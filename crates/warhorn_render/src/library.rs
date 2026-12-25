//! Uploads resources on first use and keeps the handles.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::render_resource::Face;
use warhorn_data::Resources;
use warhorn_formats::dds::Dds;
use warhorn_vfs::GameDir;

use crate::convert::{self, Form};
use crate::ground::GroundTextures;
use crate::surface::{self, Gloss};
use crate::tableau::Picture;

/// What the sky of a scene is drawn with, for people.
#[derive(Debug, Clone, Default)]
pub struct SkyReport {
    pub mesh: String,
    pub material: Option<String>,
    pub texture: Option<String>,
}

/// The roughness and the reflectance of what does not shine. An estimate.
pub const MATT: (f32, f32) = (0.9, 0.2);

/// The last of the simpler meshes: .lod4.
const SIMPLEST: u32 = 4;

/// One mesh of a model together with its material.
#[derive(Clone)]
pub struct Part {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub material_name: String,
}

#[derive(Resource)]
pub struct Library {
    pub game: GameDir,
    pub data: Resources,
    /// By the name, and whether it holds directions and not colors.
    images: HashMap<(String, bool), Option<Handle<Image>>>,
    glosses: HashMap<String, Option<Handle<Image>>>,
    materials: HashMap<String, Handle<StandardMaterial>>,
    tinted: HashMap<(String, u32), Handle<StandardMaterial>>,
    models: HashMap<(String, u32, Form), Vec<Part>>,
    levels: HashMap<(String, Form), Vec<Vec<Handle<Mesh>>>>,
    /// Textures that are painted into others, and what came out.
    pub(crate) pictures: HashMap<String, Option<Arc<Picture>>>,
    pub(crate) paintings: HashMap<String, Handle<StandardMaterial>>,
    /// Loaded with the first outdoor scene.
    pub ground: Option<GroundTextures>,
    /// The sky of the scene that was entered last, if it has one.
    pub sky: Option<SkyReport>,
    /// Things that were replaced by a placeholder, without duplicates.
    pub missing: BTreeSet<String>,
}

/// How a material treats the alpha channel. In most shaders alpha holds the
/// gloss, so it must not make the surface transparent. Guessed from shader
/// names; see docs/PLAN.md, section 3.1.
fn alpha_mode(shader: &str) -> AlphaMode {
    let shader = shader.to_ascii_lowercase();
    if ["flora", "grass", "hair"]
        .iter()
        .any(|k| shader.contains(k))
    {
        AlphaMode::Mask(0.5)
    } else if ["alpha", "particle", "water", "font"]
        .iter()
        .any(|k| shader.contains(k))
    {
        AlphaMode::Blend
    } else {
        AlphaMode::Opaque
    }
}

impl Library {
    pub fn new(game: GameDir, data: Resources) -> Self {
        Self {
            game,
            data,
            images: HashMap::new(),
            glosses: HashMap::new(),
            materials: HashMap::new(),
            tinted: HashMap::new(),
            models: HashMap::new(),
            levels: HashMap::new(),
            pictures: HashMap::new(),
            paintings: HashMap::new(),
            ground: None,
            sky: None,
            missing: BTreeSet::new(),
        }
    }

    /// The size, format and levels of a texture, if its file can be read.
    pub fn describe(&self, name: &str) -> Option<String> {
        let data = self.game.read(self.data.texture(name)?).ok()?;
        Some(crate::layer::describe(&Dds::parse(&data).ok()?))
    }

    pub fn image(&mut self, name: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        self.image_as(name, false, images)
    }

    fn image_as(
        &mut self,
        name: &str,
        plain: bool,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let key = (name.to_owned(), plain);
        if let Some(known) = self.images.get(&key) {
            return known.clone();
        }
        let handle = self
            .data
            .texture(name)
            .and_then(|file| self.game.read(file).ok())
            .and_then(|data| {
                if plain {
                    return surface::relief(&data);
                }
                convert::image(&data, &Dds::parse(&data).ok()?, false)
            })
            .map(|image| images.add(image));
        if handle.is_none() {
            self.missing.insert(format!("texture {name}"));
        }
        self.images.insert(key, handle.clone());
        handle
    }

    /// The picture that says where something shines. The same texture is used
    /// with several numbers.
    fn gloss(&mut self, gloss: &Gloss, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        let key = format!(
            "{} {:?} {} {}",
            gloss.texture, gloss.source, gloss.power, gloss.strength
        );
        if let Some(known) = self.glosses.get(&key) {
            return known.clone();
        }
        let file = (self.data.texture(gloss.texture)).and_then(|file| self.game.read(file).ok());
        let image = file.and_then(|data| gloss.image(&data));
        let handle = image.map(|image| images.add(image));
        self.glosses.insert(key, handle.clone());
        handle
    }

    pub fn material(
        &mut self,
        name: &str,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        if let Some(known) = self.materials.get(name) {
            return known.clone();
        }
        let material = match self.data.material(name).cloned() {
            Some(source) => {
                let diffuse = source
                    .textures
                    .first()
                    .filter(|t| *t != "none" && !t.is_empty());
                let texture = diffuse.and_then(|t| self.image(t, images));
                let alpha_mode = alpha_mode(&source.shader);
                let open = matches!(alpha_mode, AlphaMode::Mask(_));
                let relief = surface::texture(&source, surface::RELIEF);
                let shine = surface::of(&source);
                let shine = shine.and_then(|g| Some((g.roughness(), self.gloss(&g, images)?)));
                // Without a picture nothing shines, only a little at the edges.
                let (roughness, reflectance) = match &shine {
                    // Twice, so that white in the picture is all there can be.
                    Some((roughness, _)) => (*roughness, 2.0),
                    None => MATT,
                };
                StandardMaterial {
                    normal_map_texture: relief.and_then(|t| self.image_as(t, true, images)),
                    // Green goes down in these pictures, along with their rows.
                    flip_normal_map_y: true,
                    specular_texture: shine.map(|(_, picture)| picture),
                    // A missing texture stays easy to notice.
                    base_color: if diffuse.is_some() && texture.is_none() {
                        Color::srgb(1.0, 0.0, 1.0)
                    } else {
                        Color::WHITE
                    },
                    base_color_texture: texture,
                    perceptual_roughness: roughness,
                    reflectance,
                    alpha_mode,
                    cull_mode: (!open).then_some(Face::Back),
                    // Leaves are lit the same from both sides.
                    double_sided: false,
                    ..default()
                }
            }
            None => {
                self.missing.insert(format!("material {name}"));
                StandardMaterial::from_color(Color::srgb(1.0, 0.0, 1.0))
            }
        };
        let handle = materials.add(material);
        self.materials.insert(name.to_owned(), handle.clone());
        handle
    }

    /// A material multiplied by a color, given as `0xAARRGGBB`.
    pub fn tinted(
        &mut self,
        name: &str,
        color: u32,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let key = (name.to_lowercase(), color);
        if let Some(known) = self.tinted.get(&key) {
            return known.clone();
        }
        let plain = self.material(name, images, materials);
        let mut material = materials.get(&plain).cloned().unwrap_or_default();
        let [b, g, r, _] = color.to_le_bytes();
        material.base_color = Color::srgb_u8(r, g, b);
        let handle = materials.add(material);
        self.tinted.insert(key, handle.clone());
        handle
    }

    /// The drawable parts of a model. Empty if there is no such mesh.
    pub fn model(
        &mut self,
        name: &str,
        lod: u32,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Vec<Part> {
        self.model_as(name, lod, Form::Plain, meshes, images, materials)
    }

    /// The meshes of each part of a model for all levels of detail, the best
    /// first.
    pub fn levels(
        &mut self,
        name: &str,
        form: Form,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Vec<Vec<Handle<Mesh>>> {
        let key = (name.to_lowercase(), form);
        if let Some(known) = self.levels.get(&key) {
            return known.clone();
        }
        let best = self.model_as(name, 0, form, meshes, images, materials);
        let mut levels: Vec<Vec<Handle<Mesh>>> =
            best.iter().map(|part| vec![part.mesh.clone()]).collect();
        // A level that is missing takes the next one that there is. That the
        // original does so is not measured.
        let mut missing = 0;
        for lod in 1..=SIMPLEST {
            let mut simpler = self.model_as(name, lod, form, meshes, images, materials);
            // Each part goes on as the one with the same material.
            let found: Option<Vec<Part>> = (best.iter())
                .map(|part| {
                    let at = (simpler.iter()).position(|s| s.material_name == part.material_name);
                    at.map(|at| simpler.remove(at))
                })
                .collect();
            // One that is put together in another way would lose something.
            let Some(found) = found.filter(|_| simpler.is_empty()) else {
                missing += 1;
                continue;
            };
            for (level, part) in levels.iter_mut().zip(found) {
                level.extend(std::iter::repeat_n(part.mesh, missing + 1));
            }
            missing = 0;
        }
        self.levels.insert(key, levels.clone());
        levels
    }

    /// The same in a special form.
    pub fn model_as(
        &mut self,
        name: &str,
        lod: u32,
        form: Form,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Vec<Part> {
        let key = (name.to_lowercase(), lod, form);
        if let Some(parts) = self.models.get(&key) {
            return parts.clone();
        }
        let built: Vec<(Mesh, String)> = (self.data.model(name, lod).iter())
            .filter_map(|m| Some((convert::mesh_as(m, form)?, m.material.clone())))
            .collect();
        if built.is_empty() {
            self.missing.insert(format!("mesh {name}"));
        }
        let parts: Vec<Part> = built
            .into_iter()
            .map(|(mesh, material)| Part {
                mesh: meshes.add(mesh),
                material: self.material(&material, images, materials),
                material_name: material,
            })
            .collect();
        self.models.insert(key, parts.clone());
        parts
    }
}

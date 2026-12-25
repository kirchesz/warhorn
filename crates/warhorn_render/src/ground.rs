//! The ground of an outdoor scene: a height grid with mixed textures.

use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::shader::ShaderRef;
use warhorn_data::Resources;
use warhorn_formats::text::GroundSpec;
use warhorn_terrain::{Ground, LAYERS};
use warhorn_vfs::GameDir;

use crate::layer::{self, LEVELS, SIDE};
use crate::to_bevy;

/// What a ground that cannot be read looks like: easy to notice.
const PLACEHOLDER: [u8; 3] = [255, 0, 255];
/// A ground texture repeats `uv_scale` times over this many meters.
const TEXTURE_SPAN: f32 = 40.0;
/// Four weights fit into one texture layer.
const WEIGHT_LAYERS: usize = LAYERS.div_ceil(4);

pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundLayers>;

#[derive(Clone, ShaderType, Debug)]
pub struct Scales {
    scales: [Vec4; WEIGHT_LAYERS],
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundLayers {
    #[uniform(100)]
    scales: Scales,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    textures: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    weights: Handle<Image>,
}

impl MaterialExtension for GroundLayers {
    fn fragment_shader() -> ShaderRef {
        "embedded://warhorn_render/ground.wesl".into()
    }
}

pub struct GroundPlugin;

impl Plugin for GroundPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ground.wesl");
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default());
    }
}

/// The ground textures of the game, one array layer per ground spec.
#[derive(Clone)]
pub struct GroundTextures {
    image: Handle<Image>,
    scales: Scales,
    /// Where each layer comes from.
    pub layers: Vec<LayerReport>,
}

/// Where a layer of the ground comes from, for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerReport {
    /// The ground of `ground_specs.txt`.
    pub ground: String,
    pub texture: String,
    /// The size, format and levels of the file.
    pub source: String,
    /// What had to be done, or why it is a placeholder.
    pub changes: Vec<String>,
    pub replaced: bool,
}

/// The layers of the array, one per ground, whatever the others are like.
/// `read` gives the name and the bytes of the texture of a ground.
fn layers(
    specs: &[GroundSpec],
    read: impl Fn(&GroundSpec) -> Result<(String, Vec<u8>), String>,
) -> (Vec<u8>, Vec<LayerReport>) {
    let mut data = Vec::new();
    let mut reports = Vec::new();
    for i in 0..LAYERS {
        let spec = specs.get(i);
        let read = match spec {
            Some(spec) => read(spec),
            None => Err("the module names no such ground".to_owned()),
        };
        let mut report = LayerReport {
            ground: spec.map_or_else(|| format!("number {i}"), |s| s.id.clone()),
            texture: String::new(),
            source: String::new(),
            changes: Vec::new(),
            replaced: false,
        };
        let made = read.and_then(|(texture, bytes)| {
            report.texture = texture;
            layer::layer(&bytes)
        });
        match made {
            Ok(layer) => {
                data.extend(layer.data);
                (report.source, report.changes) = (layer.source, layer.changes);
            }
            Err(why) => {
                data.extend(layer::plain(PLACEHOLDER));
                report.changes = vec![why];
                report.replaced = true;
            }
        }
        reports.push(report);
    }
    (data, reports)
}

impl GroundTextures {
    /// Never fails: a ground whose texture cannot be read gets a placeholder,
    /// and [`Self::replaced`] says so.
    pub fn load(
        game: &GameDir,
        resources: &Resources,
        specs: &[GroundSpec],
        images: &mut Assets<Image>,
    ) -> Self {
        let (data, reports) = layers(specs, |spec| {
            let material = resources.material(&spec.material);
            let texture = material
                .and_then(|m| m.textures.first())
                .ok_or_else(|| format!("material {} is missing", spec.material))?;
            let file = resources
                .texture(texture)
                .ok_or_else(|| format!("texture {texture} is missing"))?;
            let bytes = game.read(file).map_err(|e| e.to_string())?;
            Ok((texture.clone(), bytes))
        });
        let mut scales = [Vec4::ZERO; WEIGHT_LAYERS];
        for (i, spec) in specs.iter().take(LAYERS).enumerate() {
            scales[i / 4][i % 4] = spec.uv_scale / TEXTURE_SPAN;
        }
        let mut image = array_image(
            data,
            [SIDE, SIDE],
            LAYERS as u32,
            TextureFormat::Bc1RgbaUnormSrgb,
        );
        image.texture_descriptor.mip_level_count = LEVELS;
        image.sampler = crate::convert::repeating();
        Self {
            image: images.add(image),
            scales: Scales { scales },
            layers: reports,
        }
    }

    /// What became a placeholder, and why.
    pub fn replaced(&self) -> impl Iterator<Item = String> + '_ {
        (self.layers.iter().filter(|l| l.replaced))
            .map(|l| format!("ground {}: {}", l.ground, l.changes.join(", ")))
    }
    pub fn material(&self, ground: &Ground, images: &mut Assets<Image>) -> GroundMaterial {
        let [nx, ny] = ground.vertices;
        let mut data = Vec::with_capacity(nx * ny * 4 * WEIGHT_LAYERS);
        for group in 0..WEIGHT_LAYERS {
            for y in 0..ny {
                for x in 0..nx {
                    for channel in 0..4 {
                        let weight = (ground.weights.get(group * 4 + channel))
                            .map_or(0.0, |layer| layer[ground.index(x, y)]);
                        data.push((weight * 255.0).round() as u8);
                    }
                }
            }
        }
        let mut weights = array_image(
            data,
            [nx as u32, ny as u32],
            WEIGHT_LAYERS as u32,
            TextureFormat::Rgba8Unorm,
        );
        weights.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        GroundMaterial {
            base: StandardMaterial {
                perceptual_roughness: 1.0,
                reflectance: 0.1,
                ..default()
            },
            extension: GroundLayers {
                scales: self.scales.clone(),
                textures: self.image.clone(),
                weights: images.add(weights),
            },
        }
    }
}

fn array_image(data: Vec<u8>, size: [u32; 2], layers: u32, format: TextureFormat) -> Image {
    let size = Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: layers,
    };
    let usage = RenderAssetUsages::RENDER_WORLD;
    let mut image = Image::new_uninit(size, TextureDimension::D2, format, usage);
    image.data = Some(data);
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image
}

/// The ground as one mesh. Texture coordinates address the weight texture.
pub fn mesh(ground: &Ground) -> Mesh {
    let [nx, ny] = ground.vertices;
    let mut positions = Vec::with_capacity(nx * ny);
    let mut uvs = Vec::with_capacity(nx * ny);
    let mut colors = Vec::with_capacity(nx * ny);
    for x in 0..nx {
        for y in 0..ny {
            positions.push(to_bevy(ground.position(x, y)));
            uvs.push([(x as f32 + 0.5) / nx as f32, (y as f32 + 0.5) / ny as f32]);
            let [r, g, b] = ground.colors[ground.index(x, y)];
            let color = Color::srgb(r, g, b).to_linear();
            colors.push([color.red, color.green, color.blue, 1.0]);
        }
    }
    let normals: Vec<[f32; 3]> = ground.normals().into_iter().map(to_bevy).collect();
    let indices = (ground.triangles().iter().flatten())
        .map(|&i| i as u32)
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use warhorn_formats::dds::PixelFormat;

    use super::*;
    use crate::layer::tests::dds;

    #[test]
    fn a_ground_that_cannot_be_read_leaves_the_others() {
        let spec = |i: usize| GroundSpec {
            id: format!("ground{i}"),
            flags: 0,
            material: String::new(),
            uv_scale: 1.0,
            multitex_material: String::new(),
            color: [1.0; 3],
        };
        let specs: Vec<GroundSpec> = (0..LAYERS - 1).map(spec).collect();
        let good = dds(PixelFormat::Bc1, [512, 512], &[[30, 160, 30]; 10]);
        let (data, reports) = layers(&specs, |spec| match spec.id.as_str() {
            "ground1" => Err("texture x is missing".to_owned()),
            "ground2" => Ok(("broken".to_owned(), b"DDS but no more".to_vec())),
            _ => Ok(("grass".to_owned(), good.clone())),
        });
        let one = layer::plain(PLACEHOLDER).len();
        assert_eq!(data.len(), LAYERS * one);
        let replaced: Vec<usize> = (0..LAYERS).filter(|&i| reports[i].replaced).collect();
        assert_eq!(replaced, [1, 2, LAYERS - 1]);
        assert_eq!(data[one..2 * one], layer::plain(PLACEHOLDER));
        assert_eq!(data[0..one], data[3 * one..4 * one]);
        assert_eq!(reports[1].changes, ["texture x is missing"]);
        assert_eq!(reports[2].texture, "broken");
    }
}

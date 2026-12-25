//! A Warband scene: terrain, sky, props, plants, items, lights and entry points.

pub mod agent;
mod appear;
pub mod battle;
mod carry;
pub mod fight;
mod fittings;
pub mod gait;
pub mod inspect;
pub mod mission;
pub mod nav;
mod outdoor;
pub mod outfit;
pub mod plants;
pub mod props;
pub mod sky;
pub mod solid;
pub mod things;
pub mod walker;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use fittings::Fittings;
use warhorn_data::Module;
use warhorn_formats::sco::{Scene, SceneObject};
use warhorn_formats::text::{FloraVariant, SceneDef, decode};
use warhorn_render::detail::Levels;
use warhorn_render::ground::{GroundMaterial, GroundPlugin};
use warhorn_render::particles::{Emitter, Recipe};
use warhorn_render::{Library, to_bevy_vec};
use warhorn_script::Position;
use warhorn_terrain::{Flora, Ground, Noise, TerrainCode};
use warhorn_vfs::GameDir;

const PROP: u32 = 0;
const ENTRY_POINT: u32 = 1;
const ITEM: u32 = 2;
const PLANT: u32 = 4;
const PASSAGE: u32 = 5;

/// Scene flag of rooms, which get no sun.
const INDOORS: i64 = 0x1;
/// Scene flag of rooms that still show the sky.
const FORCE_SKY: i64 = 0x2;
/// Scene flag of scenes with terrain.
const GENERATE: i64 = 0x100;
/// The ground is another one every time. Ours is always the same.
const RANDOM: i64 = 0x200;
/// The AI mesh of a random field that is this many meters off the ground belongs
/// to another one. In Native half of the points are either within centimeters or
/// farther than 12 m.
const STRANGE: f32 = 5.0;
/// Scene prop flag of helpers such as barriers and light sources.
const INVISIBLE: i64 = 0x4000;
/// Height of the eyes above the feet.
pub const EYES: f32 = 1.7;
/// Lumens for a light whose brightest color channel is 1.
const LUMENS: f32 = 20_000.0;

/// Rivers have water even though their scenes name a level far below the
/// ground. This height is a guess: grass grows down to it.
const RIVER_LEVEL: f32 = -0.3;
/// Lower water levels mean that there is no water.
const NO_WATER: f32 = -50.0;

/// Systems that keep a spawned scene up to date.
pub struct MissionPlugin;

impl Plugin for MissionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((GroundPlugin, props::PropsPlugin))
            .add_systems(
                Update,
                (plants::grow_grass, appear::appear, appear::measure),
            )
            .add_systems(PostUpdate, sky::follow_camera);
    }
}

/// Tags everything that belongs to the scene.
#[derive(Component)]
pub struct SceneEntity;

/// A sound that comes from here all the time, such as that of a fire.
#[derive(Component, Debug, Clone, Copy)]
pub struct Hum {
    pub sound: i64,
    /// Without this, it goes on only if the sound is a loop by itself.
    pub looping: bool,
}

/// Module data indexed by the names scene objects use.
#[derive(Resource)]
pub struct Catalog {
    pub module: Arc<Module>,
    noise: Noise,
    props: HashMap<String, usize>,
    items: HashMap<String, usize>,
    plants: HashMap<String, usize>,
}

impl Catalog {
    pub fn new(module: impl Into<Arc<Module>>, noise: Noise) -> Self {
        let module = module.into();
        fn index<'a>(ids: impl Iterator<Item = &'a String>) -> HashMap<String, usize> {
            ids.enumerate()
                .map(|(i, id)| (id.to_lowercase(), i))
                .collect()
        }
        Self {
            props: index(module.scene_props.iter().map(|p| &p.id)),
            items: index(module.items.iter().map(|p| &p.id)),
            plants: index(module.flora_kinds.iter().map(|p| &p.id)),
            module,
            noise,
        }
    }

    pub(crate) fn prop(&self, name: &str) -> Option<usize> {
        self.props.get(&name.to_lowercase()).copied()
    }

    pub(crate) fn item(&self, name: &str) -> Option<usize> {
        self.items.get(&name.to_lowercase()).copied()
    }

    /// What the door of a passage is called.
    pub fn door_name(&self, campaign: &props::Campaign, passage: &Passage) -> Option<String> {
        let menu = usize::try_from(campaign.0.host.stage.passages?).ok()?;
        let option = (self.module.menus.get(menu)?.options).get(passage.option as usize)?;
        let name = decode(&option.door_name);
        let name = name.trim();
        (!name.is_empty()).then(|| name.to_owned())
    }

    pub(crate) fn plant(&self, object: &SceneObject) -> Option<&FloraVariant> {
        let kind = *self.plants.get(&object.name.to_lowercase())?;
        let variants = &self.module.flora_kinds[kind].variants;
        (variants.get(object.entry as usize)).or(variants.first())
    }

    fn outdoors(&self, definition: &SceneDef, scene: &Scene) -> Option<Outdoors> {
        if definition.flags & GENERATE == 0 {
            return None;
        }
        let code = TerrainCode::parse(&definition.terrain_code)?;
        let relief = warhorn_terrain::generate(&code, &self.noise);
        let (ground, _) = Ground::new(&relief, scene.terrain.as_ref());
        let flora = warhorn_terrain::grow(&ground, &code, &self.module.flora_kinds, &self.noise);
        let stated = Some(definition.water_level).filter(|level| *level > NO_WATER);
        Some(Outdoors {
            ground,
            flora,
            water_level: stated.or(relief.has_river.then_some(RIVER_LEVEL)),
        })
    }

    /// Finds a scene by `scn_name` or `name`.
    pub fn scene(&self, name: &str) -> Option<usize> {
        let wanted = name.to_lowercase();
        let wanted = wanted.trim_start_matches("scn_");
        (self.module.scenes.iter())
            .position(|s| s.id.to_lowercase().trim_start_matches("scn_") == wanted)
    }

    /// Finds a scene and reads its file.
    pub fn load(&self, game: &GameDir, name: &str) -> Result<LoadedScene, String> {
        let index = (self.scene(name))
            .ok_or_else(|| format!("{} has no scene {name:?}", self.module.name))?;
        let definition = &self.module.scenes[index];
        let path = PathBuf::from("Modules")
            .join(&self.module.name)
            .join("SceneObj")
            .join(format!("{}.sco", definition.id));
        let data = game.read(&path).map_err(|e| e.to_string())?;
        let scene = Scene::parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(LoadedScene {
            index,
            id: definition.id.clone(),
            indoors: definition.flags & INDOORS != 0,
            random: definition.flags & RANDOM != 0,
            sky: definition.flags & INDOORS == 0 || definition.flags & FORCE_SKY != 0,
            mesh: definition.mesh.clone(),
            body: definition.body.clone(),
            outer_terrain: definition.outer_terrain.clone(),
            outdoors: self.outdoors(definition, &scene),
            scene,
        })
    }
}

/// The part of a scene that comes from its terrain code.
pub struct Outdoors {
    pub ground: Ground,
    flora: Flora,
    /// Height of the water surface.
    water_level: Option<f32>,
}

/// Module files write a missing mesh in several ways.
fn is_none(mesh: &str) -> bool {
    matches!(mesh, "none" | "0" | "")
}

/// A door to another scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Passage {
    pub place: Vec3,
    /// The entry point on the other side.
    pub entry: u32,
    /// The option of the menu that belongs to the settlement.
    pub option: u32,
}

pub struct LoadedScene {
    /// Its number in the module.
    pub index: usize,
    pub id: String,
    pub indoors: bool,
    /// Whether its ground is not made for it alone.
    random: bool,
    /// Whether the sky can be seen.
    pub sky: bool,
    /// A mesh that is the whole room, or `none`.
    mesh: String,
    /// The collision body of that room.
    pub(crate) body: String,
    outer_terrain: String,
    pub outdoors: Option<Outdoors>,
    pub scene: Scene,
}

impl LoadedScene {
    /// The ways through the scene. The AI mesh of a random field can belong to
    /// another ground, as in all four `random_scene_*_forest`, and hangs in the
    /// air or lies deep below. It would lead people anywhere but to each other,
    /// so without it they go straight, as in scenes that have none. Only random
    /// fields are asked: in others the mesh may lie on floors high above.
    pub fn paths(&self) -> nav::Paths {
        let mesh = self.scene.ai_mesh.as_ref();
        let fitting = mesh.filter(|mesh| {
            let off = self.off_the_ground(&mesh.vertices);
            !self.random || off.is_none_or(|off| off < STRANGE)
        });
        fitting.map_or_else(nav::Paths::default, nav::Paths::new)
    }

    /// How far half of the points are from the ground at least, if there is any.
    fn off_the_ground(&self, points: &[[f32; 3]]) -> Option<f32> {
        let ground = &self.outdoors.as_ref()?.ground;
        let mut off: Vec<f32> = (points.iter())
            .filter_map(|[x, y, z]| Some((ground.height_at(*x, *y)? - z).abs()))
            .collect();
        off.sort_by(f32::total_cmp);
        off.get(off.len() / 2).copied()
    }

    /// Lifts a point that is below the ground.
    pub(crate) fn above_ground(&self, point: Vec3) -> Vec3 {
        let ground = self.outdoors.as_ref().map(|o| &o.ground);
        match ground.and_then(|g| g.height_at(point.x, -point.z)) {
            Some(height) => point.with_y(point.y.max(height)),
            None => point,
        }
    }

    /// Entry points by number, as camera transforms at eye height.
    pub fn entry_points(&self) -> Vec<(u32, Transform)> {
        let mut out: Vec<(u32, Transform)> = (self.scene.objects.iter())
            .filter(|o| o.kind == ENTRY_POINT)
            .map(|o| {
                let eye = self.above_ground(to_bevy_vec(o.position)) + Vec3::Y * EYES;
                let mut forward = to_bevy_vec(o.rotation[1]);
                forward.y = 0.0;
                let forward = forward.try_normalize().unwrap_or(Vec3::NEG_Z);
                (
                    o.entry,
                    Transform::from_translation(eye).looking_to(forward, Vec3::Y),
                )
            })
            .collect();
        out.sort_by_key(|(number, _)| *number);
        out
    }

    /// Where the feet go at an entry point. If there is no such number, it is
    /// the first one.
    pub fn entry(&self, number: u32) -> Transform {
        let entries = self.entry_points();
        let found = (entries.iter().find(|(n, _)| *n == number)).or(entries.first());
        let middle = || Transform::from_translation(self.center() + Vec3::Y * EYES);
        let eyes = found.map_or_else(middle, |(_, t)| *t);
        eyes.with_translation(eyes.translation - Vec3::Y * EYES)
    }

    /// Whether a scene prop with such a name stands there.
    pub fn has_prop(&self, part: &str) -> bool {
        (self.scene.objects.iter()).any(|o| o.kind == PROP && o.name.to_lowercase().contains(part))
    }

    /// The height of the water, if there is any.
    pub fn water(&self) -> Option<f32> {
        self.outdoors.as_ref()?.water_level
    }

    pub fn passages(&self) -> Vec<Passage> {
        (self.scene.objects.iter())
            .filter(|o| o.kind == PASSAGE)
            .map(|o| Passage {
                place: to_bevy_vec(o.position),
                entry: o.entry,
                option: o.menu_entry,
            })
            .collect()
    }

    /// Where walkers may go: the terrain without its edge, or everything for a
    /// room. Falling out of the scene leads back to the first entry point.
    pub fn limits(&self) -> walker::Limits {
        const EDGE: f32 = 1.0;
        const DEPTH: f32 = 30.0;
        let heights = self.scene.objects.iter().map(|o| o.position[2]);
        let lowest = heights.fold(f32::MAX, f32::min);
        let (area, lowest) = match &self.outdoors {
            Some(outdoors) => {
                let [x, y] = outdoors.ground.size();
                let heights = outdoors.ground.heights.iter().copied();
                let area = Rect::new(EDGE, EDGE - y, x - EDGE, -EDGE);
                (area, heights.fold(lowest, f32::min))
            }
            None => (Rect::new(-1e4, -1e4, 1e4, 1e4), lowest),
        };
        let first = self.entry_points().first().map_or(0, |(number, _)| *number);
        let start = self.entry(first).translation;
        walker::Limits {
            area,
            bottom: lowest.min(start.y) - DEPTH,
            start,
        }
    }

    /// The middle of the terrain, or of everything that was placed.
    pub fn center(&self) -> Vec3 {
        if let Some(outdoors) = &self.outdoors {
            let [x, y] = outdoors.ground.size().map(|s| s / 2.0);
            let height = outdoors.ground.height_at(x, y).unwrap_or(0.0);
            return Vec3::new(x, height, -y);
        }
        let sum: Vec3 = (self.scene.objects.iter())
            .map(|o| to_bevy_vec(o.position))
            .sum();
        sum / self.scene.objects.len().max(1) as f32
    }
}

/// Where an object stands. The three rows of its rotation are taken to be its
/// local x, y and z axes; a mirrored object has a negative determinant.
pub fn object_transform(object: &SceneObject) -> Transform {
    place(object.rotation, object.position, object.scale)
}

/// Where a position of the scripts is.
pub fn transform(position: &Position) -> Transform {
    place(position.axes, position.origin, position.scale)
}

pub(crate) fn place(axes: [[f32; 3]; 3], origin: [f32; 3], scale: [f32; 3]) -> Transform {
    let [x, y, z] = axes.map(to_bevy_vec);
    let matrix = Mat4::from_cols(
        (x * scale[0]).extend(0.0),
        (z * scale[2]).extend(0.0),
        (-y * scale[1]).extend(0.0),
        to_bevy_vec(origin).extend(1.0),
    );
    Transform::from_matrix(matrix)
}

pub struct Spawner<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub library: &'a mut Library,
    pub meshes: &'a mut Assets<Mesh>,
    pub images: &'a mut Assets<Image>,
    pub materials: &'a mut Assets<StandardMaterial>,
    pub ground_materials: &'a mut Assets<GroundMaterial>,
}

impl Spawner<'_, '_, '_> {
    fn model(&mut self, name: &str, transform: Transform) {
        self.model_of(name, transform, None);
    }

    /// Shows a model. The number is that of the scene prop, if it is one.
    fn model_of(&mut self, name: &str, transform: Transform, prop: Option<usize>) {
        let parts = (self.library).model(name, 0, self.meshes, self.images, self.materials);
        for part in parts {
            let mut entity = self.commands.spawn((
                SceneEntity,
                Mesh3d(part.mesh),
                MeshMaterial3d(part.material),
                transform,
            ));
            if let Some(index) = prop {
                entity.insert(props::PropPart::new(index));
            }
        }
    }

    /// Shows an item that lies in the scene, as the prop with this number.
    /// One that somebody has let go of is turned flat onto the ground.
    pub(crate) fn lying(&mut self, mesh: &str, place: Transform, number: usize, flat: bool) {
        let place = if flat {
            let points = (self.library.data.model(mesh, 0).into_iter())
                .flat_map(|part| &part.positions)
                .map(|&p| to_bevy_vec(p));
            place * laid_flat(points)
        } else {
            place
        };
        let levels = (self.library).levels(
            mesh,
            warhorn_render::Form::Plain,
            self.meshes,
            self.images,
            self.materials,
        );
        let parts = (self.library).model(mesh, 0, self.meshes, self.images, self.materials);
        let mut levels = levels.into_iter();
        for part in parts {
            let mut entity = self.commands.spawn((
                SceneEntity,
                Mesh3d(part.mesh),
                MeshMaterial3d(part.material),
                place,
                props::PropPart::new(number),
                // Small things cast no shadows, so that hundreds of them cost
                // little.
                NotShadowCaster,
            ));
            if let Some(levels) = levels.next().and_then(Levels::new) {
                entity.insert(levels);
            }
        }
    }

    fn missing(&mut self, what: String) {
        self.library.missing.insert(what);
    }

    /// Places every object. Returns how many lights there are.
    pub fn spawn(&mut self, catalog: &Catalog, loaded: &LoadedScene, night: bool) -> usize {
        let module = &catalog.module;
        if !is_none(&loaded.mesh) {
            self.model(&loaded.mesh, Transform::IDENTITY);
        }
        if let Some(outdoors) = &loaded.outdoors {
            self.outdoor(catalog, loaded, outdoors);
        }
        let mut lights = 0;
        let mut number = 0;
        // Items are numbered after all props, as the scripts see them.
        let props = loaded.scene.objects.iter().filter(|o| o.kind == PROP);
        let mut thing = props.count();
        for object in &loaded.scene.objects {
            let name = object.name.to_lowercase();
            let transform = object_transform(object);
            match object.kind {
                PROP => {
                    let index = number;
                    number += 1;
                    let Some(prop) = catalog.props.get(&name).map(|&i| &module.scene_props[i])
                    else {
                        self.missing(format!("scene prop {name}"));
                        continue;
                    };
                    if prop.flags & INVISIBLE == 0 && prop.mesh != "0" {
                        self.model_of(&prop.mesh, transform, Some(index));
                    }
                    let fittings = fittings::from_triggers(
                        &prop.triggers,
                        fittings::PROP_INIT,
                        object.scale[0],
                        night,
                    );
                    lights += usize::from(fittings.light.is_some());
                    self.fit(module, &fittings, transform);
                }
                ITEM => {
                    let Some(item) = catalog.item(&name) else {
                        self.missing(format!("item {name}"));
                        continue;
                    };
                    if let Some(mesh) = outfit::lying_mesh(&module.items[item]) {
                        self.lying(mesh, transform, thing, false);
                    }
                    thing += 1;
                }
                PLANT => match catalog.plant(object) {
                    Some(variant) => self.model(&variant.mesh, transform),
                    None => self.missing(format!("plant {name}")),
                },
                ENTRY_POINT | PASSAGE => {}
                other => self.missing(format!("object of kind {other}")),
            }
        }
        lights
    }

    /// Adds what the script of a prop brings with it.
    fn fit(&mut self, module: &Module, fittings: &Fittings, prop: Transform) {
        let light = fittings.light.as_ref();
        if let Some(light) = light.and_then(|light| point_light(light, prop)) {
            self.commands.spawn((SceneEntity, light));
        }
        for emitter in &fittings.emitters {
            if let Some(new) = emitting(module, emitter) {
                let mut place = prop;
                place.translation = prop.transform_point(to_bevy_vec(emitter.offset));
                self.commands.spawn((SceneEntity, new, place));
            }
        }
        for &(sound, looping) in &fittings.sounds {
            (self.commands).spawn((SceneEntity, Hum { sound, looping }, prop));
        }
    }
}

/// The turn that lays a model down on its flattest side, and the lift that
/// puts that side on the ground. How the original lays things is not known.
fn laid_flat(points: impl Iterator<Item = Vec3>) -> Transform {
    let points: Vec<Vec3> = points.collect();
    let Some(&first) = points.first() else {
        return Transform::IDENTITY;
    };
    let (low, high) =
        (points.iter()).fold((first, first), |(low, high), p| (low.min(*p), high.max(*p)));
    let size = high - low;
    let turn = if size.y <= size.x.min(size.z) {
        Quat::IDENTITY
    } else if size.x <= size.z {
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
    } else {
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
    };
    let lowest = (points.iter())
        .map(|p| (turn * *p).y)
        .fold(f32::MAX, f32::min);
    Transform::from_translation(Vec3::Y * -lowest).with_rotation(turn)
}

/// A light in the place where a script puts it, if it is not black.
pub(crate) fn point_light(
    light: &fittings::Light,
    prop: Transform,
) -> Option<(PointLight, Transform)> {
    let peak = light.color.into_iter().fold(0.0f32, f32::max);
    let [r, g, b] = light.color.map(|c| c / peak);
    let lamp = PointLight {
        color: Color::linear_rgb(r, g, b),
        intensity: peak * LUMENS,
        range: 25.0,
        ..default()
    };
    let position = prop.transform_point(to_bevy_vec(light.offset));
    (peak > 0.0).then(|| (lamp, Transform::from_translation(position)))
}

/// The particles of a script, if they come by themselves or were asked to.
pub(crate) fn emitting(module: &Module, emitter: &fittings::Emitter) -> Option<Emitter> {
    let index = usize::try_from(emitter.system).ok()?;
    let recipe = Recipe::new(module.particle_systems.get(index)?);
    (emitter.forced || recipe.runs_always()).then(|| Emitter::new(index, 1.0))
}

/// Lines that show entry points (with their heading) and passages.
pub fn draw_markers(loaded: &LoadedScene, gizmos: &mut Gizmos) {
    for object in &loaded.scene.objects {
        let color = match object.kind {
            ENTRY_POINT => Color::srgb(0.2, 0.8, 1.0),
            PASSAGE => Color::srgb(1.0, 0.8, 0.2),
            _ => continue,
        };
        let base = to_bevy_vec(object.position);
        let head = base + Vec3::Y * 1.7;
        gizmos.line(base, head, color);
        gizmos.sphere(head, 0.15, color);
        gizmos.arrow(head, head + to_bevy_vec(object.rotation[1]) * 0.6, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(rotation: [[f32; 3]; 3]) -> SceneObject {
        SceneObject {
            kind: PROP,
            id: 0,
            unused: 0,
            rotation,
            position: [1.0, 2.0, 3.0],
            name: String::new(),
            entry: 0,
            menu_entry: 0,
            scale: [1.0, 1.0, 1.0],
        }
    }

    /// Rotating in Warband and then converting must equal converting first.
    #[test]
    fn transform_agrees_with_axis_conversion() {
        // A quarter turn about the vertical axis, and a mirrored object.
        for rotation in [
            [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        ] {
            let vertex = [0.5, 0.25, 0.125];
            let mut expected = [1.0, 2.0, 3.0];
            for (axis, amount) in rotation.iter().zip(vertex) {
                for i in 0..3 {
                    expected[i] += axis[i] * amount;
                }
            }
            let actual = object_transform(&object(rotation)).transform_point(to_bevy_vec(vertex));
            assert!(actual.distance(to_bevy_vec(expected)) < 1e-5);
        }
    }
}

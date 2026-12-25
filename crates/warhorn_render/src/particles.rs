//! Fire, smoke, blood, dust and rain, as `particle_systems.txt` describes
//! them. The processor moves the particles; each system is one mesh that is
//! built anew in every frame.

use std::f32::consts::TAU;

use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use warhorn_formats::text::ParticleSystem;

use crate::{Library, to_bevy_vec};

// Flags of a system.
const ALWAYS: i64 = 0x2;
/// The velocity does not turn with the emitter.
const GLOBAL: i64 = 0x10;
const ON_WATER: i64 = 0x20;
/// How a particle faces the camera.
const FACING: i64 = 0x300;
/// Upright, turned to the camera.
const UPRIGHT: i64 = 0x100;
const TOWARD_CAMERA: i64 = 0x200;
/// Along its way, like a drop.
const DROP: i64 = 0x300;
const ALONG_WAY: i64 = 0x400;
const ANY_ANGLE: i64 = 0x1000;
const ANY_SIZE: i64 = 0x2000;
const FLAT_TURBULENCE: i64 = 0x1_0000;

/// Material flag of flames and sparks, which only add light.
const ADDITIVE: u32 = 0x200;

const GRAVITY: f32 = 9.81;
/// Meters per second squared for a turbulence strength of 1. An estimate: with
/// 1, snow would fly faster than arrows.
const TURBULENCE: f32 = 0.1;
/// How much the size of particles differs if it may. An estimate.
const SIZES: f32 = 0.4;
/// Emitters farther away than this rest.
const FAR: f32 = 160.0;
/// The most particles of one system.
const MOST: usize = 6000;
/// Steps in which the past of a new fire is made up.
const PAST: usize = 12;

/// A value that goes from the first number to the second between two moments
/// of the life of a particle, which are from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fade([f32; 4]);

impl Fade {
    fn at(self, moment: f32) -> f32 {
        let [t1, v1, t2, v2] = self.0;
        if moment <= t1 {
            v1
        } else if moment >= t2 {
            v2
        } else {
            v1 + (v2 - v1) * (moment - t1) / (t2 - t1)
        }
    }
}

/// The numbers of a system by their names.
#[derive(Debug, Clone)]
pub struct Recipe {
    pub id: String,
    pub mesh: String,
    flags: i64,
    /// Particles per second.
    pub rate: f32,
    pub life: f32,
    damping: f32,
    gravity: f32,
    turbulence: [f32; 2],
    alpha: Fade,
    color: [Fade; 3],
    scale: Fade,
    /// Half of the box in which they appear, in the axes of Bevy.
    area: Vec3,
    velocity: Vec3,
    /// How far the velocity may be off, in meters per second.
    spread: f32,
    /// Radians per second.
    spin: f32,
    spin_damping: f32,
}

impl Recipe {
    pub fn new(source: &ParticleSystem) -> Self {
        let v = &source.values;
        let fade = |at: usize| Fade([v[at], v[at + 1], v[at + 2], v[at + 3]]);
        Self {
            id: source.id.clone(),
            mesh: source.mesh.clone(),
            flags: source.flags,
            rate: v[0].max(0.0),
            life: v[1].max(0.01),
            damping: v[2],
            gravity: v[3],
            turbulence: [v[4], v[5]],
            alpha: fade(6),
            color: [fade(10), fade(14), fade(18)],
            scale: fade(22),
            area: to_bevy_vec([v[26], v[27], v[28]]).abs(),
            velocity: to_bevy_vec([v[29], v[30], v[31]]),
            spread: v[32],
            spin: v[33].to_radians(),
            spin_damping: v[34],
        }
    }

    /// How opaque a particle is at a moment of its life: unlike the other
    /// values it starts from nothing and grows to that of its first moment.
    fn opacity(&self, moment: f32) -> f32 {
        let [first, value, ..] = self.alpha.0;
        if moment < first {
            value * moment.max(0.0) / first
        } else {
            self.alpha.at(moment)
        }
    }

    fn has(&self, flag: i64) -> bool {
        self.flags & flag != 0
    }

    /// About how far from the emitter its particles can be seen, in meters.
    pub fn reach(&self) -> f32 {
        // Drag slows them down.
        let seconds = if self.damping > 0.01 {
            (1.0 - (-self.damping * self.life).exp()) / self.damping
        } else {
            self.life
        };
        let way = (self.velocity.length() + self.spread) * seconds;
        let fall = 0.5 * (self.gravity * GRAVITY).abs() * seconds * seconds;
        self.area.length() + way + fall + self.scale.0[1].max(self.scale.0[3])
    }

    /// Whether it needs nobody to start it.
    pub fn runs_always(&self) -> bool {
        self.has(ALWAYS)
    }
}

#[derive(Debug, Clone, Copy)]
struct Particle {
    place: Vec3,
    velocity: Vec3,
    age: f32,
    angle: f32,
    spin: f32,
    size: f32,
    /// How the emitter was turned.
    turn: Quat,
}

/// Small, fast and the same on every computer.
#[derive(Debug, Clone)]
struct Dice(u32);

impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    /// From -1 to 1.
    fn both(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    fn direction(&mut self) -> Vec3 {
        let (up, turn) = (self.both(), self.unit() * TAU);
        let flat = (1.0 - up * up).max(0.0).sqrt();
        Vec3::new(flat * turn.cos(), up, flat * turn.sin())
    }
}

/// The picture of a particle.
struct Shape {
    corners: Vec<(Vec3, [f32; 2], [f32; 4])>,
    triangles: Vec<u32>,
    material: Handle<StandardMaterial>,
    adds_light: bool,
}

struct System {
    recipe: Recipe,
    /// Known after its first particle.
    shape: Option<Shape>,
    alive: Vec<Particle>,
    shown: Option<(Entity, Handle<Mesh>)>,
}

/// All particles that can be seen.
#[derive(Resource)]
pub struct Particles {
    systems: Vec<System>,
    dice: Dice,
    seconds: f32,
    /// The height of the water, for splashes.
    pub water: Option<f32>,
    /// The light that falls on smoke and dust.
    pub light: Vec3,
}

/// Particles come from here while it exists.
#[derive(Component, Debug, Clone)]
pub struct Emitter {
    pub system: usize,
    /// Compared with the usual number of particles.
    pub amount: f32,
    owed: f32,
    begun: bool,
}

impl Emitter {
    pub fn new(system: usize, amount: f32) -> Self {
        Self {
            system,
            amount,
            owed: 0.0,
            begun: false,
        }
    }
}

fn wave(place: Vec3, seconds: f32) -> Vec3 {
    let at = |a: f32, b: f32, c: f32| (a * 1.7 + seconds * 0.9).sin() + (b * 1.1 - c * 0.7).cos();
    Vec3::new(
        at(place.x + 1.3, place.y, place.z),
        at(place.y + 4.1, place.z, place.x) * 0.5,
        at(place.z + 2.7, place.x, place.y),
    ) * 0.5
}

impl Recipe {
    fn create(&self, dice: &mut Dice, from: &GlobalTransform, water: Option<f32>) -> Particle {
        let (_, turn, place) = from.to_scale_rotation_translation();
        let inside = self.area * Vec3::new(dice.both(), dice.both(), dice.both());
        let way = self.velocity + dice.direction() * self.spread * dice.unit();
        let (inside, velocity) = if self.has(GLOBAL) {
            (inside, way)
        } else {
            (turn * inside, turn * way)
        };
        let mut place = place + inside;
        if self.has(ON_WATER)
            && let Some(level) = water
        {
            place.y = level;
        }
        Particle {
            place,
            velocity,
            age: 0.0,
            angle: if self.has(ANY_ANGLE) {
                dice.unit() * TAU
            } else {
                0.0
            },
            spin: self.spin * if dice.unit() < 0.5 { -1.0 } else { 1.0 },
            size: if self.has(ANY_SIZE) {
                1.0 + SIZES * dice.both()
            } else {
                1.0
            },
            turn,
        }
    }

    fn advance(&self, particle: &mut Particle, seconds: f32, now: f32) {
        let [size, strength] = self.turbulence;
        if strength != 0.0 {
            let mut push = wave(particle.place / size.max(0.1) * TAU, now);
            if self.has(FLAT_TURBULENCE) {
                push.y = 0.0;
            }
            particle.velocity += push * strength * TURBULENCE * seconds;
        }
        particle.velocity.y -= self.gravity * GRAVITY * seconds;
        particle.velocity *= (-self.damping * seconds).exp();
        particle.place += particle.velocity * seconds;
        particle.spin *= (-self.spin_damping * seconds).exp();
        particle.angle += particle.spin * seconds;
        particle.age += seconds;
    }

    /// How a particle is turned to be seen by the camera.
    fn facing(&self, particle: &Particle, eye: &GlobalTransform) -> Quat {
        let toward = (eye.translation() - particle.place).normalize_or(Vec3::Z);
        let along = |up: Vec3| {
            let up = up.normalize_or(Vec3::Y);
            let right = up.cross(toward).normalize_or(eye.right().into());
            Quat::from_mat3(&Mat3::from_cols(right, up, right.cross(up)))
        };
        let turn = match self.flags & FACING {
            DROP => return along(particle.velocity),
            _ if self.has(ALONG_WAY) => return along(particle.velocity),
            UPRIGHT => along(Vec3::Y),
            TOWARD_CAMERA => eye.rotation(),
            _ => particle.turn,
        };
        turn * Quat::from_rotation_z(particle.angle)
    }
}

impl Particles {
    pub fn new(systems: &[ParticleSystem]) -> Self {
        let systems = systems.iter().map(|s| System {
            recipe: Recipe::new(s),
            shape: None,
            alive: Vec::new(),
            shown: None,
        });
        Self {
            systems: systems.collect(),
            dice: Dice(0x9e37_79b9),
            seconds: 0.0,
            water: None,
            light: Vec3::ONE,
        }
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        let id = id.trim_start_matches("psys_");
        (self.systems.iter()).position(|s| s.recipe.id.trim_start_matches("psys_") == id)
    }

    pub fn recipe(&self, system: usize) -> Option<&Recipe> {
        self.systems.get(system).map(|s| &s.recipe)
    }

    pub fn len(&self) -> usize {
        self.systems.len()
    }

    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }

    /// How many particles a system has now.
    pub fn alive(&self, system: usize) -> usize {
        self.systems.get(system).map_or(0, |s| s.alive.len())
    }

    /// Takes everything away that is in the air.
    pub fn clear(&mut self) {
        self.systems.iter_mut().for_each(|s| s.alive.clear());
    }

    /// Many particles at once. The percent are those of a second.
    pub fn burst(&mut self, system: usize, from: Transform, percent: f32) {
        let Some(found) = self.systems.get_mut(system) else {
            return;
        };
        let count = (found.recipe.rate * percent / 100.0).round().max(1.0) as usize;
        let from = GlobalTransform::from(from);
        for _ in 0..count.min(MOST.saturating_sub(found.alive.len())) {
            let new = (found.recipe).create(&mut self.dice, &from, self.water);
            found.alive.push(new);
        }
    }

    fn emit(&mut self, emitter: &mut Emitter, from: &GlobalTransform, seconds: f32) {
        let Some(system) = self.systems.get_mut(emitter.system) else {
            return;
        };
        let recipe = &system.recipe;
        let begins = !std::mem::replace(&mut emitter.begun, true);
        // A fire that has just come into view has been burning for a while.
        let past = if begins { recipe.life } else { 0.0 };
        emitter.owed += recipe.rate * emitter.amount * (seconds + past);
        let count = emitter.owed.floor();
        emitter.owed -= count;
        let count = (count as usize).min(MOST.saturating_sub(system.alive.len()));
        for _ in 0..count {
            let mut new = recipe.create(&mut self.dice, from, self.water);
            if begins {
                let step = recipe.life * self.dice.unit() / PAST as f32;
                (0..PAST).for_each(|_| recipe.advance(&mut new, step, self.seconds));
            }
            system.alive.push(new);
        }
    }

    fn advance(&mut self, seconds: f32) {
        self.seconds += seconds;
        for System { recipe, alive, .. } in &mut self.systems {
            alive.retain_mut(|particle| {
                recipe.advance(particle, seconds, self.seconds);
                particle.age < recipe.life
            });
        }
    }
}

/// Loads what a particle looks like.
fn shape(
    recipe: &Recipe,
    library: &mut Library,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> Shape {
    let source = library.data.mesh(&recipe.mesh).cloned();
    if source.is_none() {
        library.missing.insert(format!("mesh {}", recipe.mesh));
    }
    let mut corners = Vec::new();
    let mut triangles = Vec::new();
    let mut material = None;
    if let Some(mesh) = source {
        for vertex in &mesh.vertices {
            let place = mesh.positions.get(vertex.position as usize);
            let place = place.map_or(Vec3::ZERO, |p| to_bevy_vec(*p));
            let [b, g, r, a] = vertex.color.to_le_bytes();
            let color = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
            corners.push((place, [vertex.uv[0], 1.0 - vertex.uv[1]], color));
        }
        let count = corners.len() as u32;
        let whole = (mesh.triangles.iter()).filter(|t| t.iter().all(|i| *i < count));
        triangles.extend(whole.flatten());
        material = library.data.material(&mesh.material).cloned();
        if material.is_none() {
            (library.missing).insert(format!("material {}", mesh.material));
        }
    }
    let adds_light = material.as_ref().is_some_and(|m| m.flags & ADDITIVE != 0);
    let texture = (material.iter().flat_map(|m| m.textures.first()))
        .find(|t| *t != "none" && !t.is_empty())
        .and_then(|t| library.image(t, images));
    let material = materials.add(StandardMaterial {
        base_color_texture: texture,
        unlit: true,
        alpha_mode: if adds_light {
            AlphaMode::Add
        } else {
            AlphaMode::Blend
        },
        cull_mode: None,
        fog_enabled: !adds_light,
        ..default()
    });
    Shape {
        corners,
        triangles,
        material,
        adds_light,
    }
}

/// Writes all particles of a system into its mesh. Returns their middle.
fn build(system: &System, shape: &Shape, eye: &GlobalTransform, light: Vec3) -> (Mesh, Vec3) {
    let recipe = &system.recipe;
    let sum: Vec3 = system.alive.iter().map(|p| p.place).sum();
    let middle = sum / system.alive.len().max(1) as f32;
    let count = system.alive.len() * shape.corners.len();
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let mut colors = Vec::with_capacity(count);
    let mut indices = Vec::with_capacity(system.alive.len() * shape.triangles.len());
    // The farthest are drawn first.
    let mut order: Vec<(f32, &Particle)> = (system.alive.iter())
        .map(|p| (p.place.distance_squared(eye.translation()), p))
        .collect();
    if !shape.adds_light {
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
    }
    let light = if shape.adds_light { Vec3::ONE } else { light };
    for (_, particle) in order {
        let moment = particle.age / recipe.life;
        let turn = recipe.facing(particle, eye);
        let size = recipe.scale.at(moment) * particle.size;
        let [r, g, b] = recipe.color.map(|fade| fade.at(moment).max(0.0));
        let tint = Color::srgb(r, g, b).to_linear();
        let tint = [
            tint.red * light.x,
            tint.green * light.y,
            tint.blue * light.z,
            recipe.opacity(moment).clamp(0.0, 1.0),
        ];
        let first = positions.len() as u32;
        for (corner, uv, color) in &shape.corners {
            let place = particle.place - middle + turn * (*corner * size);
            positions.push(place.to_array());
            uvs.push(*uv);
            colors.push([0, 1, 2, 3].map(|i| color[i] * tint[i]));
        }
        indices.extend(shape.triangles.iter().map(|i| i + first));
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
    (mesh, middle)
}

type Shown<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut GlobalTransform,
        &'static mut Visibility,
    ),
    (With<Cloud>, Without<Emitter>, Without<Camera3d>),
>;

/// The mesh of a whole system.
#[derive(Component)]
struct Cloud;

#[allow(clippy::too_many_arguments)]
fn run(
    mut commands: Commands,
    time: Res<Time>,
    particles: Option<ResMut<Particles>>,
    mut library: ResMut<Library>,
    mut emitters: Query<(&mut Emitter, &GlobalTransform, Option<&InheritedVisibility>)>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut shown: Shown,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(mut particles) = particles else {
        return;
    };
    let active = cameras.iter().filter(|(camera, _)| camera.is_active);
    let Some((_, eye)) = active.min_by_key(|(camera, _)| camera.order) else {
        return;
    };
    // After a long frame, nothing jumps.
    let seconds = time.delta_secs().min(0.1);
    particles.advance(seconds);
    for (mut emitter, from, visibility) in &mut emitters {
        // A torch in the belt does not burn.
        let is_seen = visibility.is_none_or(|v| v.get());
        if is_seen && from.translation().distance(eye.translation()) < FAR {
            particles.emit(&mut emitter, from, seconds);
        } else {
            emitter.begun = false;
        }
    }
    let light = particles.light;
    for system in &mut particles.systems {
        if system.alive.is_empty() {
            if let Some((entity, _)) = &system.shown
                && let Ok((_, _, mut visibility)) = shown.get_mut(*entity)
            {
                visibility.set_if_neq(Visibility::Hidden);
            }
            continue;
        }
        if system.shape.is_none() {
            let new = shape(&system.recipe, &mut library, &mut images, &mut materials);
            system.shape = Some(new);
        }
        let Some(shape) = &system.shape else { continue };
        if shape.triangles.is_empty() {
            continue;
        }
        let (mesh, middle) = build(system, shape, eye, light);
        let place = Transform::from_translation(middle);
        match &system.shown {
            Some((entity, handle)) => {
                if let Some(mut known) = meshes.get_mut(handle) {
                    *known = mesh;
                }
                if let Ok((mut transform, mut global, mut visibility)) = shown.get_mut(*entity) {
                    *transform = place;
                    *global = place.into();
                    visibility.set_if_neq(Visibility::Inherited);
                }
            }
            None => {
                let handle = meshes.add(mesh);
                let entity = commands.spawn((
                    Cloud,
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(shape.material.clone()),
                    place,
                    GlobalTransform::from(place),
                    NoFrustumCulling,
                    NotShadowCaster,
                    NotShadowReceiver,
                    // Scenes and the map are never seen together.
                    RenderLayers::from_layers(&[0, 1]),
                ));
                system.shown = Some((entity.id(), handle));
            }
        }
    }
}

/// Moves and shows [`Particles`].
pub struct ParticlePlugin;

impl Plugin for ParticlePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, run.after(TransformSystems::Propagate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(flags: i64, change: impl FnOnce(&mut [f32; 35])) -> ParticleSystem {
        let mut values = [0.0; 35];
        (values[0], values[1]) = (10.0, 2.0);
        // The alpha goes from 1 to 0 in the second half.
        values[6..10].copy_from_slice(&[0.5, 1.0, 1.0, 0.0]);
        change(&mut values);
        ParticleSystem {
            id: "psys_test".into(),
            flags,
            mesh: "none".into(),
            values,
        }
    }

    #[test]
    fn values_stay_outside_of_their_moments() {
        let fade = Fade([0.5, 1.0, 1.0, 0.0]);
        assert_eq!(
            [0.0, 0.5, 0.75, 1.0].map(|t| fade.at(t)),
            [1.0, 1.0, 0.5, 0.0]
        );
        // Both moments may be the same.
        assert_eq!(Fade([0.0, 3.0, 0.0, 4.0]).at(0.5), 4.0);
    }

    #[test]
    fn particles_fade_in_from_nothing() {
        let recipe = Recipe::new(&system(0, |_| {}));
        let seen = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| recipe.opacity(t));
        assert_eq!(seen, [0.0, 0.5, 1.0, 0.5, 0.0]);
    }

    #[test]
    fn a_fire_burns_from_the_first_frame() {
        let mut particles = Particles::new(&[system(ALWAYS, |v| v[31] = 1.0)]);
        let mut emitter = Emitter::new(0, 1.0);
        let from = GlobalTransform::from_xyz(5.0, 0.0, 0.0);
        particles.emit(&mut emitter, &from, 0.0);
        assert_eq!(particles.alive(0), 20);
        let heights = particles.systems[0].alive.iter().map(|p| p.place.y);
        let (low, high) = heights.fold((f32::MAX, 0.0f32), |(l, h), y| (l.min(y), h.max(y)));
        // Warband's z is up, and nothing lives longer than two seconds.
        assert!(low < 0.5 && (1.0..=2.01).contains(&high), "{low} {high}");
        // As many come as go.
        for _ in 0..200 {
            particles.advance(0.05);
            particles.emit(&mut emitter, &from, 0.05);
        }
        assert!((18..=21).contains(&particles.alive(0)));
    }

    #[test]
    fn bursts_die_away() {
        let mut particles = Particles::new(&[system(0, |v| (v[0], v[3]) = (500.0, 1.0))]);
        particles.burst(0, Transform::default(), 10.0);
        assert_eq!(particles.alive(0), 50);
        particles.burst(0, Transform::default(), 0.01);
        assert_eq!(particles.alive(0), 51);
        particles.advance(1.0);
        assert!(particles.systems[0].alive[0].place.y < -5.0);
        particles.advance(1.1);
        assert_eq!(particles.alive(0), 0);
        particles.burst(7, Transform::default(), 100.0);
    }

    #[test]
    fn particles_look_at_the_camera() {
        let recipe = Recipe::new(&system(UPRIGHT, |_| {}));
        let mut dice = Dice(1);
        let particle = recipe.create(&mut dice, &GlobalTransform::IDENTITY, None);
        let eye = GlobalTransform::from_xyz(10.0, 5.0, 0.0);
        let turn = recipe.facing(&particle, &eye);
        assert!((turn * Vec3::Y).distance(Vec3::Y) < 1e-5);
        assert!((turn * Vec3::Z).distance(Vec3::X) < 1e-5);
    }
}

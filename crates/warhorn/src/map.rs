//! `map`: the campaign map. The player travels over it, and the menus and
//! conversations of the module open on the way.

use std::collections::HashMap;
use std::error::Error;
use std::sync::Arc;

use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_data::Module;
use warhorn_mission::agent;
use warhorn_render::particles::{Emitter, Particles};
use warhorn_render::world_map::{foam, grow, shades, surface, trees};
use warhorn_render::{Form, Library, to_bevy_vec};
use warhorn_ui::{
    Action, Label, Overview, Remark, Screen, Session, Shown, UiPlugin, WindowUi, fill, to_screen,
};
use warhorn_vfs::GameDir;
use warhorn_world::tableaux;
use warhorn_world::travel::{HOURS_PER_STEP, Order, behavior, flag};
use warhorn_world::{MAIN_PARTY, Party, Point, Stack, World};

use crate::keys;
use crate::portrait::PortraitPlugin;
use crate::ui;

/// Steps that may be made up for in one frame.
const STEPS_PER_FRAME: u32 = 8;
/// So many times as fast time passes with Control and the space bar.
const RUSH: f64 = 10.0;
/// How near to a party the mouse must be to pick it, on the screen.
const REACH: f32 = 0.03;
/// Frames of the walk for a unit of the way. An estimate.
const STRIDE: f32 = 14.0;
/// Frames of a flag in a second. An estimate.
const WAVES: f32 = 9.0;
/// The flag of icons that have no shade.
const NO_SHADE: i64 = 0x1;
/// How far from the camera shades of figures are drawn. Farther away they would
/// be smaller than a few pixels.
const SHADES: f32 = 60.0;
/// Names of small places are written only this near.
const NAMES: f32 = 60.0;
/// Names that would be smaller are not written.
const LEAST_NAME: f32 = 0.007;
const MESSAGES: usize = 8;
/// Seconds that a message can be read. An estimate.
const MESSAGE_SECONDS: f32 = 12.0;
/// How far the camera is at first. An estimate, the player changes it.
pub const DISTANCE: f32 = 24.0;
/// How near the camera comes: two pictures of the original from nearby have the
/// horizon where it is from this distance.
const NEAREST: f32 = 6.2;
/// How far it goes if `module.ini` does not say. An estimate.
const FARTHEST: f32 = 150.0;
/// The original does not go farther than about this, whatever the module says.
const MOST: f32 = 251.0;
/// Pixels that the mouse may move while a button is pressed and it is still a
/// click.
const CLICK: f32 = 6.0;

/// How far the camera of the map goes: `map_max_distance` of the module. It is
/// taken as the same unit as the distance of our camera.
fn farthest(module: &Module) -> f32 {
    let named = module.ini.number("map_max_distance");
    named.map_or(FARTHEST, |v| v.clamp(NEAREST, MOST))
}
/// The camera of the original, worked out from the places of towns in its
/// pictures: the angle that it sees from the top to the bottom, how it is
/// turned at first, and how it looks down from two distances.
const VIEW: f32 = 0.70;
const TURN: f32 = -0.167;
const PITCH: [[f32; 2]; 2] = [[16.5, 0.421], [34.0, 0.689]];

/// Where the party goes before the window opens.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct Journey {
    /// Start near this party, such as town_1
    #[arg(long, value_name = "PARTY")]
    at: Option<String>,
    /// Travel to this party
    #[arg(long, value_name = "PARTY")]
    go: Option<String>,
    /// Let so many hours pass before the window opens, or until a screen opens
    #[arg(long, default_value_t = 0.0)]
    hours: f64,
    /// Take these choices before the window opens, counted from 0
    #[arg(long, value_delimiter = ',', value_name = "N,N,...")]
    pub pick: Vec<usize>,
}

#[derive(clap::Args)]
pub struct Options {
    /// The language of the text, such as ru
    #[arg(long, default_value = "en")]
    language: String,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[command(flatten)]
    journey: Journey,
    /// How far the camera is
    #[arg(long, default_value_t = DISTANCE)]
    pub distance: f32,
}

fn find(world: &World, id: &str) -> Result<i64, String> {
    let full = format!("p_{id}");
    let mut parties = world.module.parties.iter();
    let found = parties.position(|p| p.id == id || p.id == full);
    found
        .map(|i| i as i64)
        .ok_or_else(|| format!("there is no party {id:?} on the map"))
}

/// The campaign as it is when the window opens.
pub fn prepare(
    game: &GameDir,
    module: &str,
    options: &Options,
) -> Result<WindowUi, Box<dyn Error>> {
    let mut window = ui::begin(game, module, &options.language, options.seed)?;
    window.session.open_map();
    options.journey.make(&mut window.session)?;
    Ok(window)
}

impl Journey {
    pub fn make(&self, session: &mut Session) -> Result<(), String> {
        if let Some(at) = &self.at {
            let world = &mut session.machine.host;
            let party = find(world, at)?;
            world.put_near(MAIN_PARTY, party, 3.0)?;
        }
        if let Some(go) = &self.go {
            let world = &mut session.machine.host;
            let party = find(world, go)?;
            world.order(Order::Party(party));
        }
        let steps = (self.hours / HOURS_PER_STEP) as u64;
        for _ in 0..steps {
            if !matches!(session.screen, Screen::Map(_)) {
                break;
            }
            session.travel();
        }
        for &pick in &self.pick {
            session.pick(pick);
        }
        Ok(())
    }
}

pub struct MapPlugin {
    pub distance: f32,
}

/// The water is brighter for the same light than the land is. Measured.
const WATER: [f32; 3] = [1.25, 1.45, 1.5];
/// The same for trees.
const LEAVES: f32 = 1.7;

/// The materials of the water and how fast their pictures drift.
#[derive(Resource, Default)]
struct Water(Vec<(Handle<StandardMaterial>, Vec2)>);

/// How fast the picture of the water moves, in repeats of it in a second:
/// `map_sea_speed_x` and `_y`, and those of the rivers. The unit and the way
/// that the numbers point are estimates. What `map_sea_direction`,
/// `map_river_direction` and `map_sea_wave_rotation` turn is not known.
fn drift(module: &Module, material: &str) -> Vec2 {
    let water = match material {
        "map_ocean" => "sea",
        "map_river" => "river",
        _ => return Vec2::ZERO,
    };
    let speed = |axis| {
        let key = format!("map_{water}_speed_{axis}");
        module.ini.number(&key).unwrap_or(0.0)
    };
    Vec2::new(speed("x"), speed("y"))
}

/// Where the picture of the water is after so many seconds, as a part of it.
fn drifted(speed: Vec2, seconds: f64) -> Vec2 {
    let part = |speed: f32| (-f64::from(speed) * seconds).rem_euclid(1.0) as f32;
    Vec2::new(part(speed.x), part(speed.y))
}

fn flow(time: Res<Time>, water: Res<Water>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (handle, speed) in &water.0 {
        if let Some(mut material) = materials.get_mut(handle) {
            let offset = drifted(*speed, time.elapsed_secs_f64());
            material.uv_transform = Affine2::from_translation(offset);
        }
    }
}

/// How the player looks at the map.
#[derive(Resource)]
struct View {
    /// What is in the middle, as a place on the map.
    center: Vec2,
    follows: bool,
    distance: f32,
    yaw: f32,
}

/// Campaign time as the window shows it.
#[derive(Resource, Default)]
struct Pace {
    /// Hours that have passed since the last step.
    left: f64,
    /// Where parties were before it.
    before: HashMap<i64, Point>,
    speed: f32,
    /// How much faster than usual it passes now; zero if it stands still.
    faster: f64,
    /// What the console wants instead of [`RUSH`].
    rush: Option<f64>,
    date: (i64, [String; 2]),
    /// How many messages were there at which second.
    said: Vec<(usize, f32)>,
}

/// How steeply the camera looks down from a distance.
fn pitch(distance: f32) -> f32 {
    let [[near, low], [far, high]] = PITCH;
    (low + (distance - near) / (far - near) * (high - low)).clamp(0.25, 1.35)
}

/// The models of parties.
#[derive(Resource, Default)]
struct Figures(HashMap<i64, Figure>);

struct Figure {
    entity: Entity,
    look: [i64; 2],
    bearing: f32,
    /// The way it has walked.
    walked: f32,
    /// Whether it is on its way now, even if time stands still.
    moves: bool,
}

/// The smoke of a burning village.
#[derive(Component)]
struct Smoke(i64, i64);

/// The frames of a part of a figure that walks.
#[derive(Component)]
struct Walk {
    party: i64,
    /// The first one is for those who stand.
    frames: Vec<Handle<Mesh>>,
    /// A flag, which goes on when nobody walks.
    waves: bool,
}

#[derive(Component)]
pub struct MapCamera;

/// The map is drawn apart from the scenes that open over it.
const LAYER: RenderLayers = RenderLayers::layer(1);

/// Keeps as much smoke on the map as scripts want.
fn smoke(
    mut commands: Commands,
    ui: Res<WindowUi>,
    particles: Option<ResMut<Particles>>,
    shown: Query<(Entity, &Smoke)>,
) {
    let world = &ui.session.machine.host;
    let is_open = !ui.session.in_scene;
    let wanted = |party: i64, system: i64| {
        is_open && world.smoke.contains(&(party, system)) && world.is_seen(party)
    };
    for (entity, smoke) in &shown {
        if !wanted(smoke.0, smoke.1) {
            commands.entity(entity).despawn();
        }
    }
    if !is_open {
        return;
    }
    if let Some(mut particles) = particles {
        let hour = (ui.session.machine.hours() % 24.0) as f32;
        particles.light = Vec3::splat(0.35 + 0.65 * brightness(hour));
    }
    for &(party, system) in &world.smoke {
        let known = shown.iter().any(|(_, s)| (s.0, s.1) == (party, system));
        if known || !wanted(party, system) {
            continue;
        }
        if let (Ok(at), Ok(index)) = (world.party(party), usize::try_from(system)) {
            let [x, y] = at.place();
            let place = to_bevy_vec([x, y, height(world, [x, y])]);
            commands.spawn((
                Smoke(party, system),
                Emitter::new(index, 1.0),
                Transform::from_translation(place),
            ));
        }
    }
}

fn is_open(ui: Res<WindowUi>) -> bool {
    !ui.session.in_scene
}

#[derive(Component)]
struct Sun;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        keys::hear(app);
        app.add_plugins((PortraitPlugin, UiPlugin))
            .insert_resource(View {
                center: Vec2::ZERO,
                follows: true,
                distance: self.distance,
                yaw: TURN,
            })
            .init_resource::<Pace>()
            .init_resource::<Figures>()
            .init_resource::<Water>()
            .add_systems(Startup, setup)
            .add_systems(Update, (smoke, flow.run_if(is_open)))
            .add_systems(
                Update,
                (command, pass, figures, walk, look, daylight, words)
                    .chain()
                    .run_if(is_open),
            );
    }
}

fn setup(
    mut commands: Commands,
    ui: Res<WindowUi>,
    mut library: ResMut<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water_now: ResMut<Water>,
) {
    let module = ui.session.machine.host.module.clone();
    if let Some(map) = &module.map {
        for sheet in surface(map) {
            let mut material = library.material(sheet.material, &mut images, &mut materials);
            if sheet.fades {
                let mut faded = materials.get(&material).cloned().unwrap_or_default();
                faded.alpha_mode = AlphaMode::Blend;
                material = materials.add(faded);
            } else if ["map_ocean", "map_river"].contains(&sheet.material) {
                let mut water = materials.get(&material).cloned().unwrap_or_default();
                let [r, g, b] = WATER;
                water.base_color = Color::linear_rgb(r, g, b);
                material = materials.add(water);
                let speed = drift(&module, sheet.material);
                water_now.0.push((material.clone(), speed));
            }
            commands.spawn((
                Mesh3d(meshes.add(sheet.mesh)),
                MeshMaterial3d(material),
                NotShadowCaster,
                LAYER,
            ));
        }
        let count = |key: &str| module.ini.get(key)?.parse().ok();
        let trees = trees(map, count);
        println!("{}: {} trees on the map", module.name, trees.len());
        let shade = StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            depth_bias: 50.0,
            ..default()
        };
        commands.spawn((
            Mesh3d(meshes.add(shades(&trees))),
            MeshMaterial3d(materials.add(shade)),
            NotShadowCaster,
            LAYER,
        ));
        let texture = library.image("foam", &mut images);
        if let (Some(mesh), Some(texture)) = (foam(map), texture) {
            let foam = StandardMaterial {
                base_color_texture: Some(texture),
                perceptual_roughness: 0.9,
                reflectance: 0.2,
                alpha_mode: AlphaMode::Blend,
                ..default()
            };
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(materials.add(foam)),
                NotShadowCaster,
                LAYER,
            ));
        }
        for (material, mesh) in grow(&library, &trees) {
            let material = library.material(&material, &mut images, &mut materials);
            let mut leaves = materials.get(&material).cloned().unwrap_or_default();
            leaves.base_color = Color::linear_rgb(LEAVES, LEAVES, LEAVES);
            let material = materials.add(leaves);
            // Trees have soft spots of their own.
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material),
                NotShadowCaster,
                LAYER,
            ));
        }
    }
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.5,
            maximum_distance: SHADES,
            first_cascade_far_bound: 9.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(-3.0, 5.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
        Sun,
        LAYER,
    ));
    // A little light from the side of the camera, or towns are black.
    commands.spawn((
        DirectionalLight {
            illuminance: 260.0,
            ..default()
        },
        Transform::from_xyz(-1.0, 1.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
        LAYER,
    ));
    commands.spawn((
        Camera3d::default(),
        Projection::from(PerspectiveProjection {
            fov: VIEW,
            near: 0.5,
            far: 900.0,
            ..default()
        }),
        MapCamera,
        LAYER,
    ));
}

fn height(world: &World, [x, y]: Point) -> f32 {
    world.map.at(x, y).map_or(0.0, |(_, height)| height)
}

/// The place under the mouse.
fn ground(world: &World, ray: Ray3d) -> Option<Point> {
    let direction = *ray.direction;
    if direction.y > -0.01 {
        return None;
    }
    let mut level = 0.0;
    let mut place = [0.0; 2];
    // The ground is almost flat, so its height converges soon.
    for _ in 0..6 {
        let hit = ray.origin + direction * ((level - ray.origin.y) / direction.y);
        place = [hit.x, -hit.z];
        level = height(world, place);
    }
    world.rules.is_inside(place).then_some(place)
}

/// The party under the mouse, if the player sees one there.
fn pick(
    ui: &WindowUi,
    window: &Window,
    camera: (&Camera, &GlobalTransform),
    pointer: Vec2,
) -> Option<i64> {
    let world = &ui.session.machine.host;
    let [x, y] = to_screen(window, pointer);
    let parties = (0..world.parties.len() as i64).filter(|&id| world.is_seen(id));
    parties
        .filter_map(|id| {
            let party = world.party(id).ok()?;
            let [px, py] = party.place();
            let foot = to_bevy_vec([px, py, height(world, party.place())]);
            let spot = |point| {
                let pixel = camera.0.world_to_viewport(camera.1, point).ok()?;
                Some(to_screen(window, pixel))
            };
            // Towns are larger than parties, the more so from nearby.
            let radius = if !party.has(flag::STATIC) {
                0.0
            } else if party.has(flag::LABEL_LARGE) {
                0.9
            } else {
                0.6
            };
            let middle = spot(foot + Vec3::Y * radius * 0.4)?;
            let edge = spot(foot + camera.1.right() * radius)?;
            let reach = (edge[0] - spot(foot)?[0]).abs().max(REACH);
            let far = (middle[0] - x).hypot(middle[1] - y) / reach;
            (far < 1.0).then_some((far, id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

fn is_map(ui: &WindowUi) -> bool {
    matches!(ui.session.screen, Screen::Map(_))
}

/// Clicks send the party somewhere, the right button turns the camera.
#[allow(clippy::too_many_arguments)]
fn command(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MapCamera>>,
    shown: Res<Shown>,
    mut view: ResMut<View>,
    mut ui: ResMut<WindowUi>,
    mut dragged: Local<f32>,
) {
    if !is_map(&ui) {
        return;
    }
    if scroll.delta.y != 0.0 {
        let farthest = farthest(&ui.session.machine.host.module);
        let distance = view.distance * 0.88f32.powf(scroll.delta.y.signum());
        view.distance = distance.clamp(NEAREST, farthest);
    }
    if mouse.just_pressed(MouseButton::Right) {
        *dragged = 0.0;
    }
    if mouse.pressed(MouseButton::Right) {
        view.yaw -= motion.delta.x * 0.005;
        *dragged += motion.delta.length();
    }
    // A right button that is pressed and let go without turning the camera
    // asks what can be done with the party under it.
    if mouse.just_released(MouseButton::Right)
        && *dragged < CLICK
        && let Some(pointer) = window.cursor_position()
        && let Some(party) = pick(&ui, &window, *camera, pointer)
    {
        ui.session.open_popup(party, to_screen(&window, pointer));
    }
    let world = &ui.session.machine.host;
    let down = |all: [KeyCode; 2]| {
        let down = |k| keys.pressed(k) && world.heeds(keys::code(k));
        f32::from(all.into_iter().any(down))
    };
    let axis = |plus, minus| down(plus) - down(minus);
    let push = Vec2::new(
        axis(
            [KeyCode::KeyD, KeyCode::ArrowRight],
            [KeyCode::KeyA, KeyCode::ArrowLeft],
        ),
        axis(
            [KeyCode::KeyW, KeyCode::ArrowUp],
            [KeyCode::KeyS, KeyCode::ArrowDown],
        ),
    );
    if push != Vec2::ZERO {
        let speed = view.distance * 0.8 * time.delta_secs();
        let [low, high] = ui.session.machine.host.rules.bounds;
        let center = view.center + Vec2::from_angle(view.yaw).rotate(push) * speed;
        view.center = center.clamp(low.into(), high.into());
        view.follows = false;
    }
    let Some(pointer) = window.cursor_position() else {
        return;
    };
    if !mouse.just_pressed(MouseButton::Left) || shown.0.at(to_screen(&window, pointer)).is_some() {
        return;
    }
    // A click outside of the menu only closes it.
    if ui.session.popup.is_some() {
        ui.session.act(Action::Dismiss);
        return;
    }
    let order = match pick(&ui, &window, *camera, pointer) {
        Some(MAIN_PARTY) => Order::Stop,
        Some(party) => Order::Party(party),
        None => {
            let ray = camera.0.viewport_to_world(camera.1, pointer).ok();
            let Some(place) = ray.and_then(|r| ground(&ui.session.machine.host, r)) else {
                return;
            };
            Order::Place(place)
        }
    };
    ui.session.machine.host.order(order);
    view.follows = true;
}

/// How much faster than usual time passes on the map, or 0 if it stands still:
/// it passes while the player travels, rests or holds the space bar, and in a
/// rush with Control as well. A rest is not slowed down by that.
fn haste(is_idle: bool, rest: Option<i64>, [space, control]: [bool; 2], rush: f64) -> f64 {
    let usual = rest.map_or(1, |speed| speed.clamp(1, 20)) as f64;
    match (space, control) {
        (true, true) => rush.max(usual),
        (false, _) if is_idle => 0.0,
        _ => usual,
    }
}

/// How much faster time passes now, and how much faster with Control and the
/// space bar, which can be changed.
pub fn rush(app: &mut bevy::prelude::World, times: Option<f64>) -> Option<[f64; 2]> {
    let mut pace = app.get_resource_mut::<Pace>()?;
    pace.rush = times.or(pace.rush);
    Some([pace.faster, pace.rush.unwrap_or(RUSH)])
}

fn pass(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut pace: ResMut<Pace>,
    mut ui: ResMut<WindowUi>,
) {
    if !is_map(&ui) {
        (pace.left, pace.faster) = (0.0, 0.0);
        pace.before.clear();
        return;
    }
    let world = &ui.session.machine.host;
    if pace.speed == 0.0 {
        let multiplier = world.module.ini.get("time_multiplier");
        pace.speed = multiplier.and_then(|m| m.parse().ok()).unwrap_or(0.25);
    }
    let held = |key| keys.pressed(key) && world.heeds(keys::code(key));
    let control = held(KeyCode::ControlLeft) || held(KeyCode::ControlRight);
    pace.faster = haste(
        world.is_idle(),
        world.travel.rest.map(|rest| rest.speed),
        [held(KeyCode::Space), control],
        pace.rush.unwrap_or(RUSH),
    );
    if pace.faster == 0.0 {
        return;
    }
    // `time_multiplier` is taken as campaign hours in a second.
    pace.left += f64::from(time.delta_secs().min(0.25) * pace.speed) * pace.faster;
    for _ in 0..STEPS_PER_FRAME {
        if pace.left < HOURS_PER_STEP || !is_map(&ui) {
            break;
        }
        pace.left -= HOURS_PER_STEP;
        let parties = ui.session.machine.host.parties.iter().enumerate();
        pace.before = parties
            .filter_map(|(id, p)| Some((id as i64, p.as_ref()?.place())))
            .collect();
        ui.session.travel();
    }
    pace.left = pace.left.min(HOURS_PER_STEP);
}

/// Where a party is drawn: between its last place and the one it is at.
fn shown_place(world: &World, pace: &Pace, id: i64) -> Option<Point> {
    let place = world.party(id).ok()?.place();
    let Some(&before) = pace.before.get(&id) else {
        return Some(place);
    };
    let part = (pace.left / HOURS_PER_STEP).clamp(0.0, 1.0) as f32;
    // A script may have put it far away.
    if warhorn_world::distance(before, place) > 3.0 {
        return Some(place);
    }
    Some([0, 1].map(|i| before[i] + (place[i] - before[i]) * part))
}

#[allow(clippy::too_many_arguments)]
fn figures(
    mut commands: Commands,
    mut ui: ResMut<WindowUi>,
    pace: Res<Pace>,
    mut figures: ResMut<Figures>,
    mut transforms: Query<&mut Transform>,
    mut library: ResMut<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Icons that scripts paint, with their entity and party. Nothing that is
    // done for them changes what the screens show.
    let mut painted: Vec<(Vec<Entity>, i64, i64)> = Vec::new();
    let ui = ui.bypass_change_detection();
    let world = &ui.session.machine.host;
    figures.0.retain(|&id, figure| {
        let party = world.party(id).ok().filter(|_| world.is_seen(id));
        let stays = party.is_some_and(|p| [p.flags & 0xff, p.banner] == figure.look);
        if !stays {
            commands.entity(figure.entity).despawn();
        }
        stays
    });
    for id in (0..world.parties.len() as i64).filter(|&id| world.is_seen(id)) {
        let (Ok(party), Some(place)) = (world.party(id), shown_place(world, &pace, id)) else {
            continue;
        };
        let ground = to_bevy_vec([place[0], place[1], height(world, place)]);
        if let Some(figure) = figures.0.get_mut(&id) {
            if party.has(flag::STATIC) {
                continue;
            }
            figure.moves = false;
            if let Some(&[x, y]) = pace.before.get(&id) {
                let [to_x, to_y, _] = party.position.origin;
                // Whoever has arrived stands, although the last step moved them.
                let rests = id == MAIN_PARTY && world.is_idle();
                figure.moves = !rests && [x, y] != [to_x, to_y];
                if (to_x - x).hypot(to_y - y) > 0.01 {
                    figure.bearing = (-(to_x - x)).atan2(to_y - y);
                }
            }
            if let Ok(mut transform) = transforms.get_mut(figure.entity) {
                figure.walked += transform.translation.distance(ground);
                transform.translation = ground;
                transform.rotation = Quat::from_rotation_y(figure.bearing);
            }
            continue;
        }
        // Places have a direction of their own.
        let record = world.module.parties.get(id as usize);
        let bearing = record.map_or(0.0, |p| p.bearing);
        let look = [party.flags & 0xff, party.banner];
        let transform =
            Transform::from_translation(ground).with_rotation(Quat::from_rotation_y(bearing));
        let entity = commands.spawn((transform, Visibility::default())).id();
        for (at, icon) in look.into_iter().enumerate() {
            // The party of the player looks like the first icon; no other party
            // has a banner with that number.
            let icon = (usize::try_from(icon).ok())
                .filter(|&icon| at == 0 || icon > 0)
                .and_then(|icon| world.module.map_icons.get(icon));
            let Some(icon) = icon else { continue };
            // Frame 0 is the pose for modeling; the steps follow it.
            let model = library.data.model(&icon.mesh, 0);
            let count = model.iter().map(|m| m.frames.len()).max().unwrap_or(0) as u32;
            let waves = at == 1;
            let walks = (waves || !party.has(flag::STATIC)) && count > 2;
            let mut load = |form| {
                let (meshes, images) = (&mut *meshes, &mut *images);
                library.model_as(&icon.mesh, 0, form, meshes, images, &mut materials)
            };
            let parts = load(if walks { Form::Frame(1) } else { Form::Plain });
            let steps: Vec<_> = if walks {
                (1..count).map(|frame| load(Form::Frame(frame))).collect()
            } else {
                Vec::new()
            };
            let offset = if at == 1 && !party.has(flag::STATIC) {
                // The place of the flag comes from the icon that carries it.
                let carrier = world.module.map_icons.get(look[0] as usize);
                carrier.map_or([0.0; 3], |c| c.offset)
            } else {
                [0.0; 3]
            };
            let transform = Transform::from_translation(to_bevy_vec(offset))
                .with_scale(Vec3::splat(icon.scale));
            let mut children = Vec::new();
            for (index, part) in parts.into_iter().enumerate() {
                let frames = steps
                    .iter()
                    .filter_map(|s| Some(s.get(index)?.mesh.clone()));
                let walk = Walk {
                    party: id,
                    frames: frames.collect(),
                    waves,
                };
                let child = commands.spawn((
                    Mesh3d(part.mesh),
                    MeshMaterial3d(part.material),
                    transform,
                    walk,
                    LAYER,
                    ChildOf(entity),
                ));
                let child = child.id();
                if icon.flags & NO_SHADE != 0 {
                    commands.entity(child).insert(NotShadowCaster);
                }
                children.push(child);
            }
            let waits = icon
                .triggers
                .iter()
                .any(|t| t.interval == tableaux::ICON_INIT);
            if waits {
                painted.push((children, look[at], id));
            }
        }
        let figure = Figure {
            entity,
            look,
            bearing,
            walked: 0.0,
            moves: false,
        };
        figures.0.insert(id, figure);
    }
    for (parts, icon, party) in painted {
        let Some(picture) = tableaux::map_icon(&mut ui.session.machine, icon, party) else {
            continue;
        };
        let module = Arc::clone(&ui.session.machine.host.module);
        let Some((material, painting)) = agent::painting(&module, &picture) else {
            continue;
        };
        let material = library.painted(material, &painting, &mut images, &mut materials);
        for part in parts {
            commands
                .entity(part)
                .insert(MeshMaterial3d(material.clone()));
        }
    }
}

/// Figures make steps as they move, and flags are in the wind.
fn walk(time: Res<Time>, figures: Res<Figures>, mut parts: Query<(&Walk, &mut Mesh3d)>) {
    for (walk, mut mesh) in &mut parts {
        let Some(figure) = figures
            .0
            .get(&walk.party)
            .filter(|_| !walk.frames.is_empty())
        else {
            continue;
        };
        let count = walk.frames.len();
        let frame = if walk.waves {
            // Not all of them at the same time.
            (time.elapsed_secs() * WAVES) as usize + walk.party as usize * 3
        } else if figure.moves {
            1 + (figure.walked * STRIDE) as usize % (count - 1).max(1)
        } else {
            0
        };
        let frame = frame % count;
        if mesh.0 != walk.frames[frame] {
            mesh.0 = walk.frames[frame].clone();
        }
    }
}

fn look(
    ui: Res<WindowUi>,
    pace: Res<Pace>,
    mut view: ResMut<View>,
    mut camera: Single<&mut Transform, With<MapCamera>>,
) {
    let world = &ui.session.machine.host;
    if view.follows
        && let Some(place) = shown_place(world, &pace, MAIN_PARTY)
    {
        view.center = place.into();
    }
    let center = view.center.to_array();
    let target = to_bevy_vec([center[0], center[1], height(world, center)]);
    let turn = Quat::from_rotation_y(view.yaw) * Quat::from_rotation_x(-pitch(view.distance));
    **camera =
        Transform::from_translation(target + turn * Vec3::Z * view.distance).with_rotation(turn);
}

/// How bright it is at an hour of the day, from 0 to 1.
fn brightness(hour: f32) -> f32 {
    let from_noon = (hour - 13.0).abs();
    (1.0 - (from_noon - 6.5) / 3.0).clamp(0.0, 1.0)
}

/// Where the light comes from: the sun rises in the east and is a little to the
/// north, as the shades of the original show. At night it is the moon.
fn sun_at(hour: f32) -> Vec3 {
    let part = ((hour - 5.0) / 16.0).clamp(0.0, 1.0);
    let (up, east) = if (5.0..21.0).contains(&hour) {
        (std::f32::consts::PI * part).sin_cos()
    } else {
        (1.0, 0.3)
    };
    Vec3::new(east, 0.35 + 0.65 * up, -0.35)
}

fn daylight(
    ui: Res<WindowUi>,
    pace: Res<Pace>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
) {
    let hours = ui.session.machine.hours() + pace.left;
    let hour = (hours % 24.0) as f32;
    let light = brightness(hour);
    let (sun, place) = &mut *sun;
    **place = Transform::from_translation(sun_at(hour)).looking_at(Vec3::ZERO, Vec3::Y);
    let night = Vec3::new(0.45, 0.55, 1.0);
    let color = night.lerp(Vec3::new(1.0, 0.96, 0.88), light);
    sun.color = Color::linear_rgb(color.x, color.y, color.z);
    sun.illuminance = 900.0 + 2300.0 * light;
    ambient.color = Color::linear_rgb(color.x, color.y, color.z);
    ambient.brightness = 110.0 + 50.0 * light;
    clear.0 = Color::srgb(0.10 + 0.4 * light, 0.13 + 0.45 * light, 0.2 + 0.5 * light);
}

/// The color of the faction.
fn tint(world: &World, faction: i64) -> [f32; 4] {
    let color = usize::try_from(faction)
        .ok()
        .and_then(|f| world.realm.faction_colors.get(f));
    let color = color.copied().unwrap_or(0xff_ffff);
    let [r, g, b] = [16, 8, 0].map(|s| ((color >> s) & 0xff) as f32 / 255.0);
    [r, g, b, 1.0]
}

/// The color of a name on the map: that of the faction, a little lighter,
/// unless `show_faction_color` of the module is 0, when it is white.
fn label_color(world: &World, faction: i64) -> [f32; 4] {
    if !world.module.ini.flag("show_faction_color").unwrap_or(true) {
        return [1.0; 4];
    }
    tint(world, faction).map(|c| (c * 1.1 + 0.03).min(1.0))
}

/// How many are in a party, and with a plus how many prisoners.
fn heads([members, prisoners]: [&[Stack]; 2], plus: &str) -> String {
    let count = |stacks: &[Stack]| stacks.iter().map(|s| s.count).sum::<i64>();
    match (count(members), count(prisoners)) {
        (members, 0) => members.to_string(),
        (members, prisoners) => format!("{members}{plus}{prisoners}"),
    }
}

/// The number beside those who travel. Its size and its place are measured in
/// pictures of the original, by the height of the riders next to it.
fn strength(
    party: &Party,
    world: &World,
    [x, y]: Point,
    camera: (&Camera, &GlobalTransform),
    window: &Window,
) -> Option<Label> {
    /// Units of the map: from the figure to the side, up to the middle of the
    /// letters, and the size of these.
    const ASIDE: f32 = 0.05;
    const UP: f32 = 0.165;
    const SIZE: f32 = 0.195;
    /// How high the figures are for text of the size 1.
    const FIGURES: f32 = 0.62;
    let foot = to_bevy_vec([x, y, height(world, [x, y])]);
    let point = foot + Vec3::Y * UP + camera.1.right() * ASIDE;
    let size = SIZE / camera.1.translation().distance(point);
    let pixel = camera.0.world_to_viewport(camera.1, point).ok()?;
    let [x, y] = to_screen(window, pixel);
    let shown = (-0.1..1.1).contains(&x) && (-0.05..0.8).contains(&y);
    (shown && size >= LEAST_NAME).then(|| Label {
        at: [x, y - size * FIGURES / 2.0],
        text: heads([&party.members, &party.prisoners], "+"),
        size,
        color: label_color(world, party.faction),
        beside: true,
    })
}

/// Lets the camera stand at a distance from the middle of the map, turned by
/// some degrees from how it is at first.
pub fn zoom(app: &mut bevy::prelude::World, distance: f32, degrees: Option<f32>) -> Option<f32> {
    let ui = app.get_resource::<WindowUi>()?;
    let farthest = farthest(&ui.session.machine.host.module);
    let mut view = app.get_resource_mut::<View>()?;
    view.distance = distance.clamp(NEAREST, farthest);
    if let Some(degrees) = degrees {
        view.yaw = TURN + degrees.to_radians();
    }
    Some(view.distance)
}

/// Writes the names, the hour and what the party is doing.
fn words(
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MapCamera>>,
    view: Res<View>,
    mut pace: ResMut<Pace>,
    mut ui: ResMut<WindowUi>,
) {
    if !is_map(&ui) {
        return;
    }
    let hours = ui.session.machine.hours();
    if pace.date.0 != hours as i64 + 1 {
        pace.date = (hours as i64 + 1, date(&mut ui, hours as i64));
    }
    let world = &ui.session.machine.host;
    let mut overview = Overview {
        clock: pace.date.1.clone(),
        // It lies in the corner, where the camera sees it from more above.
        view: [view.yaw, pitch(view.distance) + 0.19],
        ..Overview::default()
    };
    let eye = camera.1.translation();
    for id in (0..world.parties.len() as i64).filter(|&id| world.is_seen(id)) {
        let Ok(party) = world.party(id) else { continue };
        let large = party.has(flag::LABEL_LARGE);
        let medium = party.has(flag::LABEL_MEDIUM);
        let far = view.center.distance(party.place().into());
        let hidden = party.has(flag::NO_LABEL) || !large && far > NAMES;
        let Some(place) = shown_place(world, &pace, id).filter(|_| !hidden) else {
            continue;
        };
        if !party.has(flag::STATIC) {
            overview
                .labels
                .extend(strength(party, world, place, *camera, &window));
            continue;
        }
        // Names stand in the world over their places. They grow with the
        // distance of the camera from the middle, but not as fast.
        let kind = if large {
            1.83
        } else if medium {
            1.35
        } else {
            1.0
        };
        let grown = 0.232 + 0.019 * view.distance;
        let raised = grown * (0.65 + 0.45 * kind) + 0.2;
        let point = to_bevy_vec([place[0], place[1], height(world, place) + raised]);
        let size = grown * kind / eye.distance(point);
        if size < LEAST_NAME {
            continue;
        }
        let Ok(pixel) = camera.0.world_to_viewport(camera.1, point) else {
            continue;
        };
        let at = to_screen(&window, pixel);
        if !(-0.2..1.2).contains(&at[0]) || !(-0.05..0.8).contains(&at[1]) {
            continue;
        }
        overview.labels.push(Label {
            at,
            text: party.name.clone(),
            size,
            color: label_color(world, party.faction),
            beside: false,
        });
    }
    let rests = world.is_idle();
    overview.rests = rests && ui.session.questions.is_empty();
    if let Some(pointer) = window.cursor_position()
        && let Some(id) = pick(&ui, &window, *camera, pointer)
        && let Some(place) = shown_place(world, &pace, id)
        && let point = to_bevy_vec([place[0], place[1], height(world, place)])
        && let Ok(pixel) = camera.0.world_to_viewport(camera.1, point)
    {
        overview.near = Some((to_screen(&window, pixel), remarks(&ui.session, id)));
    }
    let messages = &world.realm.messages;
    let now = time.elapsed_secs();
    // Another game may have been loaded. What it said before is old.
    pace.said.retain(|(count, _)| *count <= messages.len());
    if pace.said.is_empty() {
        pace.said.push((messages.len(), -2.0 * MESSAGE_SECONDS));
    } else if (pace.said.last()).is_none_or(|(count, _)| *count < messages.len()) {
        pace.said.push((messages.len(), now));
    }
    let is_old = |(_, at): &&(usize, f32)| now - at > MESSAGE_SECONDS;
    let read = pace.said.iter().take_while(is_old).count();
    let read = read.checked_sub(1).map_or(0, |at| pace.said[at].0);
    for message in &messages[read.max(messages.len().saturating_sub(MESSAGES))..] {
        let color = message.color.unwrap_or(0xff_ffff);
        let [r, g, b] = [16, 8, 0].map(|s| ((color >> s) & 0xff) as f32 / 255.0);
        overview
            .messages
            .push((message.text.clone(), [r, g, b, 1.0]));
    }
    // The screen is painted anew only when the words have changed.
    if matches!(&ui.session.screen, Screen::Map(old) if *old != overview) {
        ui.session.screen = Screen::Map(overview);
    }
}

/// What is known about a party or a place, as in the original.
fn remarks(session: &Session, id: i64) -> Vec<Remark> {
    const WHITE: [f32; 4] = [0.92, 0.92, 0.88, 1.0];
    const AMBER: [f32; 4] = [0.74, 0.55, 0.13, 1.0];
    const VIOLET: [f32; 4] = [0.82, 0.73, 0.85, 1.0];
    /// Stacks that are named.
    const LINES: usize = 20;
    let world = &session.machine.host;
    let Ok(party) = world.party(id) else {
        return Vec::new();
    };
    let count = |stacks: &[Stack]| stacks.iter().map(|s| s.count).sum::<i64>();
    let name = |id: i64| world.party(id).map_or("", |p| p.name.as_str());
    let color = tint(world, party.faction);
    let mut out = Vec::new();
    let mut add = |text: String, color, listed| {
        out.push(Remark {
            text,
            color,
            listed,
        });
    };
    let is_place = party.has(flag::STATIC);
    // Those who live in a place stand together with its guests.
    let mut group = vec![party];
    group.extend(
        world
            .attached(id)
            .filter_map(|other| world.party(other).ok()),
    );
    for party in &group {
        let text = match count(&party.members) {
            0 => party.name.clone(),
            _ => format!(
                "{} ({})",
                party.name,
                heads([&party.members, &party.prisoners], " + ")
            ),
        };
        add(text, color, false);
    }
    let factions = &world.realm.faction_names;
    let faction = usize::try_from(party.faction).ok();
    if let Some(name) = faction
        .and_then(|f| factions.get(f))
        .filter(|n| !n.is_empty())
    {
        add(format!("({name})"), color, false);
    }
    if !is_place {
        let doing = match party.ai.behavior {
            behavior::TRAVEL_TO_PARTY => {
                let to = session.say("ui_travelling_to", "Travelling to");
                format!("{to} {}", name(party.ai.object))
            }
            behavior::HOLD => session.say("ui_holding", "Holding"),
            _ => session.say("ui_travelling", "Travelling"),
        };
        add(doing, WHITE, false);
        let speed = session.say("ui_speed_equals", "Speed = %2.1f");
        add(fill(&speed, &[&world.pace(party)]), WHITE, false);
    }
    let troops = if is_place {
        ("ui_defenders", "Garrison:")
    } else {
        ("ui_troops", "Troops:")
    };
    let prisoners = ("ui_prisoners", "Prisoners:");
    let stacks: [fn(&Party) -> &Vec<Stack>; 2] = [|p| &p.members, |p| &p.prisoners];
    for ((key, usual), stacks) in [troops, prisoners].into_iter().zip(stacks) {
        let mut all: Vec<Stack> = Vec::new();
        for stack in group.iter().flat_map(|p| stacks(p)) {
            match all.iter_mut().find(|s| s.troop == stack.troop) {
                Some(known) => {
                    known.count += stack.count;
                    known.wounded += stack.wounded;
                }
                None => all.push(stack.clone()),
            }
        }
        if all.is_empty() {
            continue;
        }
        all.sort_by_key(|s| !world.troop(s.troop).is_ok_and(|t| t.is_hero()));
        add(session.say(key, usual), AMBER, false);
        for stack in all.iter().take(LINES) {
            let Ok(troop) = world.troop(stack.troop) else {
                continue;
            };
            let text = if troop.is_hero() {
                format!("{} ({}%)", troop.name, troop.health)
            } else if stack.wounded > 0 {
                let healthy = stack.count - stack.wounded;
                format!("{} ({healthy}/{})", troop.name, stack.count)
            } else {
                format!("{} ({})", troop.name, stack.count)
            };
            add(text, VIOLET, true);
        }
        if all.len() > LINES {
            add("...".to_owned(), VIOLET, true);
        }
    }
    out
}
/// What the hours of the day are called. Where one name ends and the next one
/// begins is an estimate.
const HOURS: [(i64, &str, &str); 10] = [
    (1, "ui_midnight", "Midnight"),
    (4, "ui_late_night", "Late night"),
    (6, "ui_dawn", "Dawn"),
    (8, "ui_early_morning", "Early morning"),
    (11, "ui_morning", "Morning"),
    (13, "ui_noon", "Noon"),
    (17, "ui_afternoon", "Afternoon"),
    (20, "ui_dusk", "Dusk"),
    (23, "ui_evening", "Evening"),
    (24, "ui_midnight", "Midnight"),
];

/// The date as the module writes it, and the part of the day.
fn date(ui: &mut WindowUi, hours: i64) -> [String; 2] {
    let machine = &mut ui.session.machine;
    machine.state.result_text = None;
    if let Some(script) = machine.program.script("game_get_date_text") {
        machine.call(script, &[1, hours]);
    }
    let day = machine.state.result_text.take();
    let day = day.unwrap_or_else(|| format!("Day {}", hours / 24 + 1));
    let now = HOURS.iter().find(|(end, ..)| hours % 24 < *end);
    let part = now.map(|(_, key, usual)| ui.session.say(key, usual));
    [day, part.unwrap_or_default()]
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use warhorn_formats::text::{MapFace, MapMesh};

    #[test]
    fn a_click_finds_the_ground_on_a_slope() {
        let face = |vertices: [usize; 3]| MapFace {
            terrain: 3,
            unknown: 0,
            vertices: vertices.to_vec(),
        };
        let corner = |x: f32, y: f32| [x, y, x * 0.1];
        let map = MapMesh {
            vertices: vec![
                corner(-50.0, -50.0),
                corner(50.0, -50.0),
                corner(50.0, 50.0),
                corner(-50.0, 50.0),
            ],
            faces: vec![face([0, 1, 2]), face([0, 2, 3])],
        };
        let module = Module {
            map: Some(map),
            ..Module::default()
        };
        let world = warhorn_world::campaign(Arc::new(module), 1).host;
        let target = to_bevy_vec([20.0, 30.0, 2.0]);
        let eye = target + Vec3::new(3.0, 10.0, 8.0);
        let ray = Ray3d::new(eye, Dir3::new(target - eye).unwrap());
        let found = ground(&world, ray).unwrap();
        assert!(
            warhorn_world::distance(found, [20.0, 30.0]) < 0.01,
            "{found:?}"
        );
        let up = Ray3d::new(eye, Dir3::Y);
        assert_eq!(ground(&world, up), None);
    }

    #[test]
    fn module_ini_moves_the_water_and_limits_the_camera() {
        let ini = |text: &str| Module {
            ini: warhorn_formats::ini::ModuleIni::parse(text),
            ..Module::default()
        };
        let module = ini("map_sea_speed_x = 0.02\nmap_sea_speed_y = -0.02\n\
             map_river_speed_x = 0.01\nmap_max_distance = 175");
        assert_eq!(drift(&module, "map_ocean"), Vec2::new(0.02, -0.02));
        assert_eq!(drift(&module, "map_river"), Vec2::new(0.01, 0.0));
        assert_eq!(drift(&module, "map_plain"), Vec2::ZERO);
        let after = drifted(Vec2::new(0.02, -0.02), 10.0);
        assert!(after.distance(Vec2::new(0.8, 0.2)) < 1e-4, "{after}");
        assert_eq!(farthest(&module), 175.0);
        assert_eq!(farthest(&ini("map_max_distance = 900")), MOST);
        assert_eq!(farthest(&ini("")), FARTHEST);
    }

    #[test]
    fn control_and_space_make_time_fly() {
        let none = [false, false];
        let space = [true, false];
        let both = [true, true];
        assert_eq!(haste(true, None, none, RUSH), 0.0);
        assert_eq!(haste(true, None, [false, true], RUSH), 0.0);
        assert_eq!(haste(true, None, space, RUSH), 1.0);
        assert_eq!(haste(false, None, none, RUSH), 1.0);
        assert_eq!(haste(false, None, [false, true], RUSH), 1.0);
        assert_eq!(haste(true, None, both, RUSH), 10.0);
        assert_eq!(haste(false, None, both, RUSH), 10.0);
        // A rest has a speed of its own, and is never slower for it.
        assert_eq!(haste(false, Some(5), none, RUSH), 5.0);
        assert_eq!(haste(false, Some(5), both, RUSH), 10.0);
        assert_eq!(haste(false, Some(15), both, RUSH), 15.0);
    }

    #[test]
    fn prisoners_are_counted_apart() {
        let stack = |count| Stack {
            troop: 0,
            count,
            wounded: 0,
            experience: 0,
        };
        let (members, prisoners) = ([stack(1), stack(61)], [stack(2)]);
        assert_eq!(heads([&members, &[]], "+"), "62");
        assert_eq!(heads([&members, &prisoners], "+"), "62+2");
        assert_eq!(heads([&members, &prisoners], " + "), "62 + 2");
    }

    #[test]
    fn names_are_white_where_the_module_hides_the_colors() {
        let module = |text: &str| Module {
            ini: warhorn_formats::ini::ModuleIni::parse(text),
            ..Module::default()
        };
        let color = |text: &str| {
            let mut world = warhorn_world::campaign(Arc::new(module(text)), 1).host;
            world.realm.faction_colors = vec![0xff_0000];
            label_color(&world, 0)
        };
        assert_eq!(color("show_faction_color = 0"), [1.0; 4]);
        assert_eq!(color("show_faction_color = 1"), color(""));
        assert_ne!(color(""), [1.0; 4]);
    }

    #[test]
    fn nights_are_dark_and_days_are_bright() {
        assert_eq!([0.0, 2.0, 23.5].map(brightness), [0.0; 3]);
        assert_eq!([9.0, 13.0, 18.0].map(brightness), [1.0; 3]);
        assert!((0.1..0.9).contains(&brightness(20.5)));
    }
}

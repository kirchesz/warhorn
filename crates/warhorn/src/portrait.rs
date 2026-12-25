//! The one who is spoken to, in the frame beside the words, and the figures in
//! the windows.

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, Viewport};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::PrimaryWindow;
use warhorn_mission::agent::{AgentSpawner, clips, flat};
use warhorn_mission::outfit::{Outfit, counterpart};
use warhorn_render::detail::AlwaysFull;
use warhorn_render::rig::{Animator, RigPlugin};
use warhorn_render::to_bevy_vec;
use warhorn_script::{Machine, Position};
use warhorn_ui::{
    FIGURES, Figure, Figures, Screen, Shown, Stance, TalkLayout, WindowUi, to_window,
};
use warhorn_world::World;
use warhorn_world::tableaux::{Eye, Painting, Sitter, Sun, find_tableau, paint};

/// Where they stand: far below everything else.
const BOOTH: Vec3 = Vec3::new(0.0, -3000.0, 0.0);

/// How a partner is seen from the belt to above the head: from how far, how high
/// the middle of the picture is, and how much (radians) it shows. Worked out
/// from a picture of the original.
pub const TALK_FAR: f32 = 1.73;
pub const TALK_HEIGHT: f32 = 1.54;
pub const TALK_VIEW: f32 = 0.52;

pub struct PortraitPlugin;

impl Plugin for PortraitPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RigPlugin)
            .add_systems(Startup, (setup, furnish))
            .init_resource::<Figures>()
            .init_resource::<SeenInScene>()
            .add_systems(Update, (portrait, frame, sit).chain());
    }
}

#[derive(Component)]
struct PortraitCamera;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Characters face -z.
    let eye = BOOTH + Vec3::new(0.1, TALK_HEIGHT, -TALK_FAR);
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            is_active: false,
            ..default()
        },
        Projection::from(PerspectiveProjection {
            fov: TALK_VIEW,
            far: 50.0,
            ..default()
        }),
        Transform::from_translation(eye).looking_at(BOOTH + Vec3::Y * TALK_HEIGHT, Vec3::Y),
        PortraitCamera,
    ));
    commands.spawn((
        PointLight {
            intensity: 250_000.0,
            range: 12.0,
            ..default()
        },
        Transform::from_translation(BOOTH + Vec3::new(1.5, 2.5, -2.5)),
    ));
    let wall = StandardMaterial {
        base_color: Color::srgb(0.10, 0.09, 0.08),
        unlit: true,
        ..default()
    };
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(12.0, 12.0, 0.1))),
        MeshMaterial3d(materials.add(wall)),
        Transform::from_translation(BOOTH + Vec3::Z * 3.0),
    ));
}

/// Paints the n-th figure of a window.
#[derive(Component)]
struct Sitter3d(usize);

/// Where the n-th figure stands.
fn stool(at: usize) -> Vec3 {
    BOOTH + Vec3::X * 100.0 * (at + 1) as f32
}

/// The cameras and the lights of the figures.
fn furnish(mut commands: Commands) {
    for at in 0..FIGURES {
        commands.spawn((
            Camera3d::default(),
            Camera {
                order: -2 - at as isize,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                is_active: false,
                ..default()
            },
            // Bright colors stay as they are, as in the original.
            Tonemapping::None,
            DebandDither::Disabled,
            // The color is that of the scripts, 10 to 11 to 15. How bright it
            // is was chosen together with the lamps.
            AmbientLight {
                color: Color::linear_rgb(0.67, 0.73, 1.0),
                brightness: 300.0,
                ..default()
            },
            Transform::default(),
            Sitter3d(at),
        ));
    }
}

/// Lamps that shine at a figure like the suns of its picture.
fn light(commands: &mut Commands, suns: &[Sun], front: Vec3, root: Entity) {
    /// So far away that light comes from nearly one side, but not at the next
    /// figure.
    const AWAY: f32 = 12.0;
    const RANGE: f32 = 45.0;
    /// How much light a color of 1 is. Chosen by comparing hair, skin and
    /// boots with pictures of the original.
    const LUMENS: f32 = 6_500_000.0;
    /// A weak lamp behind the camera. The scripts have none, but without it
    /// faces and sleeves are much darker than in the pictures.
    const FRONT: f32 = 1_300_000.0;
    // What modules without such scripts get.
    let usual = [(Vec3::new(0.25, 0.87, -0.43), [1.75, 1.5, 1.25])];
    let suns = suns
        .iter()
        .map(|sun| (-to_bevy_vec(sun.position.axes[1]), sun.color));
    let suns: Vec<_> = suns.collect();
    let suns = if suns.is_empty() { &usual[..] } else { &suns };
    let mut hang = |toward: Vec3, color: Color, intensity: f32| {
        commands.spawn((
            PointLight {
                color,
                intensity,
                range: RANGE,
                ..default()
            },
            Transform::from_translation(Vec3::Y + toward.normalize_or(Vec3::Y) * AWAY),
            ChildOf(root),
        ));
    };
    for (toward, color) in suns {
        let strength = color.iter().copied().fold(0.0, f32::max);
        if strength > 0.0 {
            let [red, green, blue] = color.map(|c| c.max(0.0) / strength);
            hang(
                *toward,
                Color::linear_rgb(red, green, blue),
                LUMENS * strength,
            );
        }
    }
    hang(front, Color::WHITE, FRONT);
}
/// An empty picture that a camera can paint.
fn canvas(size: UVec2) -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0; 4],
        TextureFormat::Bgra8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    image
}

/// Who is in a picture, and in what clothes.
#[derive(Clone, PartialEq)]
struct Pose {
    who: i64,
    stance: Stance,
    worn: Vec<Option<i64>>,
}

/// What is there now, so that only changes are made.
#[derive(Default)]
struct Studio {
    poses: [Option<Pose>; FIGURES],
    roots: [Option<Entity>; FIGURES],
    sizes: [UVec2; FIGURES],
}

/// The picture that the scripts of the module paint of someone.
fn painting(machine: &mut Machine<World>, who: i64, stance: Stance) -> Option<Painting> {
    // Some take a turn of the figure or the wish for no horse along with it.
    let (id, parameter) = match stance {
        Stance::Bags => ("tab_troop_inventory_color", who * 4),
        Stance::Character => ("tab_troop_character_color", who),
        Stance::Party => ("tab_troop_party_color", who * 2),
        Stance::Portrait => ("tab_troop_note_color", who),
        Stance::Place => ("tab_center_note_mesh", who),
    };
    let tableau = find_tableau(&machine.host, id)?;
    paint(machine, tableau, parameter).filter(|p| p.eye.is_some())
}

/// The same for a module that has no such scripts.
fn usual(who: i64, stance: Stance) -> Painting {
    let is_portrait = stance == Stance::Portrait;
    let (height, far) = if is_portrait { (1.6, 1.4) } else { (1.0, 4.2) };
    let mut position = Position {
        // Looks at the front of someone.
        axes: [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
        ..Position::default()
    };
    position.origin = [0.0, far, height];
    Painting {
        tableau: 0,
        background: 0,
        view: [1.0; 2],
        layers: Vec::new(),
        eye: Some(Eye {
            position,
            view: [0.6; 2],
        }),
        sitters: vec![Sitter {
            troop: who,
            position: Position::default(),
            action: 1,
            seed: 0,
            flags: 0,
            items: Vec::new(),
        }],
        mounts: Vec::new(),
        icons: Vec::new(),
        suns: Vec::new(),
    }
}

/// A place of a tableau in the axes of the window.
fn stand(position: &Position) -> Transform {
    let [side, front, up] = position.axes.map(to_bevy_vec);
    // The front of a character is -z.
    let turn = Quat::from_mat3(&Mat3::from_cols(side, up, -front));
    Transform::from_translation(to_bevy_vec(position.origin)).with_rotation(turn)
}

/// Dresses the figures that a window asks for and paints them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sit(
    mut spawner: AgentSpawner,
    mut ui: ResMut<WindowUi>,
    shown: Res<Shown>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut figures: ResMut<Figures>,
    mut cameras: Query<
        (
            Entity,
            &Sitter3d,
            &mut Camera,
            &mut Projection,
            &mut Transform,
        ),
        Without<PortraitCamera>,
    >,
    mut studio: Local<Studio>,
) {
    for (entity, sitter, mut camera, mut projection, mut eye) in &mut cameras {
        let at = sitter.0;
        let figure = shown.0.figures.get(at).copied();
        if camera.is_active != figure.is_some() {
            camera.is_active = figure.is_some();
        }
        let machine = &mut ui.bypass_change_detection().session.machine;
        let Some(Figure { who, stance, size }) = figure else {
            leave(&mut spawner, &mut studio, at);
            continue;
        };
        let person = machine.host.troop(who).ok();
        let person = person.filter(|_| stance != Stance::Place);
        let worn = person.map_or(&[][..], |p| &p.equipment);
        let pose = Pose {
            who,
            stance,
            worn: worn.iter().map(|s| Some(s.as_ref()?.item)).collect(),
        };
        let pixels = window.physical_size().as_vec2() * Vec2::new(size[0], size[1] / 0.75);
        let pixels = pixels.as_uvec2().max(UVec2::splat(16));
        if studio.sizes[at] != pixels {
            studio.sizes[at] = pixels;
            let image = spawner.images.add(canvas(pixels));
            (spawner.commands.entity(entity)).insert(RenderTarget::Image(image.clone().into()));
            figures.0[at] = image;
        }
        if studio.poses[at].as_ref() == Some(&pose) {
            continue;
        }
        leave(&mut spawner, &mut studio, at);
        let painting = painting(machine, who, stance).unwrap_or_else(|| usual(who, stance));
        let stool = stool(at);
        if let Some(from) = &painting.eye {
            let [side, up, back] = from.position.axes.map(to_bevy_vec);
            let turn = Quat::from_mat3(&Mat3::from_cols(side, up, back));
            *eye = Transform::from_translation(stool + to_bevy_vec(from.position.origin))
                .with_rotation(turn);
            *projection = Projection::from(PerspectiveProjection {
                fov: 2.0 * (from.view[1] / 2.0).atan(),
                far: 100.0,
                // The original stretches its pictures too.
                aspect_ratio: size[0] / size[1],
                ..default()
            });
        }
        let root = (spawner.commands)
            .spawn((Booth, Transform::from_translation(stool)))
            .id();
        fill(&mut spawner, machine, &painting, root);
        let front = eye.translation - stool - Vec3::Y;
        light(&mut spawner.commands, &painting.suns, front, root);
        (studio.roots[at], studio.poses[at]) = (Some(root), Some(pose));
    }
}

fn leave(spawner: &mut AgentSpawner, studio: &mut Studio, at: usize) {
    studio.poses[at] = None;
    if let Some(root) = studio.roots[at].take() {
        spawner.commands.entity(root).despawn();
    }
}

/// Puts everything into a picture that belongs there.
fn fill(
    spawner: &mut AgentSpawner,
    machine: &mut Machine<World>,
    painting: &Painting,
    root: Entity,
) {
    let module = Arc::clone(&machine.host.module);
    for sitter in &painting.sitters {
        let place = stand(&sitter.position);
        let person = dress(spawner, machine, sitter, place, !painting.mounts.is_empty());
        if let Some(person) = person {
            spawner.commands.entity(person).insert(ChildOf(root));
        }
    }
    // What stands in the axes of the original.
    let axes = Mat4::from_quat(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
    let mut hang = |mesh: &str, place: Mat4| {
        let place = Transform::from_matrix(axes * place * axes.inverse());
        let (images, materials) = (&mut *spawner.images, &mut *spawner.materials);
        let parts = (spawner.library).model(mesh, 0, &mut spawner.meshes, images, materials);
        for part in parts {
            let part = (Mesh3d(part.mesh), MeshMaterial3d(part.material), place);
            spawner.commands.spawn((part, ChildOf(root)));
        }
    };
    for layer in painting.layers.iter().filter_map(|l| flat(&module, l)) {
        hang(&layer.mesh, layer.place);
    }
    for (icon, position) in &painting.icons {
        let icon = usize::try_from(*icon).ok();
        if let Some(icon) = icon.and_then(|i| module.map_icons.get(i)) {
            let place = stand(position).to_matrix();
            let scale = Mat4::from_scale(Vec3::splat(icon.scale));
            hang(&icon.mesh, axes.inverse() * place * axes * scale);
        }
    }
}

/// Stands someone at a place in what they wear.
fn dress(
    spawner: &mut AgentSpawner,
    machine: &mut Machine<World>,
    sitter: &Sitter,
    place: Transform,
    rides: bool,
) -> Option<Entity> {
    let module = Arc::clone(&machine.host.module);
    let id = sitter.troop;
    let troop = module.troops.get(usize::try_from(id).ok()?)?;
    let person = machine.host.troop(id).ok()?;
    let seed = u32::try_from(sitter.seed).unwrap_or(1);
    let chosen = machine.host.player_dresses(id);
    let (flags, items) = (sitter.flags, &sitter.items);
    let mut outfit = Outfit::worn(&module, troop, person, chosen, seed, flags, items)?;
    if !rides {
        outfit.horse = None;
    }
    outfit.put_away();
    match spawner.spawn_at_ease(&outfit, place) {
        Ok(agent) => {
            spawner.emblazon(machine, &outfit, &agent, id);
            let action = usize::try_from(sitter.action).ok();
            let action = action.and_then(|a| module.actions.get(a));
            let action = action.map_or("stand_man", |a| a.name.as_str());
            let clip = |action: &str| {
                let clips = clips(&module, &spawner.library, action);
                clips.ok().and_then(|c| c.into_iter().next())
            };
            let waits = [
                (Some(agent.body), clip(action)),
                (agent.horse, clip(counterpart(action))),
            ];
            for (entity, clip) in waits {
                if let Some(entity) = entity {
                    spawner.commands.entity(entity).insert(Waiting(clip));
                }
            }
            Some(agent.root)
        }
        Err(error) => {
            eprintln!("error: {error}");
            None
        }
    }
}
/// The frame of the conversation in the pixels of the window.
pub fn talk_frame(ui: &WindowUi, window: &Window) -> Viewport {
    let frame = TalkLayout::new(&ui.session.markup).portrait;
    let [left, bottom] = frame.at;
    let [width, height] = frame.size;
    let scale = window.scale_factor();
    let size = window.physical_size();
    let corner = |at| (to_window(window, at) * scale).max(Vec2::ZERO).as_uvec2();
    let min = corner([left, bottom + height]).min(size - 1);
    let max = corner([left + width, bottom]).clamp(min + 1, size);
    Viewport {
        physical_position: min,
        physical_size: max - min,
        ..default()
    }
}

/// Puts a camera into the frame of the conversation, or lets it have the whole
/// window.
pub fn put_into(camera: &mut Mut<Camera>, viewport: Option<Viewport>) {
    let place = |v: &Viewport| (v.physical_position, v.physical_size);
    if camera.viewport.as_ref().map(place) != viewport.as_ref().map(place) {
        camera.viewport = viewport;
    }
}

/// Whether the camera of a scene shows the one who is spoken to.
#[derive(Resource, Default, PartialEq)]
pub struct SeenInScene(pub bool);

/// Puts the picture into the frame of the conversation.
fn frame(
    ui: Res<WindowUi>,
    seen: Res<SeenInScene>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut camera: Single<&mut Camera, With<PortraitCamera>>,
) {
    let talks = matches!(ui.session.screen, Screen::Talk(_)) && !seen.0;
    if camera.is_active != talks {
        camera.is_active = talks;
    }
    if !talks {
        return;
    }
    let viewport = talk_frame(&ui, &window);
    put_into(&mut camera, Some(viewport));
}

/// What the figure of a window stands on: all that is in its picture hangs
/// on this.
#[derive(Component)]
#[require(AlwaysFull, Visibility)]
struct Booth;

#[derive(Component)]
#[require(AlwaysFull)]
struct Partner(i64);

/// Stands the one who is spoken to behind the words.
fn portrait(
    mut spawner: AgentSpawner,
    mut ui: ResMut<WindowUi>,
    shown: Query<(Entity, &Partner)>,
    waiting: Query<(Entity, &Waiting)>,
    mut animators: Query<&mut Animator>,
) {
    let partner = match &ui.session.screen {
        Screen::Talk(talk) => Some(talk.partner),
        _ => None,
    };
    for (entity, clip_of) in &waiting {
        if let Ok(mut animator) = animators.get_mut(entity) {
            if let Some(clip) = clip_of.0.clone().filter(|c| animator.fits(c)) {
                animator.play(clip);
            }
            spawner.commands.entity(entity).remove::<Waiting>();
        }
    }
    if shown.iter().next().map(|(_, p)| p.0) == partner {
        return;
    }
    for (entity, _) in &shown {
        spawner.commands.entity(entity).despawn();
    }
    let Some(partner) = partner else { return };
    let machine = &mut ui.bypass_change_detection().session.machine;
    if let Some(root) = {
        let sitter = Sitter {
            troop: partner,
            position: Position::default(),
            action: 1,
            seed: 1,
            flags: 0,
            items: Vec::new(),
        };
        let place = Transform::from_translation(BOOTH);
        dress(&mut spawner, machine, &sitter, place, false)
    } {
        spawner.commands.entity(root).insert(Partner(partner));
    }
}
/// A character that has not started to move yet.
#[derive(Component)]
struct Waiting(Option<warhorn_render::pose::Clip>);

#[cfg(test)]
mod tests {
    use bevy::camera::Viewport;
    use warhorn_render::detail::{DetailPlugin, Levels};

    use super::*;

    /// Those who stand in windows are some 3 km from the camera of the scene
    /// or the map, which chooses the meshes of everything else.
    #[test]
    fn figures_in_windows_show_full_meshes() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), DetailPlugin));
        let window = Viewport {
            physical_size: UVec2::new(1920, 1080),
            ..default()
        };
        app.world_mut().spawn((
            Camera3d::default(),
            Camera {
                viewport: Some(window),
                ..default()
            },
            GlobalTransform::default(),
        ));
        let booth = app.world_mut().spawn(Booth).id();
        let partner = app.world_mut().spawn(Partner(1)).id();
        let parts = [booth, partner].map(|on| {
            let levels = Levels::new(vec![default(); 3]).unwrap();
            let place = GlobalTransform::from_translation(BOOTH);
            let part = (place, levels, Mesh3d::default(), ChildOf(on));
            app.world_mut().spawn(part).id()
        });
        app.update();
        let shown = |part| app.world().get::<Levels>(part).unwrap().state().0;
        assert_eq!(parts.map(shown), [0, 0]);
    }
}

//! `view troop` and `view all-troops`.

// Systems take what they need.
#![allow(clippy::too_many_arguments)]

use std::sync::Arc;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_data::Module;
use warhorn_formats::text::{Troop, decode};
use warhorn_mission::agent::{Agent, AgentSpawner, clips};
use warhorn_mission::outfit::{Outfit, counterpart, find_troop};
use warhorn_mission::props::Campaign;
use warhorn_render::camera::FreeCamera;
use warhorn_render::pose::Clip;
use warhorn_render::rig::{Animator, RigPlugin};

/// Seconds an action that does not repeat holds its last pose before it is
/// shown again.
const PAUSE: f32 = 1.0;

#[derive(Resource)]
pub struct Roster(pub Arc<Module>);

impl Roster {
    pub fn find(&self, name: &str) -> Option<usize> {
        find_troop(&self.0, name)
    }
}

pub struct ViewTroopPlugin {
    pub troop: usize,
    pub action: Option<String>,
    pub seed: u32,
    /// Stops at this moment of the action, from 0 to 1.
    pub at: Option<f32>,
    pub on_foot: bool,
}

#[derive(Resource)]
struct Viewed {
    troop: usize,
    /// `None` shows what suits the weapon.
    action: Option<String>,
    seed: u32,
    at: Option<f32>,
    on_foot: bool,
    paused: bool,
    dressed: Option<Agent>,
    acting: bool,
}

impl Plugin for ViewTroopPlugin {
    fn build(&self, app: &mut App) {
        // The scripts choose the arms on shields.
        let module = Arc::clone(&app.world().resource::<Roster>().0);
        app.insert_resource(Campaign::new(module, false));
        app.insert_resource(Viewed {
            troop: self.troop,
            action: self.action.clone(),
            seed: self.seed,
            at: self.at,
            on_foot: self.on_foot,
            paused: self.at.is_some(),
            dressed: None,
            acting: false,
        })
        .add_plugins(RigPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, (controls, dress, act, repeat).chain());
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    ambient.brightness = 1500.0;
    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-2.0, 4.0, -3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Circle::new(4.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.32, 0.3),
            perceptual_roughness: 1.0,
            ..default()
        })),
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
    ));
    commands.spawn((
        Camera3d::default(),
        FreeCamera::default(),
        Transform::default(),
    ));
}

/// Left and right go through the actions, N picks other equipment, space
/// stops the movement.
fn controls(keys: Res<ButtonInput<KeyCode>>, roster: Res<Roster>, mut viewed: ResMut<Viewed>) {
    if keys.just_pressed(KeyCode::Space) {
        viewed.paused = !viewed.paused;
    }
    if keys.just_pressed(KeyCode::KeyN) {
        viewed.seed += 1;
        viewed.dressed = None;
    }
    let step = i64::from(keys.just_pressed(KeyCode::ArrowRight))
        - i64::from(keys.just_pressed(KeyCode::ArrowLeft));
    if step != 0 {
        let actions = &roster.0.actions;
        let at = (viewed.action.as_ref())
            .and_then(|name| (actions.iter()).position(|a| a.name.eq_ignore_ascii_case(name)));
        let next = (at.unwrap_or(0) as i64 + step).rem_euclid(actions.len() as i64);
        viewed.action = Some(actions[next as usize].name.clone());
        viewed.acting = false;
    }
}

fn outfit<'a>(roster: &'a Roster, troop: &Troop, viewed: &Viewed) -> Option<Outfit<'a>> {
    let mut outfit = Outfit::choose(&roster.0, troop, viewed.seed)?;
    if viewed.on_foot {
        outfit.horse = None;
    }
    Some(outfit)
}

fn dress(
    mut spawner: AgentSpawner,
    roster: Res<Roster>,
    mut campaign: ResMut<Campaign>,
    mut viewed: ResMut<Viewed>,
    old: Query<Entity, (With<Shown>, Without<ChildOf>)>,
    mut camera: Single<&mut Transform, With<FreeCamera>>,
    mut framed: Local<bool>,
    mut exit: MessageWriter<AppExit>,
) {
    if viewed.dressed.is_some() {
        return;
    }
    (old.iter()).for_each(|entity| spawner.commands.entity(entity).despawn());
    let troop = &roster.0.troops[viewed.troop];
    let Some(outfit) = outfit(&roster, troop, &viewed) else {
        eprintln!("error: {} has no skins", roster.0.name);
        exit.write(AppExit::error());
        return;
    };
    println!("{}, equipment {}:", decode(&troop.name), viewed.seed);
    (outfit.items()).for_each(|item| println!("  {}", decode(&item.name)));
    match spawner.spawn(&outfit, Transform::default()) {
        Ok(agent) => {
            spawner.commands.entity(agent.root).insert(Shown);
            let number = viewed.troop as i64;
            spawner.emblazon(&mut campaign.0, &outfit, &agent, number);
            viewed.dressed = Some(agent);
            viewed.acting = false;
        }
        Err(error) => {
            eprintln!("error: {error}");
            exit.write(AppExit::error());
            return;
        }
    }
    for missing in &spawner.library.missing {
        println!("  placeholder or skipped: {missing}");
    }
    if !*framed {
        *framed = true;
        let (height, distance) = match outfit.horse {
            Some(_) => (1.3, 4.6),
            None => (0.95, 2.9),
        };
        // Characters face +y, which is -z here: look from the front.
        let center = Vec3::Y * height;
        let eye = center + Vec3::new(0.55, 0.2, -1.0).normalize() * distance;
        **camera = Transform::from_translation(eye).looking_at(center, Vec3::Y);
    }
}

#[derive(Component)]
struct Shown;

/// Starts the action on the rider and the matching one on the horse.
fn act(
    roster: Res<Roster>,
    library: Res<warhorn_render::Library>,
    mut viewed: ResMut<Viewed>,
    mut animators: Query<&mut Animator>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    let Some(agent) = viewed.dressed.clone().filter(|_| !viewed.acting) else {
        return;
    };
    viewed.acting = true;
    let module = &roster.0;
    let Some(outfit) = outfit(&roster, &module.troops[viewed.troop], &viewed) else {
        return;
    };
    let name = (viewed.action.clone()).unwrap_or_else(|| outfit.idle_action().to_owned());
    window.title = format!(
        "{} — {} — {name}",
        warhorn_vfs::ENGINE_NAME,
        decode(&module.troops[viewed.troop].name)
    );
    if let Err(error) = start(module, &library, agent, &name, &mut animators) {
        eprintln!("error: {name}: {error}");
    }
    if let Some(at) = viewed.at {
        (animators.iter_mut()).for_each(|mut animator| animator.seek(at));
    }
}

fn first_clip(
    module: &Module,
    library: &warhorn_render::Library,
    action: &str,
) -> Result<Clip, String> {
    (clips(module, library, action)?.into_iter())
        .next()
        .ok_or_else(|| "the action has no animations".to_owned())
}

/// Plays an action on a character. Actions of the horse and of the rider
/// bring the matching one along.
fn start(
    module: &Module,
    library: &warhorn_render::Library,
    agent: Agent,
    action: &str,
    animators: &mut Query<&mut Animator>,
) -> Result<(), String> {
    let (rider, horse) = if action.to_lowercase().starts_with("horse_") {
        (counterpart(action), action)
    } else {
        (action, counterpart(action))
    };
    let clip = first_clip(module, library, rider)?;
    let base = match agent.horse {
        Some(horse_entity) => {
            let horse = first_clip(module, library, horse)?;
            let mut animator = animators.get_mut(horse_entity).map_err(|e| e.to_string())?;
            if !animator.fits(&horse) {
                return Err("this is not an animation of a horse".to_owned());
            }
            animator.play(horse);
            Some(first_clip(module, library, "ride_0")?)
        }
        None if action != rider => return Err("the troop has no horse".to_owned()),
        None => None,
    };
    let mut animator = animators.get_mut(agent.body).map_err(|e| e.to_string())?;
    if !animator.fits(&clip) {
        return Err("this is not an animation of a human".to_owned());
    }
    animator.set_base(base);
    animator.play(clip);
    Ok(())
}

/// Shows actions that end over and over.
fn repeat(mut viewed: ResMut<Viewed>, mut animators: Query<&mut Animator>) {
    let mut over = false;
    for mut animator in &mut animators {
        animator.speed = if viewed.paused { 0.0 } else { 1.0 };
        over |= animator.finished().is_some_and(|seconds| seconds > PAUSE);
    }
    if over && !viewed.paused {
        viewed.acting = false;
    }
}

/// Spawns every troop in groups, each with another action, so that all of
/// them reach the GPU.
pub struct AllTroopsPlugin;

const GROUP: usize = 40;
/// Frames each group stays on screen.
const FRAMES_PER_GROUP: u32 = 4;

impl Plugin for AllTroopsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RigPlugin)
            .add_systems(Startup, setup)
            .add_systems(Update, (show_group, animate_group).chain());
    }
}

#[derive(Resource, Default)]
struct Group(Vec<(Agent, usize)>);

#[derive(Default)]
struct Progress {
    frame: u32,
    next: usize,
    items: usize,
    failed: Vec<String>,
}

fn show_group(
    mut spawner: AgentSpawner,
    roster: Res<Roster>,
    mut progress: Local<Progress>,
    old: Query<Entity, With<Shown>>,
    mut camera: Single<&mut Transform, With<FreeCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    progress.frame += 1;
    if progress.frame % FRAMES_PER_GROUP != 1 {
        return;
    }
    (old.iter()).for_each(|entity| spawner.commands.entity(entity).despawn());
    let troops = &roster.0.troops;
    if progress.next >= troops.len() {
        println!(
            "{} troops dressed with {} items",
            troops.len() - progress.failed.len(),
            progress.items
        );
        println!("{} failed", progress.failed.len());
        progress.failed.iter().for_each(|f| println!("  {f}"));
        println!("placeholders or skipped:");
        (spawner.library.missing.iter()).for_each(|m| println!("  {m}"));
        exit.write(AppExit::Success);
        return;
    }
    **camera = Transform::from_xyz(-8.0, 6.0, -10.0).looking_at(Vec3::new(8.0, 0.0, 6.0), Vec3::Y);
    let mut group = Vec::new();
    let end = (progress.next + GROUP).min(troops.len());
    let first = progress.next;
    for (index, troop) in troops.iter().enumerate().take(end).skip(first) {
        let place = index - first;
        let position = Vec3::new((place % 8) as f32 * 2.0, 0.0, (place / 8) as f32 * 3.0);
        let spawned = Outfit::choose(&roster.0, troop, index as u32)
            .ok_or_else(|| "no skin".to_owned())
            .and_then(|outfit| {
                progress.items += outfit.items().count();
                spawner.spawn(&outfit, Transform::from_translation(position))
            });
        match spawned {
            Ok(agent) => {
                spawner.commands.entity(agent.root).insert(Shown);
                group.push((agent, index));
            }
            Err(error) => progress.failed.push(format!("{}: {error}", troop.id)),
        }
    }
    progress.next = end;
    spawner.commands.insert_resource(Group(group));
}

fn animate_group(
    roster: Res<Roster>,
    library: Res<warhorn_render::Library>,
    group: Option<ResMut<Group>>,
    mut animators: Query<&mut Animator>,
) {
    let Some(mut group) = group else { return };
    let actions = &roster.0.actions;
    for (agent, index) in std::mem::take(&mut group.0) {
        let action = &actions[index % actions.len()].name;
        // Not every action fits every troop; those stay in the rest pose.
        let _ = start(&roster.0, &library, agent, action, &mut animators);
    }
}

//! Lines and words over the picture: what is solid, where people can walk,
//! where they want to go, and what can be pressed.

use std::collections::BTreeSet;

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::ui::UiSystems;
use bevy::window::PrimaryWindow;
use warhorn_mission::Hum;
use warhorn_mission::battle::{Fate, SADDLE};
use warhorn_mission::fight::Fight;
use warhorn_mission::inspect::Outlines;
use warhorn_mission::nav::Paths;
use warhorn_mission::props::{Campaign, from_bevy};
use warhorn_mission::solid::Surface;
use warhorn_render::particles::Emitter;
use warhorn_render::to_bevy_vec;
use warhorn_ui::{Shown, WindowUi, to_window};
use warhorn_world::{MAIN_PARTY, listing};

use super::scene::{eyes, name};
use super::view::Face;
use super::{engine, in_scene, machine};
use crate::view_scene;

/// What can be drawn.
pub const KINDS: [(&str, &str); 9] = [
    (
        "solids",
        "collision bodies nearby; ladders green, exits red",
    ),
    (
        "paths",
        "the faces to walk on nearby, each region in its color",
    ),
    (
        "minds",
        "enemies that people are after, and the ways they take",
    ),
    ("agents", "numbers, health and deeds over the heads"),
    ("props", "numbers and names of the props that scripts know"),
    ("sources", "lights, particles, sounds and entry points"),
    ("areas", "what can be pressed on the screen"),
    ("place", "the name of the scene and where the player is"),
    ("fps", "the frames per second"),
];

/// Meters around the camera.
const SOLIDS: f32 = 18.0;
const PATHS: f32 = 45.0;
const WORDS: f32 = 60.0;
const MOST_WORDS: usize = 60;
/// About the size of a letter in them.
const LETTER: Vec2 = Vec2::new(7.2, 16.0);
/// Lines of this layer are seen by the camera of the scene and not by the flat
/// one of the screens, which would show the world near its middle.
const LAYER: usize = 7;

/// What is drawn now, by the names above.
#[derive(Resource, Default)]
pub struct Overlays(pub BTreeSet<&'static str>);

pub struct DrawPlugin;

impl Plugin for DrawPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Overlays>()
            .init_gizmo_group::<Marks>()
            .add_systems(Startup, configure)
            .add_systems(
                PostUpdate,
                (
                    open_eyes,
                    (solids, paths, minds, sources).after(TransformSystems::Propagate),
                    // These are laid out in the same frame.
                    (labels, areas, sign).before(UiSystems::Prepare),
                )
                    .run_if(|o: Res<Overlays>| !o.0.is_empty() || o.is_changed()),
            );
    }
}

#[derive(Default, Reflect, GizmoConfigGroup)]
struct Marks;

fn configure(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<Marks>().0;
    config.render_layers = RenderLayers::layer(LAYER);
    // Through walls that lie just over the lines, but not through all.
    config.depth_bias = -0.002;
}

type Scenic = (With<Camera3d>, Without<RenderLayers>);

/// Lets the camera of the scene see the lines.
fn open_eyes(mut commands: Commands, cameras: Query<(Entity, &Camera), Scenic>) {
    for (entity, camera) in &cameras {
        if camera.order == 0 {
            commands
                .entity(entity)
                .insert(RenderLayers::from_layers(&[0, LAYER]));
        }
    }
}

type Eye<'w, 's> = Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>;

fn eye<'a>(cameras: &'a Eye) -> Option<(&'a Camera, &'a GlobalTransform)> {
    cameras.iter().find(|(c, _)| c.is_active && c.order == 0)
}

fn solids(overlays: Res<Overlays>, cameras: Eye, outlines: Outlines, mut gizmos: Gizmos<Marks>) {
    let Some((_, at)) = eye(&cameras).filter(|_| overlays.0.contains("solids")) else {
        return;
    };
    outlines.draw(at.translation(), SOLIDS, |a, b, surface| {
        let color = match surface {
            Surface::Plain => Color::srgb(0.25, 0.55, 1.0),
            Surface::Ladder => Color::srgb(0.2, 1.0, 0.3),
            Surface::Exit => Color::srgb(1.0, 0.2, 0.2),
        };
        gizmos.line(a, b, color);
    });
}

fn paths(
    overlays: Res<Overlays>,
    cameras: Eye,
    ways: Option<Res<Paths>>,
    mut gizmos: Gizmos<Marks>,
) {
    let (Some((_, at)), Some(ways)) = (eye(&cameras), ways) else {
        return;
    };
    if !overlays.0.contains("paths") {
        return;
    }
    for (corners, region) in ways.faces() {
        let near = corners.iter().any(|c| c.distance(at.translation()) < PATHS);
        if near {
            let color = Color::hsl((region * 47 % 360) as f32, 0.9, 0.6);
            let ring = corners.iter().chain(corners.first());
            gizmos.linestrip(ring.map(|c| *c + Vec3::Y * 0.05), color);
        }
    }
}

fn minds(overlays: Res<Overlays>, fight: Option<Res<Fight>>, mut gizmos: Gizmos<Marks>) {
    let Some(fight) = fight.filter(|_| overlays.0.contains("minds")) else {
        return;
    };
    let fighters = &fight.battle.fighters;
    for fighter in fighters.iter().filter(|f| f.is_up()) {
        let Some(mind) = &fighter.mind else { continue };
        if let Some(target) = mind.target.and_then(|t| fighters.get(t)) {
            let color = Color::srgba(1.0, 0.25, 0.2, 0.8);
            gizmos.line(fighter.chest(), target.chest(), color);
        }
        if !mind.path().is_empty() {
            let way = std::iter::once(&fighter.feet).chain(mind.path());
            gizmos.linestrip(way.map(|c| *c + Vec3::Y * 0.2), Color::srgb(0.3, 0.8, 1.0));
        }
        if let Some((post, _)) = fighter.post {
            gizmos.line(fighter.feet, post, Color::srgba(1.0, 1.0, 1.0, 0.35));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sources(
    overlays: Res<Overlays>,
    campaign: Option<Res<Campaign>>,
    lights: Query<&GlobalTransform, With<PointLight>>,
    emitters: Query<&GlobalTransform, With<Emitter>>,
    hums: Query<&GlobalTransform, With<Hum>>,
    mut gizmos: Gizmos<Marks>,
) {
    if !overlays.0.contains("sources") {
        return;
    }
    let mut ball = |at: Vec3, size: f32, color: Color| {
        gizmos.sphere(Isometry3d::from_translation(at), size, color);
    };
    for at in &lights {
        ball(at.translation(), 0.35, Color::srgb(1.0, 0.95, 0.4));
    }
    for at in &emitters {
        ball(at.translation(), 0.25, Color::srgb(1.0, 0.5, 0.15));
    }
    for at in &hums {
        ball(at.translation(), 0.45, Color::srgb(0.5, 0.6, 1.0));
    }
    for entry in campaign
        .iter()
        .flat_map(|c| c.0.host.stage.field.entries.values())
    {
        let at = to_bevy_vec(entry.origin);
        let head = at + Vec3::Y * 1.7;
        let color = Color::srgb(0.2, 0.9, 1.0);
        gizmos.line(at, head, color);
        gizmos.arrow(head, head + to_bevy_vec(entry.axes[1]) * 0.8, color);
    }
}

#[derive(Component)]
struct Word;

/// Writes over the heads and the props.
fn labels(
    mut commands: Commands,
    overlays: Res<Overlays>,
    cameras: Query<(&Camera, &Transform), With<Camera3d>>,
    fight: Option<Res<Fight>>,
    campaign: Option<Res<Campaign>>,
    face: Option<Res<Face>>,
    old: Query<Entity, With<Word>>,
) {
    old.iter().for_each(|word| commands.entity(word).despawn());
    let eye = cameras.iter().find(|(c, _)| c.is_active && c.order == 0);
    let (Some((camera, eye)), Some(campaign), Some(face)) = (eye, campaign, face) else {
        return;
    };
    // Cameras have no parents.
    let eye = &GlobalTransform::from(*eye);
    let world = &campaign.0.host;
    let module = &world.module;
    let mut words: Vec<(Vec3, String, Color)> = Vec::new();
    if let Some(fight) = fight.filter(|_| overlays.0.contains("agents")) {
        let all = fight.battle.fighters.iter().enumerate();
        words.extend(all.filter(|(_, f)| !f.is_horse()).map(|(index, fighter)| {
            let state = match fighter.fate {
                Fate::Fighting => format!("{:?}", fighter.act),
                fate => format!("{fate:?}"),
            };
            let (name, health) = (name(module, fighter), fighter.health);
            let height = 2.1 + if fighter.is_rider() { SADDLE } else { 0.0 };
            let color = Color::hsl((fighter.team * 140 % 360) as f32, 0.9, 0.75);
            let text = format!("#{index} {name}\n{health:.0}/{:.0} {state}", fighter.full);
            (fighter.feet + Vec3::Y * height, text, color)
        }));
    }
    if overlays.0.contains("props") {
        let all = world.stage.props.iter().enumerate();
        words.extend(all.map(|(index, prop)| {
            let id = listing::called(module, listing::PROP, prop.kind);
            let at = to_bevy_vec(prop.position.origin) + Vec3::Y * 0.5;
            (at, format!("{index} {id}"), Color::srgb(1.0, 0.9, 0.6))
        }));
    }
    let far = |at: Vec3| at.distance(eye.translation());
    words.retain(|(at, ..)| far(*at) < WORDS);
    words.sort_by(|a, b| far(a.0).total_cmp(&far(b.0)));
    let mut taken: Vec<Rect> = Vec::new();
    for (at, text, color) in words {
        let Ok(at) = camera.world_to_viewport(eye, at) else {
            continue;
        };
        // Whoever is nearer is in front of the others.
        let wide = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        let size = Vec2::new(
            wide as f32 * LETTER.x,
            text.lines().count() as f32 * LETTER.y,
        );
        let place = Rect::from_corners(at, at + size);
        let free = taken.iter().all(|t| t.intersect(place).is_empty());
        if taken.len() >= MOST_WORDS || !free {
            continue;
        }
        taken.push(place);
        commands.spawn((
            Word,
            Text::new(text),
            face.small(),
            TextColor(color),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            TextLayout::linebreak(LineBreak::NoWrap),
            Node {
                position_type: PositionType::Absolute,
                left: px(at.x),
                top: px(at.y),
                ..default()
            },
        ));
    }
}

/// Where the player is, or the camera if there is no player, in the axes of
/// the game.
pub fn whereabouts(app: &mut World) -> Result<String, String> {
    let eyes = eyes(app).map(|e| from_bevy(e.translation));
    let machine = machine(app);
    let world = machine.as_ref().ok().map(|m| &m.host);
    if !in_scene(app)
        && let Some(world) = world
    {
        let party = world.party(MAIN_PARTY).map_err(|f| f.0)?;
        let [x, y] = party.place();
        return Ok(format!("campaign map  {x:.2} {y:.2}"));
    }
    let stage = world.map(|w| &w.stage);
    let scene = world.zip(stage.and_then(|s| s.scene));
    let scene = scene.map_or_else(
        || view_scene::shown(app).unwrap_or("unknown scene").to_owned(),
        |(world, scene)| listing::called(&world.module, listing::SCENE, scene),
    );
    let player = stage.and_then(|s| s.agents.get(usize::try_from(s.player?).ok()?));
    let (whose, at) = match player {
        Some(player) => ("", Some(player.position.origin)),
        None => ("camera ", eyes),
    };
    let [x, y, z] = at.ok_or("nobody is anywhere here")?;
    Ok(format!("{scene}  {whose}{x:.2} {y:.2} {z:.2}"))
}

#[derive(Component)]
struct Sign;

/// Writes in the corner where we are and how fast the pictures come.
fn sign(app: &mut World, mut rate: Local<(f32, String)>) {
    /// Seconds for which a number stays, so that it can be read.
    const STAYS: f32 = 0.25;
    let mut old = app.query_filtered::<Entity, With<Sign>>();
    let old = old.iter(app).next();
    let shown = |app: &World, what| app.resource::<Overlays>().0.contains(what);
    let mut lines = Vec::new();
    if shown(app, "place") {
        lines.extend(whereabouts(app));
    }
    if shown(app, "fps") {
        let now = app.resource::<Time<Real>>().elapsed_secs();
        if rate.1.is_empty() || now - rate.0 >= STAYS {
            *rate = (now, engine::rate(app).unwrap_or_default());
        }
        lines.push(rate.1.clone());
    }
    let text = (!lines.is_empty()).then(|| lines.join("\n"));
    match (text, old) {
        (Some(text), Some(old)) => {
            if let Some(mut now) = app.get_mut::<Text>(old)
                && now.0 != text
            {
                now.0 = text;
            }
        }
        (Some(text), None) => {
            let Some(font) = app.get_resource::<Face>().map(Face::small) else {
                return;
            };
            app.spawn((
                Sign,
                Text::new(text),
                font,
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
                TextLayout::linebreak(LineBreak::NoWrap),
                GlobalZIndex(1),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(8),
                    top: px(8),
                    padding: UiRect::axes(px(6), px(3)),
                    ..default()
                },
            ));
        }
        (None, Some(old)) => {
            app.despawn(old);
        }
        (None, None) => {}
    }
}

#[derive(Component)]
struct Border;

/// Frames around everything on the screen that can be pressed.
fn areas(
    mut commands: Commands,
    overlays: Res<Overlays>,
    ui: Option<Res<WindowUi>>,
    shown: Option<Res<Shown>>,
    window: Single<&Window, With<PrimaryWindow>>,
    old: Query<Entity, With<Border>>,
) {
    old.iter().for_each(|area| commands.entity(area).despawn());
    let (Some(_), Some(shown)) = (ui.filter(|_| overlays.0.contains("areas")), shown) else {
        return;
    };
    for area in &shown.0.areas {
        let corner = to_window(&window, [area.min[0], area.max[1]]);
        let other = to_window(&window, [area.max[0], area.min[1]]);
        commands.spawn((
            Border,
            Node {
                position_type: PositionType::Absolute,
                left: px(corner.x),
                top: px(corner.y),
                width: px(other.x - corner.x),
                height: px(other.y - corner.y),
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(Color::srgb(0.2, 1.0, 0.4)),
        ));
    }
}

//! Commands about the engine itself: time, frames, entities, what lies in the
//! memory, and the options.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

use bevy::app::MainScheduleOrder;
use bevy::camera::visibility::ViewVisibility;
use bevy::camera::visibility::VisibilitySystems;
use bevy::diagnostic::DiagnosticsStore;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::time::TimeSystems;
use bevy::window::PrimaryWindow;
use warhorn_mission::Hum;
use warhorn_mission::props::from_bevy;
use warhorn_mission::solid::Known;
use warhorn_mission::walker::Walker;
use warhorn_render::detail::{AlwaysFull, Detail, Levels, full_distance, shows_the_scene};
use warhorn_render::library::MATT;
use warhorn_render::particles::Emitter;
use warhorn_render::{Library, costs};

use super::draw::Overlays;
use super::{Answer, Command, change, cut, look, need, number};
use crate::settings::Settings;

pub const COMMANDS: &[Command] = &[
    look("perf", "[reset]", "how long the last frames took", perf),
    look(
        "costs",
        "[on|off]",
        "how long the parts of a frame take",
        parts,
    ),
    look(
        "fps",
        "",
        "shows or hides the frames per second",
        toggle_fps,
    ),
    look(
        "entities",
        "",
        "how many things of each kind exist",
        entities,
    ),
    look(
        "assets",
        "[images]",
        "meshes, pictures and materials in memory",
        assets,
    ),
    look(
        "cameras",
        "",
        "where the cameras are and what they show",
        cameras,
    ),
    change(
        "detail",
        "[times]",
        "how many people and weapons are shown how simply, or how far away the best meshes are",
        detail,
    ),
    change(
        "surface",
        "[full|relief|gloss|plain]",
        "how many materials have relief and gloss, or which of them those of now show",
        surface,
    ),
    change("pause", "", "stops the time of the game", pause),
    change("resume", "", "lets it go on", resume),
    change("step", "[seconds]", "lets it go on for a moment", step),
    change("speed", "[times]", "how fast it goes", speed),
    change(
        "set",
        "[option] [value]",
        "shows the options or changes one",
        set,
    ),
];

/// Frames that are remembered.
const FRAMES: usize = 600;
const MB: f64 = 1024.0 * 1024.0;

/// How the console has changed the time of the game.
#[derive(Resource)]
pub struct Pace {
    pub speed: f32,
    /// When it stops again.
    until: Option<Duration>,
}

/// Moments between the schedules of a frame, to measure these.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
enum Mark {
    Ticks,
    Update,
    After,
    Done,
}

/// Measures the schedules, some of their parts, and those of the thread that
/// draws. See [`costs`].
fn measure(app: &mut App) {
    app.add_systems(First, || {
        costs::end(costs::FRAME);
        costs::begin(costs::FRAME);
    })
    .add_systems(Mark::Ticks, || costs::begin("ticks"))
    .add_systems(Mark::Update, || {
        costs::end("ticks");
        costs::begin("update");
    })
    .add_systems(Mark::After, || {
        costs::end("update");
        costs::begin("after");
    })
    .add_systems(Mark::Done, || costs::end("after"));
    let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
    order.insert_before(RunFixedMainLoop, Mark::Ticks);
    order.insert_after(RunFixedMainLoop, Mark::Update);
    order.insert_before(PostUpdate, Mark::After);
    order.insert_after(PostUpdate, Mark::Done);

    let seen = VisibilitySystems::CheckVisibility;
    app.add_systems(
        PostUpdate,
        (
            (|| costs::begin("after/places")).before(TransformSystems::Propagate),
            (|| costs::end("after/places")).after(TransformSystems::Propagate),
            (|| costs::begin("after/seen")).before(seen.clone()),
            (|| costs::end("after/seen")).after(seen),
        ),
    );
    let Some(drawing) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    let stages = [
        (RenderSystems::Specialize, "draw/kinds"),
        (RenderSystems::Queue, "draw/queue"),
        (RenderSystems::PhaseSort, "draw/sort"),
        (RenderSystems::Prepare, "draw/prepare"),
        (RenderSystems::Render, "draw/render"),
    ];
    for (stage, name) in stages {
        drawing.add_systems(
            Render,
            (
                (move || costs::begin(name)).before(stage.clone()),
                (move || costs::end(name)).after(stage),
            ),
        );
    }
}

fn parts(app: &mut World, words: &[&str]) -> Answer {
    match words {
        ["on"] => {
            costs::turn(true);
            return Ok("measures from now on; `costs` shows it".to_owned());
        }
        ["off"] => {
            costs::turn(false);
            return Ok("measures no longer".to_owned());
        }
        _ => {}
    }
    let all = costs::all();
    let frames = all.iter().find(|(name, _)| *name == costs::FRAME);
    let Some(frames) = frames.map(|(_, cost)| cost.count.max(1)) else {
        return Err("nothing is measured; try `costs on`".to_owned());
    };
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    let mut out = vec!["  a frame       once      worst   times  part".to_owned()];
    out.extend(all.iter().map(|(name, cost)| {
        let (depth, name) = match name.rsplit_once('/') {
            Some((_, last)) => ("  ", last),
            None => ("", *name),
        };
        format!(
            "{:>6.2} ms {:>7.2} ms {:>7.2} ms {:>7.2}  {depth}{name}",
            ms(cost.sum) / f64::from(frames),
            ms(cost.sum) / f64::from(cost.count.max(1)),
            ms(cost.worst),
            f64::from(cost.count) / f64::from(frames),
        )
    }));
    // What the graphics card says, if it can.
    if let Some(diagnostics) = app.get_resource::<DiagnosticsStore>() {
        let mut drawn: Vec<(f64, String)> = (diagnostics.iter())
            .filter(|d| d.path().as_str().ends_with("elapsed_gpu"))
            .filter_map(|d| Some((d.average()?, d.path().as_str().to_owned())))
            .collect();
        drawn.sort_by(|a, b| b.0.total_cmp(&a.0));
        let sum: f64 = drawn.iter().map(|(time, _)| time).sum();
        if sum > 0.0 {
            out.push(format!("the graphics card works for {sum:.2} ms"));
        }
        let lines = drawn.iter().take(12);
        out.extend(lines.map(|(time, name)| format!("{time:>6.2} ms  {name}")));
    }
    Ok(out.join("\n"))
}

/// What the materials had before `surface` took it away.
#[derive(Resource, Default)]
struct Surfaces(HashMap<AssetId<StandardMaterial>, StandardMaterial>);

fn surface(app: &mut World, words: &[&str]) -> Answer {
    let shown = match words.first().copied() {
        None => None,
        Some("full") => Some((true, true)),
        Some("relief") => Some((true, false)),
        Some("gloss") => Some((false, true)),
        Some("plain") => Some((false, false)),
        Some(other) => return Err(format!("full, relief, gloss or plain, not {other}")),
    };
    app.init_resource::<Surfaces>();
    app.resource_scope(|app, mut before: Mut<Surfaces>| {
        let mut materials = app.resource_mut::<Assets<StandardMaterial>>();
        if let Some((relief, gloss)) = shown {
            for (id, material) in materials.iter() {
                if material.normal_map_texture.is_some() || material.specular_texture.is_some() {
                    (before.0.entry(id)).or_insert_with(|| material.clone());
                }
            }
            for (id, whole) in &before.0 {
                let Some(mut material) = materials.get_mut(*id) else {
                    continue;
                };
                *material = whole.clone();
                if !relief {
                    material.normal_map_texture = None;
                }
                if !gloss && whole.specular_texture.is_some() {
                    material.specular_texture = None;
                    (material.perceptual_roughness, material.reflectance) = MATT;
                }
            }
        }
        let count =
            |has: fn(&StandardMaterial) -> bool| materials.iter().filter(|(_, m)| has(m)).count();
        Ok(format!(
            "{} materials, {} with relief, {} with gloss",
            materials.len(),
            count(|m| m.normal_map_texture.is_some()),
            count(|m| m.specular_texture.is_some())
        ))
    })
}

fn detail(app: &mut World, words: &[&str]) -> Answer {
    if let Some(word) = words.first() {
        let times: f32 = number(word)?;
        if !(0.0..=1000.0).contains(&times) {
            return Err("from 0 to 1000".to_owned());
        }
        app.resource_mut::<Detail>().times = times;
        return Ok(format!(
            "the best meshes are shown {times} times as far away"
        ));
    }
    let triangles = |app: &World, mesh: &Mesh3d| {
        let mesh = app.resource::<Assets<Mesh>>().get(mesh)?;
        Some(mesh.try_indices().ok()?.len() / 3)
    };
    let in_a_window = |app: &World, mut entity: Entity| loop {
        if app.get::<AlwaysFull>(entity).is_some() {
            break true;
        }
        match app.get::<ChildOf>(entity) {
            Some(on) => entity = on.parent(),
            None => break false,
        }
    };
    let mut all = app.query::<(Entity, &Levels, &Mesh3d, &ViewVisibility)>();
    // The figures of windows are counted apart, under `true`.
    let mut levels: BTreeMap<(bool, usize), [usize; 3]> = BTreeMap::new();
    for (entity, level, mesh, seen) in all.iter(app) {
        let key = (in_a_window(app, entity), level.state().0);
        let count = levels.entry(key).or_default();
        count[0] += 1;
        if seen.get() {
            count[1] += 1;
            count[2] += triangles(app, mesh).unwrap_or(0);
        }
    }
    if levels.is_empty() {
        return Err("nothing here has simpler meshes".to_owned());
    }
    let lines = levels
        .iter()
        .map(|(&(window, level), [all, seen, triangles])| {
            let of = if window {
                "figures in windows, level"
            } else {
                "level"
            };
            format!(
                "{of} {level}: {all:>6} meshes, {seen:>6} of them seen, {triangles:>9} triangles"
            )
        });
    let mut out: Vec<String> = lines.collect();
    let chosen = *app.resource::<Detail>();
    out.push(format!(
        "detail of characters {:.0}%, the best meshes {} times as far away as in the original",
        100.0 * chosen.character,
        chosen.times
    ));
    let mut cameras = app.query_filtered::<(&Camera, &Projection), With<Camera3d>>();
    let full = (cameras.iter(app))
        .filter(|(camera, _)| shows_the_scene(camera))
        .find_map(|(camera, projection)| full_distance(camera, projection, &chosen));
    if let Some(full) = full {
        out.push(format!(
            "full meshes up to {full:.1} m, lod1 up to {:.1}, lod2 up to {:.1}, lod3 up to {:.1}",
            2.0 * full,
            4.0 * full,
            8.0 * full
        ));
    }
    Ok(out.join("\n"))
}

/// Seconds that the last frames took.
#[derive(Resource, Default)]
struct Frames(VecDeque<f32>);

pub struct EnginePlugin;

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        measure(app);
        app.insert_resource(Pace {
            speed: 1.0,
            until: None,
        })
        .init_resource::<Frames>()
        .add_systems(First, (count, stop).after(TimeSystems))
        .add_systems(Update, hurry);
    }
}

fn count(time: Res<Time<Real>>, mut frames: ResMut<Frames>) {
    if frames.0.len() >= FRAMES {
        frames.0.pop_front();
    }
    frames.0.push_back(time.delta_secs());
}

/// Ends a step.
fn stop(mut pace: ResMut<Pace>, mut time: ResMut<Time<Virtual>>) {
    if pace.until.is_some_and(|until| time.elapsed() >= until) {
        pace.until = None;
        time.pause();
    }
}

fn hurry(pace: Res<Pace>, mut time: ResMut<Time<Virtual>>) {
    if time.relative_speed() != pace.speed {
        time.set_relative_speed(pace.speed);
    }
}

fn perf(app: &mut World, words: &[&str]) -> Answer {
    let mut frames = app.resource_mut::<Frames>();
    if words == ["reset"] {
        frames.0.clear();
        return Ok("counts from now on".to_owned());
    }
    let mut sorted: Vec<f32> = frames.0.iter().map(|s| s * 1000.0).collect();
    if sorted.is_empty() {
        return Err("no frame has been counted yet".to_owned());
    }
    sorted.sort_by(f32::total_cmp);
    let average = sorted.iter().sum::<f32>() / sorted.len() as f32;
    let at = |part: f32| sorted[((sorted.len() - 1) as f32 * part) as usize];
    let mut out = vec![
        format!(
            "{} frames: {average:.2} ms on average, {:.0} per second",
            sorted.len(),
            1000.0 / average.max(1e-3)
        ),
        format!(
            "half of them took up to {:.2} ms, 99 of 100 up to {:.2} ms, the worst {:.2} ms",
            at(0.5),
            at(0.99),
            at(1.0)
        ),
    ];
    if let Some(adapter) = app.get_resource::<RenderAdapterInfo>() {
        out.push(format!(
            "drawn by {} with {:?}",
            adapter.name, adapter.backend
        ));
    }
    let time = app.resource::<Time<Virtual>>();
    let state = if time.is_paused() { ", paused" } else { "" };
    let (speed, seconds) = (time.relative_speed(), time.elapsed_secs());
    out.push(format!(
        "the game has run for {seconds:.1} s, speed {speed}{state}"
    ));
    Ok(out.join("\n"))
}

/// The frames per second and the milliseconds of a frame, over the last half
/// of a second.
pub fn rate(app: &World) -> Option<String> {
    const SPAN: f32 = 0.5;
    let frames = &app.get_resource::<Frames>()?.0;
    let (mut count, mut sum) = (0_u32, 0.0);
    for seconds in frames.iter().rev() {
        (count, sum) = (count + 1, sum + seconds);
        if sum >= SPAN {
            break;
        }
    }
    let one = (sum > 0.0).then_some(sum / count as f32)?;
    Some(format!("{:.0} fps, {:.1} ms", 1.0 / one, one * 1000.0))
}

fn toggle_fps(app: &mut World, _: &[&str]) -> Answer {
    let mut overlays = app.resource_mut::<Overlays>();
    if overlays.0.remove("fps") {
        return Ok("hidden".to_owned());
    }
    overlays.0.insert("fps");
    Ok(rate(app).unwrap_or_default())
}

fn how_many<F: bevy::ecs::query::QueryFilter>(app: &mut World) -> usize {
    app.query_filtered::<(), F>().iter(app).count()
}

fn entities(app: &mut World, _: &[&str]) -> Answer {
    let seen = |app: &mut World| {
        let mut all = app.query_filtered::<&ViewVisibility, With<Mesh3d>>();
        all.iter(app).filter(|v| v.get()).count()
    };
    let lines = [
        ("all", app.entities().count_spawned() as usize),
        ("meshes", how_many::<With<Mesh3d>>(app)),
        ("  that a camera or a light sees", seen(app)),
        ("flat meshes", how_many::<With<Mesh2d>>(app)),
        ("point lights", how_many::<With<PointLight>>(app)),
        ("suns", how_many::<With<DirectionalLight>>(app)),
        ("cameras", how_many::<With<Camera>>(app)),
        ("solid things", how_many::<With<Known>>(app)),
        ("walkers", how_many::<With<Walker>>(app)),
        ("sources of particles", how_many::<With<Emitter>>(app)),
        ("things that sound", how_many::<With<Hum>>(app)),
    ];
    let lines = lines.map(|(what, count)| format!("{count:>8} {what}"));
    Ok(lines.join("\n"))
}

/// The bytes of a picture with all its levels.
fn weight(image: &Image) -> f64 {
    let about = &image.texture_descriptor;
    let (wide, high) = about.format.block_dimensions();
    let block = about.format.block_copy_size(None).unwrap_or(4);
    let levels = (0..about.mip_level_count).map(|level| {
        let size = |full: u32, block: u32| (full >> level).max(1).div_ceil(block);
        f64::from(size(about.size.width, wide)) * f64::from(size(about.size.height, high))
    });
    let blocks: f64 = levels.sum();
    blocks * f64::from(block) * f64::from(about.size.depth_or_array_layers)
}

fn assets(app: &mut World, words: &[&str]) -> Answer {
    let images = need::<Assets<Image>>(app, "nothing is drawn here")?;
    let total: f64 = images.iter().map(|(_, image)| weight(image)).sum();
    if words == ["images"] {
        let mut all: Vec<(f64, String)> = (images.iter())
            .map(|(_, image)| {
                let about = &image.texture_descriptor;
                let (size, format) = (about.size, about.format);
                let text = format!("{}x{} {format:?}", size.width, size.height);
                (weight(image) / MB, text)
            })
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Many are alike.
        let mut kinds: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
        for (weight, text) in &all {
            let kind = kinds.entry(text).or_default();
            (kind.0, kind.1) = (kind.0 + 1, kind.1 + weight);
        }
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        let lines = kinds.into_iter();
        let lines = lines.map(|(kind, (count, sum))| format!("{sum:>8.1} MB {count:>5} x {kind}"));
        return Ok(cut(lines.collect(), 40));
    }
    let mut out = vec![format!(
        "{:>8} pictures, {:.0} MB",
        images.len(),
        total / MB
    )];
    let meshes = need::<Assets<Mesh>>(app, "nothing is drawn here")?;
    let (mut points, mut triangles, mut gone) = (0, 0, 0);
    for (_, mesh) in meshes.iter() {
        // Some are only in the memory of the graphics card.
        match (
            mesh.try_attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.try_indices(),
        ) {
            (Ok(positions), Ok(indices)) => {
                points += positions.len();
                triangles += indices.len() / 3;
            }
            _ => gone += 1,
        }
    }
    out.push(format!(
        "{:>8} meshes, {points} vertices, {triangles} triangles; {gone} cannot be counted",
        meshes.len()
    ));
    if let Some(materials) = app.get_resource::<Assets<StandardMaterial>>() {
        out.push(format!("{:>8} materials", materials.len()));
    }
    if let Some(library) = app.get_resource::<Library>() {
        let missing = library.missing.len();
        out.push(format!(
            "{missing:>8} replaced by a placeholder, see `missing`"
        ));
    }
    Ok(out.join("\n"))
}

pub fn place(at: Vec3) -> String {
    let [x, y, z] = from_bevy(at);
    format!("{x:.2} {y:.2} {z:.2}")
}

fn cameras(app: &mut World, _: &[&str]) -> Answer {
    let mut all = app.query::<(&Camera, &GlobalTransform, Has<Camera3d>)>();
    let mut lines: Vec<(isize, String)> = (all.iter(app))
        .map(|(camera, transform, solid)| {
            let kind = if solid { "3D" } else { "2D" };
            let state = if camera.is_active { "" } else { ", off" };
            let ahead = transform.forward();
            let (at, way) = (place(transform.translation()), place(*ahead));
            let text = format!(
                "order {:>2}, {kind}, at {at}, looks {way}{state}",
                camera.order
            );
            (camera.order, text)
        })
        .collect();
    lines.sort();
    let mut out: Vec<String> = lines.into_iter().map(|(_, text)| text).collect();
    let mut windows = app.query_filtered::<&Window, With<PrimaryWindow>>();
    if let Ok(window) = windows.single(app) {
        let size = window.physical_size();
        let mode = window.present_mode;
        out.push(format!("window {}x{}, {mode:?}", size.x, size.y));
    }
    out.push("places are in the axes of the game: east, north, up".to_owned());
    Ok(out.join("\n"))
}

fn pause(app: &mut World, _: &[&str]) -> Answer {
    app.resource_mut::<Pace>().until = None;
    app.resource_mut::<Time<Virtual>>().pause();
    Ok("paused; `step` lets a moment pass".to_owned())
}

fn resume(app: &mut World, _: &[&str]) -> Answer {
    app.resource_mut::<Pace>().until = None;
    app.resource_mut::<Time<Virtual>>().unpause();
    Ok("goes on".to_owned())
}

fn step(app: &mut World, words: &[&str]) -> Answer {
    let seconds: f32 = words.first().map_or(Ok(1.0 / 60.0), |w| number(w))?;
    let seconds = Duration::try_from_secs_f32(seconds).map_err(|e| e.to_string())?;
    let mut time = app.resource_mut::<Time<Virtual>>();
    let until = time.elapsed() + seconds;
    time.unpause();
    app.resource_mut::<Pace>().until = Some(until);
    Ok(String::new())
}

fn speed(app: &mut World, words: &[&str]) -> Answer {
    let mut pace = app.resource_mut::<Pace>();
    if let Some(word) = words.first() {
        let speed: f32 = number(word)?;
        if !(0.01..=50.0).contains(&speed) {
            return Err("from 0.01 to 50".to_owned());
        }
        pace.speed = speed;
    }
    Ok(format!("{} times the usual speed", pace.speed))
}

fn set(app: &mut World, words: &[&str]) -> Answer {
    let settings = app.get_resource_mut::<Settings>();
    let mut settings = settings.ok_or("there are no options here")?;
    let shown = |settings: &Settings, wanted: &str| {
        let all = settings.all().filter(|(name, _)| name.contains(wanted));
        let lines: Vec<String> = all
            .map(|(name, value)| format!("{name} = {value}"))
            .collect();
        lines.join("\n")
    };
    match words {
        [] => Ok(shown(&settings, "")),
        [name] => Ok(shown(&settings, name)),
        [name, value, ..] => {
            let value = number(value)?;
            settings.set_by_name(name, value)?;
            Ok(shown(&settings, name))
        }
    }
}

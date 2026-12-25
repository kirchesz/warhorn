//! Walkers in the real scenes, without a window.

use std::sync::OnceLock;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use warhorn_data::Resources;
use warhorn_formats::brf::{Body, BodyPart};
use warhorn_mission::props::{self, Campaign, PropPart, PropsPlugin};
use warhorn_mission::solid;
use warhorn_mission::walker::{Build, Intent, Limits, Solid, Walker, WalkerPlugin};
use warhorn_mission::{Catalog, LoadedScene};
use warhorn_render::to_bevy_vec;
use warhorn_script::Random;
use warhorn_vfs::GameDir;

const TICK: f64 = 1.0 / 60.0;
const CHEST: Vec3 = Vec3::new(0.0, 1.0, 0.0);

struct Game {
    dir: GameDir,
    data: Resources,
    catalog: Catalog,
}

fn game() -> &'static Game {
    static GAME: OnceLock<Game> = OnceLock::new();
    GAME.get_or_init(|| {
        let dir = GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&dir, "Native").unwrap();
        Game {
            data: Resources::load(&dir, "Native").unwrap(),
            catalog: Catalog::new(module, warhorn_data::noise(&dir).unwrap()),
            dir,
        }
    })
}

/// How often a chest went through something, and where.
#[derive(Resource, Default)]
struct Crossings(Vec<Vec3>);

#[derive(Component)]
struct Chest(Vec3);

/// Checks with a ray, independently of how walkers move.
fn watch(solid: Solid, mut crossings: ResMut<Crossings>, mut chests: Query<(&Walker, &mut Chest)>) {
    for (walker, mut chest) in &mut chests {
        let now = walker.feet + CHEST;
        // Longer jumps are walkers that were put back to the start.
        if chest.0.distance(now) < 2.0 && solid.blocked(chest.0, now) {
            crossings.0.push(now);
        }
        chest.0 = now;
    }
}

fn open(name: &str) -> (App, LoadedScene) {
    let game = game();
    let loaded = game.catalog.load(&game.dir, name).unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, WalkerPlugin, PropsPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            TICK,
        )))
        .init_resource::<Crossings>()
        .insert_resource(loaded.limits())
        .add_systems(Update, watch);
    app.finish();
    app.cleanup();
    let mut commands = app.world_mut().commands();
    solid::spawn(&mut commands, &game.catalog, &game.data, &loaded);
    app.world_mut().flush();
    (0..3).for_each(|_| app.update());
    (app, loaded)
}

fn put(app: &mut App, build: Build, feet: Vec3) -> Entity {
    let chest = Chest(feet + CHEST);
    app.world_mut()
        .spawn((Walker::new(build, feet, 0.0), chest))
        .id()
}

/// Runs the jobs on a few threads and returns what they found, in order.
fn each<T: Send>(names: &[String], job: impl Fn(&str) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    game();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(name) = names.get(index) else { break };
                    let result = job(name);
                    results.lock().unwrap().push((index, result));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

fn names(prefix: &str, suffix: &str, count: usize) -> Vec<String> {
    (1..=count)
        .map(|i| format!("{prefix}_{i}_{suffix}"))
        .collect()
}

/// The AI meshes say where people can walk. Goes from faces to their
/// neighbors and returns how many of the ways work.
fn follow_ai_mesh(name: &str, ways: usize) -> (usize, usize, Vec<String>) {
    let (mut app, loaded) = open(name);
    let Some(mesh) = &loaded.scene.ai_mesh else {
        return (0, 0, Vec::new());
    };
    let centers: Vec<Vec3> = (mesh.faces.iter())
        .map(|face| {
            let sum: Vec3 = (face.vertices.iter())
                .map(|&v| to_bevy_vec(mesh.vertices[v as usize]))
                .sum();
            sum / face.vertices.len() as f32
        })
        .collect();
    let mut sides = std::collections::HashMap::new();
    let mut pairs = Vec::new();
    for (index, face) in mesh.faces.iter().enumerate() {
        for (i, &from) in face.vertices.iter().enumerate() {
            let to = face.vertices[(i + 1) % face.vertices.len()];
            let side = (from.min(to), from.max(to));
            let middle = [from, to].map(|v| to_bevy_vec(mesh.vertices[v as usize]));
            if let Some(other) = sides.insert(side, index) {
                pairs.push((other, (middle[0] + middle[1]) / 2.0, index));
            }
        }
    }
    let mut random = Random::new(1);
    let chosen: Vec<_> = (0..ways.min(pairs.len()))
        .map(|_| pairs[random.range(0, pairs.len() as i64) as usize])
        .collect();
    let walkers: Vec<Entity> = (chosen.iter())
        .map(|(from, ..)| put(&mut app, Build::HUMAN, centers[*from] + Vec3::Y * 0.1))
        .collect();
    let mut stage = vec![0; walkers.len()];
    for _ in 0..(12.0 / TICK) as usize {
        app.update();
        for ((entity, (_, middle, to)), stage) in walkers.iter().zip(&chosen).zip(&mut stage) {
            let mut walker = app.world_mut().get_mut::<Walker>(*entity).unwrap();
            let goals = [*middle, centers[*to]];
            let Some(goal) = goals.get(*stage) else {
                walker.active = false;
                continue;
            };
            let way = (*goal - walker.feet).with_y(0.0);
            if way.length() < 0.3 && (goal.y - walker.feet.y).abs() < 1.5 {
                *stage += 1;
            }
            app.world_mut().get_mut::<Intent>(*entity).unwrap().velocity =
                way.normalize_or_zero() * 3.0;
        }
    }
    let lost = (walkers.iter().zip(&chosen).zip(&stage))
        .filter(|(_, stage)| **stage < 2)
        .map(|((entity, (from, middle, to)), stage)| {
            let feet = app.world().get::<Walker>(*entity).unwrap().feet;
            format!(
                "{name}: {} -> {middle} -> {}: at {feet}, stage {stage}",
                centers[*from], centers[*to]
            )
        })
        .collect::<Vec<_>>();
    (chosen.len() - lost.len(), chosen.len(), lost)
}

#[test]
#[ignore = "needs the game"]
fn people_can_go_where_the_ai_mesh_says() {
    let mut scenes = names("town", "center", 22);
    scenes.extend(names("town", "tavern", 22));
    scenes.extend(names("town", "castle", 22));
    let results = each(&scenes, |name| follow_ai_mesh(name, 150));
    let (mut done, mut all) = (0, 0);
    for (name, (good, total, lost)) in scenes.iter().zip(&results) {
        (done, all) = (done + good, all + total);
        if good * 100 < total * 95 {
            println!("{name}: {good} of {total}");
            lost.iter().take(4).for_each(|l| println!("    {l}"));
        }
    }
    // Some ways lead through furniture or up cliffs: the meshes were drawn
    // roughly, and those of a few towns were never edited.
    assert!(all > 4500, "{all}");
    assert!(done * 100 > all * 95, "{done} of {all} ways work");
}

/// Walks at random from every entry point.
fn wander(name: &str, seconds: f64) -> (usize, usize, usize, Vec<Vec3>) {
    let (mut app, loaded) = open(name);
    let mut random = Random::new(7);
    let starts: Vec<Vec3> = (loaded.entry_points().iter())
        .map(|(_, t)| t.translation)
        .collect();
    let walkers: Vec<Entity> = (starts.iter().enumerate())
        .map(|(i, start)| {
            let build = if i % 4 == 3 && loaded.outdoors.is_some() {
                Build::HORSE
            } else {
                Build::HUMAN
            };
            put(&mut app, build, *start - Vec3::Y * 1.6)
        })
        .collect();
    let bottom = app.world().resource::<Limits>().bottom;
    let (mut below, mut fallen) = (0, 0);
    for tick in 0..(seconds / TICK) as usize {
        if tick % 45 == 0 {
            for entity in &walkers {
                let mut intent = app.world_mut().get_mut::<Intent>(*entity).unwrap();
                let turn = (random.unit() - 0.5) * 2.5;
                intent.yaw += turn;
                intent.velocity = Quat::from_rotation_y(intent.yaw) * Vec3::NEG_Z * 4.2;
                intent.jump = random.unit() < 0.2;
            }
        }
        app.update();
        for entity in &walkers {
            let feet = app.world().get::<Walker>(*entity).unwrap().feet;
            fallen += usize::from(feet.y < bottom + 0.5);
            let ground = loaded.outdoors.as_ref().map(|o| &o.ground);
            let ground = ground.and_then(|g| g.height_at(feet.x, -feet.z));
            below += usize::from(ground.is_some_and(|g| feet.y < g - 0.3));
        }
    }
    let crossings = std::mem::take(&mut app.world_mut().resource_mut::<Crossings>().0);
    (walkers.len(), below, fallen, crossings)
}

#[test]
#[ignore = "needs the game"]
fn nobody_goes_through_walls_or_the_ground() {
    let mut scenes = names("town", "center", 22);
    scenes.extend(names("castle", "exterior", 4));
    scenes.extend(
        names("village", "", 4)
            .iter()
            .map(|n| n.trim_end_matches('_').to_owned()),
    );
    scenes.extend(names("town", "tavern", 22));
    let results = each(&scenes, |name| wander(name, 15.0));
    let mut total = [0; 4];
    for (name, (walkers, below, fallen, crossings)) in scenes.iter().zip(&results) {
        let here = [*walkers, *below, *fallen, crossings.len()];
        total = std::array::from_fn(|i| total[i] + here[i]);
        if here[1..] != [0; 3] {
            println!(
                "{name}: {here:?} {:?}",
                crossings.iter().take(3).collect::<Vec<_>>()
            );
        }
    }
    let [walkers, bad @ ..] = total;
    assert!(walkers > 900, "{walkers}");
    assert_eq!(bad, [0; 3], "below the ground, fallen out, through walls");
}

/// The sloping part of a ladder or of stairs.
struct Ramp {
    /// Horizontal direction in which it goes up.
    up: Vec3,
    /// The middle of its lower and its upper edge.
    ends: [Vec3; 2],
}

/// Finds the largest slope of a body.
fn ramp(body: &Body, transform: Transform) -> Option<Ramp> {
    let mut slopes: Vec<(Vec3, f32, Vec<Vec3>)> = Vec::new();
    for part in &body.parts {
        let polygons: Vec<Vec<[f32; 3]>> = match part {
            BodyPart::Manifold { positions, faces } => (faces.iter())
                .map(|f| f.indices.iter().map(|&i| positions[i as usize]).collect())
                .collect(),
            BodyPart::Face { positions, .. } => vec![positions.clone()],
            _ => Vec::new(),
        };
        for polygon in polygons {
            let points: Vec<Vec3> = (polygon.iter())
                .map(|p| transform.transform_point(to_bevy_vec(*p)))
                .collect();
            let area: Vec3 = (1..points.len().saturating_sub(1))
                .map(|i| (points[i] - points[0]).cross(points[i + 1] - points[0]) / 2.0)
                .sum();
            let normal = area.normalize_or_zero() * area.y.signum();
            if !(0.05..0.97).contains(&normal.y) {
                continue;
            }
            match slopes.iter_mut().find(|s| s.0.dot(normal) > 0.98) {
                Some(slope) => {
                    slope.1 += area.length();
                    slope.2.extend(points);
                }
                None => slopes.push((normal, area.length(), points)),
            }
        }
    }
    let (normal, _, points) = slopes.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let height = |end: fn(f32, f32) -> f32, from| points.iter().map(|p| p.y).fold(from, end);
    let edge = |y: f32| {
        let near: Vec<Vec3> = (points.iter().copied())
            .filter(|p| (p.y - y).abs() < 0.2)
            .collect();
        near.iter().sum::<Vec3>() / near.len() as f32
    };
    Some(Ramp {
        up: -normal.with_y(0.0).normalize_or_zero(),
        ends: [height(f32::min, f32::MAX), height(f32::max, f32::MIN)].map(edge),
    })
}

/// Lets someone go up every ladder and all stairs. Returns what happened to
/// each: the prop, how high it is and how high they got.
fn climb(name: &str) -> Vec<(String, f32, f32)> {
    const LADDER: i64 = 11;
    let (mut app, loaded) = open(name);
    let game = game();
    let props = &game.catalog.module.scene_props;
    let mut climbers = Vec::new();
    for object in loaded.scene.objects.iter().filter(|o| o.kind == 0) {
        let prop = props
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(&object.name));
        let Some(prop) = prop.filter(|p| p.flags & 0xff == LADDER) else {
            continue;
        };
        let transform = warhorn_mission::object_transform(object);
        let Some(ramp) = game.data.body(&prop.body).and_then(|b| ramp(b, transform)) else {
            continue;
        };
        // The lower end is often buried or next to a wall: start on the ramp,
        // where it has left the ground.
        let [low, high] = ramp.ends;
        let ground = loaded.outdoors.as_ref().map(|o| &o.ground);
        let depth = |p: Vec3| ground.and_then(|g| g.height_at(p.x, -p.z)).map(|g| g - p.y);
        let foot = (3..=20)
            .map(|i| low.lerp(high, i as f32 / 20.0))
            .find(|p| depth(*p).is_none_or(|d| d < 0.0));
        let Some(foot) = foot.filter(|f| high.y - f.y > 1.0) else {
            continue;
        };
        let start = foot + Vec3::Y * 0.3;
        let entity = put(&mut app, Build::HUMAN, start);
        *app.world_mut().get_mut::<Intent>(entity).unwrap() = Intent {
            velocity: ramp.up * 3.0,
            yaw: (-ramp.up.x).atan2(-ramp.up.z),
            jump: false,
        };
        climbers.push((object.name.clone(), entity, foot.y, high.y, f32::MIN));
    }
    for _ in 0..(12.0 / TICK) as usize {
        app.update();
        for (_, entity, _, _, top) in &mut climbers {
            *top = top.max(app.world().get::<Walker>(*entity).unwrap().feet.y);
        }
    }
    (climbers.into_iter())
        .map(|(prop, _, foot, high, top)| (prop, high - foot, top - foot))
        .collect()
}
#[test]
#[ignore = "needs the game"]
fn ladders_and_stairs_lead_up() {
    let mut scenes = names("castle", "exterior", 48);
    scenes.extend(names("town", "center", 22));
    let game = game();
    scenes.retain(|name| {
        let file = format!("Modules/Native/SceneObj/scn_{name}.sco");
        game.dir.root().join(file).is_file()
    });
    let results = each(&scenes, climb);
    let mut kinds = std::collections::BTreeMap::new();
    for (prop, height, climbed) in results.iter().flatten() {
        let kind: &mut (usize, usize) = kinds.entry(prop).or_default();
        kind.1 += 1;
        // The upper end may be that of the railing, or there is a landing
        // where the way turns.
        kind.0 += usize::from(*climbed > height * 0.55);
    }
    let all: usize = kinds.values().map(|k| k.1).sum();
    let climbed: usize = kinds.values().map(|k| k.0).sum();
    // The others are decoration: battlements, houses or the ground lie on them.
    assert!(
        all > 300 && climbed * 100 > all * 80,
        "{climbed} of {all}: {kinds:#?}"
    );
    assert!(kinds.values().all(|k| k.0 > 0), "{kinds:#?}");
}
#[test]
#[ignore = "needs the game"]
fn a_winch_raises_the_gate() {
    let (mut app, loaded) = open("castle_1_exterior");
    let game = game();
    let mut campaign = Campaign::new(game.catalog.module.clone(), false);
    props::enter(&mut campaign, &game.catalog, &loaded, false);
    let kinds = &game.catalog.module.scene_props;
    let kind = |index: usize| {
        let prop = &campaign.0.host.stage.props[index];
        usize::try_from(prop.kind).ok().map(|k| &kinds[k])
    };
    let count = campaign.0.host.stage.props.len();
    let winch = (0..count)
        .find(|i| kind(*i).is_some_and(props::usable))
        .unwrap();
    app.insert_resource(campaign);
    app.update();

    let places = |app: &mut App| -> Vec<(usize, Vec3)> {
        let mut query = app.world_mut().query::<(&PropPart, &Transform)>();
        let mut parts: Vec<_> = (query.iter(app.world()))
            .map(|(part, transform)| (part.prop, transform.translation))
            .collect();
        parts.sort_by_key(|(prop, _)| *prop);
        parts
    };

    let before = places(&mut app);
    let mut campaign = app.world_mut().resource_mut::<Campaign>();
    let player = campaign.join(0, props::standing(Vec3::ZERO, 0.0), true);
    assert!(props::use_prop(&mut campaign, &game.catalog, winch, player));
    let raised = |app: &mut App| {
        let now = places(app);
        (before.iter().zip(&now))
            .map(|(a, b)| b.1.y - a.1.y)
            .fold(0.0, f32::max)
    };
    // It takes its time.
    (0..60).for_each(|_| app.update());
    let halfway = raised(&mut app);
    (0..240).for_each(|_| app.update());
    let done = raised(&mut app);
    assert!((0.1..2.0).contains(&halfway), "{halfway}");
    assert!(done > 3.0, "{done}");
}

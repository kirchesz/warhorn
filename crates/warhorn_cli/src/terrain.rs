//! `terrain` and `check terrain`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use warhorn_data::module_scenes;
use warhorn_formats::sco::Scene;
use warhorn_formats::text::SceneDef;
use warhorn_terrain::{Ground, Noise, Relief, TerrainCode, generate};
use warhorn_vfs::GameDir;

use crate::Outcome;

/// How far a height may be off, in meters.
const TOLERANCE: f32 = 0.05;
/// The editor lifts AI meshes off the ground by one of these amounts.
const LIFTS: [f32; 3] = [0.0, 0.25, 0.4];
/// A scene matches if this share of its reference points does. The rest are
/// points that somebody moved, or terrain changed after the mesh was made.
const MATCH: f32 = 0.8;

fn describe(relief: &Relief) {
    let [nx, ny] = relief.vertices;
    let lowest = relief.heights.iter().copied().fold(f32::MAX, f32::min);
    let highest = relief.heights.iter().copied().fold(f32::MIN, f32::max);
    let mean = relief.heights.iter().sum::<f32>() / relief.heights.len() as f32;
    let share = |test: &dyn Fn(&warhorn_terrain::Cover) -> bool| {
        100.0 * relief.cover.iter().filter(|c| test(c)).count() as f32 / relief.cover.len() as f32
    };
    println!("  grid {nx} x {ny} vertices, step {} m", relief.cell);
    println!("  heights {lowest:.2} to {highest:.2} m, mean {mean:.2} m");
    println!(
        "  bare rock {:.1}%, river bed {:.1}%, river: {}",
        share(&|c| c.earth + c.green < 0.5),
        share(&|c| c.riverbed > 0.0),
        if relief.has_river { "yes" } else { "no" }
    );
}

/// `name` is a terrain code or the name of a scene.
pub fn show(game: &GameDir, module: &str, name: &str) -> Outcome {
    let noise = warhorn_data::noise(game)?;
    let (code, text) = match TerrainCode::parse(name) {
        Some(code) => (code, name.to_owned()),
        None => {
            let (_, scenes) = module_scenes(game, module)?;
            let wanted = name.trim_start_matches("scn_");
            let Some(scene) = (scenes.iter())
                .find(|s| s.id.trim_start_matches("scn_").eq_ignore_ascii_case(wanted))
            else {
                eprintln!("error: {name:?} is neither a terrain code nor a scene of {module}");
                return Ok(false);
            };
            let Some(code) = TerrainCode::parse(&scene.terrain_code) else {
                eprintln!("error: {} has no terrain", scene.id);
                return Ok(false);
            };
            (code, scene.terrain_code.clone())
        }
    };
    println!("{text}");
    println!(
        "  region {:?}, {} x {} m, seeds {:#x} {:#x} {:#x}",
        code.region,
        code.size[0],
        code.size[1],
        code.terrain_seed,
        code.river_seed,
        code.flora_seed
    );
    println!(
        "  hill height {}, ruggedness {}, valley {}, vegetation {}, river {}, deep water {}",
        code.hill_height,
        code.ruggedness,
        code.valley,
        code.vegetation,
        code.place_river,
        code.deep_water
    );
    describe(&generate(&code, &noise));
    Ok(true)
}

struct Comparison {
    id: String,
    river: bool,
    edits_fit: bool,
    points: usize,
    within: usize,
    median: f32,
}

/// Vertices of an AI mesh were placed on the ground by the original, so they
/// tell how high it was.
fn compare(game: &GameDir, module: &str, scene: &SceneDef, noise: &Noise) -> Option<Comparison> {
    let code = TerrainCode::parse(&scene.terrain_code)?;
    let path = Path::new("Modules")
        .join(module)
        .join("SceneObj")
        .join(format!("{}.sco", scene.id));
    let file = Scene::parse(&game.read(&path).ok()?).ok()?;
    let mesh = file.ai_mesh?;
    let relief = generate(&code, noise);
    let (ground, edits_fit) = Ground::new(&relief, file.terrain.as_ref());
    let on_grid = |v: f32| (v / ground.cell - (v / ground.cell).round()).abs() < 1e-3;
    let differences: Vec<f32> = (mesh.vertices.iter())
        .filter(|v| on_grid(v[0]) && on_grid(v[1]))
        .filter_map(|v| Some(v[2] - ground.height_at(v[0], v[1])?))
        .collect();
    if differences.len() < 50 {
        return None;
    }
    let within = |lift: f32| {
        let close = |d: &&f32| (**d - lift).abs() <= TOLERANCE;
        differences.iter().filter(close).count()
    };
    let lift = (LIFTS.into_iter()).max_by_key(|&lift| within(lift))?;
    let mut errors: Vec<f32> = differences.iter().map(|d| (d - lift).abs()).collect();
    errors.sort_by(f32::total_cmp);
    Some(Comparison {
        id: scene.id.clone(),
        river: code.place_river,
        edits_fit,
        points: errors.len(),
        within: errors.partition_point(|e| *e <= TOLERANCE),
        median: errors[errors.len() / 2],
    })
}

pub fn check(game: &GameDir, module: &str, all: bool) -> Outcome {
    let noise = warhorn_data::noise(game)?;
    let (module, scenes) = module_scenes(game, module)?;
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut results: Vec<Comparison> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    while let Some(scene) = scenes.get(next.fetch_add(1, Ordering::Relaxed)) {
                        found.extend(compare(game, &module, scene, &noise));
                    }
                    found
                })
            })
            .collect();
        (workers.into_iter())
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    let share = |c: &Comparison| c.within as f32 / c.points as f32;
    results.sort_by(|a, b| share(a).total_cmp(&share(b)).then(a.id.cmp(&b.id)));

    let matching = |c: &&Comparison| share(c) >= MATCH;
    for (title, river) in [("without a river", false), ("with a river", true)] {
        let group = || results.iter().filter(|c| c.river == river && c.edits_fit);
        println!(
            "Scenes {title}: {} of {} match the AI mesh within {} cm",
            group().filter(matching).count(),
            group().count(),
            TOLERANCE * 100.0
        );
    }
    let unfit = results.iter().filter(|c| !c.edits_fit).count();
    println!("Scenes whose stored grid has another size, not counted: {unfit}");
    println!("\nshare  points  median error, m");
    for c in results.iter().filter(|c| all || !matching(c)) {
        println!(
            "{:>4.0}%  {:>6}  {:>6.3}  {}{}{}",
            share(c) * 100.0,
            c.points,
            c.median,
            c.id,
            if c.river { "  river" } else { "" },
            if c.edits_fit { "" } else { "  other grid" }
        );
    }
    Ok(!results.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the game"]
    fn heights_match_the_original() {
        let game = GameDir::discover(None).unwrap();
        let noise = warhorn_data::noise(&game).unwrap();
        let (module, scenes) = module_scenes(&game, "Native").unwrap();
        // Steppe with a failed river, snow, desert, forest, plains with a river.
        for id in [
            "scn_lair_steppe_bandits",
            "scn_lair_taiga_bandits",
            "scn_castle_43_exterior",
            "scn_lair_forest_bandits",
            "scn_village_26",
        ] {
            let scene = scenes.iter().find(|s| s.id == id).unwrap();
            let result = compare(&game, &module, scene, &noise).unwrap();
            let share = result.within as f32 / result.points as f32;
            assert!(share > 0.97, "{id}: {share}");
        }
    }
}

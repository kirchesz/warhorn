use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use warhorn_formats::brf::Brf;
use warhorn_formats::dds::Dds;
use warhorn_formats::sco::Scene;
use warhorn_vfs::{GameDir, extension};

use crate::Outcome;

/// What was learned from one file or, after merging, from many.
#[derive(Default)]
struct Report {
    /// Files read and files failed, by format.
    files: BTreeMap<&'static str, (usize, usize)>,
    /// How often something occurs, by format and description.
    counts: BTreeMap<(&'static str, String), usize>,
    failures: Vec<(PathBuf, String)>,
    problems: Vec<(PathBuf, String)>,
}

impl Report {
    fn count(&mut self, format: &'static str, what: impl Into<String>, amount: usize) {
        *self.counts.entry((format, what.into())).or_default() += amount;
    }

    fn merge(&mut self, other: Self) {
        for (format, (read, failed)) in other.files {
            let total = self.files.entry(format).or_default();
            total.0 += read;
            total.1 += failed;
        }
        for (key, amount) in other.counts {
            *self.counts.entry(key).or_default() += amount;
        }
        self.failures.extend(other.failures);
        self.problems.extend(other.problems);
    }
}

pub fn resources(game: &GameDir, show_problems: bool) -> Outcome {
    let files: Vec<PathBuf> = (game.files()?.into_iter())
        .filter(|f| format_of(f).is_some())
        .collect();
    let mut report = check_all(game, &files);
    report.failures.sort();
    report.problems.sort();

    for (format, (read, failed)) in &report.files {
        println!("{format}: {read}/{} files read to the end", read + failed);
        for ((_, what), amount) in report.counts.iter().filter(|((f, _), _)| f == format) {
            println!("  {what:<24} {amount:>7}");
        }
    }
    if !report.problems.is_empty() {
        println!("\n{} oddities in the data", report.problems.len());
        if show_problems {
            for (path, problem) in &report.problems {
                println!("  {}: {problem}", path.display());
            }
        } else {
            println!("  use --problems to list them");
        }
    }
    if report.failures.is_empty() {
        println!("\nAll files were read.");
    } else {
        println!("\n{} files could not be read:", report.failures.len());
        for (path, error) in &report.failures {
            println!("  {}: {error}", path.display());
        }
    }
    Ok(report.failures.is_empty())
}

fn check_all(game: &GameDir, files: &[PathBuf]) -> Report {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let mut total = Report::default();
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut report = Report::default();
                    while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        check_file(game, file, &mut report);
                    }
                    report
                })
            })
            .collect();
        for worker in workers {
            total.merge(worker.join().expect("a checking thread panicked"));
        }
    });
    total
}

fn format_of(path: &Path) -> Option<&'static str> {
    match extension(path).as_str() {
        "brf" => Some("BRF"),
        "sco" => Some("SCO"),
        "dds" => Some("DDS"),
        _ => None,
    }
}

fn check_file(game: &GameDir, path: &Path, report: &mut Report) {
    let Some(format) = format_of(path) else {
        return;
    };
    let result = game.read(path).map_err(|e| e.to_string()).and_then(|data| {
        let problems = match format {
            "BRF" => Brf::parse(&data).map(|brf| check_brf(&brf, report)),
            "SCO" => Scene::parse(&data).map(|scene| check_scene(&scene, report)),
            _ => Dds::parse(&data).map(|dds| {
                report.count("DDS", format!("{:?}", dds.format), 1);
                Vec::new()
            }),
        };
        problems.map_err(|e| e.to_string())
    });
    let files = report.files.entry(format).or_default();
    match result {
        Ok(problems) => {
            files.0 += 1;
            let problems = problems.into_iter().map(|p| (path.to_owned(), p));
            report.problems.extend(problems);
        }
        Err(error) => {
            files.1 += 1;
            report.failures.push((path.to_owned(), error));
        }
    }
}

fn check_brf(brf: &Brf, report: &mut Report) -> Vec<String> {
    for (what, amount) in [
        ("textures", brf.textures.len()),
        ("shaders", brf.shaders.len()),
        ("materials", brf.materials.len()),
        ("meshes", brf.meshes.len()),
        ("bodies", brf.bodies.len()),
        ("skeletons", brf.skeletons.len()),
        ("animations", brf.animations.len()),
    ] {
        report.count("BRF", what, amount);
    }
    brf.problems()
}

fn check_scene(scene: &Scene, report: &mut Report) -> Vec<String> {
    report.count("SCO", format!("version {}", scene.version), 1);
    report.count("SCO", "objects", scene.objects.len());
    report.count("SCO", "with AI mesh", usize::from(scene.ai_mesh.is_some()));
    report.count("SCO", "with terrain", usize::from(scene.terrain.is_some()));
    scene.problems()
}

//! Damaged files must give an error or odd data, never a panic.

mod support;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use warhorn_formats::{brf::Brf, dds::Dds, sco::Scene};
use warhorn_vfs::{GAME_DIR_VAR, GameDir, extension};

fn parse_brf(data: &[u8]) -> bool {
    Brf::parse(data).map(|brf| brf.problems()).is_ok()
}

fn parse_scene(data: &[u8]) -> bool {
    Scene::parse(data).map(|scene| scene.problems()).is_ok()
}

fn parse_dds(data: &[u8]) -> bool {
    Dds::parse(data).is_ok()
}

type Parse = fn(&[u8]) -> bool;

fn samples() -> Vec<(Vec<u8>, Parse)> {
    let mut samples: Vec<(Vec<u8>, Parse)> = vec![
        (support::brf(), parse_brf as Parse),
        (support::dds(), parse_dds),
    ];
    for version in [0, 2, 3, 4] {
        samples.push((support::scene(version), parse_scene));
    }
    samples
}

/// A small repeatable random number generator (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// Overwrites a few bytes, favoring values that break counts and sizes.
fn damage(data: &mut [u8], random: &mut Random) {
    for _ in 0..=random.below(4) {
        let at = random.below(data.len());
        let value = match random.below(4) {
            0 => 0x00,
            1 => 0xFF,
            2 => 0x7F,
            _ => random.below(256) as u8,
        };
        let len = [1, 4][random.below(2)].min(data.len() - at);
        data[at..at + len].fill(value);
    }
}

#[test]
fn truncated_brf_and_dds_are_errors() {
    for (file, parse) in [
        (support::brf(), parse_brf as Parse),
        (support::dds(), parse_dds),
    ] {
        assert!(parse(&file));
        for len in 0..file.len() {
            assert!(!parse(&file[..len]), "length {len}");
        }
    }
}

/// A scene may legally stop where an optional block would start, so only
/// those lengths may be accepted.
#[test]
fn truncated_scenes_are_errors() {
    for (version, optional_blocks) in [(0, 0), (2, 1), (3, 1), (4, 2)] {
        let file = support::scene(version);
        let accepted = (0..file.len())
            .filter(|&len| parse_scene(&file[..len]))
            .count();
        assert_eq!(accepted, optional_blocks, "version {version}");
    }
}

#[test]
fn random_damage_never_panics() {
    let mut random = Random(0x5EED);
    for (file, parse) in samples() {
        for _ in 0..50_000 {
            let mut copy = file.clone();
            damage(&mut copy, &mut random);
            parse(&copy);
        }
    }
}

/// Damages the player's own files in memory. The files are only read.
#[test]
#[ignore = "needs a copy of Warband; set WARBAND_DIR and run with --ignored"]
fn damaged_game_files_never_panic() {
    let dir = std::env::var_os(GAME_DIR_VAR).expect("WARBAND_DIR is not set");
    let game = GameDir::discover(Some(Path::new(&dir))).unwrap();
    let mut files = game.files().unwrap();
    files.retain(|f| matches!(extension(f).as_str(), "brf" | "sco" | "dds"));
    assert!(!files.is_empty(), "no files to test");

    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(index) else { break };
                    damage_game_file(&game, file, &mut Random(index as u64 + 1));
                }
            });
        }
    });
}

fn damage_game_file(game: &GameDir, file: &Path, random: &mut Random) {
    let mut data = game.read(file).unwrap();
    // Only the header of a texture is interpreted, so damage that.
    let (parse, region) = match extension(file).as_str() {
        "brf" => (parse_brf as Parse, data.len()),
        "sco" => (parse_scene as Parse, data.len()),
        _ => (parse_dds as Parse, 128),
    };
    assert!(parse(&data), "{}", file.display());
    parse(&data[..random.below(data.len())]);
    // Damage adds up from round to round.
    for _ in 0..4 {
        damage(&mut data[..region], random);
        parse(&data);
    }
}

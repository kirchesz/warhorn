//! Needs the game: every sound of Native can be played, and music is found for
//! the usual situations.

use std::time::{Duration, Instant};

use warhorn_audio::{Bank, Clip, State, situation};
use warhorn_data::Resources;
use warhorn_vfs::GameDir;

/// Files that `sounds.txt` and `music.txt` name but the game does not have.
const ABSENT: [&str; 9] = [
    "quest_concluded.ogg",
    "s_swordClash2.wav",
    "s_swordClash3.wav",
    "footstep_horse_5.ogg",
    "footstep_horse_2.ogg",
    "footstep_horse_3.ogg",
    "footstep_horse_4.ogg",
    "body_fall_very_big_1.ogg",
    "wooden_hit_high_armor_low_damage.ogg",
];

fn native() -> (GameDir, Resources, warhorn_data::Module) {
    let game = GameDir::discover(None).unwrap();
    let data = Resources::load(&game, "Native").unwrap();
    let module = warhorn_data::module::load(&game, "Native").unwrap();
    (game, data, module)
}

#[test]
#[ignore = "needs the game"]
fn all_sounds_of_native_load() {
    let (game, data, module) = native();
    let mut bank = Bank::new(&game, &data, &module);
    let samples = module.sounds.as_ref().unwrap().samples.clone();
    let begin = Instant::now();
    let mut seconds = 0.0;
    let mut absent = Vec::new();
    for (sample, (name, _)) in samples.iter().enumerate() {
        loop {
            match bank.sample(sample) {
                State::Ready(clip) => {
                    assert!(clip.seconds() > 0.02, "{name} is {} s", clip.seconds());
                    seconds += clip.seconds();
                    break;
                }
                State::Missing => {
                    absent.push(name.as_str());
                    break;
                }
                State::Coming => std::thread::sleep(Duration::from_millis(1)),
            }
            assert!(begin.elapsed().as_secs() < 300);
        }
    }
    println!(
        "{} samples, {seconds:.0} seconds, read in {:?}; missing: {:?}",
        samples.len(),
        begin.elapsed(),
        bank.missing
    );
    if std::env::var("WARHORN_LIST").is_ok() {
        for (number, sound) in module.sounds.as_ref().unwrap().sounds.iter().enumerate() {
            let lengths = (bank.samples(number).into_iter()).map(|s| match bank.sample(s) {
                State::Ready(clip) => format!("{:.2}/{}", clip.seconds(), clip.channels),
                _ => "-".to_owned(),
            });
            println!("{} {}", sound.id, lengths.collect::<Vec<_>>().join(" "));
        }
    }
    assert_eq!(absent, ABSENT);
    // Every other sound can be heard.
    let mut silent: Vec<String> = (module.sounds.as_ref().unwrap().sounds.iter().enumerate())
        .filter(|(number, _)| {
            let samples = bank.samples(*number);
            samples
                .into_iter()
                .all(|s| bank.sample(s) == State::Missing)
        })
        .map(|(_, sound)| sound.id.clone())
        .collect();
    silent.sort();
    let expected = [
        "snd_footstep_horse",
        "snd_quest_concluded",
        // This one names no file at all.
        "snd_quest_taken",
        "snd_sword_clash_2",
        "snd_sword_clash_3",
    ];
    assert_eq!(silent, expected);
}

#[test]
#[ignore = "needs the game"]
fn all_music_of_native_begins() {
    let (game, data, module) = native();
    for track in &module.music {
        let Some(file) = data.track(&track.file) else {
            // The first track is there to be missing.
            assert_eq!(track.file, "cant_find_this.ogg");
            continue;
        };
        let bytes = game.read(file).unwrap();
        // Only a part of it: the whole would take minutes.
        let clip = Clip::decode(&bytes[..bytes.len().min(200_000)]);
        let clip = clip.unwrap_or_else(|e| panic!("{}: {e}", track.file));
        assert!(clip.seconds() > 1.0, "{}", track.file);
    }
}

#[test]
#[ignore = "needs the game"]
fn native_has_music_for_battle_town_and_map() {
    use situation::*;
    let (_, _, module) = native();
    let fitting = |situation, culture| {
        let mood = warhorn_audio::Mood { situation, culture };
        (module.music.iter())
            .filter(|t| warhorn_audio::fits(t.flags, mood))
            .map(|t| t.file.trim_end_matches(".ogg"))
            .collect::<Vec<_>>()
    };
    // The numbers are those that Native gives to its script.
    let nords = 0x8;
    assert!(fitting(FIGHT, nords).contains(&"fight_as_nord"));
    assert!(!fitting(FIGHT, nords).contains(&"fight_as_rhodok"));
    assert!(fitting(TOWN, nords).contains(&"town_nord"));
    assert!(fitting(TRAVEL, nords).contains(&"travel_nord"));
    assert!(fitting(TAVERN, 0).contains(&"tavern_1"));
    assert!(fitting(SIEGE, 0).contains(&"siege_attempt"));
    assert_eq!(fitting(TITLE, 0), ["mount_and_blade_title_screen"]);
}

//! Commands about sounds and music.

use bevy::prelude::*;
use warhorn_audio::{Bank, Hurry, Music, Place, Voices, situation};
use warhorn_world::listing;

use super::engine::place;
use super::{Answer, Command, change, cut, look, need, need_module};

pub const COMMANDS: &[Command] = &[
    look("sounds", "", "what can be heard now", sounds),
    look(
        "music",
        "",
        "the track, and the mood that it follows",
        music,
    ),
    change("play", "<sound>", "plays a sound", play),
    change("silence", "", "ends all sounds", silence),
    change(
        "track",
        "[name]",
        "plays a piece of music to its end; without a name, what fits",
        track,
    ),
];

const NO_SOUND: &str = "the sound is off";

fn sounds(app: &mut World, _: &[&str]) -> Answer {
    let module = need_module(app)?;
    let voices = need::<Voices>(app, NO_SOUND)?;
    let mut out = Vec::new();
    match app.get_resource::<Bank>() {
        Some(bank) => {
            let (samples, seconds) = bank.read();
            out.push(format!(
                "{} sounds, {samples} samples of {seconds:.0} s are read, {} missing",
                bank.len(),
                bank.missing.len()
            ));
        }
        None => out.push(NO_SOUND.to_owned()),
    }
    let (played, waiting) = (voices.played, voices.waiting());
    out.push(format!(
        "{played} have been played, {waiting} are being read"
    ));
    for (sound, at, looping, [left, right], seconds) in voices.heard() {
        let id = listing::called(&module, listing::SOUND, sound as i64);
        let at = match at {
            Place::Everywhere => "everywhere".to_owned(),
            Place::At(at) => format!("at {}", place(at)),
            Place::On(entity) => format!("on {entity}"),
        };
        let time = if looping {
            "again and again".to_owned()
        } else {
            format!("{seconds:.1} s left")
        };
        out.push(format!("  {left:.2} {right:.2} {id} {at}, {time}"));
    }
    Ok(cut(out, 60))
}

const SITUATIONS: [(i64, &str); 8] = [
    (situation::TITLE, "title"),
    (situation::TRAVEL, "travel"),
    (situation::TOWN, "town"),
    (situation::TAVERN, "tavern"),
    (situation::FIGHT, "fight"),
    (situation::AMBUSH, "ambush"),
    (situation::SIEGE, "siege"),
    (situation::VICTORY, "victory"),
];

fn music(app: &mut World, _: &[&str]) -> Answer {
    let music = need::<Music>(app, NO_SOUND)?;
    let mood = music.mood;
    let names = SITUATIONS
        .iter()
        .filter(|(flag, _)| mood.situation & flag != 0);
    let names: Vec<&str> = names.map(|s| s.1).collect();
    let mut out = vec![
        match music.playing() {
            Some(track) if music.suits() => format!("plays {track}, which fits"),
            Some(track) => format!("plays {track}, which does not fit"),
            None => "no music plays".to_owned(),
        },
        format!(
            "mood {:#x} ({}), culture {:#x}",
            mood.situation,
            names.join(", "),
            mood.culture
        ),
    ];
    let fitting: Vec<&str> = music.fitting().collect();
    out.push(format!("could play {}", fitting.join(", ")));
    Ok(out.join("\n"))
}

fn play(app: &mut World, words: &[&str]) -> Answer {
    let name = words.first().ok_or("which sound?")?;
    let bare = name.trim_start_matches("snd_");
    let bank = need::<Bank>(app, NO_SOUND)?;
    let sound = bank.find(name).or_else(|| bank.find(bare));
    let sound = sound.ok_or_else(|| format!("there is no sound {name:?}"))?;
    let mut voices = app.get_resource_mut::<Voices>().ok_or(NO_SOUND)?;
    voices.play(sound, Place::Everywhere);
    Ok(String::new())
}

fn silence(app: &mut World, _: &[&str]) -> Answer {
    let mut voices = app.get_resource_mut::<Voices>().ok_or(NO_SOUND)?;
    voices.stop(|_, _| true);
    Ok(String::new())
}

fn track(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let Some(name) = words.first().map(|w| w.to_lowercase()) else {
        app.get_resource_mut::<Music>().ok_or(NO_SOUND)?.held = false;
        return Ok("follows the mood again".to_owned());
    };
    let mut all = module.music.iter();
    let index = all.position(|t| t.file.to_lowercase().contains(&name));
    let index = index.ok_or_else(|| format!("there is no track {name:?}"))?;
    let mut music = app.get_resource_mut::<Music>().ok_or(NO_SOUND)?;
    music.request = Some((index, Hurry::Cut));
    music.held = true;
    Ok(module.music[index].file.clone())
}

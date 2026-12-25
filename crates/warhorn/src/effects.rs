//! Passes what scripts and battles want to be heard and seen on to those who
//! play and show it: sounds, music and particles.

// Systems take what they need.
#![allow(clippy::too_many_arguments)]

use std::sync::Arc;

use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::window::PrimaryWindow;
use warhorn_audio::{AudioPlugin, Bank, Hurry, Mood, Music, Place, Voices, Volume, situation};
use warhorn_data::{Module, Resources};
use warhorn_mission::Catalog;
use warhorn_mission::battle::Event;
use warhorn_mission::fight::Fight;
use warhorn_mission::props::Campaign;
use warhorn_render::particles::{ParticlePlugin, Particles};
use warhorn_render::to_bevy_vec;
use warhorn_ui::{Screen, Shown, WindowUi, to_screen};
use warhorn_vfs::GameDir;
use warhorn_world::World;
use warhorn_world::cues::{Change, Source};

use crate::battle;
use crate::din::{self, Ground};
use crate::play::Play;
use crate::settings::Loudness;
use crate::stage;

/// Sounds and particles for everything that shows a scene or the map.
pub struct EffectsPlugin {
    module: Arc<Module>,
    volume: Volume,
}

/// Puts everything in place that the effects need. Without a volume, nothing
/// is read and nothing is played.
pub fn add(
    app: &mut App,
    game: &GameDir,
    data: &Resources,
    module: &Arc<Module>,
    volume: Option<f32>,
) {
    if volume.is_some() {
        let mut bank = Bank::new(game, data, module);
        din::prepare(&mut bank);
        app.insert_resource(bank);
    }
    let volume = volume.unwrap_or(0.0);
    let volume = Volume {
        sounds: volume,
        music: volume * MUSIC,
    };
    app.insert_resource(Particles::new(&module.particle_systems))
        .insert_resource(Loudness(volume))
        .add_plugins(EffectsPlugin {
            module: Arc::clone(module),
            volume,
        });
}

/// How loud music is compared with sounds. An estimate.
const MUSIC: f32 = 0.5;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ParticlePlugin, AudioPlugin::new(&self.module, self.volume)))
            .add_systems(
                Update,
                (din::battle, wounds)
                    .before(battle::news)
                    .run_if(resource_exists::<Fight>),
            )
            .add_systems(Update, (din::steps, click))
            .add_systems(
                PostUpdate,
                (scene_ends, cues, din::hums, mood, stage::fall)
                    .chain()
                    .after(crate::play::lend)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// How much blood a wound throws: percent of the particles in a second, times
/// `blood_multiplier` of the module, if it names one.
fn drops(module: Option<&Module>) -> f32 {
    const DROPS: f32 = 6.0;
    let times = module.and_then(|m| m.ini.number("blood_multiplier"));
    DROPS * times.map_or(1.0, |v| v.clamp(0.0, 16.0))
}

/// Blood where someone was hit.
fn wounds(fight: Res<Fight>, catalog: Option<Res<Catalog>>, particles: Option<ResMut<Particles>>) {
    let drops = drops(catalog.as_ref().map(|c| &*c.module));
    let Some(mut particles) = particles.filter(|_| !fight.news.is_empty()) else {
        return;
    };
    for event in &fight.news {
        let Event::Hit {
            attacker,
            place,
            damage,
            ..
        } = *event
        else {
            continue;
        };
        if damage < 1.0 {
            continue;
        }
        let way = fight.battle.fighters[attacker].feet - place;
        let from = Transform::from_translation(place)
            .looking_to(way.with_y(0.0).normalize_or(Vec3::NEG_Z), Vec3::Y);
        for name in ["game_blood", "game_blood_2"] {
            if let Some(system) = particles.find(name) {
                particles.burst(system, from, drops);
            }
        }
    }
}

fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    shown: Option<Res<Shown>>,
    bank: Option<Res<Bank>>,
    mut voices: ResMut<Voices>,
) {
    let (Some(shown), Some(bank)) = (shown, bank) else {
        return;
    };
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let pointer = window.cursor_position().map(|p| to_screen(&window, p));
    if pointer.is_some_and(|p| shown.0.at(p).is_some())
        && let Some(sound) = bank.find("click")
    {
        voices.play(sound, Place::Everywhere);
    }
}

/// Nothing goes on from one scene to the next.
fn scene_ends(
    ground: Option<Res<Ground>>,
    particles: Option<ResMut<Particles>>,
    bank: Option<Res<Bank>>,
    mut voices: ResMut<Voices>,
    mut had: Local<bool>,
) {
    let has = ground.is_some();
    let is_new = ground.as_ref().is_some_and(|g| g.is_added());
    if *had && (!has || is_new) {
        voices.end_scene();
        if let Some(mut particles) = particles.filter(|_| !has) {
            particles.clear();
        }
    }
    *had = has;
    let rains = ground.is_some_and(|g| g.falls == Some(warhorn_world::cues::Fall::Rain));
    if rains
        && let Some(sound) = bank.and_then(|b| b.find("rain"))
        && !voices.plays(sound, Place::Everywhere)
    {
        voices.order(sound, Place::Everywhere, 1.0, true);
    }
}

/// Takes the sounds and particles that scripts have asked for.
fn cues(
    ui: Option<ResMut<WindowUi>>,
    campaign: Option<ResMut<Campaign>>,
    fight: Option<Res<Fight>>,
    particles: Option<ResMut<Particles>>,
    mut voices: ResMut<Voices>,
) {
    let mut particles = particles;
    let mut take = |world: &mut World| {
        if std::mem::take(&mut world.cues.silence) {
            voices.stop(|_, _| true);
        }
        for prop in std::mem::take(&mut world.cues.stops) {
            let prop = usize::try_from(prop).ok();
            if let Some(prop) = prop.and_then(|p| world.stage.props.get(p)) {
                let at = Place::At(to_bevy_vec(prop.position.origin));
                voices.stop(|_, place| place == at);
            }
        }
        for cue in std::mem::take(&mut world.cues.sounds) {
            let place = match cue.source {
                Source::Everywhere => Some(Place::Everywhere),
                Source::Place(place) => Some(Place::At(to_bevy_vec(place))),
                Source::Agent(agent) => (usize::try_from(agent).ok())
                    .and_then(|agent| fight.as_ref()?.body(agent))
                    .map(Place::On),
                Source::Prop(prop) => (usize::try_from(prop).ok())
                    .and_then(|prop| world.stage.props.get(prop))
                    .map(|prop| Place::At(to_bevy_vec(prop.position.origin))),
            };
            if let (Some(place), Ok(sound)) = (place, usize::try_from(cue.sound)) {
                voices.order(sound, place, 1.0, cue.looping);
            }
        }
        for burst in std::mem::take(&mut world.cues.bursts) {
            if let (Some(particles), Ok(system)) = (&mut particles, usize::try_from(burst.system)) {
                let from = warhorn_mission::transform(&burst.position);
                particles.burst(system, from, burst.percent);
            }
        }
    };
    // In a game, both have a world, and one of them is only a spare.
    if let Some(mut ui) = ui {
        take(&mut ui.bypass_change_detection().session.machine.host);
    }
    if let Some(mut campaign) = campaign {
        take(&mut campaign.bypass_change_detection().0.host);
    }
}

/// Tells the music what it has to fit.
fn mood(
    play: Option<Res<Play>>,
    ui: Option<ResMut<WindowUi>>,
    campaign: Option<ResMut<Campaign>>,
    mut music: ResMut<Music>,
) {
    let on_map = ui.as_ref().is_some_and(|ui| {
        let session = &ui.session;
        matches!(session.screen, Screen::Map(_)) && !session.in_scene
    });
    let is_title = play.as_ref().is_some_and(|play| !play.has_begun());
    let in_scene = play.as_ref().map_or(ui.is_none(), |play| play.is_lent());
    let mut take = |world: &mut World| {
        let wanted = &mut world.cues.music;
        let request = wanted.request.take().and_then(|(track, change)| {
            let hurry = match change {
                Change::Fade => Hurry::Fade,
                Change::Cut => Hurry::Cut,
            };
            Some((usize::try_from(track).ok()?, hurry))
        });
        // A game that was loaded has not said yet what it wants, and a new one
        // begins with the music of the title.
        let usual = match (is_title, on_map) {
            (false, true) => situation::TRAVEL,
            _ if play.is_some() => situation::TITLE,
            _ => 0,
        };
        let situation = if is_title {
            usual
        } else {
            wanted.situation.unwrap_or(usual)
        };
        let mood = Mood {
            situation,
            culture: wanted.culture,
        };
        music.mood = mood;
        if request.is_some() {
            music.request = request;
        }
    };
    if in_scene {
        if let Some(mut campaign) = campaign {
            take(&mut campaign.bypass_change_detection().0.host);
        }
    } else if let Some(mut ui) = ui {
        take(&mut ui.bypass_change_detection().session.machine.host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_ini_says_how_much_blood_there_is() {
        let ini = |text: &str| Module {
            ini: warhorn_formats::ini::ModuleIni::parse(text),
            ..Module::default()
        };
        let usual = drops(None);
        assert_eq!(drops(Some(&ini(""))), usual);
        assert_eq!(drops(Some(&ini("blood_multiplier = 2"))), 2.0 * usual);
        assert_eq!(drops(Some(&ini("blood_multiplier = 0"))), 0.0);
    }
}

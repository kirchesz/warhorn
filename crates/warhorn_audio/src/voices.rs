//! Plays sounds in the scene and music over everything.

use std::sync::Arc;

use bevy::audio::{AddAudioSource, AudioSinkPlayback};
use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_formats::text::Track;

use crate::bank::{Bank, State};
use crate::clip::{Loudness, Voice, ogg};
use crate::jukebox::{Hurry, Jukebox, Mood, Step, fits};

// Flags of a sound.
/// It has no place in the scene.
const FLAT: i64 = 0x1;
const LOOPING: i64 = 0x2;
const ANY_START: i64 = 0x4;
/// The loudness of a sound that does not say it, from 0 to 15. An estimate.
const USUAL: i64 = 10;

/// Voices at the same time.
const MOST: usize = 48;
/// Sounds are as loud as they can be up to this distance, and cannot be heard
/// from beyond the other one. Estimates.
const NEAR: f32 = 4.0;
const FAR: f32 = 140.0;
/// Below this, nobody hears it.
const FAINT: f32 = 0.004;
/// Loops stop a bit below the loudness at which they start.
const HUMS: f32 = 0.02;
/// The recordings are played up to this much faster or slower.
const TONES: f32 = 0.05;
/// How long a sound may be late, in seconds.
const LATE: f32 = 0.3;
/// How far to the side a sound can be. With 1, one ear would not hear it.
const SIDE: f32 = 0.75;
/// Seconds in which music fades out, and in which a sound does.
const MUSIC_FADE: f32 = 2.5;
const FADE: f32 = 0.15;

/// How loud everything is, from 0 to 1.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Volume {
    pub sounds: f32,
    pub music: f32,
}

/// Where a sound comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Everywhere,
    At(Vec3),
    /// It moves with this entity and ends with it.
    On(Entity),
}

#[derive(Debug, Clone)]
struct Order {
    sound: usize,
    /// Chosen when it was first tried.
    sample: Option<usize>,
    place: Place,
    looping: bool,
    loudness: f32,
    waits: f32,
}

struct Heard {
    entity: Entity,
    sound: usize,
    place: Place,
    looping: bool,
    /// Without the distance.
    loudness: f32,
    priority: i64,
    ears: Arc<Loudness>,
    /// Seconds until it is over.
    left: f32,
    ending: bool,
}

/// Sounds that play or are about to.
#[derive(Resource, Default)]
pub struct Voices {
    orders: Vec<Order>,
    heard: Vec<Heard>,
    dice: u32,
    /// The sample that each sound had last.
    last: std::collections::HashMap<usize, usize>,
    /// How many sounds were played, for tests.
    pub played: u64,
}

impl Voices {
    /// Plays a sound.
    pub fn play(&mut self, sound: usize, place: Place) {
        self.order(sound, place, 1.0, false);
    }

    /// The same, but not as loud, or again and again.
    pub fn order(&mut self, sound: usize, place: Place, loudness: f32, looping: bool) {
        self.orders.push(Order {
            sound,
            sample: None,
            place,
            looping,
            loudness,
            waits: 0.0,
        });
    }

    /// What plays now: the sound, its place, whether it goes on for ever, how
    /// loud it is for each ear, and the seconds that are left.
    pub fn heard(&self) -> impl Iterator<Item = (usize, Place, bool, [f32; 2], f32)> {
        (self.heard.iter()).map(|h| (h.sound, h.place, h.looping, h.ears.get(), h.left))
    }

    /// How many sounds wait for their recordings.
    pub fn waiting(&self) -> usize {
        self.orders.len()
    }

    /// Whether this sound plays there now.
    pub fn plays(&self, sound: usize, place: Place) -> bool {
        let heard = (self.heard.iter()).any(|h| h.sound == sound && h.place == place && !h.ending);
        heard || (self.orders.iter()).any(|o| o.sound == sound && o.place == place)
    }

    /// Ends a sound, or all of them.
    pub fn stop(&mut self, which: impl Fn(usize, Place) -> bool) {
        self.orders.retain(|o| !which(o.sound, o.place));
        for heard in self.heard.iter_mut().filter(|h| which(h.sound, h.place)) {
            heard.end();
        }
    }

    /// Ends what belongs to a scene: everything with a place, and what would
    /// go on for ever.
    pub fn end_scene(&mut self) {
        let stays = |place: Place, looping: bool| place == Place::Everywhere && !looping;
        self.orders.retain(|o| stays(o.place, o.looping));
        for heard in &mut self.heard {
            if !stays(heard.place, heard.looping) {
                heard.end();
            }
        }
    }

    fn chance(&mut self) -> u32 {
        self.dice = self
            .dice
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.dice >> 8
    }

    fn unit(&mut self) -> f32 {
        self.chance() as f32 / (1 << 24) as f32
    }
}

impl Heard {
    fn end(&mut self) {
        if !self.ending {
            self.ending = true;
            self.left = self.left.min(FADE);
        }
    }
}

/// The part of a sound that is left at a distance.
fn distant(distance: f32) -> f32 {
    let edge = (1.0 - (distance / FAR).powi(2)).max(0.0);
    NEAR / distance.max(NEAR) * edge
}

/// How loud a place is for both ears.
fn ears(ear: &GlobalTransform, place: Vec3) -> [f32; 2] {
    let way = place - ear.translation();
    let distance = way.length();
    let side = way.normalize_or_zero().dot(ear.right().into()) * SIDE;
    // What is very near is all around.
    let side = side * (distance / 1.0).min(1.0);
    let loud = distant(distance);
    [
        loud * ((1.0 - side) / 2.0).sqrt() * std::f32::consts::SQRT_2,
        loud * ((1.0 + side) / 2.0).sqrt() * std::f32::consts::SQRT_2,
    ]
}

#[allow(clippy::too_many_arguments)]
fn speak(
    mut commands: Commands,
    time: Res<Time>,
    volume: Res<Volume>,
    bank: Option<ResMut<Bank>>,
    mut voices: ResMut<Voices>,
    mut assets: ResMut<Assets<Voice>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    places: Query<&GlobalTransform>,
) {
    let Some(mut bank) = bank else { return };
    let voices = &mut *voices;
    let active = cameras.iter().filter(|(camera, _)| camera.is_active);
    let ear = active.min_by_key(|(camera, _)| camera.order);
    let ear = ear.map_or(GlobalTransform::IDENTITY, |(_, place)| *place);
    // `None` if the entity is gone.
    let hear = |place: Place| match place {
        Place::Everywhere => Some([1.0; 2]),
        Place::At(place) => Some(ears(&ear, place)),
        Place::On(entity) => Some(ears(&ear, places.get(entity).ok()?.translation())),
    };
    let seconds = time.delta_secs();

    voices.heard.retain_mut(|heard| {
        if !heard.looping || heard.ending {
            heard.left -= seconds;
        }
        let now = hear(heard.place);
        match now {
            Some(ears) if !heard.ending => {
                let loud = heard.loudness * volume.sounds;
                heard.ears.set(ears.map(|e| e * loud));
                if heard.looping && ears[0].max(ears[1]) * heard.loudness < HUMS / 2.0 {
                    heard.end();
                }
            }
            // The last words of someone who is gone are still heard.
            None if !heard.looping => {}
            _ => {
                heard.end();
                heard.ears.set([0.0; 2]);
            }
        }
        let stays = heard.left > 0.0;
        if !stays {
            commands.entity(heard.entity).try_despawn();
        }
        stays
    });

    for mut order in std::mem::take(&mut voices.orders) {
        let flags = bank.flags(order.sound);
        if flags & FLAT != 0 {
            order.place = Place::Everywhere;
        }
        let looping = order.looping || flags & LOOPING != 0;
        let level = match flags >> 8 & 0xf {
            0 => USUAL,
            level => level,
        };
        let loudness = order.loudness * level as f32 / 15.0;
        let Some(now) = hear(order.place) else {
            continue;
        };
        let strength = loudness * now[0].max(now[1]);
        if strength < if looping { HUMS } else { FAINT } {
            continue;
        }
        let sample = match order.sample {
            Some(sample) => sample,
            None => {
                let mut samples = bank.samples(order.sound);
                samples.retain(|sample| bank.sample(*sample) != State::Missing);
                let last = voices.last.get(&order.sound).copied();
                if samples.len() > 1 {
                    samples.retain(|sample| Some(*sample) != last);
                }
                if samples.is_empty() {
                    continue;
                }
                samples[voices.chance() as usize % samples.len()]
            }
        };
        let clip = match bank.sample(sample) {
            State::Ready(clip) => clip,
            State::Missing => continue,
            State::Coming => {
                order.sample = Some(sample);
                order.waits += seconds;
                if looping || order.waits < LATE {
                    voices.orders.push(order);
                }
                continue;
            }
        };
        let priority = flags >> 4 & 0xf;
        if voices.heard.len() >= MOST {
            // The least important one makes room.
            let weight = |priority: i64, strength: f32| strength * (1.0 + priority as f32 / 4.0);
            let least = (voices.heard.iter().enumerate())
                .map(|(at, heard)| {
                    let [left, right] = heard.ears.get();
                    let now = left.max(right) / volume.sounds.max(1e-6);
                    (weight(heard.priority, now), at)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match least {
                Some((least, at)) if least < weight(priority, strength) => {
                    let gone = voices.heard.swap_remove(at);
                    commands.entity(gone.entity).try_despawn();
                }
                _ => continue,
            }
        }
        voices.last.insert(order.sound, sample);
        voices.played += 1;
        let speed = 1.0 + TONES * (voices.unit() * 2.0 - 1.0);
        let ears = Arc::new(Loudness::default());
        ears.set(now.map(|e| e * loudness * volume.sounds));
        let start = if flags & ANY_START != 0 {
            voices.unit()
        } else {
            0.0
        };
        let voice = Voice {
            clip: Arc::clone(&clip),
            loudness: Arc::clone(&ears),
            looping,
            start,
            speed: if looping { 1.0 } else { speed },
            placed: order.place != Place::Everywhere,
        };
        let entity = commands
            .spawn((AudioPlayer(assets.add(voice)), PlaybackSettings::ONCE))
            .id();
        voices.heard.push(Heard {
            entity,
            sound: order.sound,
            place: order.place,
            looping,
            loudness,
            priority,
            ears,
            left: clip.seconds() * (1.0 - start) / speed + FADE,
            ending: false,
        });
    }
}

/// The music that plays, and the mood it follows.
#[derive(Resource, Default)]
pub struct Music {
    pub mood: Mood,
    pub request: Option<(usize, Hurry)>,
    /// The track goes on to its end, whatever the mood is.
    pub held: bool,
    jukebox: Jukebox,
    tracks: Vec<Track>,
    now: Option<Entity>,
}

impl Music {
    pub fn playing(&self) -> Option<&str> {
        let track = self.jukebox.playing()?;
        self.tracks.get(track).map(|t| t.file.as_str())
    }
}

impl Music {
    /// The tracks that fit the mood.
    pub fn fitting(&self) -> impl Iterator<Item = &str> {
        let fitting = self.tracks.iter().filter(|t| fits(t.flags, self.mood));
        fitting.map(|t| t.file.as_str())
    }

    /// Whether the track was written for this situation.
    pub fn is_for(&self, situation: i64) -> bool {
        let track = self.jukebox.playing().and_then(|t| self.tracks.get(t));
        track.is_some_and(|t| t.flags & situation != 0)
    }

    /// Whether something plays that fits the mood, or may go on in it.
    pub fn suits(&self) -> bool {
        let track = self.jukebox.playing().and_then(|t| self.tracks.get(t));
        track.is_some_and(|t| fits(t.flags | t.continue_flags, self.mood))
    }
}

/// Music on its way out.
#[derive(Component)]
struct Fading {
    left: f32,
    whole: f32,
}

fn play_music(
    mut commands: Commands,
    time: Res<Time<Real>>,
    volume: Res<Volume>,
    bank: Option<Res<Bank>>,
    mut music: ResMut<Music>,
    mut assets: ResMut<Assets<AudioSource>>,
    mut sinks: Query<(Entity, &mut AudioSink, Option<&mut Fading>)>,
) {
    let Some(bank) = bank else { return };
    let music = &mut *music;
    let seconds = time.delta_secs().min(0.1);
    let loud = volume.music.clamp(0.0, 1.0);
    let mut finished = false;
    for (entity, mut sink, fading) in &mut sinks {
        let Some(mut fading) = fading else {
            finished |= music.now == Some(entity) && sink.empty();
            continue;
        };
        fading.left -= seconds;
        let part = (fading.left / fading.whole).max(0.0);
        sink.set_volume(bevy::audio::Volume::Linear(loud * part));
        if fading.left <= 0.0 {
            commands.entity(entity).try_despawn();
        }
    }
    let request = music.request.take();
    let chance = (time.elapsed_secs() * 977.0) as usize;
    music.held &= !finished;
    let step = if music.held && request.is_none() {
        Step::Stay
    } else {
        (music.jukebox).step(&music.tracks, music.mood, request, finished, chance)
    };
    let mut leave = |now: &mut Option<Entity>, hurry: Hurry| {
        let Some(old) = now.take() else { return };
        let whole = if hurry == Hurry::Cut {
            FADE
        } else {
            MUSIC_FADE
        };
        commands.entity(old).insert(Fading { left: whole, whole });
    };
    match step {
        Step::Stay => {}
        Step::Silence => leave(&mut music.now, Hurry::Fade),
        Step::Play {
            track,
            looping,
            hurry,
        } => {
            leave(&mut music.now, hurry);
            let file = bank.tracks.get(track).cloned().flatten();
            let data = file.and_then(|file| bank.game.read(&file).ok());
            // The player of Bevy does not take broken files.
            let Some(data) = data.filter(|data| ogg(data).is_ok()) else {
                music.jukebox.give_up(track);
                return;
            };
            let settings = if looping {
                PlaybackSettings::LOOP
            } else {
                PlaybackSettings::ONCE
            };
            let source = assets.add(AudioSource { bytes: data.into() });
            let entity = commands
                .spawn((
                    AudioPlayer(source),
                    settings.with_volume(bevy::audio::Volume::Linear(loud)),
                ))
                .id();
            music.now = Some(entity);
        }
    }
}

/// Plays what [`Voices`] and [`Music`] are asked for. Needs a [`Bank`].
pub struct AudioPlugin {
    pub tracks: Vec<Track>,
    pub volume: Volume,
}

impl AudioPlugin {
    pub fn new(module: &Module, volume: Volume) -> Self {
        Self {
            tracks: module.music.clone(),
            volume,
        }
    }
}

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        // Without a window there is no device to play on, but the rest runs.
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            app.add_audio_source::<Voice>();
        } else {
            app.init_asset::<Voice>().init_asset::<AudioSource>();
        }
        app.init_resource::<Voices>()
            .insert_resource(self.volume)
            .insert_resource(Music {
                tracks: self.tracks.clone(),
                ..default()
            })
            // Bevy starts new sounds in `PostUpdate`. If one was taken away
            // in the same schedule, Bevy would stop the program.
            .add_systems(Last, (speak, play_music));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_fade_with_distance_and_have_a_side() {
        let ear = GlobalTransform::IDENTITY;
        let [left, right] = ears(&ear, Vec3::new(10.0, 0.0, 0.0));
        assert!(right > left * 2.0 && left > 0.0);
        let ahead = |far: f32| ears(&ear, Vec3::NEG_Z * far);
        assert!((ahead(2.0)[0] - 1.0).abs() < 1e-3);
        assert_eq!(ahead(9.0)[0], ahead(9.0)[1]);
        assert!(ahead(20.0)[0] > ahead(40.0)[0]);
        assert_eq!(ahead(FAR), [0.0; 2]);
        assert!((ears(&ear, Vec3::ZERO)[0] - 1.0).abs() < 1e-3);
    }
}

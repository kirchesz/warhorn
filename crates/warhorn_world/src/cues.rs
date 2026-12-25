//! What scripts want to be heard and seen for a moment: sounds, music,
//! particles and the weather. Nothing of it is the state of the campaign.
//! Whoever shows the game takes it from here.

use std::hash::{DefaultHasher, Hash, Hasher};

use warhorn_script::{Entry, OK, Position, done, op, partial};

use crate::{MAIN_PARTY, World, answer, record};

/// More than this can wait only if nobody listens.
const MOST: usize = 200;
/// Sound option: play it again and again.
pub const LOOPING: i64 = 0x2;
/// How long the weather of a script lasts, in hours.
const LASTING: i64 = 12;
/// Hours from one kind of weather to the next.
const SPELL: i64 = 9;
/// It rains when there are more clouds than this.
const RAINY: i64 = 72;

// Kinds of ground on the map.
const SNOW: i64 = 4;
const DESERT: i64 = 5;
const SNOW_FOREST: i64 = 12;
const DESERT_FOREST: i64 = 13;

/// Where a sound comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    /// It is heard the same everywhere.
    Everywhere,
    Place([f32; 3]),
    Agent(i64),
    Prop(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    pub sound: i64,
    pub source: Source,
    /// It goes on until the scene is over, whatever the sound itself says.
    pub looping: bool,
}

/// Particles that come all at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burst {
    pub system: i64,
    pub position: Position,
    pub percent: f32,
}

/// How a track that scripts ask for follows the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The old one fades out.
    Fade,
    /// The old one stops at once.
    Cut,
}

/// What the music has to fit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Music {
    /// Bits like those in the flags of a track. Nothing plays without any.
    /// `None` until a script has said something.
    pub situation: Option<i64>,
    pub culture: i64,
    /// A track that a script has chosen itself.
    pub request: Option<(i64, Change)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fall {
    Rain,
    Snow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weather {
    /// From 0 to 100.
    pub clouds: i64,
    pub haze: i64,
    /// What falls from the sky, and how much of it, from 0 to 100.
    pub falls: Option<(Fall, i64)>,
}

impl Weather {
    pub const FAIR: Self = Self {
        clouds: 30,
        haze: 0,
        falls: None,
    };
}

#[derive(Debug, Clone, Default)]
pub struct Cues {
    pub sounds: Vec<Cue>,
    /// Props whose sounds have to stop.
    pub stops: Vec<i64>,
    pub bursts: Vec<Burst>,
    /// Every sound has to stop.
    pub silence: bool,
    pub music: Music,
    /// The prop whose script runs now.
    pub speaker: Option<Source>,
    /// Scripts have set these at such an hour.
    clouds: Option<(i64, i64)>,
    haze: Option<(i64, i64)>,
    rain: Option<(Fall, i64)>,
}

impl Cues {
    pub fn play(&mut self, sound: i64, source: Source, options: i64) {
        if self.sounds.len() < MOST {
            self.sounds.push(Cue {
                sound,
                source,
                looping: options & LOOPING != 0,
            });
        }
    }

    /// Forgets what belongs to a scene that is over.
    pub fn end_scene(&mut self) {
        self.sounds.clear();
        self.stops.clear();
        self.bursts.clear();
        self.rain = None;
        self.speaker = None;
    }
}

/// A number from 0 to 100 that depends on nothing but these.
fn chance(spell: i64, what: i64) -> i64 {
    let mut hasher = DefaultHasher::new();
    (spell, what).hash(&mut hasher);
    (hasher.finish() % 101) as i64
}

/// Goes smoothly from one random number to the next.
fn drift(hours: i64, what: i64) -> i64 {
    let (spell, part) = (hours.div_euclid(SPELL), hours.rem_euclid(SPELL));
    (chance(spell, what) * (SPELL - part) + chance(spell + 1, what) * part) / SPELL
}

impl World {
    /// Plays a sound that belongs to the engine, if the module has it.
    pub(crate) fn signal(&mut self, name: &str) {
        let sounds = self.module.sounds.iter().flat_map(|s| &s.sounds);
        let mut found = (0..).zip(sounds).filter(|(_, s)| s.id == name);
        if let Some((sound, _)) = found.next() {
            self.cues.play(sound, Source::Everywhere, 0);
        }
    }

    /// The weather where the player is. The original does not say how it
    /// chooses it, so all of this is an estimate.
    pub fn weather(&self) -> Weather {
        let hours = self.realm.hours;
        let lasting = |set: Option<(i64, i64)>| {
            set.filter(|(at, _)| (0..LASTING).contains(&(hours - at)))
                .map(|(_, value)| value)
        };
        let clouds = lasting(self.cues.clouds).unwrap_or_else(|| drift(hours, 1));
        let haze = lasting(self.cues.haze).unwrap_or_else(|| drift(hours, 2) / 2);
        let ground = (self.party(MAIN_PARTY).ok()).and_then(|p| {
            let [x, y] = p.place();
            Some(self.map.at(x, y)?.0)
        });
        let falls = match ground {
            _ if clouds <= RAINY => None,
            Some(DESERT | DESERT_FOREST) => None,
            Some(SNOW | SNOW_FOREST) => Some(Fall::Snow),
            _ => Some(Fall::Rain),
        };
        let amount = 40 + 60 * (clouds - RAINY) / (100 - RAINY);
        Weather {
            clouds,
            haze,
            falls: self.cues.rain.or(falls.map(|fall| (fall, amount))),
        }
    }
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::play_sound => done(|w, c| {
            let sound = c.int(0)?;
            let source = w.cues.speaker.unwrap_or(Source::Everywhere);
            w.cues.play(sound, source, c.int_or(1, 0)?);
            OK
        }),
        op::play_sound_at_position => done(|w, c| {
            let place = c.position(1)?.origin;
            w.cues
                .play(c.int(0)?, Source::Place(place), c.int_or(2, 0)?);
            OK
        }),
        op::agent_play_sound => done(|w, c| {
            let (agent, sound) = (c.int(0)?, c.int(1)?);
            record(&w.stage.agents, agent, "agent")?;
            w.cues.play(sound, Source::Agent(agent), c.int_or(2, 0)?);
            OK
        }),
        op::prop_instance_stop_sound => done(|w, c| {
            let prop = c.int(0)?;
            record(&w.stage.props, prop, "prop in the scene")?;
            // One that waits to be played goes too.
            w.cues.sounds.retain(|cue| cue.source != Source::Prop(prop));
            if w.cues.stops.len() < MOST {
                w.cues.stops.push(prop);
            }
            OK
        }),
        op::prop_instance_play_sound => done(|w, c| {
            let (prop, sound) = (c.int(0)?, c.int(1)?);
            record(&w.stage.props, prop, "prop in the scene")?;
            w.cues.play(sound, Source::Prop(prop), c.int_or(2, 0)?);
            OK
        }),
        op::stop_all_sounds => done(|w, _| {
            w.cues.sounds.clear();
            w.cues.silence = true;
            OK
        }),
        op::music_set_situation => done(|w, c| {
            w.cues.music.situation = Some(c.int(0)?);
            OK
        }),
        op::music_set_culture => done(|w, c| {
            w.cues.music.culture = c.int(0)?;
            OK
        }),
        op::play_track => done(|w, c| {
            let track = c.int(0)?;
            record(&w.module.music, track, "track")?;
            let change = if c.int_or(1, 0)? == 2 {
                Change::Cut
            } else {
                Change::Fade
            };
            w.cues.music.request = Some((track, change));
            OK
        }),
        // The music of the situation comes back by itself after both.
        op::play_cue_track => done(|w, c| {
            let track = c.int(0)?;
            record(&w.module.music, track, "track")?;
            w.cues.music.request = Some((track, Change::Fade));
            OK
        }),
        op::particle_system_burst | op::particle_system_burst_no_sync => done(|w, c| {
            let (system, position) = (c.int(0)?, c.position(1)?);
            record(&w.module.particle_systems, system, "particle system")?;
            let percent = c.int_or(2, 100)? as f32;
            if w.cues.bursts.len() < MOST {
                w.cues.bursts.push(Burst {
                    system,
                    position,
                    percent,
                });
            }
            OK
        }),
        // What a prop brings with it when the scene opens is read from its
        // script by whoever puts it there.
        op::add_point_light
        | op::add_point_light_to_entity
        | op::set_current_color
        | op::set_position_delta
        | op::particle_system_add_new
        | op::particle_system_emit => done(|_, _| OK),
        op::party_add_particle_system => done(|w, c| {
            let (party, system) = (c.int(0)?, c.int(1)?);
            w.party(party)?;
            record(&w.module.particle_systems, system, "particle system")?;
            if !w.smoke.contains(&(party, system)) {
                w.smoke.push((party, system));
            }
            OK
        }),
        op::party_clear_particle_systems => done(|w, c| {
            let party = c.int(0)?;
            w.smoke.retain(|(p, _)| *p != party);
            OK
        }),
        op::get_global_cloud_amount => done(|w, c| {
            let clouds = w.weather().clouds;
            answer(c, Ok(clouds))
        }),
        op::set_global_cloud_amount => done(|w, c| {
            w.cues.clouds = Some((w.realm.hours, c.int(0)?.clamp(0, 100)));
            OK
        }),
        op::get_global_haze_amount => done(|w, c| {
            let haze = w.weather().haze;
            answer(c, Ok(haze))
        }),
        op::set_global_haze_amount => done(|w, c| {
            w.cues.haze = Some((w.realm.hours, c.int(0)?.clamp(0, 100)));
            OK
        }),
        // The particles that a module may name for it are not used.
        op::set_rain => partial(|w, c| {
            let fall = match c.int(0)? {
                1 => Some(Fall::Rain),
                2 => Some(Fall::Snow),
                _ => None,
            };
            let amount = c.int_or(1, 100)?.clamp(0, 100);
            w.cues.rain = fall.map(|fall| (fall, amount));
            OK
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_changes_slowly() {
        let mut most = 0;
        for hour in 0..2000 {
            let (now, next) = (drift(hour, 1), drift(hour + 1, 1));
            assert!((0..=100).contains(&now));
            most = most.max((now - next).abs());
        }
        assert!(most <= 100 / SPELL + 1, "{most}");
        // Some days are fair and some are not.
        let rainy = (0..2000).filter(|h| drift(*h, 1) > RAINY).count();
        assert!((200..800).contains(&rainy), "{rainy}");
    }
}

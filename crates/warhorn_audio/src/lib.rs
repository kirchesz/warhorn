//! Sounds and music. Sounds are decoded once and kept; each voice that plays
//! one has a loudness for each ear, which follows the place of the sound.
//! Music is decoded while it plays.

mod bank;
mod clip;
mod jukebox;
mod voices;

pub use bank::{Bank, State};
pub use clip::Clip;
pub use jukebox::{Hurry, Jukebox, Mood, Step, fits, situation};
pub use voices::{AudioPlugin, Music, Place, Voices, Volume};

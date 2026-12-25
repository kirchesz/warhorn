//! A decoded sound, and a voice that plays it.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use bevy::asset::Asset;
use bevy::audio::{ChannelCount, Decodable, Sample, SampleRate, Source};
use bevy::reflect::TypePath;
use lewton::inside_ogg::OggStreamReader;
use warhorn_formats::wav::Wav;

/// Longer sounds than this are not sounds. In samples.
const LONGEST: usize = 48_000 * 2 * 300;
/// How fast the loudness of a voice follows, per sample.
const GLIDE: f32 = 0.002;

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub channels: u16,
    pub rate: u32,
    /// One sample of every channel after another.
    pub samples: Arc<[i16]>,
}

impl Clip {
    /// Decodes an OGG or a WAV file, whatever its name says.
    pub fn decode(data: &[u8]) -> Result<Self, String> {
        let (channels, rate, samples) = if data.starts_with(b"RIFF") {
            let wav = Wav::parse(data).map_err(|e| e.to_string())?;
            (wav.channels, wav.rate, wav.samples)
        } else {
            let mut reader = ogg(data)?;
            let mut samples = Vec::new();
            loop {
                match reader.read_dec_packet_itl() {
                    Ok(Some(packet)) => samples.extend(packet),
                    Ok(None) => break,
                    // The end of a file may be damaged.
                    Err(_) if !samples.is_empty() => break,
                    Err(error) => return Err(error.to_string()),
                }
                if samples.len() > LONGEST {
                    return Err("the sound does not end".to_owned());
                }
            }
            let about = &reader.ident_hdr;
            let channels = u16::from(about.audio_channels);
            (channels, about.audio_sample_rate, samples)
        };
        if channels == 0 || rate == 0 || samples.len() < usize::from(channels) {
            return Err("the sound is empty".to_owned());
        }
        Ok(Self {
            channels,
            rate,
            samples: samples.into(),
        })
    }

    fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels)
    }

    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.rate as f32
    }

    /// The values for the left and the right ear, from -1 to 1.
    fn frame(&self, index: usize) -> [f32; 2] {
        let channels = usize::from(self.channels);
        let at = |channel: usize| f32::from(self.samples[index * channels + channel]) / 32768.0;
        [at(0), at(1 % channels)]
    }
}

/// Opens an OGG file with music or a sound in it.
pub(crate) fn ogg(data: &[u8]) -> Result<OggStreamReader<Cursor<&[u8]>>, String> {
    OggStreamReader::new(Cursor::new(data)).map_err(|e| e.to_string())
}

/// How loud a voice is for each ear. Changed while it plays.
#[derive(Debug, Default)]
pub(crate) struct Loudness([AtomicU32; 2]);

impl Loudness {
    pub fn set(&self, ears: [f32; 2]) {
        for (place, value) in self.0.iter().zip(ears) {
            place.store(value.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn get(&self) -> [f32; 2] {
        [0, 1].map(|ear| f32::from_bits(self.0[ear].load(Ordering::Relaxed)))
    }
}

/// One playing of a sound.
#[derive(Asset, TypePath, Debug, Clone)]
pub(crate) struct Voice {
    pub clip: Arc<Clip>,
    pub loudness: Arc<Loudness>,
    pub looping: bool,
    /// Where it starts, from 0 to 1.
    pub start: f32,
    /// Compared with the speed of the recording.
    pub speed: f32,
    /// Both ears hear the same, only not as loud.
    pub placed: bool,
}

pub(crate) struct Playing {
    voice: Voice,
    frame: usize,
    /// The value for the right ear, which comes next.
    right: Option<f32>,
    ears: [f32; 2],
}

impl Iterator for Playing {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        if self.frame >= self.voice.clip.frames() {
            if !self.voice.looping {
                return None;
            }
            self.frame = 0;
        }
        let mut values = self.voice.clip.frame(self.frame);
        self.frame += 1;
        if self.voice.placed {
            values = [(values[0] + values[1]) / 2.0; 2];
        }
        let wanted = self.voice.loudness.get();
        for ear in 0..2 {
            self.ears[ear] += (wanted[ear] - self.ears[ear]) * GLIDE;
            values[ear] *= self.ears[ear];
        }
        self.right = Some(values[1]);
        Some(values[0])
    }
}

impl Source for Playing {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        const TWO: ChannelCount = ChannelCount::new(2).unwrap();
        TWO
    }

    fn sample_rate(&self) -> SampleRate {
        let rate = (self.voice.clip.rate as f32 * self.voice.speed) as u32;
        SampleRate::new(rate.max(1)).unwrap_or(SampleRate::MIN)
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for Voice {
    type Decoder = Playing;

    fn decoder(&self) -> Playing {
        let frames = self.clip.frames();
        Playing {
            frame: ((frames as f32 * self.start) as usize).min(frames - 1),
            right: None,
            ears: self.loudness.get(),
            voice: self.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(looping: bool, placed: bool) -> Voice {
        let loudness = Loudness::default();
        loudness.set([1.0, 0.5]);
        Voice {
            clip: Arc::new(Clip {
                channels: 2,
                rate: 1000,
                samples: [16384, 0, 0, 16384].into(),
            }),
            loudness: Arc::new(loudness),
            looping,
            start: 0.0,
            speed: 1.0,
            placed,
        }
    }

    #[test]
    fn each_ear_has_its_loudness() {
        let all: Vec<f32> = voice(false, false).decoder().collect();
        assert_eq!(all, [0.5, 0.0, 0.0, 0.25]);
        let placed: Vec<f32> = voice(false, true).decoder().collect();
        assert_eq!(placed, [0.25, 0.125, 0.25, 0.125]);
        let looping: Vec<f32> = voice(true, false).decoder().take(6).collect();
        assert_eq!(looping, [0.5, 0.0, 0.0, 0.25, 0.5, 0.0]);
    }

    #[test]
    fn nonsense_is_no_sound() {
        assert!(Clip::decode(b"OggS").is_err());
        assert!(Clip::decode(b"RIFF").is_err());
        assert!(Clip::decode(b"").is_err());
    }
}

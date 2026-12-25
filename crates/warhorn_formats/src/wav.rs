//! WAV sounds, limited to plain samples of 8 and 16 bits.

use crate::Result;
use crate::reader::Reader;

/// The number of the format that stores samples as they are.
const PLAIN: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wav {
    pub channels: u16,
    /// Samples per second and channel.
    pub rate: u32,
    /// One sample of every channel after another.
    pub samples: Vec<i16>,
}

impl Wav {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let r = &mut Reader::new(data);
        let begins = r.bytes(4)? == b"RIFF" && {
            r.u32()?;
            r.bytes(4)? == b"WAVE"
        };
        if !begins {
            return r.error("not a WAV file");
        }
        let mut format = None;
        loop {
            let name: [u8; 4] = [r.u8()?, r.u8()?, r.u8()?, r.u8()?];
            let size = r.u32()? as usize;
            match &name {
                b"fmt " => {
                    let bytes = r.bytes(size)?;
                    let inner = &mut Reader::new(bytes);
                    let (kind, channels) = (inner.u16()?, inner.u16()?);
                    let rate = inner.u32()?;
                    inner.bytes(6)?; // bytes per second and per sample
                    format = Some((kind, channels, rate, inner.u16()?));
                }
                b"data" => {
                    let Some((kind, channels, rate, bits)) = format else {
                        return r.error("samples come before their format");
                    };
                    if kind != PLAIN || channels == 0 || rate == 0 {
                        return r.error(format!("sound format {kind} is not supported"));
                    }
                    // Some files end before they say.
                    let left = data.len() - r.pos();
                    let bytes = r.bytes(size.min(left))?;
                    let samples = match bits {
                        8 => (bytes.iter()).map(|b| (i16::from(*b) - 128) << 8).collect(),
                        16 => (bytes.as_chunks::<2>().0.iter())
                            .map(|b| i16::from_le_bytes(*b))
                            .collect(),
                        _ => return r.error(format!("{bits}-bit sounds are not supported")),
                    };
                    return Ok(Self {
                        channels,
                        rate,
                        samples,
                    });
                }
                // Chunks have an even length.
                _ => {
                    r.bytes(size + size % 2)?;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(bits: u16, samples: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
        out.extend(PLAIN.to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(22050u32.to_le_bytes());
        out.extend([0; 6]);
        out.extend(bits.to_le_bytes());
        out.extend(b"data");
        out.extend((samples.len() as u32).to_le_bytes());
        out.extend(samples);
        out
    }

    #[test]
    fn reads_both_sizes() {
        let wav = Wav::parse(&file(16, &[1, 0, 0xff, 0xff])).unwrap();
        assert_eq!((wav.channels, wav.rate), (2, 22050));
        assert_eq!(wav.samples, [1, -1]);
        let wav = Wav::parse(&file(8, &[128, 0, 255])).unwrap();
        assert_eq!(wav.samples, [0, -32768, 32512]);
        assert!(Wav::parse(&file(24, &[0; 6])).is_err());
        assert!(Wav::parse(b"RIFF").is_err());
    }
}

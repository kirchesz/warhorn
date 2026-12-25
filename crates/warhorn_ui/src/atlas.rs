//! The texture of the font, redrawn for our renderer. The shapes of the letters
//! are in the alpha channel. The original blends on the screen as the numbers
//! are stored, we blend light, which makes dark strokes pale and light ones
//! fat; so the coverage is changed, for dark letters and for light ones.

use warhorn_formats::dds::{Dds, PixelFormat};

const HEADER: usize = 128;
/// How the numbers of a screen stand to light.
const GAMMA: f32 = 2.2;
/// The same for light letters. Less, or their thin lines are lost over a scene.
const PALE: f32 = 1.2;

/// The coverage in light that looks like this one in the numbers of the screen.
fn curved(coverage: u8, dark: bool) -> u8 {
    let part = f32::from(coverage) / 255.0;
    let part = if dark {
        1.0 - (1.0 - part).powf(GAMMA)
    } else {
        part.powf(PALE)
    };
    (part * 255.0).round() as u8
}

/// The alpha of every pixel of the largest level, row by row.
pub(crate) fn alpha(data: &[u8], dds: &Dds) -> Option<(u32, u32, Vec<u8>)> {
    let block = match dds.format {
        PixelFormat::Bc2 | PixelFormat::Bc3 => 16,
        _ => return None,
    };
    let (width, height) = (dds.width as usize, dds.height as usize);
    let across = width.div_ceil(4);
    let blocks = data.get(HEADER..HEADER + across * height.div_ceil(4) * block)?;
    let mut out = vec![0; width * height];
    for (at, block) in blocks.chunks_exact(block).enumerate() {
        let bytes: [u8; 8] = block[..8].try_into().ok()?;
        let values = if dds.format == PixelFormat::Bc2 {
            let bits = u64::from_le_bytes(bytes);
            std::array::from_fn(|i| ((bits >> (4 * i)) & 15) as u8 * 17)
        } else {
            interpolated(bytes)
        };
        let (left, top) = (at % across * 4, at / across * 4);
        for (i, value) in values.into_iter().enumerate() {
            let (x, y) = (left + i % 4, top + i / 4);
            if x < width && y < height {
                out[y * width + x] = value;
            }
        }
    }
    Some((dds.width, dds.height, out))
}

/// An alpha block of BC3.
fn interpolated(bytes: [u8; 8]) -> [u8; 16] {
    let [a, b] = [u16::from(bytes[0]), u16::from(bytes[1])];
    let mut palette = [a, b, 0, 0, 0, 0, 0, 255];
    let steps = if a > b { 7 } else { 5 };
    for i in 1..steps {
        palette[i as usize + 1] = ((steps - i) * a + i * b) / steps;
    }
    let mut bits = [0; 8];
    bits[..6].copy_from_slice(&bytes[2..]);
    let bits = u64::from_le_bytes(bits);
    std::array::from_fn(|i| palette[((bits >> (3 * i)) & 7) as usize] as u8)
}

/// White pixels with the coverage as alpha, the largest level first, and the
/// number of levels.
pub(crate) fn levels(width: u32, height: u32, mut alpha: Vec<u8>, dark: bool) -> (Vec<u8>, u32) {
    let (mut width, mut height) = (width as usize, height as usize);
    let (mut out, mut count) = (Vec::new(), 0);
    loop {
        out.extend((alpha.iter()).flat_map(|&a| [255, 255, 255, curved(a, dark)]));
        count += 1;
        if width == 1 && height == 1 {
            return (out, count);
        }
        let (w, h) = ((width / 2).max(1), (height / 2).max(1));
        let smaller = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            let at = |dx: usize, dy: usize| {
                let x = (x * 2 + dx).min(width - 1);
                let y = (y * 2 + dy).min(height - 1);
                u16::from(alpha[y * width + x])
            };
            ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8
        });
        alpha = smaller.collect();
        (width, height) = (w, h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_every_smaller_copy() {
        let (data, count) = levels(4, 2, vec![255; 8], true);
        assert_eq!(count, 3);
        assert_eq!(data.len(), (8 + 2 + 1) * 4);
        assert!(data.iter().all(|&b| b == 255));
        assert!(curved(128, true) > 180 && curved(128, false) < 128);
        assert_eq!(interpolated([255, 0, 0, 0, 0, 0, 0, 0]), [255; 16]);
    }
}

//! Makes any texture into a layer of the array of ground textures: BC1,
//! 1024 by 1024, with all levels. What the file has in that shape is copied.

use warhorn_formats::dds::{Dds, PixelFormat};

use crate::tableau::{Pixel, decode};

/// Side of the largest level of every layer.
pub const SIDE: u32 = 1024;
/// 1024 down to 1.
pub const LEVELS: u32 = SIDE.ilog2() + 1;

/// A layer and where it comes from.
pub struct Layer {
    /// The blocks of all levels, the largest first.
    pub data: Vec<u8>,
    /// What the file holds, such as `512x512 BC1, 10 levels`.
    pub source: String,
    /// What had to be done, if it was not taken as it is.
    pub changes: Vec<String>,
}

fn blocks(side: u32) -> usize {
    (side.div_ceil(4) as usize).pow(2)
}

/// Reads a DDS file into a layer.
pub fn layer(bytes: &[u8]) -> Result<Layer, String> {
    let dds = Dds::parse(bytes).map_err(|e| e.to_string())?;
    let size = |level: usize| [dds.width, dds.height].map(|s| (s >> level).max(1) as usize);
    let pixels = |level: usize| {
        let data = bytes.get(dds.levels.get(level)?.clone())?;
        decode(dds.format, data, size(level))
    };
    let mut data = Vec::new();
    let (mut recolored, mut encoded, mut made) = (false, false, 0);
    let mut resized = None;
    for n in 0..LEVELS {
        let side = SIDE >> n;
        let start = data.len();
        let exact = (0..dds.levels.len()).find(|&l| size(l) == [side as usize; 2]);
        let source = exact.and_then(|l| Some((l, bytes.get(dds.levels[l].clone())?)));
        match (source, dds.format) {
            (Some((_, blocks)), PixelFormat::Bc1) => data.extend_from_slice(blocks),
            (Some((_, two)), PixelFormat::Bc2 | PixelFormat::Bc3) => {
                // The second half of each block is its color.
                for block in two.as_chunks::<16>().0 {
                    data.extend(opaque(&block[8..]));
                }
                recolored = true;
            }
            (Some((level, _)), _) => {
                let found = pixels(level).ok_or("its pixels cannot be read")?;
                encode(&found, side, &mut data);
                encoded = true;
            }
            (None, _) if n == 0 => {
                // The smallest level that is large enough, or the largest.
                let level = (0..dds.levels.len())
                    .rev()
                    .find(|&l| size(l).iter().all(|&s| s >= side as usize))
                    .unwrap_or(0);
                let found = pixels(level).ok_or("its pixels cannot be read")?;
                encode(
                    &resample(found, size(level), side as usize),
                    side,
                    &mut data,
                );
                resized = Some(size(level));
            }
            (None, _) => {
                let above = SIDE >> (n - 1);
                let before = start - blocks(above) * 8;
                let found = decode(PixelFormat::Bc1, &data[before..], [above as usize; 2]);
                let found = found.ok_or("a level cannot be made")?;
                encode(&halve(&found, [above as usize; 2]).0, side, &mut data);
                made += 1;
            }
        }
        debug_assert_eq!(data.len() - start, blocks(side) * 8);
    }
    let mut changes = Vec::new();
    if let Some([width, height]) = resized {
        changes.push(format!("{SIDE}x{SIDE} made from {width}x{height}"));
    }
    if recolored {
        changes.push("colors of its blocks taken, without alpha".to_owned());
    }
    if encoded {
        changes.push("compressed".to_owned());
    }
    if made > 0 {
        changes.push(format!("{made} smaller levels made"));
    }
    Ok(Layer {
        data,
        source: describe(&dds),
        changes,
    })
}

/// What a texture file holds, for people.
pub fn describe(dds: &Dds) -> String {
    let format = match dds.format {
        PixelFormat::Bc1 => "BC1",
        PixelFormat::Bc2 => "BC2",
        PixelFormat::Bc3 => "BC3",
        PixelFormat::Bgra8 => "BGRA8",
        PixelFormat::Bgr5A1 => "BGR5A1",
        PixelFormat::L16 => "L16",
    };
    let levels = match dds.levels.len() {
        1 => "1 level".to_owned(),
        n => format!("{n} levels"),
    };
    format!("{}x{} {format}, {levels}", dds.width, dds.height)
}

/// A layer of one color.
pub fn plain(color: [u8; 3]) -> Vec<u8> {
    let [r, g, b] = color;
    let pixels = [[r, g, b, 255]; 16];
    let block = block(&pixels);
    let all = (0..LEVELS).map(|n| blocks(SIDE >> n)).sum();
    std::iter::repeat_n(block, all).flatten().collect()
}

/// A color block of BC2 or BC3 as one of BC1. There the order of the two colors
/// means nothing; in BC1 it chooses between four colors and three with a hole.
fn opaque(color: &[u8]) -> [u8; 8] {
    let mut out: [u8; 8] = std::array::from_fn(|i| color[i]);
    let [a, b] = [0, 2].map(|at| u16::from_le_bytes([color[at], color[at + 1]]));
    if a < b {
        out[..2].copy_from_slice(&b.to_le_bytes());
        out[2..4].copy_from_slice(&a.to_le_bytes());
        // The first color with the second, and the two mixed ones.
        out[4..].iter_mut().for_each(|bits| *bits ^= 0x55);
    } else if a == b {
        out[4..].fill(0);
    }
    out
}

/// Half as wide and as high, each pixel the mean of those it stands for.
fn halve(pixels: &[Pixel], [width, height]: [usize; 2]) -> (Vec<Pixel>, [usize; 2]) {
    let [w, h] = [width, height].map(|s| (s / 2).max(1));
    let at = |x: usize, y: usize| pixels[y.min(height - 1) * width + x.min(width - 1)];
    let out = (0..w * h).map(|i| {
        let (x, y) = (i % w * 2, i / w * 2);
        let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
        std::array::from_fn(|c| {
            let sum: u32 = four.iter().map(|p| u32::from(p[c])).sum();
            ((sum + 2) / 4) as u8
        })
    });
    (out.collect(), [w, h])
}

/// A square of `side` pixels from a texture that repeats.
fn resample(mut pixels: Vec<Pixel>, mut size: [usize; 2], side: usize) -> Vec<Pixel> {
    // Halved first where it is far too large, or pixels would be left out.
    while size[0] >= 2 * side && size[1] >= 2 * side {
        (pixels, size) = halve(&pixels, size);
    }
    if size == [side; 2] {
        return pixels;
    }
    let [width, height] = size;
    (0..side * side)
        .map(|i| {
            let x = ((i % side) as f32 + 0.5) / side as f32 * width as f32 - 0.5;
            let y = ((i / side) as f32 + 0.5) / side as f32 * height as f32 - 0.5;
            let (left, top) = (x.floor(), y.floor());
            let (across, down) = (x - left, y - top);
            let at = |dx: f32, dy: f32| {
                let x = (left + dx).rem_euclid(width as f32) as usize % width;
                let y = (top + dy).rem_euclid(height as f32) as usize % height;
                pixels[y * width + x]
            };
            let four = [at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)];
            std::array::from_fn(|c| {
                let [a, b, d, e] = four.map(|p| f32::from(p[c]));
                let above = a + (b - a) * across;
                let below = d + (e - d) * across;
                (above + (below - above) * down).round() as u8
            })
        })
        .collect()
}

/// Appends a square of pixels as BC1 blocks.
fn encode(pixels: &[Pixel], side: u32, out: &mut Vec<u8>) {
    let side = side as usize;
    let across = side.div_ceil(4);
    for index in 0..across * across {
        let corner = [index % across * 4, index / across * 4];
        // A level smaller than a block repeats in it.
        let block_pixels = std::array::from_fn(|i| {
            let (x, y) = (corner[0] + i % 4, corner[1] + i / 4);
            pixels[(y % side) * side + x % side]
        });
        out.extend(block(&block_pixels));
    }
}

fn packed(color: [f32; 3]) -> u16 {
    let part = |value: f32, most: f32| (value / 255.0 * most).round().clamp(0.0, most) as u16;
    part(color[0], 31.0) << 11 | part(color[1], 63.0) << 5 | part(color[2], 31.0)
}

/// One block: two colors along the line through the pixels that says most
/// about them, and for each pixel the nearest of the four.
fn block(pixels: &[Pixel; 16]) -> [u8; 8] {
    let colors = pixels.map(|p| [0, 1, 2].map(|c| f32::from(p[c])));
    let mean: [f32; 3] = std::array::from_fn(|c| colors.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    let apart = colors.map(|p| [0, 1, 2].map(|c| p[c] - mean[c]));
    // The strongest axis of how the channels go together.
    let mut axis = [0.577f32; 3];
    for _ in 0..8 {
        let next: [f32; 3] = std::array::from_fn(|c| {
            let along = |p: &[f32; 3]| p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2];
            apart.iter().map(|p| p[c] * along(p)).sum()
        });
        let length = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length < 1e-3 {
            break;
        }
        axis = next.map(|v| v / length);
    }
    let along = apart.map(|p| p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2]);
    let end = |t: f32| packed(std::array::from_fn(|c| mean[c] + axis[c] * t));
    let low = along.iter().copied().fold(f32::MAX, f32::min);
    let high = along.iter().copied().fold(f32::MIN, f32::max);
    let (a, b) = (end(low), end(high));
    let (first, second) = (a.max(b), a.min(b));
    let mut out = [0; 8];
    out[..2].copy_from_slice(&first.to_le_bytes());
    out[2..4].copy_from_slice(&second.to_le_bytes());
    if first == second {
        return out;
    }
    let ends = decode(
        PixelFormat::Bc1,
        &[&out[..4], &[0xe4, 0, 0, 0]].concat(),
        [4, 4],
    );
    let Some(palette) = ends else { return out };
    let mut bits = 0u32;
    for (i, color) in colors.iter().enumerate() {
        let off = |p: &Pixel| {
            let part = |c: usize| (color[c] - f32::from(p[c])).powi(2);
            part(0) + part(1) + part(2)
        };
        let nearest = (0..4).min_by(|&x, &y| off(&palette[x]).total_cmp(&off(&palette[y])));
        bits |= (nearest.unwrap_or(0) as u32) << (2 * i);
    }
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A DDS file with a level of one color for each color given.
    pub(crate) fn dds(
        format: PixelFormat,
        [width, height]: [u32; 2],
        levels: &[[u8; 3]],
    ) -> Vec<u8> {
        let (flags, fourcc, bits, masks): (u32, &[u8; 4], u32, [u32; 4]) = match format {
            PixelFormat::Bc1 => (4, b"DXT1", 0, [0; 4]),
            PixelFormat::Bc2 => (4, b"DXT3", 0, [0; 4]),
            PixelFormat::Bc3 => (4, b"DXT5", 0, [0; 4]),
            PixelFormat::Bgra8 => (0x40, &[0; 4], 32, [0xff_0000, 0xff00, 0xff, 0xff00_0000]),
            PixelFormat::Bgr5A1 => (0x40, &[0; 4], 16, [0x7c00, 0x3e0, 0x1f, 0x8000]),
            PixelFormat::L16 => (0x40, &[0; 4], 16, [0xffff, 0, 0, 0]),
        };
        let mut out = b"DDS ".to_vec();
        let count = levels.len() as u32;
        let head = [124, 0, height, width, 0, 0, count];
        out.extend(head.iter().flat_map(|v| v.to_le_bytes()));
        out.extend([0; 44]);
        out.extend(32u32.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend(fourcc);
        out.extend(bits.to_le_bytes());
        out.extend(masks.iter().flat_map(|v| v.to_le_bytes()));
        out.extend([0; 20]);
        for (level, &[r, g, b]) in levels.iter().enumerate() {
            let [w, h] = [width, height].map(|s| (s >> level).max(1) as usize);
            let block = block(&[[r, g, b, 255]; 16]);
            let count = w.div_ceil(4) * h.div_ceil(4);
            match format {
                PixelFormat::Bc1 => out.extend(std::iter::repeat_n(block, count).flatten()),
                PixelFormat::Bc2 | PixelFormat::Bc3 => {
                    for _ in 0..count {
                        out.extend([0xff; 8]);
                        out.extend(block);
                    }
                }
                PixelFormat::Bgra8 => {
                    out.extend(std::iter::repeat_n([b, g, r, 255], w * h).flatten());
                }
                PixelFormat::Bgr5A1 => {
                    let five = |c: u8| u16::from(c >> 3);
                    let v = 0x8000 | five(r) << 10 | five(g) << 5 | five(b);
                    out.extend(std::iter::repeat_n(v.to_le_bytes(), w * h).flatten());
                }
                PixelFormat::L16 => {
                    out.extend(std::iter::repeat_n([0, r], w * h).flatten());
                }
            }
        }
        out
    }

    /// The colors of the levels of a layer, one pixel of each.
    fn colors(data: &[u8]) -> Vec<[u8; 3]> {
        let mut at = 0;
        (0..LEVELS)
            .map(|n| {
                let pixels = decode(PixelFormat::Bc1, &data[at..at + 8], [4, 4]).unwrap();
                at += blocks(SIDE >> n) * 8;
                [0, 1, 2].map(|c| pixels[0][c])
            })
            .collect()
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 8)
    }

    fn full() -> usize {
        (0..LEVELS).map(|n| blocks(SIDE >> n) * 8).sum()
    }

    const RED: [u8; 3] = [200, 40, 40];

    #[test]
    fn a_texture_of_the_right_shape_is_taken_as_it_is() {
        let file = dds(PixelFormat::Bc1, [1024, 1024], &[RED; 11]);
        let layer = layer(&file).unwrap();
        assert_eq!(layer.data, file[128..]);
        assert_eq!(layer.source, "1024x1024 BC1, 11 levels");
        assert!(layer.changes.is_empty());
    }

    #[test]
    fn a_larger_texture_gives_its_smaller_levels() {
        let mut levels = [RED; 12];
        levels[0] = [0, 0, 200];
        let file = dds(PixelFormat::Bc1, [2048, 2048], &levels);
        let layer = layer(&file).unwrap();
        assert_eq!(layer.data.len(), full());
        assert!(layer.data.ends_with(&file[file.len() - 8 * 3..]));
        assert!(colors(&layer.data).iter().all(|&c| near(c, RED)));
        assert!(layer.changes.is_empty());
    }

    #[test]
    fn a_smaller_texture_is_made_larger_and_keeps_its_levels() {
        let file = dds(PixelFormat::Bc1, [512, 512], &[RED; 10]);
        let layer = layer(&file).unwrap();
        assert_eq!(layer.data.len(), full());
        assert_eq!(layer.data[blocks(1024) * 8..], file[128..]);
        assert!(colors(&layer.data).iter().all(|&c| near(c, RED)));
        assert_eq!(layer.changes, ["1024x1024 made from 512x512"]);
    }

    #[test]
    fn missing_levels_are_made_also_for_odd_sizes() {
        for size in [[1024, 1024], [2048, 1024], [300, 200], [1, 1]] {
            let file = dds(PixelFormat::Bc1, size, &[RED]);
            let layer = layer(&file).unwrap();
            assert_eq!(layer.data.len(), full(), "{size:?}");
            assert!(
                colors(&layer.data).iter().all(|&c| near(c, RED)),
                "{size:?}"
            );
        }
    }

    #[test]
    fn every_format_keeps_its_color() {
        use PixelFormat::{Bc2, Bc3, Bgr5A1, Bgra8, L16};
        for format in [Bc2, Bc3, Bgra8, Bgr5A1, L16] {
            let file = dds(format, [1024, 1024], &[RED; 11]);
            let layer = layer(&file).unwrap();
            let wanted = if format == L16 { [RED[0]; 3] } else { RED };
            assert_eq!(layer.data.len(), full(), "{format:?}");
            assert!(
                colors(&layer.data).iter().all(|&c| near(c, wanted)),
                "{format:?}"
            );
            assert!(!layer.changes.is_empty(), "{format:?}");
        }
    }

    #[test]
    fn color_blocks_of_bc3_look_the_same_in_bc1() {
        // Colors in either order and twice the same, with every index.
        for (a, b) in [(0xf800u16, 0x001fu16), (0x001f, 0xf800), (0x07e0, 0x07e0)] {
            let mut block = [0u8; 8];
            block[..2].copy_from_slice(&a.to_le_bytes());
            block[2..4].copy_from_slice(&b.to_le_bytes());
            block[4..].copy_from_slice(&[0xe4, 0x1b, 0x4e, 0xb1]);
            let as_bc3 = [&[0xff; 8][..], &block].concat();
            let wanted = decode(PixelFormat::Bc3, &as_bc3, [4, 4]).unwrap();
            let got = decode(PixelFormat::Bc1, &opaque(&block), [4, 4]).unwrap();
            assert_eq!(got, wanted, "{a:x} {b:x}");
        }
    }

    #[test]
    fn the_compressor_keeps_two_colors_apart() {
        let pixels: [Pixel; 16] = std::array::from_fn(|i| {
            if i < 8 {
                [200, 40, 40, 255]
            } else {
                [20, 180, 60, 255]
            }
        });
        let out = decode(PixelFormat::Bc1, &block(&pixels), [4, 4]).unwrap();
        for (got, wanted) in out.iter().zip(pixels) {
            assert!(near(
                [got[0], got[1], got[2]],
                [wanted[0], wanted[1], wanted[2]]
            ));
        }
    }

    #[test]
    fn a_plain_layer_has_all_levels() {
        let data = plain([255, 0, 255]);
        assert_eq!(data.len(), full());
        assert!(colors(&data).iter().all(|&c| near(c, [255, 0, 255])));
    }
}

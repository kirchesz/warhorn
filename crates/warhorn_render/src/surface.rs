//! What the surface of a material is like: its relief, and where it shines.
//!
//! For the shine the game has a picture, with a number that says how strongly,
//! and one that says how sharply. The renderer wants a roughness and a picture
//! of the reflectance.

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use warhorn_formats::brf::Material;
use warhorn_formats::dds::{Dds, PixelFormat};

use crate::convert::{self, repeating};
use crate::tableau::{Pixel, decode};

/// Places of the textures of a material. The second one is another color, such
/// as an older face, the fourth what is mirrored.
pub const RELIEF: usize = 2;
pub const GLOSS: usize = 4;

/// Pictures of gloss are not kept larger than this.
const SIDE: usize = 512;

/// Where the gloss of a material comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The colors of its fifth texture.
    Colors,
    /// The alpha of its first one.
    Alpha,
}

/// How a material shines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gloss<'a> {
    pub texture: &'a str,
    pub source: Source,
    /// Four numbers of the material: the higher the first, the smaller and
    /// sharper the light. The others are multiplied with the picture.
    pub power: f32,
    pub strength: f32,
}

/// What texture a material has at a place.
pub fn texture(material: &Material, place: usize) -> Option<&str> {
    let name = material.textures.get(place)?.as_str();
    (name != "none" && !name.is_empty()).then_some(name)
}

/// `None` for what does not shine. Which materials do is guessed from the names
/// of their shaders and from their textures.
pub fn of(material: &Material) -> Option<Gloss<'_>> {
    let [power, colors @ ..] = material.parameters;
    let strength = colors.iter().sum::<f32>() / 3.0;
    let shader = material.shader.to_ascii_lowercase();
    if !(power > 0.0 && strength > 0.0) || shader.contains("nospec") {
        return None;
    }
    let (texture, source) = match texture(material, GLOSS) {
        Some(name) => (name, Source::Colors),
        None if ["iron", "specular"].iter().any(|k| shader.contains(k)) => {
            (texture(material, 0)?, Source::Alpha)
        }
        None => return None,
    };
    Some(Gloss {
        texture,
        source,
        power,
        strength,
    })
}

impl Gloss<'_> {
    /// The roughness of a surface whose light is about as sharp.
    pub fn roughness(&self) -> f32 {
        /// The shine has a wider edge here, so it begins narrower.
        const NARROW: f32 = 0.8;
        (2.0 / (self.power.max(1.0) + 2.0)).powf(0.25) * NARROW
    }

    /// The reflectance of a pixel, from 0 to 1. In the original colors are mixed
    /// as they are stored, hence the exponent. `PART` is an estimate: with it
    /// leather looks as in pictures of the original. With more it turns gray,
    /// since here the light from all around is mirrored as well.
    fn reflectance(&self, pixel: Pixel) -> u8 {
        /// The light that comes back from straight ahead at a reflectance of 1.
        const MOST: f32 = 0.16;
        const PART: f32 = 0.12;
        let [r, g, b, a] = pixel.map(|v| f32::from(v) / 255.0);
        let value = match self.source {
            Source::Colors => (r + g + b) / 3.0,
            Source::Alpha => a,
        };
        let added = (value * self.strength).min(1.0).powf(2.2);
        let straight = added * 8.0 / (self.power.max(1.0) + 2.0);
        ((straight * PART / MOST).sqrt().min(1.0) * 255.0).round() as u8
    }

    /// Makes the picture of the reflectance, which is its alpha. `None` if
    /// nothing in it shines or it cannot be read.
    pub fn image(&self, data: &[u8]) -> Option<Image> {
        let dds = Dds::parse(data).ok()?;
        if self.source == Source::Alpha
            && !matches!(
                dds.format,
                PixelFormat::Bc2 | PixelFormat::Bc3 | PixelFormat::Bgra8
            )
        {
            return None;
        }
        let size = |level: usize| [dds.width, dds.height].map(|s| (s as usize >> level).max(1));
        let whole = |level: usize| size(level).iter().all(|s| s.is_multiple_of(4));
        let first = (0..dds.levels.len())
            .find(|&l| size(l).iter().all(|&s| s <= SIDE))
            .filter(|&l| whole(l))
            .or_else(|| whole(0).then_some(0))?;
        let mut blocks = Vec::new();
        let mut shines = false;
        for level in first..dds.levels.len() {
            let pixels = decode(
                dds.format,
                data.get(dds.levels[level].clone())?,
                size(level),
            )?;
            let values: Vec<u8> = pixels.into_iter().map(|p| self.reflectance(p)).collect();
            shines |= values.iter().any(|v| *v > 0);
            compress(&values, size(level), &mut blocks);
        }
        if !shines {
            return None;
        }
        let [width, height] = size(first).map(|s| s as u32);
        let mut image = Image::new_uninit(
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            TextureFormat::Bc3RgbaUnorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.texture_descriptor.mip_level_count = (dds.levels.len() - first) as u32;
        image.data = Some(blocks);
        image.sampler = repeating();
        Some(image)
    }
}

/// The picture of a relief. Most are as usual, with a direction in red, green
/// and blue. In others, DXT5 without red and blue, alpha has what red has
/// elsewhere, and blue has to be worked out.
pub fn relief(data: &[u8]) -> Option<Image> {
    let dds = Dds::parse(data).ok()?;
    let size = |level: usize| [dds.width, dds.height].map(|s| (s as usize >> level).max(1));
    let last = dds.levels.len().checked_sub(1)?;
    let read = |level: usize| {
        decode(
            dds.format,
            data.get(dds.levels[level].clone())?,
            size(level),
        )
    };
    let is_packed =
        dds.format == PixelFormat::Bc3 && read(last)?.iter().all(|[r, _, b, _]| *r < 32 && *b < 32);
    let mut image = convert::image(data, &dds, true)?;
    if !is_packed {
        return Some(image);
    }
    let mut blocks = Vec::new();
    for (level, place) in dds.levels.iter().enumerate() {
        let bytes = data.get(place.clone())?;
        let green: Vec<u8> = read(level)?.iter().map(|p| p[1]).collect();
        let green = tiles(&green, size(level));
        for (block, green) in bytes.as_chunks::<16>().0.iter().zip(green) {
            // Alpha is stored in the same way as each of the two directions.
            blocks.extend(&block[..8]);
            blocks.extend(shades(green));
        }
    }
    image.data = Some(blocks);
    image.texture_descriptor.format = TextureFormat::Bc5RgUnorm;
    Some(image)
}

/// Cuts a level into blocks of 4x4. What hangs over its edge repeats the edge.
fn tiles(values: &[u8], [width, height]: [usize; 2]) -> impl Iterator<Item = [u8; 16]> {
    let corners = (0..height)
        .step_by(4)
        .flat_map(move |top| (0..width).step_by(4).map(move |left| (left, top)));
    corners.map(move |(left, top)| {
        std::array::from_fn(|i| {
            let (x, y) = (left + i % 4, top + i / 4);
            values[y.min(height - 1) * width + x.min(width - 1)]
        })
    })
}

/// Packs 16 numbers as the alpha of BC3 or a channel of BC5.
fn shades(block: [u8; 16]) -> [u8; 8] {
    let high = block.iter().copied().max().unwrap_or(0);
    let low = block.iter().copied().min().unwrap_or(0);
    let span = u32::from(high - low).max(1);
    let bits = block.iter().enumerate().fold(0u64, |bits, (i, value)| {
        // Steps down from the highest: 0 is the first number, 7 the second, and
        // those between them follow.
        let step = (u32::from(high - value) * 7 + span / 2) / span;
        let code = match step {
            0 => 0,
            7 => 1,
            step => step + 1,
        };
        bits | u64::from(code) << (3 * i)
    });
    let [a, b, c, d, e, f, ..] = bits.to_le_bytes();
    [high, low, a, b, c, d, e, f]
}

/// Packs one level into the alpha of white BC3 blocks.
fn compress(values: &[u8], size: [usize; 2], out: &mut Vec<u8>) {
    for block in tiles(values, size) {
        out.extend(shades(block));
        out.extend([255, 255, 255, 255, 0, 0, 0, 0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(shader: &str, textures: [&str; 5], parameters: [f32; 4]) -> Material {
        Material {
            name: "one".into(),
            flags: 0,
            shader: shader.into(),
            textures: textures.map(str::to_owned),
            parameters,
        }
    }

    #[test]
    fn names_and_places_say_what_shines() {
        let numbers = [16.0, 10.0, 10.0, 10.0];
        let five = ["a", "none", "b", "none", "c"];
        let armor = material("specular_shader_skin_bump_high", five, numbers);
        let gloss = of(&armor).unwrap();
        assert_eq!((gloss.texture, gloss.source), ("c", Source::Colors));
        assert_eq!((gloss.power, gloss.strength), (16.0, 10.0));
        assert_eq!(texture(&armor, RELIEF), Some("b"));
        assert_eq!(texture(&armor, 1), None);
        let one = ["a", "none", "none", "none", "none"];
        let iron = material("iron_shader", one, numbers);
        assert_eq!(of(&iron).unwrap().source, Source::Alpha);
        let wool = material("standart_shader_nobump_nospec", one, numbers);
        assert_eq!(of(&wool), None);
        let dull = material("iron_shader", one, [16.0, 0.0, 0.0, 0.0]);
        assert_eq!(of(&dull), None);
    }

    #[test]
    fn sharper_light_means_a_smoother_surface() {
        let gloss = |power| Gloss {
            texture: "a",
            source: Source::Colors,
            power,
            strength: 1.0,
        };
        assert!((gloss(16.0).roughness() - 0.462).abs() < 0.001);
        assert!(gloss(30.0).roughness() < gloss(16.0).roughness());
        assert_eq!(gloss(16.0).reflectance([0, 0, 0, 255]), 0);
        let some = [30, 60, 120].map(|v| gloss(16.0).reflectance([v, v, v, 0]));
        assert!(some[0] < some[1] && some[1] < some[2], "{some:?}");
    }

    /// A DXT5 file of 4x4 pixels, all with the same color and alpha.
    fn dds(alpha: u8, color: u16) -> Vec<u8> {
        let mut file = vec![0; 128];
        let mut put = |at: usize, value: u32| {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        put(0, u32::from_le_bytes(*b"DDS "));
        put(4, 124);
        for at in [12, 16] {
            put(at, 4);
        }
        put(28, 1);
        put(76, 32);
        put(80, 4);
        put(84, u32::from_le_bytes(*b"DXT5"));
        file.extend([alpha, alpha, 0, 0, 0, 0, 0, 0]);
        file.extend(color.to_le_bytes());
        file.extend(color.to_le_bytes());
        file.extend([0; 4]);
        file
    }

    #[test]
    fn relief_without_red_and_blue_is_unpacked() {
        // Green is in the middle, 32 of 63.
        let packed = relief(&dds(200, 32 << 5)).unwrap();
        assert_eq!(packed.texture_descriptor.format, TextureFormat::Bc5RgUnorm);
        let data = packed.data.unwrap();
        assert_eq!((data.len(), data[0]), (16, 200));
        assert!((128..=131).contains(&data[8]), "{}", data[8]);
        let usual = relief(&dds(200, 16 << 11 | 32 << 5 | 31)).unwrap();
        assert_eq!(usual.texture_descriptor.format, TextureFormat::Bc3RgbaUnorm);
    }

    #[test]
    fn what_was_packed_can_be_read() {
        let values: Vec<u8> = (0..32).map(|i| i * 8).collect();
        let mut packed = Vec::new();
        compress(&values, [8, 4], &mut packed);
        let read = decode(PixelFormat::Bc3, &packed, [8, 4]).unwrap();
        for (value, pixel) in values.iter().zip(read) {
            assert_eq!(&pixel[..3], [255; 3]);
            assert!(value.abs_diff(pixel[3]) <= 16, "{value} is {}", pixel[3]);
        }
        // Levels smaller than a block still take one.
        let mut packed = Vec::new();
        compress(&[7, 9], [2, 1], &mut packed);
        assert_eq!(packed.len(), 16);
    }
}

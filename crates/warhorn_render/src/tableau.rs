//! Paints flat meshes over each other into a texture, for arms on shields and
//! armor. It happens on the processor, once for each picture.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use warhorn_formats::dds::{Dds, PixelFormat};

use crate::Library;
use crate::convert::repeating;

/// A mesh in the picture, in the axes of Warband: x goes right and y up, and
/// what has a higher z covers the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub mesh: String,
    pub place: Mat4,
    /// `0xAARRGGBB`
    pub color: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Painting {
    pub size: [u32; 2],
    /// Width and height of what is seen around zero.
    pub view: [f32; 2],
    pub background: u32,
    pub layers: Vec<Layer>,
}

pub(crate) type Pixel = [u8; 4];

/// A texture that can be read, with all its levels.
pub struct Picture {
    levels: Vec<([usize; 2], Vec<Pixel>)>,
}

fn five_six_five(color: u16) -> [i32; 3] {
    let (r, g, b) = (color >> 11, color >> 5 & 0x3f, color & 0x1f);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2].map(i32::from)
}

/// The colors of a block of 4x4 pixels.
fn colors(block: &[u8], has_holes: bool) -> [Pixel; 16] {
    let [low, high] = [0, 2].map(|at| u16::from_le_bytes([block[at], block[at + 1]]));
    let (a, b) = (five_six_five(low), five_six_five(high));
    let mix = |x: i32, y: i32, whole: i32| {
        let [r, g, b] = [0, 1, 2].map(|i| ((a[i] * x + b[i] * y) / whole) as u8);
        [r, g, b, 255]
    };
    let palette = if low > high || !has_holes {
        [mix(1, 0, 1), mix(0, 1, 1), mix(2, 1, 3), mix(1, 2, 3)]
    } else {
        [mix(1, 0, 1), mix(0, 1, 1), mix(1, 1, 2), [0; 4]]
    };
    let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    std::array::from_fn(|i| palette[(bits >> (2 * i) & 3) as usize])
}

/// The alpha of a block of 4x4 pixels in DXT5.
fn alphas(block: &[u8]) -> [u8; 16] {
    let (a, b) = (u32::from(block[0]), u32::from(block[1]));
    let palette: [u32; 8] = std::array::from_fn(|i| match i as u32 {
        0 => a,
        1 => b,
        i if a > b => ((8 - i) * a + (i - 1) * b) / 7,
        6 => 0,
        7 => 255,
        i => ((6 - i) * a + (i - 1) * b) / 5,
    });
    let bits = (0..6).fold(0u64, |all, i| all | u64::from(block[2 + i]) << (8 * i));
    std::array::from_fn(|i| palette[(bits >> (3 * i) & 7) as usize] as u8)
}

/// The pixels of a level, red first.
pub(crate) fn decode(
    format: PixelFormat,
    data: &[u8],
    [width, height]: [usize; 2],
) -> Option<Vec<Pixel>> {
    let mut out = vec![[0; 4]; width * height];
    let length = match format {
        PixelFormat::Bc1 => 8,
        PixelFormat::Bc2 | PixelFormat::Bc3 => 16,
        PixelFormat::Bgra8 => {
            for (pixel, source) in out.iter_mut().zip(data.as_chunks::<4>().0) {
                *pixel = [source[2], source[1], source[0], source[3]];
            }
            return Some(out);
        }
        PixelFormat::Bgr5A1 => {
            for (pixel, source) in out.iter_mut().zip(data.as_chunks::<2>().0) {
                let v = u16::from_le_bytes(*source);
                let five = |shift: u16| {
                    let c = (v >> shift & 31) as u8;
                    c << 3 | c >> 2
                };
                *pixel = [five(10), five(5), five(0), 255 * (v >> 15) as u8];
            }
            return Some(out);
        }
        PixelFormat::L16 => {
            for (pixel, source) in out.iter_mut().zip(data.as_chunks::<2>().0) {
                *pixel = [source[1], source[1], source[1], 255];
            }
            return Some(out);
        }
    };
    let across = width.div_ceil(4);
    for (index, block) in data.chunks_exact(length).enumerate() {
        let mut pixels = colors(&block[length - 8..], format == PixelFormat::Bc1);
        match format {
            PixelFormat::Bc3 => {
                for (pixel, alpha) in pixels.iter_mut().zip(alphas(block)) {
                    pixel[3] = alpha;
                }
            }
            PixelFormat::Bc2 => {
                for (i, pixel) in pixels.iter_mut().enumerate() {
                    pixel[3] = (block[i / 2] >> (4 * (i % 2)) & 0xf) * 17;
                }
            }
            _ => {}
        }
        let corner = [index % across * 4, index / across * 4];
        for (i, pixel) in pixels.into_iter().enumerate() {
            let (x, y) = (corner[0] + i % 4, corner[1] + i / 4);
            if x < width && y < height {
                out[y * width + x] = pixel;
            }
        }
    }
    Some(out)
}

impl Picture {
    pub fn read(data: &[u8]) -> Option<Self> {
        let dds = Dds::parse(data).ok()?;
        let levels = (dds.levels.iter().enumerate()).map(|(level, range)| {
            let size = [dds.width, dds.height].map(|side| (side as usize >> level).max(1));
            Some((size, decode(dds.format, data.get(range.clone())?, size)?))
        });
        Some(Self {
            levels: levels.collect::<Option<_>>()?,
        })
    }

    /// The smooth color at a point; the texture repeats.
    fn at(&self, uv: Vec2, level: usize) -> Vec4 {
        let (size, pixels) = &self.levels[level.min(self.levels.len() - 1)];
        let side = Vec2::new(size[0] as f32, size[1] as f32);
        let point = uv * side - 0.5;
        let (corner, part) = (point.floor(), point - point.floor());
        let pixel = |x: f32, y: f32| {
            let x = (corner.x + x).rem_euclid(side.x) as usize % size[0];
            let y = (corner.y + y).rem_euclid(side.y) as usize % size[1];
            Vec4::from_array(pixels[y * size[0] + x].map(f32::from))
        };
        let above = pixel(0.0, 0.0).lerp(pixel(1.0, 0.0), part.x);
        let below = pixel(0.0, 1.0).lerp(pixel(1.0, 1.0), part.x);
        above.lerp(below, part.y)
    }

    /// The level whose pixels are about as large as those of the picture.
    fn level(&self, points: &[Vec2; 3], uvs: &[Vec2; 3]) -> usize {
        let area = |[a, b, c]: &[Vec2; 3]| (*b - *a).perp_dot(*c - *a).abs();
        let [width, height] = self.levels[0].0;
        let texels = area(uvs) * (width * height) as f32;
        let ratio = (texels / area(points).max(1e-6)).sqrt();
        ratio.max(1.0).log2().round() as usize
    }
}

fn color(value: u32) -> Vec4 {
    let [b, g, r, a] = value.to_le_bytes();
    Vec4::new(r.into(), g.into(), b.into(), a.into())
}

struct Canvas {
    size: [usize; 2],
    pixels: Vec<Pixel>,
}

impl Canvas {
    fn new([width, height]: [usize; 2], background: u32) -> Self {
        let [b, g, r, _] = background.to_le_bytes();
        Self {
            size: [width, height],
            pixels: vec![[r, g, b, 255]; width * height],
        }
    }

    /// Paints a triangle whose corners are in pixels. The color goes from 0
    /// to 255.
    fn triangle(&mut self, points: [Vec2; 3], uvs: [Vec2; 3], tint: Vec4, picture: &Picture) {
        let [a, b, c] = points;
        let whole = (b - a).perp_dot(c - a);
        if whole.abs() < 1e-6 {
            return;
        }
        let level = picture.level(&points, &uvs);
        let edge = Vec2::new(self.size[0] as f32, self.size[1] as f32);
        let low = a.min(b).min(c).floor().clamp(Vec2::ZERO, edge).as_uvec2();
        let high = a.max(b).max(c).ceil().clamp(Vec2::ZERO, edge).as_uvec2();
        for y in low.y..high.y {
            for x in low.x..high.x {
                let point = Vec2::new(x as f32, y as f32) + 0.5;
                let v = (point - a).perp_dot(c - a) / whole;
                let w = (b - a).perp_dot(point - a) / whole;
                if v < 0.0 || w < 0.0 || v + w > 1.0 {
                    continue;
                }
                let uv = uvs[0] * (1.0 - v - w) + uvs[1] * v + uvs[2] * w;
                let new = picture.at(uv, level) * tint / 255.0;
                let pixel = &mut self.pixels[y as usize * self.size[0] + x as usize];
                let old = Vec4::from_array(pixel.map(f32::from));
                let mixed = old.lerp(new, new.w / 255.0).round();
                *pixel = [mixed.x as u8, mixed.y as u8, mixed.z as u8, 255];
            }
        }
    }

    /// The picture with all its smaller versions.
    fn finish(self) -> Image {
        let [mut width, mut height] = self.size;
        let size = Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        };
        let mut all: Vec<u8> = self.pixels.iter().flatten().copied().collect();
        let mut last = self.pixels;
        let mut levels = 1;
        while width > 1 || height > 1 {
            let [w, h] = [width, height].map(|side| (side / 2).max(1));
            let next = (0..w * h).map(|i| {
                let (x, y) = (i % w * 2, i / w * 2);
                let corners = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                    let (x, y) = ((x + dx).min(width - 1), (y + dy).min(height - 1));
                    last[y * width + x]
                });
                [0, 1, 2, 3]
                    .map(|c| (corners.iter().map(|p| u32::from(p[c])).sum::<u32>() / 4) as u8)
            });
            last = next.collect();
            (width, height) = (w, h);
            all.extend(last.iter().flatten());
            levels += 1;
        }
        let mut image = Image::new_uninit(
            size,
            TextureDimension::D2,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.texture_descriptor.mip_level_count = levels;
        image.data = Some(all);
        image.sampler = repeating();
        image
    }
}

impl Library {
    /// The texture of a material, to be read by the processor.
    fn picture(&mut self, material: &str) -> Option<std::sync::Arc<Picture>> {
        let texture = self.data.material(material)?.textures.first()?.clone();
        if let Some(known) = self.pictures.get(&texture) {
            return known.clone();
        }
        let data = (self.data.texture(&texture)).and_then(|file| self.game.read(file).ok());
        let picture = data.and_then(|data| Picture::read(&data)).map(Into::into);
        if picture.is_none() {
            self.missing.insert(format!("texture {texture} for arms"));
        }
        self.pictures.insert(texture, picture.clone());
        picture
    }

    fn draw(&mut self, painting: &Painting) -> Canvas {
        let size = painting.size.map(|side| side.clamp(1, 2048) as usize);
        let mut canvas = Canvas::new(size, painting.background);
        let scale = Vec2::new(size[0] as f32, size[1] as f32) / Vec2::from(painting.view);
        let middle = Vec2::new(size[0] as f32, size[1] as f32) / 2.0;
        let mut layers: Vec<&Layer> = painting.layers.iter().collect();
        layers.sort_by(|a, b| a.place.w_axis.z.total_cmp(&b.place.w_axis.z));
        for layer in layers {
            for mesh in self
                .data
                .model(&layer.mesh, 0)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
            {
                let Some(picture) = self.picture(&mesh.material) else {
                    continue;
                };
                let corner = |index: u32| {
                    let vertex = mesh.vertices.get(index as usize)?;
                    let place = mesh.positions.get(vertex.position as usize)?;
                    let point = layer.place.transform_point3(Vec3::from(*place)).truncate();
                    let uv = Vec2::new(vertex.uv[0], 1.0 - vertex.uv[1]);
                    let point = middle + point * scale * Vec2::new(1.0, -1.0);
                    Some((point, uv, color(vertex.color)))
                };
                for triangle in &mesh.triangles {
                    let [Some(a), Some(b), Some(c)] = triangle.map(corner) else {
                        continue;
                    };
                    let tint = a.2 * color(layer.color) / 255.0;
                    canvas.triangle([a.0, b.0, c.0], [a.1, b.1, c.1], tint, &picture);
                }
            }
        }
        canvas
    }

    /// A material with a painting in the place of its texture. The same
    /// painting is made only once.
    pub fn painted(
        &mut self,
        material: &str,
        painting: &Painting,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let key = format!("{material} {painting:?}");
        if let Some(known) = self.paintings.get(&key) {
            return known.clone();
        }
        let plain = self.material(material, images, materials);
        let mut new = materials.get(&plain).cloned().unwrap_or_default();
        new.base_color = Color::WHITE;
        new.alpha_mode = AlphaMode::Opaque;
        new.base_color_texture = Some(images.add(self.draw(painting).finish()));
        let handle = materials.add(new);
        self.paintings.insert(key, handle.clone());
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_have_two_colors_and_mixtures() {
        // Red and blue, and the four pixels of the first row take them all.
        let block = [0x00, 0xf8, 0x1f, 0x00, 0b1110_0100, 0, 0, 0];
        let pixels = colors(&block, true);
        assert_eq!(pixels[0], [255, 0, 0, 255]);
        assert_eq!(pixels[1], [0, 0, 255, 255]);
        assert_eq!(pixels[2], [170, 0, 85, 255]);
        assert_eq!(pixels[3], [85, 0, 170, 255]);
        // The other way round, the last one is a hole.
        let block = [0x1f, 0x00, 0x00, 0xf8, 0b1110_0100, 0, 0, 0];
        assert_eq!(colors(&block, true)[3], [0; 4]);
        assert_eq!(colors(&block, false)[3][3], 255);
        let alpha = [255, 0, 0b1000_1000, 0, 0, 0, 0, 0];
        assert_eq!(alphas(&alpha)[..3], [255, 0, 218]);
    }

    #[test]
    fn what_is_higher_covers_the_rest() {
        let picture = |pixel| Picture {
            levels: vec![([1, 1], vec![pixel])],
        };
        let mut canvas = Canvas::new([8, 8], 0xff00_00ff);
        let half = [Vec2::ZERO, Vec2::new(8.0, 0.0), Vec2::new(0.0, 8.0)];
        let white = Vec4::splat(255.0);
        canvas.triangle(half, [Vec2::ZERO; 3], white, &picture([255, 0, 0, 255]));
        assert_eq!(canvas.pixels[0], [255, 0, 0, 255]);
        // The other half still shows the background.
        assert_eq!(canvas.pixels[63], [0, 0, 255, 255]);
        canvas.triangle(half, [Vec2::ZERO; 3], white, &picture([0, 0, 0, 0]));
        assert_eq!(canvas.pixels[0], [255, 0, 0, 255]);
        let image = canvas.finish();
        assert_eq!(image.texture_descriptor.mip_level_count, 4);
        assert_eq!(image.data.unwrap().len(), (64 + 16 + 4 + 1) * 4);
    }
}

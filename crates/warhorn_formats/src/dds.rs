//! DDS textures, limited to the pixel formats that Warband uses.

use std::ops::Range;

use crate::Result;
use crate::reader::Reader;

const HEADER_SIZE: u32 = 124;
const PIXEL_FORMAT_FOURCC: u32 = 0x4;
const CUBE_MAP: u32 = 0xFE00;
const VOLUME: u32 = 0x20_0000;
const MAX_SIDE: u32 = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PixelFormat {
    /// DXT1
    Bc1,
    /// DXT3
    Bc2,
    /// DXT5
    Bc3,
    /// 8 bits each of blue, green, red, alpha
    Bgra8,
    /// 5 bits each of blue, green, red, then 1 bit of alpha
    Bgr5A1,
    /// 16-bit grayscale
    L16,
}

impl PixelFormat {
    fn level_size(self, width: u32, height: u32) -> usize {
        let (width, height) = (width as usize, height as usize);
        let blocks = width.div_ceil(4) * height.div_ceil(4);
        match self {
            Self::Bc1 => blocks * 8,
            Self::Bc2 | Self::Bc3 => blocks * 16,
            Self::Bgra8 => width * height * 4,
            Self::Bgr5A1 | Self::L16 => width * height * 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dds {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    /// Byte ranges of the mip levels in the file, largest level first.
    pub levels: Vec<Range<usize>>,
}

impl Dds {
    /// Parses the header and locates the pixels without copying them.
    ///
    /// Bytes after the last level are allowed: some textures have padding.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let r = &mut Reader::new(data);
        if r.bytes(4)? != b"DDS " || r.u32()? != HEADER_SIZE {
            return r.error("not a DDS file");
        }
        let _flags = r.u32()?;
        let height = r.u32()?;
        let width = r.u32()?;
        let _pitch = r.u32()?;
        let depth = r.u32()?;
        let level_count = r.u32()?.max(1);
        r.bytes(44)?; // reserved
        r.bytes(4)?; // size of the pixel format block
        let pixel_flags = r.u32()?;
        let fourcc = r.bytes(4)?;
        let bits = r.u32()?;
        let masks = [r.u32()?, r.u32()?, r.u32()?, r.u32()?];
        let _caps = r.u32()?;
        let caps2 = r.u32()?;
        r.bytes(12)?; // reserved

        if caps2 & CUBE_MAP != 0 {
            return r.error("cube maps are not supported");
        }
        // Some flat textures are saved as volumes with a single slice.
        if caps2 & VOLUME != 0 && depth > 1 {
            return r.error("volume textures are not supported");
        }
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return r.error(format!("texture size {width}x{height} is not plausible"));
        }
        if level_count > width.max(height).ilog2() + 1 {
            return r.error(format!(
                "{level_count} levels are too many for {width}x{height}"
            ));
        }

        let format = if pixel_flags & PIXEL_FORMAT_FOURCC != 0 {
            match fourcc {
                b"DXT1" => PixelFormat::Bc1,
                b"DXT3" => PixelFormat::Bc2,
                b"DXT5" => PixelFormat::Bc3,
                other => {
                    return r.error(format!(
                        "compression {:?} is not supported",
                        String::from_utf8_lossy(other)
                    ));
                }
            }
        } else {
            match (bits, masks) {
                (32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]) => PixelFormat::Bgra8,
                (16, [0x7C00, 0x3E0, 0x1F, 0x8000]) => PixelFormat::Bgr5A1,
                (16, [0xFFFF, 0, 0, 0]) => PixelFormat::L16,
                _ => {
                    return r.error(format!(
                        "{bits}-bit pixels with masks {masks:x?} are not supported"
                    ));
                }
            }
        };

        let mut levels = Vec::new();
        for level in 0..level_count {
            let side = |full: u32| (full >> level).max(1);
            let start = r.pos();
            r.bytes(format.level_size(side(width), side(height)))?;
            levels.push(start..r.pos());
        }
        Ok(Self {
            width,
            height,
            format,
            levels,
        })
    }
}

//! Terrain codes: `0x` and five or six 32-bit numbers in hex, last key first.

/// Which climate a scene has. Numbers that scenes do not use are `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Steppe,
    Plain,
    Snow,
    Desert,
    SteppeForest,
    Forest,
    SnowForest,
    DesertForest,
    Other(u8),
}

impl Region {
    fn new(number: u32) -> Self {
        match number {
            2 => Self::Steppe,
            3 => Self::Plain,
            4 => Self::Snow,
            5 => Self::Desert,
            10 => Self::SteppeForest,
            11 => Self::Forest,
            12 => Self::SnowForest,
            13 => Self::DesertForest,
            other => Self::Other(other as u8),
        }
    }

    pub fn is_desert(self) -> bool {
        matches!(self, Self::Desert | Self::DesertForest)
    }

    pub fn is_snow(self) -> bool {
        matches!(self, Self::Snow | Self::SnowForest)
    }

    pub fn is_forest(self) -> bool {
        matches!(
            self,
            Self::SteppeForest | Self::Forest | Self::SnowForest | Self::DesertForest
        )
    }
}

/// The settings a scene's terrain is generated from.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainCode {
    pub terrain_seed: u32,
    pub river_seed: u32,
    pub flora_seed: u32,
    pub deep_water: bool,
    /// Meters along x and y.
    pub size: [u32; 2],
    pub shade_occluded: bool,
    pub place_river: bool,
    /// 0 to 1.27.
    pub valley: f32,
    /// Meters.
    pub hill_height: u32,
    pub ruggedness: u32,
    /// 0 to 1.27.
    pub vegetation: f32,
    pub region: Region,
    /// 0 to 3: the grid step is this plus 2 meters.
    pub detail: u32,
    pub disable_grass: bool,
}

/// Faces along one side of the grid.
const MIN_FACES: u32 = 40;
const MAX_FACES: u32 = 250;

impl TerrainCode {
    /// `None` if this is not a terrain code; scenes without one have `0`.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix("0x")?;
        if hex.is_empty() || hex.len() > 48 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut keys = [0u32; 6];
        let mut rest = hex;
        for key in &mut keys {
            let (head, tail) = rest.split_at(rest.len().saturating_sub(8));
            if !tail.is_empty() {
                *key = u32::from_str_radix(tail, 16).ok()?;
            }
            rest = head;
        }
        let bits = |key: usize, shift: u32, count: u32| (keys[key] >> shift) & ((1 << count) - 1);
        Some(Self {
            terrain_seed: bits(0, 0, 31),
            river_seed: bits(1, 0, 31),
            deep_water: bits(1, 31, 1) != 0,
            flora_seed: bits(2, 0, 31),
            size: [bits(3, 0, 10), bits(3, 10, 10)],
            shade_occluded: bits(3, 30, 1) != 0,
            place_river: bits(3, 31, 1) != 0,
            valley: bits(4, 0, 7) as f32 / 100.0,
            hill_height: bits(4, 7, 7),
            ruggedness: bits(4, 14, 7),
            vegetation: bits(4, 21, 7) as f32 / 100.0,
            region: Region::new(bits(4, 28, 4)),
            detail: bits(5, 0, 2),
            disable_grass: bits(5, 2, 2) != 0,
        })
    }

    /// The grid step in meters.
    pub fn cell(&self) -> f32 {
        self.detail as f32 + 2.0
    }

    /// Vertices along x and y.
    pub fn vertices(&self) -> [usize; 2] {
        (self.size).map(|s| ((s / (self.detail + 2)).clamp(MIN_FACES, MAX_FACES) + 1) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stored_last_first() {
        let code =
            TerrainCode::parse("0x00000001b0e2141980018c60000000070000000500000003").unwrap();
        assert_eq!(code.terrain_seed, 3);
        assert_eq!(code.river_seed, 5);
        assert_eq!(code.flora_seed, 7);
        assert!(code.place_river && !code.deep_water);
        assert_eq!(code.size, [96, 99]);
        assert_eq!(code.region, Region::Forest);
        assert_eq!(code.cell(), 3.0);
        assert_eq!(code.vertices(), [41, 41]);
    }

    #[test]
    fn short_codes_have_the_finest_grid() {
        let code = TerrainCode::parse("0x3000000000019190000000000000000000000001").unwrap();
        assert_eq!(code.region, Region::Plain);
        assert_eq!(code.cell(), 2.0);
        assert_eq!(code.size, [400, 100]);
    }

    #[test]
    fn other_values_are_not_codes() {
        assert_eq!(TerrainCode::parse("0"), None);
        assert_eq!(TerrainCode::parse("0xzz"), None);
    }
}

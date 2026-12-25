//! Plants and rocks that grow on generated terrain. They stand in colonies:
//! patches of one kind, shaped by noise.
//!
//! Density and look follow the original, but not the exact place of each
//! plant. Scenes that were edited store their trees anyway.

use warhorn_formats::text::FloraKind;

use crate::noise::{Noise, total};
use crate::random::Random;
use crate::{Ground, Region, TerrainCode};

// Flags of a plant kind. The high half is its density.
const ALIGN: i64 = 0x4_0000;
const GRASS: i64 = 0x8_0000;
const ON_GREEN: i64 = 0x10_0000;
const ROCK: i64 = 0x20_0000;
const TREE: i64 = 0x40_0000;
const GUARANTEED: i64 = 0x100_0000;

/// Nothing grows lower than this: it would stand in water.
const LOWEST: f32 = -0.3;

#[derive(Debug, Clone, PartialEq)]
pub struct Plant {
    /// Indices into the plant kinds and their variants.
    pub kind: usize,
    pub variant: usize,
    pub position: [f32; 3],
    /// The direction it grows in.
    pub up: [f32; 3],
    /// Radians.
    pub yaw: f32,
    pub scale: [f32; 3],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flora {
    pub grass: Vec<Plant>,
    /// Trees and rocks.
    pub plants: Vec<Plant>,
}

struct Colony {
    kind: usize,
    wavelength: f32,
    offset: [f32; 3],
    threshold: f32,
    density: f32,
}

/// Kinds that grow in a region carry this flag.
fn region_flag(region: Region) -> i64 {
    match region {
        Region::Steppe => 0x8,
        Region::Snow => 0x10,
        Region::Desert => 0x20,
        Region::Forest => 0x400,
        Region::SteppeForest => 0x800,
        Region::SnowForest => 0x1000,
        Region::DesertForest => 0x2000,
        Region::Plain | Region::Other(_) => 0x4,
    }
}

/// Fewest and most colonies of rocks, grass and trees.
fn colony_counts(region: Region) -> [[u32; 2]; 3] {
    match region {
        Region::Forest => [[2, 3], [4, 4], [2, 5]],
        Region::SnowForest => [[2, 2], [4, 4], [2, 2]],
        Region::SteppeForest => [[2, 4], [3, 3], [2, 5]],
        Region::DesertForest => [[2, 5], [3, 3], [2, 5]],
        Region::Desert => [[2, 5], [3, 3], [0, 0]],
        Region::Plain | Region::Steppe | Region::Snow | Region::Other(_) => {
            [[2, 5], [4, 4], [0, 2]]
        }
    }
}

fn colonies(
    class: i64,
    [fewest, most]: [u32; 2],
    region: Region,
    kinds: &[FloraKind],
    random: &mut Random,
) -> Vec<Colony> {
    let local: Vec<usize> = (0..kinds.len())
        .filter(|&i| kinds[i].flags & class != 0 && kinds[i].flags & region_flag(region) != 0)
        .filter(|&i| !kinds[i].variants.is_empty())
        .collect();
    if local.is_empty() {
        return Vec::new();
    }
    let count = fewest + random.below(most - fewest + 1);
    let guaranteed = (local.iter().copied()).filter(|&i| kinds[i].flags & GUARANTEED != 0);
    let mut chosen: Vec<usize> = guaranteed.take(count as usize).collect();
    while chosen.len() < count as usize {
        chosen.push(local[random.below(local.len() as u32) as usize]);
    }
    (chosen.into_iter())
        .map(|kind| {
            let offset = std::array::from_fn(|_| random.range(0.0, 10_000.0));
            let mut wavelength = random.range(50.0, 100.0);
            let mut threshold = random.range(0.0, 0.05);
            if class == GRASS {
                wavelength *= 0.45;
                threshold -= 0.11;
            } else if class == TREE && region.is_forest() {
                threshold -= 0.07;
            }
            let per_kind = (kinds[kind].flags >> 32) as f32 / 1000.0;
            let share = 3.0 / (count as f32 + 2.0);
            Colony {
                kind,
                wavelength,
                offset,
                threshold,
                density: (threshold + 0.4) * random.range(1.0, 2.0) * per_kind * 15.0 * share,
            }
        })
        .collect()
}

pub fn grow(ground: &Ground, code: &TerrainCode, kinds: &[FloraKind], noise: &Noise) -> Flora {
    let mut random = Random::new(code.flora_seed);
    let mut flora = Flora::default();
    let [rocks, grass, trees] = colony_counts(code.region);
    for (class, counts) in [(ROCK, rocks), (GRASS, grass), (TREE, trees)] {
        for colony in colonies(class, counts, code.region, kinds, &mut random) {
            let out = if class == GRASS {
                &mut flora.grass
            } else {
                &mut flora.plants
            };
            populate(ground, &colony, kinds, noise, &mut random, out);
        }
    }
    flora
}

fn populate(
    ground: &Ground,
    colony: &Colony,
    kinds: &[FloraKind],
    noise: &Noise,
    random: &mut Random,
    out: &mut Vec<Plant>,
) {
    let kind = &kinds[colony.kind];
    let is_grass = kind.flags & GRASS != 0;
    let per_triangle = colony.density * ground.cell.powf(1.7) * 0.3;
    let [nx, ny] = ground.vertices;
    for x in 0..nx - 1 {
        for y in 0..ny - 1 {
            let corner = ground.position(x, y);
            let point = std::array::from_fn(|axis| corner[axis] + colony.offset[axis]);
            let value = total(noise.sample(colony.wavelength, 0.6, 3, point)).min(0.5);
            // Two triangles per cell.
            let mut expected = (value - colony.threshold) * per_triangle * 2.0;
            while expected > random.unit() {
                expected -= 1.0;
                let at = [0, 1].map(|axis| corner[axis] + random.unit() * ground.cell);
                let (Some(height), Some([earth, green])) = (
                    ground.height_at(at[0], at[1]),
                    ground.fertile_at(at[0], at[1]),
                ) else {
                    continue;
                };
                let grows = if is_grass {
                    earth + green > 0.9 && green + 0.3 > random.unit()
                } else {
                    earth + green > 0.5
                };
                let on_green =
                    kind.flags & ON_GREEN == 0 || is_grass || green - 0.2 > random.unit();
                if height <= LOWEST || !grows || !on_green {
                    continue;
                }
                let size = random.range(0.65, 1.35);
                let up = if kind.flags & ALIGN != 0 {
                    ground.normal_at(at[0], at[1])
                } else {
                    [0.0, 0.0, 1.0]
                };
                out.push(Plant {
                    kind: colony.kind,
                    variant: random.below(kind.variants.len() as u32) as usize,
                    position: [at[0], at[1], height],
                    up,
                    yaw: random.range(0.0, std::f32::consts::TAU),
                    scale: [
                        size * random.range(0.9, 1.1),
                        size * random.range(0.9, 1.1),
                        size * random.range(0.85, 1.15),
                    ],
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use warhorn_formats::text::FloraVariant;

    use super::*;

    fn kind(density: i64, flags: i64) -> FloraKind {
        let variant = FloraVariant {
            mesh: "mesh".into(),
            body: "0".into(),
            alternative: None,
        };
        FloraKind {
            id: "kind".into(),
            flags: (density << 32) | flags,
            variants: vec![variant],
        }
    }

    #[test]
    fn plants_stand_on_dry_ground_of_their_region() {
        let noise = Noise::synthetic(5);
        let code = "0x00000001323c8f0580028ca300004b4b00001d2e00002b67";
        let code = TerrainCode::parse(code).unwrap();
        let (ground, _) = Ground::new(&crate::generate(&code, &noise), None);
        let kinds = [
            kind(1500, GRASS | GUARANTEED | 0x4),
            kind(1500, GRASS | 0x8),
            kind(50, ROCK | 0x4),
        ];
        let flora = grow(&ground, &code, &kinds, &noise);
        assert!(flora.grass.len() > 100);
        assert!(!flora.plants.is_empty());
        assert!(flora.grass.iter().all(|p| p.kind == 0));
        assert!(flora.plants.iter().all(|p| p.kind == 2));
        for plant in flora.grass.iter().chain(&flora.plants) {
            let [x, y, z] = plant.position;
            assert!(z > LOWEST);
            assert_eq!(ground.height_at(x, y), Some(z));
        }
    }
}

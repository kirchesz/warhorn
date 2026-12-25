//! From a terrain code to heights and natural ground cover.
//!
//! The order of random draws and of additions is part of the result, so steps
//! must not be reordered or merged. See docs/PLAN.md, section 3.3.

use std::f32::consts::{LOG2_E, PI};

use crate::noise::{Noise, total};
use crate::random::Random;
use crate::river;
use crate::{Region, TerrainCode};

/// Raised lines along each side of the scene.
const BORDER: usize = 13;

/// How much of each natural layer covers a vertex, from 0 to 1. Whatever they
/// leave uncovered is rock.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cover {
    pub earth: f32,
    pub green: f32,
    pub riverbed: f32,
}

/// The generated terrain. Values are stored column by column: all of `x = 0`
/// first, y growing.
#[derive(Debug, Clone, PartialEq)]
pub struct Relief {
    /// Vertices along x and y.
    pub vertices: [usize; 2],
    pub cell: f32,
    pub region: Region,
    pub heights: Vec<f32>,
    pub cover: Vec<Cover>,
    /// Bare rock is brown stone instead of gray.
    pub brown_rock: bool,
    /// Per cell: cut from corner (0, 0) to (1, 1) instead of (1, 0) to (0, 1).
    pub diagonals: Vec<bool>,
    pub has_river: bool,
}

/// The grid while it is being generated.
pub(crate) struct Grid {
    /// Cells along x and y.
    pub cells: [i32; 2],
    pub cell: f32,
    pub heights: Vec<f32>,
}

impl Grid {
    pub fn index(&self, x: i32, y: i32) -> usize {
        x as usize * (self.cells[1] as usize + 1) + y as usize
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        (0..=self.cells[0]).contains(&x) && (0..=self.cells[1]).contains(&y)
    }

    pub fn height(&self, x: i32, y: i32) -> f32 {
        self.heights[self.index(x, y)]
    }

    pub fn point(&self, x: i32, y: i32) -> [f32; 3] {
        [
            x as f32 * self.cell,
            y as f32 * self.cell,
            self.height(x, y),
        ]
    }

    /// All vertices, x running fastest.
    fn rows(&self) -> impl Iterator<Item = (i32, i32)> + use<> {
        let [nx, ny] = self.cells;
        (0..=ny).flat_map(move |y| (0..=nx).map(move |x| (x, y)))
    }
}

/// Neighbors in the order that sums and choices go through them.
pub(crate) const NEIGHBORS: [[i32; 2]; 8] = [
    [0, 1],
    [1, 1],
    [1, 0],
    [1, -1],
    [0, -1],
    [-1, -1],
    [-1, 0],
    [-1, 1],
];

fn shift(point: [f32; 3], offset: [f32; 3]) -> [f32; 3] {
    [
        point[0] + offset[0],
        point[1] + offset[1],
        point[2] + offset[2],
    ]
}

pub fn generate(code: &TerrainCode, noise: &Noise) -> Relief {
    let vertices = code.vertices();
    let mut grid = Grid {
        cells: vertices.map(|v| v as i32 - 1),
        cell: code.cell(),
        heights: vec![0.0; vertices[0] * vertices[1]],
    };

    let mut random = Random::new(code.terrain_seed);
    let brown_rock = random.draw() & 1 == 1;
    random.draw();
    if code.region == Region::Steppe {
        random.draw();
    }
    hills(&mut grid, code, noise, &mut random);

    let mut random = Random::new(code.river_seed);
    let has_river = river::carve(&mut grid, code, &mut random);
    smooth(&mut grid, &mut random);
    let cover = cover(&grid, code, noise);
    let diagonals = diagonals(&grid, &cover);
    roughen(&mut grid, &cover, &mut random);

    Relief {
        vertices,
        cell: grid.cell,
        region: code.region,
        heights: grid.heights,
        cover,
        brown_rock,
        diagonals,
        has_river,
    }
}

/// Raises borders and hills.
fn hills(grid: &mut Grid, code: &TerrainCode, noise: &Noise, random: &mut Random) {
    let [nx, ny] = grid.cells;
    let cell = grid.cell;
    let (width, depth) = (nx as f32 * cell, ny as f32 * cell);
    let scale = ((depth + width) * 0.5) * random.range(1.0, 1.5);
    let wavelength = ((depth + width) * 0.2) * random.range(1.0, 1.5);
    let offset = [
        random.unit() * 10_000.0,
        random.unit() * 10_000.0,
        random.unit() * 10_000.0,
    ];

    // Patches where hills are lower.
    let mut mask = vec![1.0f32; grid.heights.len()];
    for (x, y) in grid.rows() {
        let value = total(noise.sample(wavelength, 0.6, 2, shift(grid.point(x, y), offset)));
        let flat = ((value * code.valley) * 9.0).clamp(0.0, 1.0);
        mask[grid.index(x, y)] = ((flat * PI).cos() + 1.0) * 0.45 + 0.1;
    }

    let edge = random.range(7.0, 10.0);
    let raise = |grid: &mut Grid, x: i32, y: i32, profile: f32| {
        let value = noise.sample(40.0, 0.6, 5, shift(grid.point(x, y), offset))[2];
        let index = grid.index(x, y);
        let candidate = ((value + value) + 0.4) * profile;
        grid.heights[index] = grid.heights[index].max(candidate);
    };
    let profile = |d: usize| ((1.0 - d as f32 / BORDER as f32) * 3.2).sin() * edge;
    for d in 0..BORDER {
        for y in 0..=ny {
            raise(grid, d as i32, y, profile(d));
            raise(grid, nx - d as i32, y, profile(d));
        }
    }
    for d in 0..BORDER {
        for x in 0..=nx {
            raise(grid, x, d as i32, profile(d));
            raise(grid, x, ny - d as i32, profile(d));
        }
    }

    let ruggedness = code.ruggedness.min(99) as f32;
    let passes = (scale / (2.0f32.powf((100.0 - ruggedness) * 0.045) * 4.0)).max(2.0);
    let last = (passes.ln() * LOG2_E) as i32;
    let mut height_scale = 1.0f32;
    for pass in 0..=last {
        let full = 2.0f32.powi(pass);
        let size = scale / full;
        let density = if pass < last {
            1.0
        } else {
            (passes - full) / full
        };
        let tiles = round_half_down(((width * density) * depth) / ((size * size) * 0.25));
        let count = ((tiles * random.range(0.4, 0.6)) * 30.0) as i32;
        for _ in 0..count {
            let radius = (random.centered() * 0.5 + 0.05) * size;
            let center_y = (depth + 2.0 * size) * random.unit() - size;
            let center_x = (width + 2.0 * size) * random.unit() - size;
            let height = (random.range(0.2, 0.3) * radius) * height_scale;
            let bounds = |center: f32, cells: i32| {
                let from = (((center - radius) / cell).ceil() as i32).max(0);
                let to = (((center + radius) / cell).floor() as i32).min(cells);
                from..=to
            };
            for x in bounds(center_x, nx) {
                let dx = x as f32 * cell - center_x;
                for y in bounds(center_y, ny) {
                    let dy = y as f32 * cell - center_y;
                    let distance = (dx * dx + dy * dy).sqrt() / radius;
                    if distance < 1.0 {
                        let index = grid.index(x, y);
                        let shape = ((distance * PI).cos() + 1.0) * 0.5;
                        grid.heights[index] +=
                            (((shape * height) * mask[index]) * code.hill_height as f32) * 0.01;
                    }
                }
            }
        }
        height_scale -= 0.05;
    }

    let lowest = grid.heights.iter().copied().fold(10_000.0, f32::min);
    grid.heights.iter_mut().for_each(|h| *h -= lowest);
}

fn round_half_down(value: f32) -> f32 {
    let floor = value.floor();
    if value - floor > 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// Moves each vertex toward the mean of its neighborhood, in place.
fn smooth(grid: &mut Grid, random: &mut Random) {
    for (x, y) in grid.rows() {
        let own = grid.height(x, y);
        let (mut sum, mut count) = (own, 1);
        for [dx, dy] in NEIGHBORS {
            if grid.contains(x + dx, y + dy) {
                sum += grid.height(x + dx, y + dy);
                count += 1;
            }
        }
        let change = (sum / count as f32 - own).clamp(-10.0, 2.0);
        let index = grid.index(x, y);
        grid.heights[index] += random.range(0.2, 0.6) * change;
    }
}

/// Up components of the vertex normals, all cells cut from (1, 0) to (0, 1).
fn upward(grid: &Grid) -> Vec<f32> {
    let [nx, ny] = grid.cells;
    let mut sums = vec![[0.0f32; 3]; grid.heights.len()];
    for y in 0..ny {
        for x in 0..nx {
            for triangle in [[[1, 0], [0, 1], [0, 0]], [[1, 0], [1, 1], [0, 1]]] {
                let corners = triangle.map(|[dx, dy]| grid.point(x + dx, y + dy));
                let normal = triangle_normal(corners);
                for [dx, dy] in triangle {
                    let sum = &mut sums[grid.index(x + dx, y + dy)];
                    (0..3).for_each(|axis| sum[axis] += normal[axis]);
                }
            }
        }
    }
    (sums.iter())
        .map(|[x, y, z]| z / (x * x + y * y + z * z).sqrt())
        .collect()
}

pub(crate) fn triangle_normal([a, b, c]: [[f32; 3]; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let normal = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let [x, y, z] = normal;
    let length = (x * x + y * y + z * z).sqrt();
    normal.map(|n| n / length)
}

fn cover(grid: &Grid, code: &TerrainCode, noise: &Noise) -> Vec<Cover> {
    let barrenness = if code.region.is_desert() { 0.26 } else { 0.19 };
    let has_green = !code.region.is_desert() && !code.region.is_snow();
    let upward = upward(grid);
    let mut out = vec![Cover::default(); grid.heights.len()];
    for (x, y) in grid.rows() {
        let index = grid.index(x, y);
        let steepness = ((1.0 - upward[index]) - barrenness) * 12.0;
        let mut earth = 1.0 - steepness.clamp(0.0, 1.0);
        let mut green = 0.0;
        if has_green {
            // Grid indices, not meters: the pattern is the same everywhere.
            let value = total(noise.sample(15.0, 0.6, 4, [x as f32, y as f32, 0.0]));
            let strength = (value * 4.5 + 0.7).clamp(0.0, 1.0);
            green = earth * strength;
            if strength > 0.99 {
                earth = 0.0;
            }
        }
        let wet = code.place_river && grid.heights[index] < 0.0;
        out[index] = Cover {
            earth,
            green,
            riverbed: if wet { 1.0 } else { 0.0 },
        };
    }
    out
}

/// The topmost layer that clearly covers a vertex; 0 is rock.
fn leading_layer(cover: &Cover) -> u8 {
    if cover.riverbed > 0.4 {
        3
    } else if cover.green > 0.4 {
        2
    } else if cover.earth > 0.4 {
        1
    } else {
        0
    }
}

/// Cuts cells so that a corner with a different ground gets its own triangle;
/// otherwise along the lower pair of corners.
fn diagonals(grid: &Grid, cover: &[Cover]) -> Vec<bool> {
    let [nx, ny] = grid.cells;
    let mut out = Vec::with_capacity((nx * ny) as usize);
    for x in 0..nx {
        for y in 0..ny {
            let corners = [[0, 0], [1, 0], [1, 1], [0, 1]]
                .map(|[dx, dy]: [i32; 2]| grid.index(x + dx, y + dy));
            let [l0, l1, l2, l3] = corners.map(|i| leading_layer(&cover[i]));
            let [z0, z1, z2, z3] = corners.map(|i| grid.heights[i]);
            out.push(if l3 != l0 && l3 != l2 {
                true
            } else if l3 != l2 && l1 != l2 {
                false
            } else if l2 != l1 && l0 != l1 {
                true
            } else if l1 != l0 && l3 != l0 {
                false
            } else {
                z0 + z2 <= z1 + z3
            });
        }
    }
    out
}

/// Makes bare rock uneven.
fn roughen(grid: &mut Grid, cover: &[Cover], random: &mut Random) {
    for (x, y) in grid.rows() {
        let index = grid.index(x, y);
        let Cover { earth, green, .. } = cover[index];
        if green + earth < 0.5 {
            let change = ((random.range(-0.5, 0.5) * (1.0 - earth)) * grid.cell) * 0.7;
            grid.heights[index] += change;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIVER: &str = "0x00000001323c8f0580028ca300004b4b00001d2e00002b67";

    #[test]
    fn same_code_gives_the_same_terrain() {
        let noise = Noise::synthetic(5);
        let code = TerrainCode::parse(RIVER).unwrap();
        let first = generate(&code, &noise);
        assert_eq!(first, generate(&code, &noise));
        assert_eq!(first.vertices, [55, 55]);
        assert!(first.heights.iter().all(|h| h.is_finite()));
        assert!(first.heights.iter().any(|h| *h > 1.0));
    }

    #[test]
    fn halves_round_down() {
        assert_eq!([2.5, 2.51, 2.4].map(round_half_down), [2.0, 3.0, 2.0]);
    }
}

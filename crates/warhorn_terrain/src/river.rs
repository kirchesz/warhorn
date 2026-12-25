//! Rivers: a random walk from a border to the far side that prefers to go
//! downhill, then widened and lowered.

use crate::TerrainCode;
use crate::random::Random;
use crate::relief::{Grid, NEIGHBORS};

const ATTEMPTS: u32 = 4;
/// A river must reach a point lower than this.
const HIGHEST_BED: f32 = 3.5;
const DEPTH: f32 = -1.3;
const DEEP: f32 = -2.3;

struct Walk {
    wet: Vec<bool>,
    /// The step at which the path reached a vertex.
    step: Vec<i32>,
}

/// Returns whether there is a river. Draws random numbers either way.
pub(crate) fn carve(grid: &mut Grid, code: &TerrainCode, random: &mut Random) -> bool {
    let count = grid.heights.len();
    let mut walk = Walk {
        wet: vec![false; count],
        step: vec![-1; count],
    };
    let mut found = false;
    if code.place_river {
        for _ in 0..ATTEMPTS {
            let start = choose_start(grid, random);
            let Some(end) = choose_end(grid, start, random) else {
                continue;
            };
            if walk.run(grid, code, start, end, random) < HIGHEST_BED {
                found = true;
                break;
            }
            walk.wet.fill(false);
        }
    }

    let widen = random.draw() % 3;
    if !found {
        return false;
    }
    let widen = match code.detail {
        _ if code.deep_water => 0,
        0 => widen,
        1 => widen.min(1),
        _ => 0,
    };
    // The first step only looks in four directions.
    let mut wet = widened(grid, &walk.wet, &[2, 4, 5, 6]);
    for _ in 0..widen {
        wet = widened(grid, &wet, &[0, 1, 2, 3, 4, 5, 6, 7]);
    }

    let bed = if code.deep_water { DEEP } else { DEPTH };
    let [nx, ny] = grid.cells;
    for x in 0..=nx {
        for y in 0..=ny {
            let index = grid.index(x, y);
            if wet[index] {
                grid.heights[index] = bed;
                continue;
            }
            let near = |even: usize| {
                NEIGHBORS.iter().skip(even).step_by(2).any(|[dx, dy]| {
                    grid.contains(x + dx, y + dy) && wet[grid.index(x + dx, y + dy)]
                })
            };
            let factor = if near(0) {
                0.5
            } else if near(1) {
                0.5 * 0.7
            } else {
                continue;
            };
            grid.heights[index] += (bed - grid.heights[index]) * factor;
        }
    }
    true
}

fn widened(grid: &Grid, wet: &[bool], directions: &[usize]) -> Vec<bool> {
    let [nx, ny] = grid.cells;
    let mut out = wet.to_vec();
    for x in 0..=nx {
        for y in 0..=ny {
            out[grid.index(x, y)] |= directions.iter().any(|&d| {
                let [dx, dy] = NEIGHBORS[d];
                grid.contains(x + dx, y + dy) && wet[grid.index(x + dx, y + dy)]
            });
        }
    }
    out
}

/// Draws twenty candidates and takes the first. The original seems to compare
/// them, but in every scene that can be checked the first one wins.
fn choose_start(grid: &Grid, random: &mut Random) -> [i32; 2] {
    let near_side = |random: &mut Random, cells: i32| {
        let distance = (random.draw() % 4) as i32 + 3;
        if random.unit() < 0.5 {
            cells - distance
        } else {
            distance
        }
    };
    let along = |random: &mut Random, cells: i32| random.below((cells - 3) as u32) as i32 + 3;
    let [nx, ny] = grid.cells;
    let mut candidate = || {
        if random.unit() >= 0.5 {
            let x = along(random, nx);
            [x, near_side(random, ny)]
        } else {
            let x = near_side(random, nx);
            [x, along(random, ny)]
        }
    };
    let first = candidate();
    (1..20).for_each(|_| _ = candidate());
    first
}
fn choose_end(grid: &Grid, start: [i32; 2], random: &mut Random) -> Option<[i32; 2]> {
    let [nx, ny] = grid.cells;
    let side = |random: &mut Random, cells: i32| {
        if random.unit() < 0.5 { cells + 1 } else { 0 }
    };
    for _ in 0..50 {
        let end = if random.unit() >= 0.5 {
            let y = side(random, ny);
            [random.below(nx as u32 + 1) as i32, y]
        } else {
            let x = side(random, nx);
            [x, random.below(ny as u32 + 1) as i32]
        };
        let distance = (end[0] - start[0]).abs() + (end[1] - start[1]).abs();
        if (nx + ny) as f32 * 0.7 < distance as f32 {
            return Some(end);
        }
    }
    None
}

fn unit([x, y]: [f32; 2]) -> [f32; 2] {
    let length = (x * x + y * y).sqrt();
    if length <= 0.0 {
        [0.0, 1.0]
    } else {
        [x / length, y / length]
    }
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn toward(from: [i32; 2], to: [i32; 2]) -> [f32; 2] {
    unit([(to[0] - from[0]) as f32, (to[1] - from[1]) as f32])
}

/// Keeps the path away from the scene border.
fn border_penalty([nx, ny]: [i32; 2], [x, y]: [i32; 2], direction: [f32; 2]) -> f32 {
    let closeness = (20 - x).max(0) + (x + 20 - nx).max(0) + (20 - y).max(0) + (y + 20 - ny).max(0);
    let outward = (x <= 20 && direction[0] <= 0.0)
        || (y <= 20 && direction[1] <= 0.0)
        || (x >= nx - 20 && direction[0] >= 0.0)
        || (y >= ny - 20 && direction[1] >= 0.0);
    if closeness > 0 && outward {
        closeness.min(24) as f32 * -0.04
    } else {
        0.0
    }
}

impl Walk {
    /// Returns the lowest height on the path.
    fn run(
        &mut self,
        grid: &Grid,
        code: &TerrainCode,
        start: [i32; 2],
        end: [i32; 2],
        random: &mut Random,
    ) -> f32 {
        let [nx, ny] = grid.cells;
        let uphill = 0.25 - code.hill_height as f32 * 0.0022;
        let mut at = start;
        let mut heading = toward(start, end);
        let mut lowest = 10_000.0f32;
        let mut stop = false;
        self.wet[grid.index(at[0], at[1])] = true;
        for n in 0..100_000 {
            let bearing = toward(at, end);
            let mut likelihood = [0.0f32; 8];
            for (k, [dx, dy]) in NEIGHBORS.into_iter().enumerate() {
                let next = [at[0] + dx, at[1] + dy];
                let direction = unit([dx as f32, dy as f32]);
                likelihood[k] = if !grid.contains(next[0], next[1]) {
                    (dot(direction, heading) + 1.0) / 2.0
                } else {
                    let index = grid.index(next[0], next[1]);
                    if self.wet[index] {
                        stop |= self.step[index] < n - 30;
                        -1.0
                    } else {
                        let fall = grid.height(at[0], at[1]) - grid.heights[index];
                        let mut drop = (fall * 0.9) * 3.0;
                        if drop < 0.0 {
                            drop *= uphill;
                        }
                        drop + ((dot(heading, direction) + 0.7) * 0.5) * 1.5
                            + ((dot(bearing, direction) + 0.7) * 0.5) * 0.65
                            + border_penalty(grid.cells, next, direction)
                    }
                };
            }
            let mut sum = 0.0;
            for value in likelihood.iter_mut().filter(|v| **v > 0.0) {
                *value = *value * *value * *value;
                sum += *value;
            }
            let threshold = sum * random.unit();
            let mut running = 0.0;
            let mut chosen = None;
            for (k, value) in likelihood.into_iter().enumerate().filter(|(_, v)| *v > 0.0) {
                let before = running;
                running += value;
                if before <= threshold && running > threshold {
                    chosen = Some(k);
                    break;
                }
            }
            let Some(k) = chosen else {
                break;
            };
            let next = [at[0] + NEIGHBORS[k][0], at[1] + NEIGHBORS[k][1]];
            if !(3..=nx - 3).contains(&next[0]) || !(3..=ny - 3).contains(&next[1]) {
                break;
            }
            let direction = unit(NEIGHBORS[k].map(|d| d as f32));
            heading = unit([
                heading[0] * 0.9 + direction[0] * 0.1,
                heading[1] * 0.9 + direction[1] * 0.1,
            ]);
            at = next;
            let index = grid.index(at[0], at[1]);
            self.wet[index] = true;
            self.step[index] = n + 1;
            lowest = lowest.min(grid.heights[index]);
            if stop {
                break;
            }
        }
        lowest
    }
}

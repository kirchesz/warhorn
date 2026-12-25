//! What is where on the campaign map.

use warhorn_formats::text::MapMesh;
use warhorn_script::Random;

use crate::paths::{self, Links};

const WATER: i64 = 0;
const MOUNTAIN: i64 = 1;
const RIVER: i64 = 8;
const STEPPE_FOREST: i64 = 10;
const DESERT_FOREST: i64 = 13;
/// How often a random place is drawn before giving up.
const TRIES: usize = 200;

pub(crate) struct Triangle {
    pub corners: [[f32; 3]; 3],
    pub terrain: i64,
}

/// Whether a party can stand on a type of terrain.
pub fn is_land(terrain: i64) -> bool {
    ![WATER, MOUNTAIN, RIVER].contains(&terrain)
}

pub fn is_forest(terrain: i64) -> bool {
    (STEPPE_FOREST..=DESERT_FOREST).contains(&terrain)
}

/// The map mesh, sorted into cells of one map unit.
#[derive(Default)]
pub struct Map {
    pub(crate) triangles: Vec<Triangle>,
    /// Which triangles a party can go to from each one.
    pub(crate) links: Vec<Links>,
    cells: Vec<Vec<u32>>,
    corner: [f32; 2],
    width: usize,
}

impl Map {
    pub fn new(mesh: Option<&MapMesh>) -> Self {
        let Some(mesh) = mesh.filter(|m| !m.vertices.is_empty()) else {
            return Self::default();
        };
        let limit = |axis: usize, pick: fn(f32, f32) -> f32| {
            mesh.vertices
                .iter()
                .map(|v| v[axis])
                .reduce(pick)
                .unwrap_or(0.0)
        };
        let corner = [limit(0, f32::min), limit(1, f32::min)];
        let size = [0, 1].map(|axis| (limit(axis, f32::max) - corner[axis]) as usize + 1);
        let mut map = Self {
            triangles: Vec::with_capacity(mesh.faces.len()),
            links: Vec::new(),
            cells: vec![Vec::new(); size[0] * size[1]],
            corner,
            width: size[0],
        };
        for face in &mesh.faces {
            for i in 2..face.vertices.len() {
                let corners = [0, i - 1, i].map(|v| mesh.vertices[face.vertices[v]]);
                let index = map.triangles.len() as u32;
                let span = |axis: usize| {
                    let values = corners.map(|c| c[axis] - corner[axis]);
                    let low = values.iter().copied().fold(f32::INFINITY, f32::min);
                    let high = values.iter().copied().fold(0.0, f32::max);
                    low as usize..=high as usize
                };
                for y in span(1) {
                    for x in span(0) {
                        map.cells[y * size[0] + x].push(index);
                    }
                }
                map.triangles.push(Triangle {
                    corners,
                    terrain: face.terrain,
                });
            }
        }
        map.links = paths::links(&map.triangles);
        map
    }

    /// The terrain type and height of a place, if it is on the map.
    pub fn at(&self, x: f32, y: f32) -> Option<(i64, f32)> {
        let (index, height) = self.find(x, y)?;
        Some((self.triangles[index].terrain, height))
    }

    /// The triangle under a place and the height there.
    pub(crate) fn find(&self, x: f32, y: f32) -> Option<(usize, f32)> {
        let (across, up) = (x - self.corner[0], y - self.corner[1]);
        if across < 0.0 || up < 0.0 || across as usize >= self.width {
            return None;
        }
        let cell = self.cells.get(up as usize * self.width + across as usize)?;
        cell.iter().find_map(|&index| {
            let triangle = &self.triangles[index as usize];
            let [a, b, c] = triangle.corners;
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            let v = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / area;
            let w = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / area;
            let inside = v >= -1e-4 && w >= -1e-4 && v + w <= 1.0001;
            let height = a[2] + (b[2] - a[2]) * v + (c[2] - a[2]) * w;
            inside.then_some((index as usize, height))
        })
    }

    /// A random place within `radius` that `fits`. If there is none, or no
    /// map, `None`.
    fn search(
        &self,
        around: [f32; 2],
        radius: f32,
        random: &mut Random,
        fits: impl Fn(i64) -> bool,
    ) -> Option<[f32; 2]> {
        (0..TRIES).find_map(|_| {
            let (sin, cos) = (random.unit() * std::f32::consts::TAU).sin_cos();
            let distance = radius * random.unit().sqrt();
            let [x, y] = [around[0] + cos * distance, around[1] + sin * distance];
            let (terrain, _) = self.at(x, y)?;
            fits(terrain).then_some([x, y])
        })
    }

    /// A place a party can stand on, or the center if there is none.
    pub fn land(&self, around: [f32; 2], radius: f32, random: &mut Random) -> [f32; 2] {
        let found = self.search(around, radius, random, is_land);
        found.unwrap_or(around)
    }

    pub fn water(&self, around: [f32; 2], radius: f32, random: &mut Random) -> Option<[f32; 2]> {
        self.search(around, radius, random, |t| [WATER, RIVER].contains(&t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::text::MapFace;

    /// A square of land beside a square of water.
    pub(crate) fn map() -> Map {
        let face = |terrain, vertices: [usize; 3]| MapFace {
            terrain,
            unknown: 0,
            vertices: vertices.to_vec(),
        };
        Map::new(Some(&MapMesh {
            vertices: vec![
                [-10.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 2.0],
                [-10.0, 10.0, 0.0],
                [0.0, 10.0, 0.0],
                [10.0, 10.0, 2.0],
            ],
            faces: vec![
                face(WATER, [0, 1, 4]),
                face(WATER, [0, 4, 3]),
                face(3, [1, 2, 5]),
                face(3, [1, 5, 4]),
            ],
        }))
    }

    #[test]
    fn finds_terrain_and_height() {
        let map = map();
        assert_eq!(map.at(-5.0, 5.5), Some((WATER, 0.0)));
        let (terrain, height) = map.at(5.0, 2.0).unwrap();
        assert_eq!(terrain, 3);
        assert!((height - 1.0).abs() < 1e-4);
        assert_eq!(map.at(11.0, 5.0), None);
        assert_eq!(Map::new(None).at(0.0, 0.0), None);
    }

    #[test]
    fn random_places_fit_the_terrain() {
        let (map, mut random) = (map(), Random::new(1));
        for _ in 0..50 {
            assert!(map.land([0.0, 5.0], 4.0, &mut random)[0] >= 0.0);
            assert!(map.water([0.0, 5.0], 4.0, &mut random).unwrap()[0] <= 0.0);
        }
        assert_eq!(map.water([8.0, 5.0], 1.0, &mut random), None);
    }
}

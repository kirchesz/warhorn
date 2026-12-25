//! The finished ground of a scene: generated terrain plus the changes that the
//! scene file stores.

use warhorn_formats::sco::{LayerCells, Terrain};

use crate::relief::triangle_normal;
use crate::{Region, Relief};

/// The ground specs the engine knows, in the order of `ground_specs.txt`.
pub const LAYERS: usize = 11;

const GRAY_STONE: usize = 0;
const BROWN_STONE: usize = 1;
const TURF: usize = 2;
const STEPPE: usize = 3;
const SNOW: usize = 4;
const EARTH: usize = 5;
const DESERT: usize = 6;
const FOREST: usize = 7;
const PEBBLES: usize = 8;

/// Names of the ground specs as scene files write them.
const NAMES: [&str; LAYERS] = [
    "gray_stone",
    "brown_stone",
    "turf",
    "steppe",
    "snow",
    "earth",
    "desert",
    "forest",
    "pebbles",
    "village",
    "path",
];

/// A grid of vertices, stored like [`Relief`].
#[derive(Debug, Clone, PartialEq)]
pub struct Ground {
    /// Vertices along x and y.
    pub vertices: [usize; 2],
    /// Grid step in meters.
    pub cell: f32,
    pub heights: Vec<f32>,
    /// Share of each ground spec in the final picture. They add up to 1.
    pub weights: Vec<Vec<f32>>,
    /// sRGB multiplier of the texture color.
    pub colors: Vec<[f32; 3]>,
    /// See [`Relief::diagonals`].
    diagonals: Vec<bool>,
    /// The specs that plants grow on.
    earth: usize,
    green: Option<usize>,
}

/// The ground specs a region uses for earth and for greenery.
fn natural_specs(region: Region) -> (usize, Option<usize>) {
    match region {
        Region::Steppe => (EARTH, Some(STEPPE)),
        Region::Snow | Region::SnowForest => (SNOW, None),
        Region::Desert | Region::DesertForest => (DESERT, None),
        Region::Forest => (FOREST, Some(TURF)),
        Region::SteppeForest => (FOREST, Some(STEPPE)),
        Region::Plain | Region::Other(_) => (EARTH, Some(TURF)),
    }
}

/// Scene files store layers row by row, x running fastest. If the grid has
/// another size, what does not overlap stays empty.
fn arrange<T: Copy + Default>(cells: &[T], stored: [usize; 2], vertices: [usize; 2]) -> Vec<T> {
    let mut out = Vec::with_capacity(vertices[0] * vertices[1]);
    for x in 0..vertices[0] {
        for y in 0..vertices[1] {
            let inside = x < stored[0] && y < stored[1];
            let cell = inside.then(|| cells.get(y * stored[0] + x)).flatten();
            out.push(cell.copied().unwrap_or_default());
        }
    }
    out
}

impl Ground {
    /// Combines a generated grid with what the scene file changed. Returns
    /// whether the scene's grid had the same size.
    pub fn new(relief: &Relief, edits: Option<&Terrain>) -> (Self, bool) {
        let vertices = relief.vertices;
        let mut heights = relief.heights.clone();
        let count = vertices[0] * vertices[1];
        let stored = edits.map_or(vertices, |e| [e.width as usize, e.height as usize]);
        let mut paint: Vec<Option<Vec<u8>>> = vec![None; LAYERS];
        let mut colors = vec![[1.0; 3]; count];
        for layer in edits.iter().flat_map(|e| &e.layers) {
            match &layer.cells {
                Some(LayerCells::Elevation(cells)) => {
                    for (height, change) in heights.iter_mut().zip(arrange(cells, stored, vertices))
                    {
                        *height += change;
                    }
                }
                Some(LayerCells::Color(cells)) => {
                    for (color, cell) in colors.iter_mut().zip(arrange(cells, stored, vertices)) {
                        // Zero marks a vertex nobody painted.
                        if cell != 0 {
                            let [b, g, r, _] = cell.to_le_bytes();
                            *color = [r, g, b].map(|c| f32::from(c) / 255.0);
                        }
                    }
                }
                Some(LayerCells::Paint(cells)) => {
                    if let Some(spec) = NAMES.iter().position(|n| *n == layer.name) {
                        paint[spec] = Some(arrange(cells, stored, vertices));
                    }
                }
                None => {}
            }
        }

        let (earth, green) = natural_specs(relief.region);
        let rock = if relief.brown_rock {
            BROWN_STONE
        } else {
            GRAY_STONE
        };
        let mut weights = vec![vec![0.0; count]; LAYERS];
        for i in 0..count {
            // Each layer hides what is below it in proportion to its strength.
            let mut visible = 1.0;
            let mut cover_with = |spec: usize, strength: f32| {
                weights[spec][i] += visible * strength;
                visible *= 1.0 - strength;
            };
            for spec in (0..LAYERS).rev() {
                if let Some(cells) = &paint[spec] {
                    cover_with(spec, f32::from(cells[i]) / 255.0);
                }
            }
            let cover = relief.cover[i];
            cover_with(PEBBLES, cover.riverbed);
            if let Some(green) = green {
                cover_with(green, cover.green);
            }
            cover_with(earth, cover.earth);
            cover_with(rock, 1.0);
        }
        let ground = Self {
            vertices,
            cell: relief.cell,
            heights,
            weights,
            colors,
            diagonals: relief.diagonals.clone(),
            earth,
            green,
        };
        (ground, stored == vertices)
    }

    pub fn index(&self, x: usize, y: usize) -> usize {
        x * self.vertices[1] + y
    }

    /// A vertex in Warband axes.
    pub fn position(&self, x: usize, y: usize) -> [f32; 3] {
        let height = self.heights[self.index(x, y)];
        [x as f32 * self.cell, y as f32 * self.cell, height]
    }

    /// Meters along x and y.
    pub fn size(&self) -> [f32; 2] {
        self.vertices.map(|n| (n - 1) as f32 * self.cell)
    }

    /// Whether a cell is cut from corner (0, 0) to (1, 1).
    fn is_cut_from_origin(&self, x: usize, y: usize) -> bool {
        self.diagonals[x * (self.vertices[1] - 1) + y]
    }

    /// Vertex indices, counter-clockwise from above.
    pub fn triangles(&self) -> Vec<[usize; 3]> {
        let [nx, ny] = self.vertices;
        let mut out = Vec::with_capacity((nx - 1) * (ny - 1) * 2);
        for x in 0..nx - 1 {
            for y in 0..ny - 1 {
                let corners = [
                    self.index(x, y),
                    self.index(x + 1, y),
                    self.index(x + 1, y + 1),
                    self.index(x, y + 1),
                ];
                let [a, b, c, d] = corners;
                out.extend(if self.is_cut_from_origin(x, y) {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[b, d, a], [b, c, d]]
                });
            }
        }
        out
    }

    /// Smooth vertex normals in Warband axes.
    pub fn normals(&self) -> Vec<[f32; 3]> {
        let mut sums = vec![[0.0f32; 3]; self.heights.len()];
        let at = |i: usize| self.position(i / self.vertices[1], i % self.vertices[1]);
        for triangle in self.triangles() {
            let normal = triangle_normal(triangle.map(at));
            for corner in triangle {
                (0..3).for_each(|axis| sums[corner][axis] += normal[axis]);
            }
        }
        for sum in &mut sums {
            let length = sum.iter().map(|v| v * v).sum::<f32>().sqrt();
            *sum = sum.map(|v| v / length);
        }
        sums
    }

    /// The cell that holds a point, and where in the cell the point is.
    fn locate(&self, x: f32, y: f32) -> Option<([usize; 2], [f32; 2])> {
        let [nx, ny] = self.vertices;
        let (gx, gy) = (x / self.cell, y / self.cell);
        if !(gx >= 0.0 && gy >= 0.0 && gx <= (nx - 1) as f32 && gy <= (ny - 1) as f32) {
            return None;
        }
        let ix = (gx as usize).min(nx - 2);
        let iy = (gy as usize).min(ny - 2);
        Some(([ix, iy], [gx - ix as f32, gy - iy as f32]))
    }

    /// Shares of earth and of greenery at a point.
    pub fn fertile_at(&self, x: f32, y: f32) -> Option<[f32; 2]> {
        let ([ix, iy], [fx, fy]) = self.locate(x, y)?;
        let share = |spec: usize| {
            let w = |dx: usize, dy: usize| self.weights[spec][self.index(ix + dx, iy + dy)];
            let near = w(0, 0) * (1.0 - fx) + w(1, 0) * fx;
            let far = w(0, 1) * (1.0 - fx) + w(1, 1) * fx;
            near * (1.0 - fy) + far * fy
        };
        Some([share(self.earth), self.green.map_or(0.0, share)])
    }

    /// The direction the surface faces, or up outside of the grid.
    pub fn normal_at(&self, x: f32, y: f32) -> [f32; 3] {
        let Some(([ix, iy], _)) = self.locate(x, y) else {
            return [0.0, 0.0, 1.0];
        };
        let [a, b, c, d] = [[0, 0], [1, 0], [1, 1], [0, 1]]
            .map(|[dx, dy]| self.heights[self.index(ix + dx, iy + dy)]);
        let slope = [b + c - a - d, c + d - a - b].map(|s| s / (2.0 * self.cell));
        let length = (slope[0] * slope[0] + slope[1] * slope[1] + 1.0).sqrt();
        [-slope[0] / length, -slope[1] / length, 1.0 / length]
    }

    /// The height of the surface at a point, or `None` outside of the grid.
    pub fn height_at(&self, x: f32, y: f32) -> Option<f32> {
        let ([ix, iy], [fx, fy]) = self.locate(x, y)?;
        let h = |dx: usize, dy: usize| self.heights[self.index(ix + dx, iy + dy)];
        let (h00, h10, h11, h01) = (h(0, 0), h(1, 0), h(1, 1), h(0, 1));
        Some(if self.is_cut_from_origin(ix, iy) {
            if fx >= fy {
                h00 + (h10 - h00) * fx + (h11 - h10) * fy
            } else {
                h00 + (h11 - h01) * fx + (h01 - h00) * fy
            }
        } else if fx + fy <= 1.0 {
            h00 + (h10 - h00) * fx + (h01 - h00) * fy
        } else {
            h11 + (h01 - h11) * (1.0 - fx) + (h10 - h11) * (1.0 - fy)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::sco::Layer;

    fn ground(edits: Option<&Terrain>) -> (Ground, bool) {
        let relief = Relief {
            vertices: [3, 2],
            cell: 2.0,
            region: Region::Plain,
            heights: (0..6).map(|i| i as f32).collect(),
            cover: vec![crate::Cover::default(); 6],
            brown_rock: false,
            diagonals: vec![true, false],
            has_river: false,
        };
        Ground::new(&relief, edits)
    }

    fn terrain(name: &str, cells: LayerCells) -> Terrain {
        Terrain {
            width: 3,
            height: 2,
            layers: vec![Layer {
                index: 0,
                name: name.into(),
                cells: Some(cells),
            }],
        }
    }

    #[test]
    fn stored_elevation_is_added() {
        let edits = terrain(
            "ground_elevation",
            LayerCells::Elevation(vec![0.0, 0.5, 0.0, 0.0, 0.0, 0.25]),
        );
        let (ground, applied) = ground(Some(&edits));
        assert!(applied);
        // Files store rows of growing x.
        assert_eq!(ground.position(2, 1), [4.0, 2.0, 5.25]);
        assert_eq!(ground.position(1, 0), [2.0, 0.0, 2.5]);
        // The surface passes through its vertices and is flat between them.
        assert_eq!(ground.height_at(4.0, 2.0), Some(5.25));
        assert_eq!(ground.height_at(1.0, 0.0), Some(1.25));
        assert_eq!(ground.height_at(4.1, 0.0), None);
    }

    #[test]
    fn weights_add_up_to_one() {
        let (ground, _) = ground(Some(&terrain("path", LayerCells::Paint(vec![51; 6]))));
        let sum: f32 = ground.weights.iter().map(|l| l[0]).sum();
        assert!((sum - 1.0).abs() < 1e-6);
        assert!((ground.weights[10][0] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn triangles_face_up() {
        let (ground, _) = ground(None);
        for [a, b, c] in ground.triangles() {
            let xy = |i: usize| [(i / 2) as f32, (i % 2) as f32];
            let (a, b, c) = (xy(a), xy(b), xy(c));
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            assert!(cross > 0.0);
        }
    }
}

//! Ways through a scene. The AI mesh of a scene is made of faces that can be
//! walked on, up to the walls and over ladders. A way goes from face to face
//! through the edges they share.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use bevy::prelude::*;
use warhorn_formats::sco::AiMesh;
use warhorn_render::to_bevy_vec;

/// Meters of a cell of the grid that finds faces.
const CELL: f32 = 4.0;
/// How far above or below a face someone can be who stands on it.
const HEIGHT: f32 = 2.5;
/// Distance kept from the ends of an edge.
const MARGIN: f32 = 0.35;
/// Edges that are this near lead to each other although the faces do not
/// share them.
const SEAM: f32 = 0.05;
/// Those who are farther than this from the mesh go to it first.
const OFF: f32 = 0.3;
/// How many faces are tried for someone who is not on one.
const TRIES: usize = 8;
/// Climbing costs more than walking.
const CLIMB: f32 = 1.5;

/// Whether nothing stands between two places on the ground.
pub type Clear<'a> = dyn Fn(Vec3, Vec3) -> bool + 'a;

struct Face {
    corners: Vec<Vec3>,
    middle: Vec3,
    /// The faces next to it, and the edge between.
    next: Vec<(usize, [Vec3; 2])>,
    /// Ways lead only to faces of the same region.
    region: usize,
}

#[derive(Resource, Default)]
pub struct Paths {
    faces: Vec<Face>,
    grid: HashMap<(i32, i32), Vec<usize>>,
}

fn cell(x: f32, z: f32) -> (i32, i32) {
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

impl Paths {
    pub fn new(mesh: &AiMesh) -> Self {
        let place = |i: u32| mesh.vertices.get(i as usize).map(|v| to_bevy_vec(*v));
        let mut faces: Vec<Face> = Vec::new();
        // Vertices at the same place count as one.
        let key = |v: Vec3| (v / SEAM).round().as_ivec3();
        let mut edges: HashMap<[IVec3; 2], Vec<(usize, [Vec3; 2])>> = HashMap::new();
        for face in &mesh.faces {
            let corners: Vec<Vec3> = face.vertices.iter().filter_map(|v| place(*v)).collect();
            if corners.len() < 3 || corners.len() != face.vertices.len() {
                continue;
            }
            let index = faces.len();
            for (i, a) in corners.iter().enumerate() {
                let b = corners[(i + 1) % corners.len()];
                let mut ends = [key(*a), key(b)];
                ends.sort_by_key(|k| k.to_array());
                edges.entry(ends).or_default().push((index, [*a, b]));
            }
            faces.push(Face {
                middle: corners.iter().sum::<Vec3>() / corners.len() as f32,
                corners,
                next: Vec::new(),
                region: usize::MAX,
            });
        }
        for shared in edges.values() {
            for (a, edge) in shared {
                for (b, _) in shared.iter().filter(|(b, _)| a != b) {
                    faces[*a].next.push((*b, *edge));
                }
            }
        }
        for face in &mut faces {
            face.next.sort_by_key(|(next, _)| *next);
        }
        for first in 0..faces.len() {
            let mut open = vec![first];
            while let Some(index) = open.pop() {
                if faces[index].region == usize::MAX {
                    faces[index].region = first;
                    open.extend(faces[index].next.iter().map(|(next, _)| *next));
                }
            }
        }
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (index, face) in faces.iter().enumerate() {
            let low = face.corners.iter().copied().fold(Vec3::MAX, Vec3::min);
            let high = face.corners.iter().copied().fold(Vec3::MIN, Vec3::max);
            let (low, high) = (cell(low.x, low.z), cell(high.x, high.z));
            for x in low.0..=high.0 {
                for z in low.1..=high.1 {
                    grid.entry((x, z)).or_default().push(index);
                }
            }
        }
        Self { faces, grid }
    }

    /// The corners of each face and its region, to look at them.
    pub fn faces(&self) -> impl Iterator<Item = (&[Vec3], usize)> {
        self.faces.iter().map(|f| (&*f.corners, f.region))
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Faces near a place that a filter lets through, the nearest first, or
    /// all of them if none is near.
    fn faces_near(&self, at: Vec3, filter: impl Fn(&Face) -> bool) -> Vec<usize> {
        let (x, z) = cell(at.x, at.z);
        let near = (x - 1..=x + 1).flat_map(|x| (z - 1..=z + 1).map(move |z| (x, z)));
        let mut faces: Vec<usize> = near
            .filter_map(|cell| self.grid.get(&cell))
            .flatten()
            .copied()
            .filter(|face| filter(&self.faces[*face]))
            .collect();
        faces.sort_unstable();
        faces.dedup();
        let cost = |index: usize| {
            let on = self.faces[index].nearest(at);
            let up = (on.y - at.y).abs();
            (
                on.xz().distance(at.xz()) + if up > HEIGHT { up * 4.0 } else { up * 0.5 },
                index,
            )
        };
        let mut costs: Vec<(f32, usize)> = faces.into_iter().map(cost).collect();
        if costs.is_empty() {
            // Those who are far from the mesh go to where it begins.
            let all = (0..self.faces.len()).filter(|face| filter(&self.faces[*face]));
            costs.extend(all.map(cost));
        }
        costs.sort_by(|a, b| a.0.total_cmp(&b.0));
        costs.into_iter().map(|(_, index)| index).collect()
    }

    /// The face someone stands on, or the nearest one that `clear` allows.
    /// Walls are holes in the mesh, and what is behind one may be nearer.
    fn face(&self, at: Vec3, clear: &Clear) -> Option<usize> {
        let faces = self.faces_near(at, |_| true);
        let reachable = faces.iter().take(TRIES).find(|index| {
            let on = self.faces[**index].nearest(at);
            on.xz().distance(at.xz()) < 0.05 || clear(at, on)
        });
        reachable.or(faces.first()).copied()
    }

    /// The place nearest to `at` to which a way leads from `home`.
    pub fn near(&self, at: Vec3, home: Vec3) -> Option<Vec3> {
        let region = self.faces[self.face(home, &|_, _| true)?].region;
        let faces = self.faces_near(at, |face| face.region == region);
        faces.first().map(|face| self.faces[*face].nearest(at))
    }

    /// The corners of a way without its start. `clear` tells whether nothing
    /// stands between two places.
    pub fn route(&self, from: Vec3, to: Vec3, clear: &Clear) -> Option<Vec<Vec3>> {
        let (start, end) = (self.face(from, clear)?, self.face(to, clear)?);
        let enter = |place: Vec3, face: usize| {
            let on = self.faces[face].nearest(place);
            (on.xz().distance(place.xz()) > OFF).then_some(on)
        };
        let (first, last) = (enter(from, start), enter(to, end));
        if start == end && first.is_none() && last.is_none() {
            return Some(vec![to]);
        }
        let origin = first.unwrap_or(from);
        let ahead = |index: usize| self.faces[index].middle.distance(to);
        // The place where each face was entered, and from which face.
        let mut known: HashMap<usize, (f32, Vec3, usize)> = HashMap::new();
        known.insert(start, (0.0, origin, start));
        let mut open = BinaryHeap::new();
        let rank = |cost: f32| Reverse((cost * 100.0) as i64);
        open.push((rank(ahead(start)), start));
        let mut done = vec![false; self.faces.len()];
        while let Some((_, index)) = open.pop() {
            if index == end {
                break;
            }
            if std::mem::replace(&mut done[index], true) {
                continue;
            }
            let (cost, place, _) = known[&index];
            for (next, edge) in &self.faces[index].next {
                let through = crossing(place, to, *edge);
                let way = through - place;
                let cost = cost + way.xz().length() + way.y.abs() * CLIMB;
                if known.get(next).is_none_or(|k| cost < k.0) {
                    known.insert(*next, (cost, through, index));
                    open.push((rank(cost + ahead(*next)), *next));
                }
            }
        }
        let mut corners = vec![to];
        corners.extend(last);
        let mut index = end;
        while index != start {
            let (_, place, before) = *known.get(&index)?;
            corners.push(place);
            index = before;
        }
        corners.extend(first);
        corners.reverse();
        Some(corners)
    }
}

/// Where a straight line would cross an edge, not too close to its ends.
fn crossing(from: Vec3, to: Vec3, [a, b]: [Vec3; 2]) -> Vec3 {
    let along = b - a;
    let length = along.length();
    if length < 1e-3 {
        return a;
    }
    let (way, side) = ((to - from).xz(), along.xz());
    let cross = way.perp_dot(side);
    let at = if cross.abs() > 1e-4 {
        (a - from).xz().perp_dot(way) / cross
    } else {
        0.5
    };
    let margin = (MARGIN / length).min(0.5);
    a + along * at.clamp(margin, 1.0 - margin)
}

impl Face {
    /// The nearest point of the face, seen from above.
    fn nearest(&self, at: Vec3) -> Vec3 {
        let mut inside = true;
        let mut best = (f32::MAX, self.corners[0]);
        let turn = {
            let [a, b, c] = [0, 1, 2].map(|i| self.corners[i].xz());
            (b - a).perp_dot(c - b).signum()
        };
        for (i, a) in self.corners.iter().enumerate() {
            let b = self.corners[(i + 1) % self.corners.len()];
            let along = b - *a;
            let to = at - *a;
            if along.xz().perp_dot(to.xz()) * turn < 0.0 {
                inside = false;
            }
            let t = to.xz().dot(along.xz()) / along.xz().length_squared().max(1e-6);
            let point = *a + along * t.clamp(0.0, 1.0);
            let distance = point.xz().distance_squared(at.xz());
            if distance < best.0 {
                best = (distance, point);
            }
        }
        if !inside {
            return best.1;
        }
        let normal = (self.corners[1] - self.corners[0]).cross(self.corners[2] - self.corners[1]);
        if normal.y.abs() < 1e-4 {
            return best.1;
        }
        let to = at - self.corners[0];
        let height = -(normal.x * to.x + normal.z * to.z) / normal.y;
        Vec3::new(at.x, self.corners[0].y + height, at.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::sco::{AiFace, Scene};
    use warhorn_vfs::GameDir;

    /// Squares of ten meters, given by their corners in Warband axes.
    fn mesh(squares: &[[[f32; 3]; 4]]) -> AiMesh {
        let vertices: Vec<[f32; 3]> = squares.iter().flatten().copied().collect();
        AiMesh {
            faces: (0..squares.len() as u32)
                .map(|i| AiFace {
                    vertices: (i * 4..i * 4 + 4).collect(),
                    edges: vec![0; 4],
                    extra: None,
                })
                .collect(),
            vertices,
            edges: Vec::new(),
        }
    }

    fn square(x: f32, y: f32, z: f32) -> [[f32; 3]; 4] {
        [
            [x, y, z],
            [x + 10.0, y, z],
            [x + 10.0, y + 10.0, z],
            [x, y + 10.0, z],
        ]
    }

    #[test]
    fn ways_go_around_a_corner() {
        // An L: right, then up.
        let paths = Paths::new(&mesh(&[
            square(0.0, 0.0, 0.0),
            square(10.0, 0.0, 0.0),
            square(10.0, 10.0, 0.0),
        ]));
        let route = paths
            .route(
                Vec3::new(1.0, 0.0, -1.0),
                Vec3::new(11.0, 0.0, -19.0),
                &|_, _| true,
            )
            .unwrap();
        assert_eq!(route.len(), 3, "{route:?}");
        assert!((route[0].x - 10.0).abs() < 1e-3, "{route:?}");
        assert!((route[1].z + 10.0).abs() < 1e-3, "{route:?}");
        assert_eq!(route[2], Vec3::new(11.0, 0.0, -19.0));
    }

    #[test]
    fn floors_above_each_other_are_told_apart() {
        let paths = Paths::new(&mesh(&[square(0.0, 0.0, 0.0), square(0.0, 0.0, 6.0)]));
        let open: &Clear = &|_, _| true;
        assert_eq!(paths.face(Vec3::new(5.0, 0.3, -5.0), open), Some(0));
        assert_eq!(paths.face(Vec3::new(5.0, 6.3, -5.0), open), Some(1));
        // Nothing leads up.
        let up = paths.route(Vec3::new(5.0, 0.0, -5.0), Vec3::new(5.0, 6.0, -5.0), open);
        assert_eq!(up, None);
        // So a place above someone is no place to go to.
        let near = paths.near(Vec3::new(5.0, 6.0, -5.0), Vec3::new(2.0, 0.0, -2.0));
        assert_eq!(near, Some(Vec3::new(5.0, 0.0, -5.0)));
    }

    /// The mesh has a hole where a wall is. Who leans on the wall must not
    /// be taken for someone on the other side.
    #[test]
    fn nobody_starts_behind_a_wall() {
        // A wall at x = 12, nearer to the face behind it.
        let paths = Paths::new(&mesh(&[square(0.0, 0.0, 0.0), square(12.5, 0.0, 0.0)]));
        let at = Vec3::new(11.8, 0.0, -5.0);
        let wall = |a: Vec3, b: Vec3| (a.x < 12.0) == (b.x < 12.0);
        assert_eq!(paths.face(at, &|_, _| true), Some(1));
        assert_eq!(paths.face(at, &wall), Some(0));
        let route = paths.route(at, Vec3::new(2.0, 0.0, -5.0), &wall).unwrap();
        assert!((route[0].x - 10.0).abs() < 1e-3, "{route:?}");
    }

    /// Attackers of every castle and town must find a way to the place that
    /// the defenders hold.
    #[test]
    #[ignore = "needs the game"]
    fn sieges_have_ways_up_the_walls() {
        let game = GameDir::discover(None).unwrap();
        let (_, scenes) = warhorn_data::module_scenes(&game, "Native").unwrap();
        let mut closed = Vec::new();
        let mut open = 0;
        for scene in scenes {
            let siege = (scene.id.contains("castle_") && scene.id.ends_with("_exterior"))
                || (scene.id.contains("town_") && scene.id.ends_with("_walls"));
            if !siege {
                continue;
            }
            let path = format!("Modules/Native/SceneObj/{}.sco", scene.id);
            let Ok(data) = game.read(std::path::Path::new(&path)) else {
                continue;
            };
            let scene_file = Scene::parse(&data).unwrap();
            let Some(mesh) = &scene_file.ai_mesh else {
                continue;
            };
            let paths = Paths::new(mesh);
            let entry = |n| {
                (scene_file.objects.iter())
                    .find(|o| o.kind == crate::ENTRY_POINT && o.entry == n)
                    .map(|o| to_bevy_vec(o.position))
            };
            let (Some(from), Some(to)) = (entry(0), entry(10)) else {
                continue;
            };
            match paths.route(from, to, &|_, _| true) {
                Some(_) => open += 1,
                None => closed.push(scene.id),
            }
        }
        assert!(open > 60 && closed.len() < 6, "{open} {closed:?}");
    }
}

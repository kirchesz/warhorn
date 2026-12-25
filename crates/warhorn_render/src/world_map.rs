//! The surface of the campaign map and the trees on it.

use std::collections::BTreeMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use warhorn_formats::text::MapMesh;

use crate::{Library, convert, to_bevy, to_bevy_vec};

/// A texture covers this many units of the map. An estimate.
const TEXTURE_SPAN: f32 = 10.0;
/// Trees on a square unit of forest, and their size. Estimates.
const TREES: f32 = 0.9;
const TREE_SIZE: [f32; 2] = [0.52, 0.86];
/// The foam of the sea: how far it goes from the shore, how much of the map its
/// texture covers, and how far above the water it is. Estimates.
const FOAM: f32 = 2.3;
const FOAM_SPAN: f32 = 4.5;
const FOAM_RISE: f32 = 0.02;
/// The shade under a tree of the size 1: how wide it is, where its middle is
/// and how dark that is.
const SHADE: f32 = 1.5;
const SHADE_OFFSET: [f32; 2] = [-0.7, -0.45];
const SHADE_ALPHA: f32 = 0.42;
/// Trees are drawn in squares of this many units.
const CHUNK: f32 = 50.0;

/// The kinds of trees by the type of the forest, with the key of `module.ini`
/// that says how many of them there are.
const FORESTS: [(i64, &str, &str); 4] = [
    (10, "steppe_tree", "map_steppe_tree_types"),
    (11, "map_tree", "map_tree_types"),
    (12, "snow_tree", "map_snow_tree_types"),
    (13, "desert_tree", "map_desert_tree_types"),
];

/// The material of a terrain type.
fn material(terrain: i64) -> &'static str {
    match terrain {
        0 => "map_ocean",
        1 => "map_mountain",
        2 | 10 => "map_steppe",
        4 | 12 => "map_snow",
        5 | 13 => "map_desert",
        7 => "map_bridge",
        8 => "map_river",
        9 => "map_mountain_forest",
        _ => "map_plain",
    }
}

fn is_water(terrain: i64) -> bool {
    [0, 7, 8].contains(&terrain)
}

/// Some triangles of the map that are painted with one material.
pub struct Sheet {
    pub material: &'static str,
    pub mesh: Mesh,
    /// Fades out over a neighbor instead of covering the ground.
    pub fades: bool,
}

/// The map as one sheet for each material, and more sheets that let one kind
/// of land pass into another.
pub fn surface(map: &MapMesh) -> Vec<Sheet> {
    let mut normals = vec![Vec3::ZERO; map.vertices.len()];
    // The materials of the land around each vertex.
    let mut around: Vec<Vec<&'static str>> = vec![Vec::new(); map.vertices.len()];
    let mut faces: BTreeMap<(bool, &'static str), Vec<[usize; 3]>> = BTreeMap::new();
    let triangles = || {
        map.faces.iter().flat_map(|face| {
            let v = &face.vertices;
            (2..v.len()).map(move |i| (face.terrain, [v[0], v[i - 1], v[i]]))
        })
    };
    for (terrain, corners) in triangles() {
        let [a, b, c] = corners.map(|i| Vec3::from_array(map.vertices[i]));
        let mut normal = (b - a).cross(c - a);
        if normal.z < 0.0 {
            normal = -normal;
        }
        for corner in corners {
            normals[corner] += normal;
            let name = material(terrain);
            if !is_water(terrain) && !around[corner].contains(&name) {
                around[corner].push(name);
            }
        }
        (faces.entry((false, material(terrain))).or_default()).push(corners);
    }
    for (terrain, corners) in triangles().filter(|(t, _)| !is_water(*t)) {
        let mut others: Vec<&'static str> = Vec::new();
        for name in corners.iter().flat_map(|&i| &around[i]) {
            if *name != material(terrain) && !others.contains(name) {
                others.push(name);
            }
        }
        for other in others {
            faces.entry((true, other)).or_default().push(corners);
        }
    }
    let sheets = faces.into_iter();
    sheets
        .map(|((fades, material), triangles)| Sheet {
            material,
            mesh: sheet(map, &normals, &triangles, |vertex| {
                if !fades {
                    1.0
                } else if around[vertex].contains(&material) {
                    // Both sides of a border show half of each other.
                    0.5
                } else {
                    0.0
                }
            }),
            fades,
        })
        .collect()
}

fn sheet(
    map: &MapMesh,
    normals: &[Vec3],
    triangles: &[[usize; 3]],
    alpha: impl Fn(usize) -> f32,
) -> Mesh {
    let mut places = BTreeMap::new();
    let (mut positions, mut uvs) = (Vec::new(), Vec::new());
    let (mut directions, mut colors) = (Vec::new(), Vec::new());
    let mut indices = Vec::with_capacity(triangles.len() * 3);
    for corners in triangles {
        let [a, b, c] = corners.map(|i| Vec3::from_array(map.vertices[i]));
        // Seen from above, triangles go around to the left.
        let corners = if (b - a).cross(c - a).z < 0.0 {
            [corners[0], corners[2], corners[1]]
        } else {
            *corners
        };
        for vertex in corners {
            let index = *places.entry(vertex).or_insert_with(|| {
                let [x, y, z] = map.vertices[vertex];
                positions.push(to_bevy([x, y, z]));
                directions.push(to_bevy_vec(
                    normals[vertex].normalize_or(Vec3::Z).to_array(),
                ));
                uvs.push([x / TEXTURE_SPAN, -y / TEXTURE_SPAN]);
                colors.push([1.0, 1.0, 1.0, alpha(vertex)]);
                positions.len() as u32 - 1
            });
            indices.push(index);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, directions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// The foam where the sea ends: a strip along the shore that fades away over
/// the water. Its texture is `foam`.
pub fn foam(map: &MapMesh) -> Option<Mesh> {
    // Edges of the land, whose sides the sea also has.
    let mut shore: BTreeMap<[usize; 2], bool> = BTreeMap::new();
    for face in map.faces.iter().filter(|f| !is_water(f.terrain)) {
        let v = &face.vertices;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            shore.insert([a.min(b), a.max(b)], true);
        }
    }
    let mut edges = Vec::new();
    // Where the water is from each end of an edge.
    let mut inward: BTreeMap<usize, Vec2> = BTreeMap::new();
    let flat = |i: usize| Vec2::new(map.vertices[i][0], map.vertices[i][1]);
    for face in map.faces.iter().filter(|f| f.terrain == 0) {
        let v = &face.vertices;
        for i in 0..v.len() {
            let (a, b, other) = (v[i], v[(i + 1) % v.len()], v[(i + 2) % v.len()]);
            if !shore.contains_key(&[a.min(b), a.max(b)]) {
                continue;
            }
            let along = flat(b) - flat(a);
            let mut away = along.perp().normalize_or_zero();
            if away.dot(flat(other) - flat(a)) < 0.0 {
                away = -away;
            }
            for end in [a, b] {
                *inward.entry(end).or_default() += away;
            }
            edges.push([a, b]);
        }
    }
    if edges.is_empty() {
        return None;
    }
    let (mut positions, mut uvs, mut colors) = (Vec::new(), Vec::new(), Vec::new());
    let mut indices = Vec::new();
    for ends in edges {
        let first = positions.len() as u32;
        for (end, out) in [(0, 0.0), (1, 0.0), (1, FOAM), (0, FOAM)] {
            let vertex = ends[end];
            let place = flat(vertex) + inward[&vertex].normalize_or_zero() * out;
            let level = map.vertices[vertex][2] + FOAM_RISE;
            positions.push(to_bevy([place.x, place.y, level]));
            uvs.push([place.x / FOAM_SPAN, -place.y / FOAM_SPAN]);
            colors.push([1.0, 1.0, 1.0, if out == 0.0 { 1.0 } else { 0.0 }]);
        }
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(positions[first as usize + i]));
        let order = if (b - a).cross(c - a).y > 0.0 {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        indices.extend(order.map(|i| first + i));
    }
    Some(raised(positions, uvs, colors, indices))
}

/// A mesh whose light is that of level ground.
fn raised(
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
) -> Mesh {
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Soft dark spots on the ground beside the trees, black with the darkness as
/// alpha.
pub fn shades(trees: &[Tree]) -> Mesh {
    const SIDES: u32 = 8;
    let (mut positions, mut colors, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for tree in trees {
        let size = tree.transform.scale.x;
        let foot = tree.transform.translation;
        let on_ground = |x: f32, y: f32| {
            let level = -(tree.slope[0] * x + tree.slope[1] * y);
            (foot + to_bevy_vec([x, y, level + 0.03])).to_array()
        };
        let first = positions.len() as u32;
        let [x, y] = SHADE_OFFSET.map(|v| v * size);
        positions.push(on_ground(x, y));
        colors.push([0.0, 0.0, 0.0, SHADE_ALPHA]);
        for side in 0..SIDES {
            let (sin, cos) = (side as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            let reach = SHADE * size;
            positions.push(on_ground(x + cos * reach, y + sin * reach * 0.6));
            colors.push([0.0; 4]);
            indices.extend([first, first + 1 + side, first + 1 + (side + 1) % SIDES]);
        }
    }
    let uvs = vec![[0.0; 2]; positions.len()];
    raised(positions, uvs, colors, indices)
}

/// Numbers from 0 to 1 that depend only on where they are used, so the same
/// map always gets the same trees.
struct Scatter(u64);

impl Scatter {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Where a tree stands: its mesh, and its place on the map.
pub struct Tree {
    pub mesh: String,
    pub transform: Transform,
    /// How much the ground falls with each unit to the east and to the north.
    slope: [f32; 2],
}

/// Trees in the forests of the map. `count` gives the numbers of `module.ini`.
pub fn trees(map: &MapMesh, count: impl Fn(&str) -> Option<usize>) -> Vec<Tree> {
    let mut out = Vec::new();
    for (index, face) in map.faces.iter().enumerate() {
        let Some((_, name, key)) = FORESTS.iter().find(|f| f.0 == face.terrain) else {
            continue;
        };
        let kinds = count(key).unwrap_or(1).clamp(1, 26);
        let mut scatter = Scatter(index as u64);
        for i in 2..face.vertices.len() {
            let corners = [0, i - 1, i].map(|v| Vec3::from_array(map.vertices[face.vertices[v]]));
            let [a, b, c] = corners;
            let normal = (b - a).cross(c - a);
            let slope = [normal.x / normal.z, normal.y / normal.z];
            let area = (b - a).truncate().perp_dot((c - a).truncate()).abs() / 2.0;
            for _ in 0..(area * TREES + scatter.next()) as usize {
                let (mut u, mut v) = (scatter.next(), scatter.next());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let place = a + (b - a) * u + (c - a) * v;
                let kind = (scatter.next() * kinds as f32) as usize % kinds;
                let [small, large] = TREE_SIZE;
                out.push(Tree {
                    mesh: format!("{name}_{}", (b'a' + kind as u8) as char),
                    transform: Transform {
                        translation: to_bevy_vec(place.to_array()),
                        rotation: Quat::from_rotation_y(scatter.next() * std::f32::consts::TAU),
                        scale: Vec3::splat(small + (large - small) * scatter.next()),
                    },
                    slope: slope.map(|s| if s.is_finite() { s } else { 0.0 }),
                });
            }
        }
    }
    out
}

/// Joins the trees of each part of the map into one mesh for each material.
pub fn grow(library: &Library, trees: &[Tree]) -> Vec<(String, Mesh)> {
    let mut models: BTreeMap<&str, Vec<(String, Mesh)>> = BTreeMap::new();
    let mut out: BTreeMap<(i32, i32, String), Mesh> = BTreeMap::new();
    for tree in trees {
        let model = models.entry(&tree.mesh).or_insert_with(|| {
            let parts = library.data.model(&tree.mesh, 0).into_iter();
            parts
                .filter_map(|m| Some((m.material.clone(), convert::mesh(m)?)))
                .collect()
        });
        let place = tree.transform.translation / CHUNK;
        for (material, mesh) in model {
            let mut mesh = mesh.clone().transformed_by(tree.transform);
            // All the leaves are lit like the ground under them.
            let count = mesh.count_vertices();
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count]);
            let key = (
                place.x.floor() as i32,
                place.z.floor() as i32,
                material.clone(),
            );
            match out.entry(key) {
                std::collections::btree_map::Entry::Vacant(empty) => {
                    empty.insert(mesh);
                }
                std::collections::btree_map::Entry::Occupied(mut full) => {
                    // All of them are made by the same function, so they have
                    // the same attributes and can always be joined.
                    let _ = full.get_mut().merge(&mesh);
                }
            }
        }
    }
    out.into_iter().map(|((_, _, m), mesh)| (m, mesh)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::text::MapFace;

    fn map(terrains: [i64; 2]) -> MapMesh {
        let face = |terrain, vertices: [usize; 3]| MapFace {
            terrain,
            unknown: 0,
            vertices: vertices.to_vec(),
        };
        MapMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [10.0, 10.0, 1.0],
                [0.0, 10.0, 0.0],
            ],
            // The second one is stored the other way around.
            faces: vec![face(terrains[0], [0, 1, 2]), face(terrains[1], [0, 3, 2])],
        }
    }

    #[test]
    fn land_passes_into_land_but_not_into_water() {
        let names = |terrains| {
            let sheets = surface(&map(terrains));
            let names = sheets.iter().map(|s| (s.material, s.fades));
            names.collect::<Vec<_>>()
        };
        let all = [
            ("map_plain", false),
            ("map_snow", false),
            ("map_plain", true),
            ("map_snow", true),
        ];
        assert_eq!(names([3, 4]), all);
        assert_eq!(names([3, 0]), [("map_ocean", false), ("map_plain", false)]);
        // A forest stands on the ground around it.
        assert_eq!(names([3, 11]), [("map_plain", false)]);
    }

    #[test]
    fn everything_faces_up() {
        for sheet in surface(&map([3, 4])) {
            let positions = sheet.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            let positions = positions.as_float3().unwrap();
            let indices: Vec<usize> = sheet.mesh.indices().unwrap().iter().collect();
            for triangle in indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(positions[triangle[i]]));
                assert!((b - a).cross(c - a).y > 0.0);
            }
        }
    }

    #[test]
    fn trees_stand_in_forests_and_stay_there() {
        let map = map([11, 3]);
        let trees = |_: &str| Some(3);
        let first = super::trees(&map, trees);
        assert!((35..=55).contains(&first.len()), "{}", first.len());
        for (a, b) in first.iter().zip(super::trees(&map, trees)) {
            assert_eq!(a.transform, b.transform);
            let place = a.transform.translation;
            assert!(-place.z <= place.x + 1e-4, "{place}");
        }
    }

    #[test]
    fn foam_lies_only_where_land_meets_the_sea() {
        let land = FORESTS[0].0;
        assert!(foam(&map([land, land])).is_none());
        assert!(foam(&map([0, 0])).is_none());
        let foam = foam(&map([land, 0])).unwrap();
        assert!(foam.count_vertices() >= 4);
    }
}

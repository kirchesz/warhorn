//! Warband uses x to the right, y forward and z up. Bevy uses y up and -z
//! forward. Swapping them is a pure rotation, so triangle winding and
//! handedness stay as they are.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Vec3;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use warhorn_formats::brf;
use warhorn_formats::dds::{Dds, PixelFormat};

pub fn to_bevy([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, z, -y]
}

pub fn to_bevy_vec(v: [f32; 3]) -> Vec3 {
    Vec3::from_array(to_bevy(v))
}

/// What a mesh is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Form {
    /// As stored.
    Plain,
    /// With bone weights. It can only be drawn together with a skeleton.
    Skinned,
    /// Heads and beards are stored as one half. This adds the other one.
    Mirrored,
    /// As it is in a frame of its vertex animation.
    Frame(u32),
    /// As it is at a time of its vertex animation, between the frames around
    /// it. A mesh without frames stays as stored.
    At(i32),
    /// The same with bone weights.
    SkinnedAt(i32),
}

/// So near to the middle of a head its halves meet, in meters.
const EDGE: f32 = 0.0005;

/// The number of bones that move one vertex.
const INFLUENCES: usize = 4;

/// Builds a Bevy mesh. Returns `None` for a mesh with indices out of range or
/// no triangles.
pub fn mesh_as(source: &brf::Mesh, form: Form) -> Option<Mesh> {
    match form {
        Form::Plain => mesh(source),
        Form::At(time) => mesh(&posed(source, time)),
        Form::SkinnedAt(time) => mesh_as(&posed(source, time), Form::Skinned),
        Form::Skinned => {
            let (joints, weights) = influences(source);
            let of_vertex = |v: &brf::Vertex| v.position as usize;
            let mesh = mesh(source)?;
            let joints = (source.vertices.iter())
                .map(|v| joints[of_vertex(v)])
                .collect();
            let weights: Vec<_> = (source.vertices.iter())
                .map(|v| weights[of_vertex(v)])
                .collect();
            Some(
                mesh.with_inserted_attribute(
                    Mesh::ATTRIBUTE_JOINT_INDEX,
                    VertexAttributeValues::Uint16x4(joints),
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights),
            )
        }
        Form::Mirrored => {
            // Where the halves meet, both sides look straight ahead, or there
            // would be an edge.
            let mut half = source.clone();
            for vertex in &mut half.vertices {
                let on_edge = (source.positions.get(vertex.position as usize))
                    .is_some_and(|[x, ..]| x.abs() < EDGE);
                if on_edge && (vertex.normal[1] != 0.0 || vertex.normal[2] != 0.0) {
                    vertex.normal[0] = 0.0;
                }
            }
            let source = &half;
            let mut whole = source.clone();
            let (points, vertices) = (source.positions.len(), source.vertices.len());
            let flip = |[x, y, z]: [f32; 3]| [-x, y, z];
            whole
                .positions
                .extend(source.positions.iter().map(|p| flip(*p)));
            whole
                .vertices
                .extend(source.vertices.iter().map(|v| brf::Vertex {
                    position: v.position + points as u32,
                    normal: flip(v.normal),
                    // In a mirror the other side is the left one.
                    tangent: v.tangent.map(|t| brf::Tangent {
                        direction: flip(t.direction),
                        handedness: u8::from(t.handedness == 0),
                    }),
                    ..*v
                }));
            let offset = vertices as u32;
            whole.triangles.extend(
                (source.triangles.iter()).map(|[a, b, c]| [c + offset, b + offset, a + offset]),
            );
            mesh(&whole)
        }
        Form::Frame(index) => {
            let Some(frame) = source.frames.get(index as usize) else {
                return mesh(source);
            };
            let mut posed = source.clone();
            if frame.positions.len() == posed.positions.len() {
                posed.positions.clone_from(&frame.positions);
            }
            if frame.normals.len() == posed.vertices.len() {
                for (vertex, normal) in posed.vertices.iter_mut().zip(&frame.normals) {
                    vertex.normal = *normal;
                }
            }
            mesh(&posed)
        }
    }
}

/// A mesh with its corners where they are at a time of its vertex animation.
/// Before the first frame and after the last one it holds still.
fn posed(source: &brf::Mesh, time: i32) -> brf::Mesh {
    let mut posed = source.clone();
    let after = source.frames.iter().position(|f| f.time >= time);
    let (from, to) = match after {
        Some(0) => (source.frames.first(), source.frames.first()),
        Some(at) => (source.frames.get(at - 1), source.frames.get(at)),
        None => (source.frames.last(), source.frames.last()),
    };
    let (Some(from), Some(to)) = (from, to) else {
        return posed;
    };
    let part = match to.time - from.time {
        0 => 0.0,
        length => ((time - from.time) as f32 / length as f32).clamp(0.0, 1.0),
    };
    let between = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part);
    let count = posed.positions.len();
    if from.positions.len() == count && to.positions.len() == count {
        let corners = from.positions.iter().zip(&to.positions);
        posed.positions = corners.map(|(&a, &b)| between(a, b)).collect();
    }
    let count = posed.vertices.len();
    if from.normals.len() == count && to.normals.len() == count {
        let normals = from.normals.iter().zip(&to.normals);
        for (vertex, (&a, &b)) in posed.vertices.iter_mut().zip(normals) {
            vertex.normal = between(a, b);
        }
    }
    posed
}

/// The strongest bones of every position. The weights add up to 1. Positions
/// without a bone follow the root.
fn influences(source: &brf::Mesh) -> (Vec<[u16; INFLUENCES]>, Vec<[f32; INFLUENCES]>) {
    let mut all: Vec<Vec<(u16, f32)>> = vec![Vec::new(); source.positions.len()];
    for group in &source.skinning {
        let Ok(bone) = u16::try_from(group.bone) else {
            continue;
        };
        for (position, weight) in &group.weights {
            if let Some(list) = all.get_mut(*position as usize)
                && *weight > 0.0
            {
                list.push((bone, *weight));
            }
        }
    }
    all.into_iter()
        .map(|mut list| {
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            list.truncate(INFLUENCES);
            if list.is_empty() {
                list.push((0, 1.0));
            }
            let sum: f32 = list.iter().map(|(_, w)| w).sum();
            let (mut joints, mut weights) = ([0; INFLUENCES], [0.0; INFLUENCES]);
            for (i, (bone, weight)) in list.into_iter().enumerate() {
                joints[i] = bone;
                weights[i] = weight / sum;
            }
            (joints, weights)
        })
        .unzip()
}

/// Builds a Bevy mesh in the form the file stores it.
pub fn mesh(source: &brf::Mesh) -> Option<Mesh> {
    let count = source.vertices.len();
    if count == 0
        || source.triangles.is_empty()
        || !source
            .triangles
            .iter()
            .flatten()
            .all(|&i| (i as usize) < count)
    {
        return None;
    }
    let mut positions = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let mut colors = Vec::with_capacity(count);
    let mut tangents = Vec::with_capacity(count);
    for vertex in &source.vertices {
        positions.push(to_bevy(*source.positions.get(vertex.position as usize)?));
        let normal = to_bevy_vec(vertex.normal).try_normalize();
        normals.push(normal.unwrap_or(Vec3::Y).to_array());
        // BRF counts v from the bottom of the texture.
        uvs.push([vertex.uv[0], 1.0 - vertex.uv[1]]);
        // Stored as 0xAARRGGBB in sRGB.
        let [b, g, r, a] = vertex.color.to_le_bytes();
        let color = bevy::color::Color::srgba_u8(r, g, b, a).to_linear();
        colors.push([color.red, color.green, color.blue, color.alpha]);
        if let Some(tangent) = &vertex.tangent {
            // Square to the normal, which may have moved with a frame.
            let normal = normal.unwrap_or(Vec3::Y);
            let along = to_bevy_vec(tangent.direction);
            let along = (along - normal * along.dot(normal)).try_normalize();
            let [x, y, z] = along.unwrap_or(normal.any_orthonormal_vector()).to_array();
            let side = if tangent.handedness == 0 { -1.0 } else { 1.0 };
            tangents.push([x, y, z, side]);
        }
    }
    let indices = source.triangles.iter().flatten().copied().collect();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    if tangents.len() == count {
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
    }
    Some(
        mesh.with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32(indices)),
    )
}

/// Builds a Bevy image from a DDS file. `None` if it cannot be uploaded. What
/// holds directions and not colors must be `plain`.
pub fn image(data: &[u8], dds: &Dds, plain: bool) -> Option<Image> {
    let compressed = matches!(
        dds.format,
        PixelFormat::Bc1 | PixelFormat::Bc2 | PixelFormat::Bc3
    );
    // The GPU needs whole 4x4 blocks in the largest level.
    if compressed && (!dds.width.is_multiple_of(4) || !dds.height.is_multiple_of(4)) {
        return None;
    }
    let format = match dds.format {
        PixelFormat::Bc1 => TextureFormat::Bc1RgbaUnormSrgb,
        PixelFormat::Bc2 => TextureFormat::Bc2RgbaUnormSrgb,
        PixelFormat::Bc3 => TextureFormat::Bc3RgbaUnormSrgb,
        PixelFormat::Bgra8 => TextureFormat::Bgra8UnormSrgb,
        PixelFormat::Bgr5A1 | PixelFormat::L16 => TextureFormat::Rgba8UnormSrgb,
    };
    let format = if plain {
        format.remove_srgb_suffix()
    } else {
        format
    };
    let mut pixels = Vec::new();
    for level in &dds.levels {
        let bytes = data.get(level.clone())?;
        match dds.format {
            PixelFormat::Bgr5A1 => pixels.extend(bytes.as_chunks::<2>().0.iter().flat_map(|p| {
                let v = u16::from_le_bytes([p[0], p[1]]);
                let five = |shift: u16| {
                    let c = ((v >> shift) & 31) as u8;
                    (c << 3) | (c >> 2)
                };
                [
                    five(10),
                    five(5),
                    five(0),
                    if v >> 15 == 1 { 255 } else { 0 },
                ]
            })),
            PixelFormat::L16 => pixels.extend(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .flat_map(|p| [p[1], p[1], p[1], 255]),
            ),
            _ => pixels.extend_from_slice(bytes),
        }
    }
    let size = Extent3d {
        width: dds.width,
        height: dds.height,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new_uninit(
        size,
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = dds.levels.len() as u32;
    image.data = Some(pixels);
    image.sampler = repeating();
    Some(image)
}

/// Smooth sampling of a texture that tiles.
pub(crate) fn repeating() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_between_frames_is_between_their_shapes() {
        let frame = |time, x: f32| brf::MeshFrame {
            time,
            positions: vec![[x, 0.0, 0.0]; 3],
            normals: vec![[1.0, 0.0, 0.0]; 3],
        };
        let mut mesh = half();
        assert_eq!(posed(&mesh, 50), mesh);
        mesh.frames = vec![frame(0, 1.0), frame(100, 3.0)];
        let x = |time| posed(&mesh, time).positions[0][0];
        assert_eq!(
            [x(-5), x(0), x(25), x(100), x(300)],
            [1.0, 1.0, 1.5, 3.0, 3.0]
        );
    }

    fn half() -> brf::Mesh {
        let vertex = |position| brf::Vertex {
            position,
            color: u32::MAX,
            normal: [1.0, 0.0, 0.0],
            tangent: None,
            uv: [0.0, 0.0],
        };
        brf::Mesh {
            name: "half".into(),
            flags: 0,
            material: String::new(),
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            skinning: vec![
                brf::BoneWeights {
                    bone: 3,
                    weights: vec![(0, 0.5), (1, 0.2)],
                },
                brf::BoneWeights {
                    bone: 5,
                    weights: vec![(0, 1.5)],
                },
            ],
            frames: Vec::new(),
            vertices: vec![vertex(2), vertex(0), vertex(1)],
            triangles: vec![[0, 1, 2]],
        }
    }

    #[test]
    fn weights_are_sorted_and_add_up_to_one() {
        let (joints, weights) = influences(&half());
        assert_eq!(joints, [[5, 3, 0, 0], [3, 0, 0, 0], [0; 4]]);
        assert_eq!(
            weights,
            [
                [0.75, 0.25, 0.0, 0.0],
                [1.0, 0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0, 0.0]
            ]
        );
    }

    #[test]
    fn weights_follow_vertices_not_positions() {
        let mesh = mesh_as(&half(), Form::Skinned).unwrap();
        let Some(VertexAttributeValues::Uint16x4(joints)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        else {
            panic!("no joints");
        };
        assert_eq!(joints.as_slice(), [[0; 4], [5, 3, 0, 0], [3, 0, 0, 0]]);
    }

    #[test]
    fn halves_meet_without_an_edge() {
        let mut source = half();
        source.vertices[1].normal = [0.6, 0.8, 0.0];
        source.vertices[0].normal = [0.6, 0.8, 0.0];
        let mesh = mesh_as(&source, Form::Mirrored).unwrap();
        let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap();
        let normals = normals.as_float3().unwrap();
        // Two of its points lie in the middle, at x = 0.
        assert_eq!(normals[1][0], 0.0);
        assert_eq!(normals[1], normals[4]);
    }

    #[test]
    fn tangents_point_along_the_texture() {
        let mut source = half();
        for vertex in &mut source.vertices {
            vertex.tangent = Some(brf::Tangent {
                direction: [0.5, 1.0, 0.0],
                handedness: 1,
            });
        }
        let tangents = |source: &brf::Mesh, form| {
            let mesh = mesh_as(source, form).unwrap();
            match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
                Some(VertexAttributeValues::Float32x4(all)) => all.clone(),
                _ => Vec::new(),
            }
        };
        // Square to the normal, which is x.
        assert_eq!(tangents(&source, Form::Plain)[0], [0.0, 0.0, -1.0, 1.0]);
        let sides = tangents(&source, Form::Mirrored).into_iter().map(|t| t[3]);
        let sides: Vec<f32> = sides.collect();
        assert_eq!(sides, [1.0, 1.0, 1.0, -1.0, -1.0, -1.0]);
        source.vertices[0].tangent = None;
        assert!(tangents(&source, Form::Plain).is_empty());
    }

    /// The second half must face outward too.
    #[test]
    fn mirrored_half_turns_its_triangles() {
        let mesh = mesh_as(&half(), Form::Mirrored).unwrap();
        assert_eq!(mesh.count_vertices(), 6);
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        assert_eq!(indices, [0, 1, 2, 5, 4, 3]);
    }
}

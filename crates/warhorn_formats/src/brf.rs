//! BRF: meshes, materials, textures, shaders, collision bodies, skeletons and
//! animations. The layout is described in `docs/PLAN.md`, section 3.1.

use crate::reader::Reader;
use crate::{Result, Vec3};

/// Mesh flag: every vertex carries a tangent.
pub const MESH_HAS_TANGENTS: u32 = 0x1_0000;

/// The only version found in Warband 1.174.
const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Brf {
    pub textures: Vec<Texture>,
    pub shaders: Vec<Shader>,
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub bodies: Vec<Body>,
    pub skeletons: Vec<Skeleton>,
    pub animations: Vec<Animation>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    pub name: String,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shader {
    pub name: String,
    pub flags: u32,
    pub requires: u32,
    pub technique: String,
    pub fallbacks: Vec<String>,
    /// Four numbers per texture access. Their meaning is not confirmed.
    pub texture_accesses: Vec<[u32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub flags: u32,
    pub shader: String,
    /// Texture names in file order. `none` means there is no texture.
    pub textures: [String; 5],
    /// Four numbers whose meaning is not confirmed.
    pub parameters: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub flags: u32,
    pub material: String,
    pub positions: Vec<Vec3>,
    pub skinning: Vec<BoneWeights>,
    pub frames: Vec<MeshFrame>,
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
}

/// The positions that one bone moves.
#[derive(Debug, Clone, PartialEq)]
pub struct BoneWeights {
    pub bone: i32,
    /// Position index and weight.
    pub weights: Vec<(u32, f32)>,
}

/// One frame of vertex animation.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshFrame {
    pub time: i32,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// Index into [`Mesh::positions`].
    pub position: u32,
    pub color: u32,
    pub normal: Vec3,
    pub tangent: Option<Tangent>,
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tangent {
    pub direction: Vec3,
    pub handedness: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub name: String,
    pub parts: Vec<BodyPart>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BodyPart {
    Manifold {
        positions: Vec<Vec3>,
        faces: Vec<ManifoldFace>,
    },
    Face {
        positions: Vec<Vec3>,
        flags: u32,
    },
    Capsule {
        radius: f32,
        start: Vec3,
        end: Vec3,
        flags: u32,
    },
    Sphere {
        radius: f32,
        center: Vec3,
        flags: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManifoldFace {
    /// Two numbers whose meaning is not confirmed.
    pub header: [i32; 2],
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    /// Index of the parent bone, or -1 for the root.
    pub parent: i32,
    pub name: String,
    /// Not understood. It is 0 in the bones inspected so far.
    pub unknown: i32,
    pub rotation: [Vec3; 3],
    pub translation: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub name: String,
    /// Rotation keys for each bone.
    pub bones: Vec<Vec<RotationKey>>,
    pub translations: Vec<TranslationKey>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationKey {
    pub frame: i32,
    /// In file order. Which component is the scalar is not confirmed.
    pub quaternion: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TranslationKey {
    pub frame: i32,
    pub offset: Vec3,
}

impl Brf {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let r = &mut Reader::new(data);
        if r.string()? != "rfver " {
            return r.error("not a BRF file: the version section is missing");
        }
        let version = r.u32()?;
        if version != VERSION {
            return r.error(format!("BRF version {version} is not supported"));
        }

        let mut brf = Self::default();
        loop {
            let section = r.string()?;
            // The minimum sizes are those of a record with empty strings and lists.
            match section.as_str() {
                "texture" => brf.textures.extend(r.list(8, texture)?),
                "shader" => brf.shaders.extend(r.list(24, shader)?),
                "material" => brf.materials.extend(r.list(48, material)?),
                "mesh" => brf.meshes.extend(r.list(32, mesh)?),
                "body" => brf.bodies.extend(r.list(8, body)?),
                "skeleton" => brf.skeletons.extend(r.list(8, skeleton)?),
                "skeleton_anim" => brf.animations.extend(r.list(12, animation)?),
                "end" => break,
                other => return r.error(format!("unknown section {other:?}")),
            }
        }
        r.finish()?;
        Ok(brf)
    }

    /// Finds data that parses but contradicts itself, such as an index that
    /// points past the end of a list.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for mesh in &self.meshes {
            mesh.problems(&mut problems);
        }
        for body in &self.bodies {
            for part in &body.parts {
                if let BodyPart::Manifold { positions, faces } = part
                    && !(faces.iter().flat_map(|f| &f.indices))
                        .all(|&i| (i as usize) < positions.len())
                {
                    problems.push(format!("body {}: face index out of range", body.name));
                }
            }
        }
        for skeleton in &self.skeletons {
            for (index, bone) in skeleton.bones.iter().enumerate() {
                if bone.parent < -1 || bone.parent >= index as i32 {
                    problems.push(format!(
                        "skeleton {}: bone {} has parent {}",
                        skeleton.name, bone.name, bone.parent
                    ));
                }
            }
        }
        for animation in &self.animations {
            let keys = animation.bones.iter().flatten();
            let off = keys.filter(|k| !is_unit(&k.quaternion)).count();
            if off > 0 {
                problems.push(format!(
                    "animation {}: {off} rotations are not unit quaternions",
                    animation.name
                ));
            }
        }
        problems
    }
}

impl Mesh {
    fn problems(&self, out: &mut Vec<String>) {
        let positions = self.positions.len();
        let mut report = |text: String| out.push(format!("mesh {}: {text}", self.name));

        if !(self.vertices.iter()).all(|v| (v.position as usize) < positions) {
            report("vertex position index out of range".into());
        }
        if !(self.triangles.iter().flatten()).all(|&i| (i as usize) < self.vertices.len()) {
            report("triangle index out of range".into());
        }
        if !(self.skinning.iter().flat_map(|b| &b.weights)).all(|w| (w.0 as usize) < positions) {
            report("bone weight index out of range".into());
        }
        for frame in &self.frames {
            if frame.positions.len() != positions || frame.normals.len() != self.vertices.len() {
                report(format!(
                    "frame {} has {} positions and {} normals, expected {positions} and {}",
                    frame.time,
                    frame.positions.len(),
                    frame.normals.len(),
                    self.vertices.len()
                ));
            }
        }
        let off = self.vertices.iter().filter(|v| !is_unit(&v.normal)).count();
        if off > 0 {
            report(format!("{off} normals are not unit length"));
        }
    }
}

fn is_unit(vector: &[f32]) -> bool {
    let length_squared: f32 = vector.iter().map(|v| v * v).sum();
    (length_squared - 1.0).abs() < 0.02
}

fn texture(r: &mut Reader) -> Result<Texture> {
    Ok(Texture {
        name: r.string()?,
        flags: r.u32()?,
    })
}

fn shader(r: &mut Reader) -> Result<Shader> {
    Ok(Shader {
        name: r.string()?,
        flags: r.u32()?,
        requires: r.u32()?,
        technique: r.string()?,
        fallbacks: r.list(4, Reader::string)?,
        texture_accesses: r.list(16, |r| Ok([r.u32()?, r.u32()?, r.u32()?, r.u32()?]))?,
    })
}

fn material(r: &mut Reader) -> Result<Material> {
    Ok(Material {
        name: r.string()?,
        flags: r.u32()?,
        shader: r.string()?,
        textures: [
            r.string()?,
            r.string()?,
            r.string()?,
            r.string()?,
            r.string()?,
        ],
        parameters: r.floats()?,
    })
}

fn mesh(r: &mut Reader) -> Result<Mesh> {
    let name = r.string()?;
    let flags = r.u32()?;
    let tangents = flags & MESH_HAS_TANGENTS != 0;
    Ok(Mesh {
        name,
        flags,
        material: r.string()?,
        positions: r.list(12, Reader::floats)?,
        skinning: r.list(8, |r| {
            Ok(BoneWeights {
                bone: r.i32()?,
                weights: r.list(8, |r| Ok((r.u32()?, r.f32()?)))?,
            })
        })?,
        frames: r.list(12, |r| {
            Ok(MeshFrame {
                time: r.i32()?,
                positions: r.list(12, Reader::floats)?,
                normals: r.list(12, Reader::floats)?,
            })
        })?,
        vertices: r.list(if tangents { 41 } else { 28 }, |r| vertex(r, tangents))?,
        triangles: r.list(12, |r| Ok([r.u32()?, r.u32()?, r.u32()?]))?,
    })
}

fn vertex(r: &mut Reader, tangents: bool) -> Result<Vertex> {
    Ok(Vertex {
        position: r.u32()?,
        color: r.u32()?,
        normal: r.floats()?,
        tangent: if tangents {
            Some(Tangent {
                direction: r.floats()?,
                handedness: r.u8()?,
            })
        } else {
            None
        },
        uv: r.floats()?,
    })
}

fn body(r: &mut Reader) -> Result<Body> {
    let name = r.string()?;
    let kind = r.string()?;
    // Only a composite body has a part count.
    let parts = if kind == "composite" {
        r.list(8, |r| {
            let kind = r.string()?;
            body_part(r, &kind)
        })?
    } else {
        vec![body_part(r, &kind)?]
    };
    Ok(Body { name, parts })
}

fn body_part(r: &mut Reader, kind: &str) -> Result<BodyPart> {
    Ok(match kind {
        "manifold" => BodyPart::Manifold {
            positions: r.list(12, Reader::floats)?,
            faces: r.list(12, |r| {
                Ok(ManifoldFace {
                    header: [r.i32()?, r.i32()?],
                    indices: r.list(4, Reader::u32)?,
                })
            })?,
        },
        "face" => BodyPart::Face {
            positions: r.list(12, Reader::floats)?,
            flags: r.u32()?,
        },
        "capsule" => BodyPart::Capsule {
            radius: r.f32()?,
            start: r.floats()?,
            end: r.floats()?,
            flags: r.u32()?,
        },
        "sphere" => BodyPart::Sphere {
            radius: r.f32()?,
            center: r.floats()?,
            flags: r.u32()?,
        },
        other => return r.error(format!("unknown body type {other:?}")),
    })
}

fn skeleton(r: &mut Reader) -> Result<Skeleton> {
    Ok(Skeleton {
        name: r.string()?,
        bones: r.list(60, |r| {
            Ok(Bone {
                parent: r.i32()?,
                name: r.string()?,
                unknown: r.i32()?,
                rotation: [r.floats()?, r.floats()?, r.floats()?],
                translation: r.floats()?,
            })
        })?,
    })
}

fn animation(r: &mut Reader) -> Result<Animation> {
    Ok(Animation {
        name: r.string()?,
        bones: r.list(4, |r| {
            r.list(20, |r| {
                Ok(RotationKey {
                    frame: r.i32()?,
                    quaternion: r.floats()?,
                })
            })
        })?,
        translations: r.list(16, |r| {
            Ok(TranslationKey {
                frame: r.i32()?,
                offset: r.floats()?,
            })
        })?,
    })
}

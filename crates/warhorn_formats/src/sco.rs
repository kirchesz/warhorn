//! SCO: scene objects, the AI mesh and terrain layers. The layout is described
//! in `docs/PLAN.md`, section 3.2.

use crate::reader::Reader;
use crate::{Result, Vec3};

const MAGIC: u32 = 0xFFFF_FD33;
const TERRAIN_MAGIC: u32 = 0xFF4A_D1A6;

/// Scene sizes are stored in 10 bits, so a larger grid means a misread field.
const MAX_GRID: u32 = 1024;

/// Warband uses 12 or 13. A few bytes can describe a whole layer of zeros, so
/// without a limit a small corrupted file could demand a lot of memory.
const MAX_LAYERS: u32 = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// 0 for files that predate the version field.
    pub version: u32,
    pub objects: Vec<SceneObject>,
    pub ai_mesh: Option<AiMesh>,
    pub terrain: Option<Terrain>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    /// Probably 0 prop, 1 entry point, 2 item, 4 plant, 5 passage.
    pub kind: u32,
    pub id: u32,
    /// Often uninitialized memory from the original editor.
    pub unused: u32,
    pub rotation: [Vec3; 3],
    pub position: Vec3,
    /// Empty in version 0, which has no names.
    pub name: String,
    pub entry: u32,
    pub menu_entry: u32,
    pub scale: Vec3,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiMesh {
    pub vertices: Vec<Vec3>,
    /// Five numbers whose meaning is not confirmed.
    pub edges: Vec<[i32; 5]>,
    pub faces: Vec<AiFace>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiFace {
    pub vertices: Vec<u32>,
    pub edges: Vec<u32>,
    pub extra: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Terrain {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub index: i32,
    pub name: String,
    /// `None` if the layer is present but empty.
    pub cells: Option<LayerCells>,
}

/// One value per grid cell. Cells the file leaves out are zero.
#[derive(Debug, Clone, PartialEq)]
pub enum LayerCells {
    /// Strength of a ground texture.
    Paint(Vec<u8>),
    Elevation(Vec<f32>),
    /// `0xRRGGBB` ground color from the `ground_leveling` layer.
    Color(Vec<u32>),
}

impl Scene {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let r = &mut Reader::new(data);
        // Version 0 has no header: the file starts with the object count.
        let version = if data.starts_with(&MAGIC.to_le_bytes()) {
            r.u32()?;
            r.u32()?
        } else {
            0
        };
        if !matches!(version, 0 | 2..=4) {
            return r.error(format!("SCO version {version} is not supported"));
        }

        let min_size = match version {
            0 => 68,
            2 => 72,
            _ => 84,
        };
        let objects = r.list(min_size, |r| object(r, version))?;
        let ai_mesh = if version >= 4 && r.remaining() > 0 {
            sized(r, "AI mesh", ai_mesh)?
        } else {
            None
        };
        let terrain = if r.remaining() > 0 {
            let magic = r.u32()?;
            if magic != TERRAIN_MAGIC {
                return r.error(format!("expected terrain, found {magic:#010x}"));
            }
            Some(sized(r, "terrain", terrain)?)
        } else {
            None
        };
        r.finish()?;
        Ok(Self {
            version,
            objects,
            ai_mesh,
            terrain,
        })
    }

    /// Finds data that parses but contradicts itself.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let floats = |o: &SceneObject| {
            let rotation = o.rotation.iter().flatten();
            let finite = rotation.chain(&o.position).chain(&o.scale);
            finite.copied().all(f32::is_finite)
        };
        let bad = self.objects.iter().filter(|o| !floats(o)).count();
        if bad > 0 {
            problems.push(format!("{bad} objects have invalid placement"));
        }
        if let Some(mesh) = &self.ai_mesh {
            let faces = || mesh.faces.iter();
            if !(faces().flat_map(|f| &f.vertices)).all(|&i| (i as usize) < mesh.vertices.len()) {
                problems.push("AI mesh vertex index out of range".into());
            }
            if !(faces().flat_map(|f| &f.edges)).all(|&i| (i as usize) < mesh.edges.len()) {
                problems.push("AI mesh edge index out of range".into());
            }
        }
        problems
    }
}

/// Reads a block that starts with its own length and checks that length.
fn sized<T>(r: &mut Reader, what: &str, read: impl FnOnce(&mut Reader) -> Result<T>) -> Result<T> {
    let size = r.u32()? as usize;
    let start = r.pos();
    let value = read(r)?;
    let used = r.pos() - start;
    if used != size {
        return r.error(format!("{what} should take {size} bytes, took {used}"));
    }
    Ok(value)
}

fn object(r: &mut Reader, version: u32) -> Result<SceneObject> {
    Ok(SceneObject {
        kind: r.u32()?,
        id: r.u32()?,
        unused: r.u32()?,
        rotation: [r.floats()?, r.floats()?, r.floats()?],
        position: r.floats()?,
        name: if version >= 2 {
            r.string()?
        } else {
            String::new()
        },
        entry: r.u32()?,
        menu_entry: r.u32()?,
        scale: if version >= 3 { r.floats()? } else { [1.0; 3] },
    })
}

/// An empty AI mesh is stored as three zero counts.
fn ai_mesh(r: &mut Reader) -> Result<Option<AiMesh>> {
    let mesh = AiMesh {
        vertices: r.list(12, Reader::floats)?,
        edges: r.list(20, |r| {
            Ok([r.i32()?, r.i32()?, r.i32()?, r.i32()?, r.i32()?])
        })?,
        faces: r.list(8, ai_face)?,
    };
    Ok((mesh != AiMesh::default()).then_some(mesh))
}

fn ai_face(r: &mut Reader) -> Result<AiFace> {
    let vertices = r.list(8, Reader::u32)?;
    let mut edges = Vec::with_capacity(vertices.len());
    for _ in 0..vertices.len() {
        edges.push(r.u32()?);
    }
    let has_extra = r.u32()? != 0;
    Ok(AiFace {
        vertices,
        edges,
        extra: if has_extra { Some(r.u32()?) } else { None },
    })
}

fn terrain(r: &mut Reader) -> Result<Terrain> {
    let layer_count = r.u32()?;
    let width = r.u32()?;
    let height = r.u32()?;
    if width > MAX_GRID || height > MAX_GRID {
        return r.error(format!("terrain size {width}x{height} is not plausible"));
    }
    if layer_count > MAX_LAYERS {
        return r.error(format!("{layer_count} terrain layers are not plausible"));
    }
    let cells = (width * height) as usize;
    let mut layers = Vec::new();
    for _ in 0..layer_count {
        layers.push(layer(r, cells)?);
    }
    Ok(Terrain {
        width,
        height,
        layers,
    })
}

fn layer(r: &mut Reader, cells: usize) -> Result<Layer> {
    let index = r.i32()?;
    let name = r.string()?;
    let enabled = r.u32()? != 0;
    let cells = if !enabled {
        None
    } else {
        Some(match name.as_str() {
            "ground_elevation" => LayerCells::Elevation(sparse(r, cells, |r| r.f32())?),
            "ground_leveling" => LayerCells::Color(sparse(r, cells, |r| r.u32())?),
            _ => LayerCells::Paint(sparse(r, cells, |r| r.u8())?),
        })
    };
    Ok(Layer { index, name, cells })
}

/// Reads cells stored as alternating runs: a number of zero cells to skip,
/// then a number of cells with values. The last skip has no values after it.
fn sparse<T: Clone + Default>(
    r: &mut Reader,
    cells: usize,
    value: impl Fn(&mut Reader) -> Result<T>,
) -> Result<Vec<T>> {
    let mut out = Vec::new();
    while out.len() < cells {
        let skip = r.u32()? as usize;
        if skip > cells - out.len() {
            return r.error("terrain layer is longer than the grid");
        }
        out.resize(out.len() + skip, T::default());
        if out.len() == cells {
            break;
        }
        let count = r.u32()? as usize;
        if count > cells - out.len() {
            return r.error("terrain layer is longer than the grid");
        }
        for _ in 0..count {
            out.push(value(r)?);
        }
    }
    Ok(out)
}

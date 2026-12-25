use std::path::{Path, PathBuf};

use warhorn_formats::brf::{Animation, Body, BodyPart, Brf, Material, Mesh, Shader, Skeleton};
use warhorn_vfs::{GameDir, extension};

use crate::Outcome;

/// Shows the files called `name`, or else every record called `name`.
pub fn show(game: &GameDir, name: &str) -> Outcome {
    let files: Vec<PathBuf> = (game.files()?.into_iter())
        .filter(|f| extension(f) == "brf")
        .collect();
    let stem = match name
        .len()
        .checked_sub(4)
        .and_then(|at| name.split_at_checked(at))
    {
        Some((stem, end)) if end.eq_ignore_ascii_case(".brf") => stem,
        _ => name,
    };

    let mut found = false;
    for file in files.iter().filter(|f| has_stem(f, stem)) {
        found = true;
        println!("{}", file.display());
        list(&Brf::parse(&game.read(file)?)?);
    }
    if found {
        return Ok(true);
    }

    for file in &files {
        let brf = match Brf::parse(&game.read(file)?) {
            Ok(brf) => brf,
            Err(error) => {
                eprintln!("warning: {}: {error}", file.display());
                continue;
            }
        };
        let records = matching(&brf, name);
        if !records.is_empty() {
            found = true;
            println!("{}", file.display());
            records.iter().for_each(|record| println!("  {record}"));
        }
    }
    if !found {
        eprintln!("error: no BRF file or record is called {name:?}");
    }
    Ok(found)
}

fn has_stem(file: &Path, stem: &str) -> bool {
    (file.file_stem()).is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(stem))
}

/// Lists the names of all records in a file.
fn list(brf: &Brf) {
    fn section<T>(title: &str, records: &[T], name: impl Fn(&T) -> &str) {
        if !records.is_empty() {
            println!("  {title} ({})", records.len());
            for record in records {
                println!("    {}", name(record));
            }
        }
    }
    section("textures", &brf.textures, |t| &t.name);
    section("shaders", &brf.shaders, |s| &s.name);
    section("materials", &brf.materials, |m| &m.name);
    section("meshes", &brf.meshes, |m| &m.name);
    section("bodies", &brf.bodies, |b| &b.name);
    section("skeletons", &brf.skeletons, |s| &s.name);
    section("animations", &brf.animations, |a| &a.name);
}

/// Describes the records called `name`.
fn matching(brf: &Brf, name: &str) -> Vec<String> {
    let is = |other: &str| other.eq_ignore_ascii_case(name);
    let mut out = Vec::new();
    for t in brf.textures.iter().filter(|t| is(&t.name)) {
        out.push(format!("texture {}: flags {:#x}", t.name, t.flags));
    }
    out.extend((brf.shaders.iter().filter(|s| is(&s.name))).map(shader));
    out.extend((brf.materials.iter().filter(|m| is(&m.name))).map(material));
    out.extend((brf.meshes.iter().filter(|m| is(&m.name))).map(mesh));
    out.extend((brf.bodies.iter().filter(|b| is(&b.name))).map(body));
    out.extend((brf.skeletons.iter().filter(|s| is(&s.name))).map(skeleton));
    out.extend((brf.animations.iter().filter(|a| is(&a.name))).map(animation));
    out
}

fn shader(s: &Shader) -> String {
    format!(
        "shader {}: flags {:#x}, technique {}, {} fallbacks",
        s.name,
        s.flags,
        s.technique,
        s.fallbacks.len()
    )
}

fn material(m: &Material) -> String {
    // Empty places are shown, since what a texture is for depends on its place.
    let textures: Vec<&str> = (m.textures.iter().map(String::as_str))
        .map(|t| if t.is_empty() || t == "none" { "-" } else { t })
        .collect();
    format!(
        "material {}: flags {:#x}, shader {}, textures [{}], numbers {:?}",
        m.name,
        m.flags,
        m.shader,
        textures.join(", "),
        m.parameters
    )
}

fn mesh(m: &Mesh) -> String {
    let mut text = format!(
        "mesh {}: flags {:#x}, material {}, {} vertices{}, {} triangles, {} bones, {} frames",
        m.name,
        m.flags,
        m.material,
        m.vertices.len(),
        if m.vertices.iter().any(|v| v.tangent.is_some()) {
            " with tangents"
        } else {
            ""
        },
        m.triangles.len(),
        m.skinning.len(),
        m.frames.len()
    );
    if let Some(first) = m.positions.first() {
        let (mut min, mut max) = (*first, *first);
        for position in &m.positions {
            for axis in 0..3 {
                min[axis] = min[axis].min(position[axis]);
                max[axis] = max[axis].max(position[axis]);
            }
        }
        text += &format!(", bounds {min:.2?} to {max:.2?}");
    }
    text
}

fn body(b: &Body) -> String {
    let parts: Vec<String> = (b.parts.iter())
        .map(|part| match part {
            BodyPart::Manifold { faces, .. } => format!("manifold with {} faces", faces.len()),
            BodyPart::Face { positions, .. } => format!("face with {} points", positions.len()),
            BodyPart::Capsule { radius, .. } => format!("capsule of radius {radius:.2}"),
            BodyPart::Sphere { radius, .. } => format!("sphere of radius {radius:.2}"),
        })
        .collect();
    format!("body {}: {}", b.name, parts.join(", "))
}

fn skeleton(s: &Skeleton) -> String {
    let bones: Vec<&str> = s.bones.iter().map(|b| b.name.as_str()).collect();
    format!(
        "skeleton {}: {} bones: {}",
        s.name,
        bones.len(),
        bones.join(", ")
    )
}

fn animation(a: &Animation) -> String {
    let rotations = a.bones.iter().flatten().map(|k| k.frame);
    let frames = rotations.chain(a.translations.iter().map(|k| k.frame));
    let range = match (frames.clone().min(), frames.max()) {
        (Some(first), Some(last)) => format!("frames {first} to {last}"),
        _ => "no frames".to_owned(),
    };
    format!("animation {}: {} bones, {range}", a.name, a.bones.len())
}

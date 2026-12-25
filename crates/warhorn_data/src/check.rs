//! References from one file to another that lead nowhere.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::{Module, Resources};
use warhorn_vfs::{GameDir, extension};

/// Missing things, grouped by what kind of reference it was.
pub type Report = BTreeMap<&'static str, BTreeSet<String>>;

fn is_none(name: &str) -> bool {
    matches!(name, "" | "0" | "none")
}

/// Checks a module against the resources it loads.
pub fn references(game: &GameDir, module: &Module, resources: &Resources) -> crate::Result<Report> {
    let mut report = Report::new();
    let mut missing = |kind, what: String| {
        report.entry(kind).or_default().insert(what);
    };
    let has_model = |name: &str| !resources.model(name, 0).is_empty();

    for prop in &module.scene_props {
        if !has_model(&prop.mesh) {
            missing("prop without mesh", prop.id.clone());
        }
        if !is_none(&prop.body) && resources.body(&prop.body).is_none() {
            missing("prop without body", prop.id.clone());
        }
    }
    for item in &module.items {
        for (mesh, _) in &item.meshes {
            if !is_none(mesh) && !has_model(mesh) {
                missing("item mesh", mesh.clone());
            }
        }
    }
    for flora in &module.flora_kinds {
        for variant in &flora.variants {
            if !is_none(&variant.mesh) && !has_model(&variant.mesh) {
                missing("flora mesh", variant.mesh.clone());
            }
        }
    }
    for action in &module.actions {
        for sequence in &action.sequences {
            if !resources.has_animation(&sequence.animation) {
                missing("animation", sequence.animation.clone());
            }
        }
    }

    let prefix = format!("modules/{}/sceneobj/", module.name).to_lowercase();
    let scene_files: HashSet<String> = (game.files()?.iter())
        .filter(|f| extension(f) == "sco")
        .filter_map(|f| {
            let path = f.to_string_lossy().replace('\\', "/").to_lowercase();
            Some(path.strip_prefix(&prefix)?.to_owned())
        })
        .collect();
    for scene in &module.scenes {
        let file = format!("{}.sco", scene.id).to_lowercase();
        if !scene_files.contains(&file) {
            missing("scene without .sco", scene.id.clone());
        }
    }

    for name in &resources.mesh_names {
        if let Some(mesh) = resources.mesh(name)
            && resources.material(&mesh.material).is_none()
        {
            missing("material", mesh.material.clone());
        }
    }
    for material in resources.materials() {
        for texture in material.textures.iter().filter(|t| !is_none(t)) {
            if resources.texture(texture).is_none() {
                missing("texture", texture.clone());
            }
        }
    }
    Ok(report)
}

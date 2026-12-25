//! All BRF records and texture files a module sees, looked up by name.
//!
//! Files are loaded in the order of `module.ini`. When two records share a name
//! the later one wins. That rule is a hypothesis (docs/PLAN.md, section 3.1).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use warhorn_formats::brf::{Animation, Body, Brf, Material, Mesh, Skeleton};
use warhorn_formats::ini::{ModuleIni, ResourceDir};
use warhorn_vfs::{GameDir, extension};

use crate::{Error, Result};

/// The engine loads these itself; `module.ini` does not list them.
const CORE: [&str; 5] = [
    "core_shaders",
    "core_textures",
    "core_materials",
    "core_pictures",
    "core_ui_meshes",
];

/// Part numbers above this do not occur. The highest in Native is 70.
const MAX_PARTS: u32 = 99;

#[derive(Default)]
pub struct Resources {
    meshes: HashMap<String, Mesh>,
    /// Lower-case names in the order they were first defined.
    pub mesh_names: Vec<String>,
    materials: HashMap<String, Material>,
    bodies: HashMap<String, Body>,
    skeletons: HashMap<String, Skeleton>,
    animations: HashMap<String, Arc<Animation>>,
    /// Lower-case file name without extension, relative path.
    textures: HashMap<String, PathBuf>,
    /// The same for sounds and for music.
    sounds: HashMap<String, PathBuf>,
    tracks: HashMap<String, PathBuf>,
    /// Problems that did not stop loading.
    pub warnings: Vec<String>,
}

/// The `module.ini` of a module, found without regard to case.
pub fn module_ini(game: &GameDir, module: &str) -> Result<(String, ModuleIni)> {
    let name = (game.modules()?.into_iter())
        .find(|m| m.eq_ignore_ascii_case(module))
        .ok_or_else(|| Error::NoSuchModule(module.to_owned()))?;
    let data = game.read(&Path::new("Modules").join(&name).join("module.ini"))?;
    let ini = ModuleIni::parse(&String::from_utf8_lossy(&data));
    Ok((name, ini))
}

impl Resources {
    pub fn load(game: &GameDir, module: &str) -> Result<Self> {
        let (module, ini) = module_ini(game, module)?;
        let files = game.files()?;
        let mut out = Self::default();
        out.index_textures(&files, &module);
        let has_sounds = ini.get("scan_module_sounds").is_some_and(|v| v != "0");
        out.index_audio(&files, &module, has_sounds);

        let by_name: HashMap<String, &PathBuf> = (files.iter())
            .filter(|f| extension(f) == "brf")
            .map(|f| (lower_path(f), f))
            .collect();
        let core = CORE.iter().map(|n| (ResourceDir::Common, *n));
        let mut wanted = Vec::new();
        for (dir, name) in core.chain(ini.resources()) {
            let path = match dir {
                ResourceDir::Common => format!("commonres/{name}.brf"),
                ResourceDir::Module => format!("modules/{module}/resource/{name}.brf"),
            }
            .to_lowercase();
            match by_name.get(&path) {
                Some(file) => wanted.push((*file).clone()),
                None => out.warnings.push(format!("resource {name} was not found")),
            }
        }

        for (file, result) in wanted.iter().zip(parse_all(game, &wanted)) {
            match result {
                Ok(brf) => out.add(brf),
                Err(message) => out.warnings.push(format!("{}: {message}", file.display())),
            }
        }
        Ok(out)
    }

    /// Module textures win over the HD ones, which win over the plain ones.
    fn index_textures(&mut self, files: &[PathBuf], module: &str) {
        let module_prefix = format!("modules/{module}/textures/").to_lowercase();
        for prefix in ["textures/", "textureshd/", module_prefix.as_str()] {
            for file in files.iter().filter(|f| extension(f) == "dds") {
                let path = lower_path(file);
                let Some(rest) = path.strip_prefix(prefix) else {
                    continue;
                };
                if !rest.contains('/') {
                    self.textures
                        .insert(rest.trim_end_matches(".dds").to_owned(), file.clone());
                }
            }
        }
    }

    /// Files of the module win over those of the game. Data files name them with
    /// the wrong extension now and then, so it does not count.
    fn index_audio(&mut self, files: &[PathBuf], module: &str, has_sounds: bool) {
        let own = |folder: &str| format!("modules/{module}/{folder}/").to_lowercase();
        let places = [
            ("sounds/".to_owned(), false, true),
            (own("sounds"), false, has_sounds),
            ("music/".to_owned(), true, true),
            (own("music"), true, true),
        ];
        for (prefix, is_music, _) in places.iter().filter(|p| p.2) {
            let known = if *is_music {
                &mut self.tracks
            } else {
                &mut self.sounds
            };
            for file in files {
                let path = lower_path(file);
                if matches!(extension(file).as_str(), "ogg" | "wav")
                    && let Some(name) = path.strip_prefix(prefix.as_str())
                    && !name.contains('/')
                {
                    known.insert(stem(name).to_owned(), file.clone());
                }
            }
        }
    }

    fn add(&mut self, brf: Brf) {
        for mesh in brf.meshes {
            let name = mesh.name.to_lowercase();
            if self.meshes.insert(name.clone(), mesh).is_none() {
                self.mesh_names.push(name);
            }
        }
        for material in brf.materials {
            self.materials
                .insert(material.name.to_lowercase(), material);
        }
        for animation in brf.animations {
            self.animations
                .insert(animation.name.to_lowercase(), Arc::new(animation));
        }
        for body in brf.bodies {
            self.bodies.insert(body.name.to_lowercase(), body);
        }
        for skeleton in brf.skeletons {
            self.skeletons
                .insert(skeleton.name.to_lowercase(), skeleton);
        }
    }

    pub fn mesh(&self, name: &str) -> Option<&Mesh> {
        self.meshes.get(&name.to_lowercase())
    }

    pub fn material(&self, name: &str) -> Option<&Material> {
        self.materials.get(&name.to_lowercase())
    }

    pub fn materials(&self) -> impl Iterator<Item = &Material> {
        self.materials.values()
    }

    pub fn has_animation(&self, name: &str) -> bool {
        self.animations.contains_key(&name.to_lowercase())
    }

    pub fn animation(&self, name: &str) -> Option<Arc<Animation>> {
        self.animations.get(&name.to_lowercase()).cloned()
    }

    pub fn body(&self, name: &str) -> Option<&Body> {
        self.bodies.get(&name.to_lowercase())
    }

    pub fn skeleton(&self, name: &str) -> Option<&Skeleton> {
        self.skeletons.get(&name.to_lowercase())
    }

    /// The file of a texture, given with or without the `.dds` extension.
    pub fn texture(&self, name: &str) -> Option<&Path> {
        let name = name.to_lowercase();
        let stem = name.strip_suffix(".dds").unwrap_or(&name);
        self.textures.get(stem).map(PathBuf::as_path)
    }

    /// The file of a sound, whatever its extension is.
    pub fn sound(&self, name: &str) -> Option<&Path> {
        let found = self.sounds.get(stem(&name.to_lowercase()));
        found.map(PathBuf::as_path)
    }

    /// The file of a piece of music.
    pub fn track(&self, name: &str) -> Option<&Path> {
        let found = self.tracks.get(stem(&name.to_lowercase()));
        found.map(PathBuf::as_path)
    }

    /// A model: the mesh called `name` and its `name.1`, `name.2` … parts,
    /// which carry the other materials. `lod` picks a level of detail.
    pub fn model(&self, name: &str, lod: u32) -> Vec<&Mesh> {
        let base = match lod {
            0 => name.to_lowercase(),
            n => format!("{}.lod{n}", name.to_lowercase()),
        };
        let mut parts: Vec<&Mesh> = self.meshes.get(&base).into_iter().collect();
        // The numbering may have gaps.
        parts.extend((1..=MAX_PARTS).filter_map(|i| self.meshes.get(&format!("{base}.{i}"))));
        parts
    }

    /// How many levels of detail a model has, counting the full one.
    pub fn lod_count(&self, name: &str) -> u32 {
        let mut lod = 1;
        while !self.model(name, lod).is_empty() {
            lod += 1;
        }
        lod
    }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn lower_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Parses BRF files on all cores, keeping their order.
fn parse_all(game: &GameDir, files: &[PathBuf]) -> Vec<std::result::Result<Brf, String>> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let mut results: Vec<(usize, std::result::Result<Brf, String>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(index) else { break };
                        let result = (game.read(file).map_err(|e| e.to_string()))
                            .and_then(|data| Brf::parse(&data).map_err(|e| e.to_string()));
                        done.push((index, result));
                    }
                    done
                })
            })
            .collect();
        (workers.into_iter())
            .flat_map(|w| w.join().expect("a loading thread panicked"))
            .collect()
    });
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, r)| r).collect()
}

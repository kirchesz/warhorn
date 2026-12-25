use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::{Error, GameDir, plain_relative};

/// A folder the engine may write to. It can never be inside the game folder.
#[derive(Debug, Clone)]
pub struct OutputDir {
    root: PathBuf,
}

impl OutputDir {
    /// Creates the folder if needed, after checking that it is outside the game.
    pub fn create(game: &GameDir, path: &Path) -> Result<Self, Error> {
        let resolved = resolve(path)?;
        let game_root = resolve(game.root())?;
        if is_inside(&resolved, &game_root) {
            return Err(Error::InsideGame { path: resolved });
        }
        fs::create_dir_all(&resolved).map_err(|e| Error::io(&resolved, e))?;
        Ok(Self { root: resolved })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Writes a file, given its path relative to this folder.
    pub fn write(&self, relative: &Path, contents: &[u8]) -> Result<PathBuf, Error> {
        let path = self.root.join(plain_relative(relative)?);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        fs::write(&path, contents).map_err(|e| Error::io(&path, e))?;
        Ok(path)
    }
}

/// Resolves links in the part of the path that exists and appends the rest.
fn resolve(path: &Path) -> Result<PathBuf, Error> {
    let absolute = std::path::absolute(path).map_err(|e| Error::io(path, e))?;
    for existing in absolute.ancestors() {
        match fs::canonicalize(existing) {
            Ok(base) => {
                let rest = absolute.strip_prefix(existing).unwrap_or(Path::new(""));
                if rest.components().any(|c| c == Component::ParentDir) {
                    return Err(Error::UnsafePath {
                        path: path.to_owned(),
                    });
                }
                return Ok(base.join(rest));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(existing, e)),
        }
    }
    Err(Error::io(path, io::ErrorKind::NotFound.into()))
}

/// Whether `path` is `root` or below it. Case is ignored on every platform:
/// refusing a harmless folder is better than writing into the game.
fn is_inside(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    root.components().all(|expected| {
        path.next().is_some_and(|actual| {
            actual.as_os_str().to_string_lossy().to_lowercase()
                == expected.as_os_str().to_string_lossy().to_lowercase()
        })
    })
}

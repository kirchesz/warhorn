//! Finds the player's copy of Warband and gives read-only access to it.
//!
//! Nothing in this crate can write to the game folder: [`GameDir`] only reads,
//! and [`OutputDir`] refuses any location inside the game.

mod output;
mod steam;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub use output::OutputDir;

/// The only place that spells the engine's name for display.
pub const ENGINE_NAME: &str = "Warhorn";

/// Shown wherever the engine introduces itself.
pub const DISCLAIMER: &str = "Unofficial project, not affiliated with TaleWorlds Entertainment. \
     Requires your own copy of Mount & Blade: Warband.";

/// Environment variable that points at the game folder.
pub const GAME_DIR_VAR: &str = "WARBAND_DIR";

/// Folders that every Warband installation has.
const REQUIRED_DIRS: [&str; 3] = ["CommonRes", "Data", "Modules"];

#[derive(Debug)]
pub enum Error {
    /// The path the user gave does not exist or is not a folder.
    NotADirectory {
        path: PathBuf,
        source: Source,
    },
    /// The folder exists but does not look like Warband.
    NotWarband {
        path: PathBuf,
        missing: Vec<&'static str>,
        source: Source,
    },
    /// No path was given and Steam did not lead to the game.
    NotFound {
        searched: Vec<PathBuf>,
    },
    /// Something tried to use the game folder as an output location.
    InsideGame {
        path: PathBuf,
    },
    /// A path that must stay below its root does not.
    UnsafePath {
        path: PathBuf,
    },
    Io {
        path: PathBuf,
        error: io::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotADirectory { path, source } => {
                write!(f, "{} ({source}) is not a folder", path.display())
            }
            Self::NotWarband {
                path,
                missing,
                source,
            } => write!(
                f,
                "{} ({source}) is not a Warband folder: {} not found in it",
                path.display(),
                missing.join(", ")
            ),
            Self::NotFound { searched } => {
                write!(
                    f,
                    "Warband was not found. Pass --game-dir <path> or set {GAME_DIR_VAR}."
                )?;
                for path in searched {
                    write!(f, "\n  looked in {}", path.display())?;
                }
                Ok(())
            }
            Self::InsideGame { path } => write!(
                f,
                "refusing to write to {}: it is inside the game folder",
                path.display()
            ),
            Self::UnsafePath { path } => {
                write!(f, "{} must be a plain relative path", path.display())
            }
            Self::Io { path, error } => write!(f, "{}: {error}", path.display()),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    fn io(path: &Path, error: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            error,
        }
    }
}

/// How the game folder was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Argument,
    Environment,
    Steam,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Argument => "from --game-dir",
            Self::Environment => "from WARBAND_DIR",
            Self::Steam => "from Steam",
        })
    }
}

/// A read-only view of an installed copy of Warband.
#[derive(Debug, Clone)]
pub struct GameDir {
    root: PathBuf,
    source: Source,
}

impl GameDir {
    /// Finds the game: an explicit path wins, then `WARBAND_DIR`, then Steam.
    ///
    /// A wrong explicit path is an error. Falling through to another copy
    /// would hide the mistake.
    pub fn discover(explicit: Option<&Path>) -> Result<Self, Error> {
        if let Some(path) = explicit {
            return Self::open(path, Source::Argument);
        }
        if let Some(path) = std::env::var_os(GAME_DIR_VAR).filter(|v| !v.is_empty()) {
            return Self::open(Path::new(&path), Source::Environment);
        }
        let searched = steam::candidate_dirs();
        searched
            .iter()
            .find_map(|path| Self::open(path, Source::Steam).ok())
            .ok_or(Error::NotFound { searched })
    }

    /// Opens a specific folder and checks that it is Warband.
    pub fn open(path: &Path, source: Source) -> Result<Self, Error> {
        if !path.is_dir() {
            return Err(Error::NotADirectory {
                path: path.to_owned(),
                source,
            });
        }
        let missing: Vec<_> = REQUIRED_DIRS
            .into_iter()
            .filter(|dir| !path.join(dir).is_dir())
            .collect();
        if !missing.is_empty() {
            return Err(Error::NotWarband {
                path: path.to_owned(),
                missing,
                source,
            });
        }
        let root = std::path::absolute(path).map_err(|e| Error::io(path, e))?;
        Ok(Self { root, source })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// Reads one file, given its path relative to the game folder.
    pub fn read(&self, relative: &Path) -> Result<Vec<u8>, Error> {
        let path = self.root.join(plain_relative(relative)?);
        fs::read(&path).map_err(|e| Error::io(&path, e))
    }

    /// Lists every file, relative to the game folder, in a stable order.
    pub fn files(&self) -> Result<Vec<PathBuf>, Error> {
        let mut found = Vec::new();
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
                let entry = entry.map_err(|e| Error::io(&dir, e))?;
                let path = entry.path();
                // `file_type` does not follow links, so a link cannot cause a loop.
                let kind = entry.file_type().map_err(|e| Error::io(&path, e))?;
                if kind.is_dir() {
                    pending.push(path);
                } else if kind.is_file()
                    && let Ok(relative) = path.strip_prefix(&self.root)
                {
                    found.push(relative.to_owned());
                }
            }
        }
        found.sort();
        Ok(found)
    }

    /// Names of the folders in `Modules` that contain a `module.ini`.
    pub fn modules(&self) -> Result<Vec<String>, Error> {
        let dir = self.root.join("Modules");
        let mut names = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
            let entry = entry.map_err(|e| Error::io(&dir, e))?;
            if entry.path().join("module.ini").is_file() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// The game version, such as `1.174`.
    ///
    /// The version resource of `mb_warband.exe` always says 1.0.0.0, so this
    /// looks for the version string stored in the program's data instead.
    pub fn version(&self) -> Option<String> {
        find_version(&self.read(Path::new("mb_warband.exe")).ok()?)
    }
}

/// Finds a NUL-delimited `1.1xx` string.
fn find_version(program: &[u8]) -> Option<String> {
    program.windows(7).find_map(|w| match w {
        [0, b'1', b'.', b'1', a, b, 0] if a.is_ascii_digit() && b.is_ascii_digit() => {
            Some(w[1..6].iter().map(|&c| char::from(c)).collect())
        }
        _ => None,
    })
}

/// Accepts only paths that cannot leave the folder they are joined to.
fn plain_relative(path: &Path) -> Result<&Path, Error> {
    let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
    if plain && path.components().next().is_some() {
        Ok(path)
    } else {
        Err(Error::UnsafePath {
            path: path.to_owned(),
        })
    }
}

/// The extension in lower case, or an empty string.
pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Counts files by lower-case extension.
pub fn count_by_extension(files: &[PathBuf]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for file in files {
        *counts.entry(extension(file)).or_default() += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_needs_nul_on_both_sides() {
        assert_eq!(find_version(b"xx\x001.174\0yy").as_deref(), Some("1.174"));
        assert_eq!(find_version(b"xx 1.174\0"), None);
        assert_eq!(find_version(b"\x001.1745\0"), None);
        assert_eq!(find_version(b""), None);
    }

    #[test]
    fn only_plain_relative_paths_are_accepted() {
        assert!(plain_relative(Path::new("Data/flora_kinds.txt")).is_ok());
        assert!(plain_relative(Path::new("../secret")).is_err());
        assert!(plain_relative(Path::new("Data/../../secret")).is_err());
        assert!(plain_relative(Path::new("/etc")).is_err());
        assert!(plain_relative(Path::new("")).is_err());
    }

    #[test]
    fn extensions_are_counted_without_case() {
        let files = ["a.BRF", "b.brf", "c"].map(PathBuf::from);
        let counts = count_by_extension(&files);
        assert_eq!(counts["brf"], 2);
        assert_eq!(counts[""], 1);
    }
}

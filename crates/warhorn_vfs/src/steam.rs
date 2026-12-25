//! Finds Warband through Steam's list of library folders.

use std::fs;
use std::path::{Path, PathBuf};

const GAME_FOLDER: &str = "MountBlade Warband";

/// Folders where Steam may have installed Warband, best guess first.
pub fn candidate_dirs() -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for steam in steam_roots() {
        let list = steam.join("steamapps").join("libraryfolders.vdf");
        // The list spells paths properly; the registry has them in lower case.
        if let Ok(text) = fs::read_to_string(list) {
            libraries.extend(library_paths(&text));
        }
        libraries.push(steam);
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for library in libraries {
        let dir = library.join("steamapps").join("common").join(GAME_FOLDER);
        if !dirs.iter().any(|known| same_path(known, &dir)) {
            dirs.push(dir);
        }
    }
    dirs
}

fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let normal = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
        normal(a) == normal(b)
    } else {
        a == b
    }
}

#[cfg(windows)]
fn steam_roots() -> Vec<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ]
    .into_iter()
    .filter_map(|(hive, key, value)| {
        let key = RegKey::predef(hive).open_subkey(key).ok()?;
        key.get_value::<String, _>(value).ok().map(PathBuf::from)
    })
    .collect()
}

#[cfg(not(windows))]
fn steam_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    [
        ".steam/steam",
        ".local/share/Steam",
        "Library/Application Support/Steam",
    ]
    .map(|dir| home.join(dir))
    .into()
}

/// Extracts the `"path"` values from `libraryfolders.vdf`.
fn library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let value = line.trim().strip_prefix("\"path\"")?.trim();
            let value = value.strip_prefix('"')?.strip_suffix('"')?;
            Some(PathBuf::from(value.replace("\\\\", "\\")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_paths_are_unescaped() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\\\\Steam\"\n\
                   \t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"/mnt/games\"\n\t}\n}\n";
        assert_eq!(
            library_paths(vdf),
            [
                PathBuf::from("D:\\Games\\Steam"),
                PathBuf::from("/mnt/games")
            ]
        );
    }
}

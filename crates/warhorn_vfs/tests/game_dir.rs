//! Uses a made-up folder layout, never real game files.

use std::fs;
use std::path::{Path, PathBuf};

use warhorn_vfs::{Error, GameDir, OutputDir, Source};

/// A temporary folder that is removed when the test ends.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("warhorn-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn game(&self) -> GameDir {
        let root = self.0.join("Game");
        for dir in ["CommonRes", "Data", "Modules/Test", "Modules/NotAModule"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("Modules/Test/module.ini"), "module_name = Test").unwrap();
        fs::write(root.join("Data/a.txt"), "hello").unwrap();
        fs::write(root.join("mb_warband.exe"), b"MZ\0\x001.174\0\0").unwrap();
        GameDir::open(&root, Source::Argument).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn describes_the_game() {
    let temp = Temp::new("describe");
    let game = temp.game();
    assert_eq!(game.version().as_deref(), Some("1.174"));
    assert_eq!(game.modules().unwrap(), ["Test"]);
    assert_eq!(game.files().unwrap().len(), 3);
    assert_eq!(game.read(Path::new("Data/a.txt")).unwrap(), b"hello");
}

#[test]
fn wrong_folders_are_explained() {
    let temp = Temp::new("wrong");
    let missing = GameDir::discover(Some(&temp.0.join("nope"))).unwrap_err();
    assert!(matches!(missing, Error::NotADirectory { .. }));

    let other = GameDir::discover(Some(&temp.0)).unwrap_err();
    assert!(other.to_string().contains("CommonRes, Data, Modules"));
}

#[test]
fn output_inside_the_game_is_refused() {
    let temp = Temp::new("output");
    let game = temp.game();
    let inside = [
        game.root().to_owned(),
        game.root().join("Data"),
        game.root().join("new/cache"),
        temp.0.join("Game/../Game/cache"),
        temp.0.join("GAME/cache"),
    ];
    for path in inside {
        let result = OutputDir::create(&game, &path);
        assert!(
            matches!(result, Err(Error::InsideGame { .. })),
            "{} gave {result:?}",
            path.display()
        );
    }
    assert!(!game.root().join("new").exists());
}

#[test]
fn output_outside_the_game_works() {
    let temp = Temp::new("outside");
    let game = temp.game();
    // Shares a name prefix with the game folder, but is a different folder.
    let out = OutputDir::create(&game, &temp.0.join("Game cache")).unwrap();
    let file = out.write(Path::new("sub/file.bin"), b"data").unwrap();
    assert_eq!(fs::read(file).unwrap(), b"data");
    assert!(out.write(Path::new("../Game/evil"), b"").is_err());
}

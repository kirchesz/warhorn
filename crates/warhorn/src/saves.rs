//! Saved games as files in a folder of our own.

use std::error::Error;
use std::fs;
use std::path::Path;

use warhorn_script::Machine;
use warhorn_ui::{TAKEN, Wish};
use warhorn_vfs::{GameDir, OutputDir};
use warhorn_world::{PLAYER, World, save};

use crate::settings::own_folder;

/// The first one is written by the game itself.
pub const AUTOSAVE: usize = 0;
/// As many as the window of the original has places for.
const SLOTS: usize = 9;

/// The folder with the saved games of a module.
pub struct Saves {
    folder: OutputDir,
}

impl Saves {
    pub fn open(
        game: &GameDir,
        module: &str,
        chosen: Option<&Path>,
    ) -> Result<Self, Box<dyn Error>> {
        let base = match chosen {
            Some(path) => path.to_owned(),
            None => own_folder()?.join("Saves"),
        };
        Ok(Self {
            folder: OutputDir::create(game, &base.join(module))?,
        })
    }

    fn name(slot: usize) -> String {
        match slot {
            AUTOSAVE => "autosave.whs".to_owned(),
            _ => format!("save_{slot}.whs"),
        }
    }

    /// Writes a new file first, so that a crash does not spoil the old one.
    pub fn write(&self, slot: usize, machine: &Machine<World>) -> Result<(), String> {
        let world = &machine.host;
        let player = world.troop(PLAYER).map(|t| (t.name.clone(), t.level));
        let (name, level) = player.unwrap_or_default();
        let day = machine.hours() as i64 / 24 + 1;
        let title = format!("{name}, level {level}, day {day}");
        let bytes = save::save(machine, &title);
        let name = Self::name(slot);
        let written = (self.folder)
            .write(Path::new(&format!("{name}.new")), &bytes)
            .map_err(|e| e.to_string())?;
        fs::rename(&written, self.folder.root().join(name)).map_err(|e| e.to_string())
    }

    pub fn read(&self, slot: usize, machine: &Machine<World>) -> Result<Machine<World>, String> {
        let path = self.folder.root().join(Self::name(slot));
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        save::load(&machine.host.module, &bytes)
    }

    fn title(&self, slot: usize) -> Option<String> {
        let bytes = fs::read(self.folder.root().join(Self::name(slot))).ok()?;
        Some(match save::read_header(&bytes) {
            Ok(header) => header.title,
            Err(error) => error,
        })
    }

    /// The lines of a menu that saves games or loads them. `empty` is what a
    /// place without a game is called.
    pub fn lines(&self, saves: bool, empty: &str) -> Vec<(String, Wish)> {
        let first = if saves { 1 } else { AUTOSAVE };
        (first..SLOTS)
            .filter_map(|slot| {
                let title = self.title(slot);
                let wish = if saves {
                    Wish::Save(slot)
                } else {
                    Wish::Load(slot)
                };
                let verb = if saves { "Save" } else { "Load" };
                let place = if slot == AUTOSAVE {
                    "autosave".to_owned()
                } else {
                    slot.to_string()
                };
                match title {
                    Some(title) => {
                        let (name, rest) = title.split_once(", ").unwrap_or((&title, ""));
                        Some((format!("{verb} {place}: {name}{TAKEN}{rest}"), wish))
                    }
                    None if saves => Some((format!("Save {place}: {empty}"), wish)),
                    None => None,
                }
            })
            .collect()
    }
}

//! Prints the code of a module in a readable way.

use warhorn_data::module;
use warhorn_vfs::GameDir;
use warhorn_world::listing;

use crate::Outcome;

/// Shows everything with code whose name contains `wanted`.
pub fn show(game: &GameDir, module: &str, wanted: &str) -> Outcome {
    let module = module::load(game, module)?;
    let found = listing::code(&module, wanted);
    match &found {
        Some(text) => print!("{text}"),
        None => eprintln!("error: {} has nothing called {wanted:?}", module.name),
    }
    Ok(found.is_some())
}

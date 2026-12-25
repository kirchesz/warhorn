use warhorn_data::{Module, Resources, Translation, check, module};
use warhorn_formats::text::decode;
use warhorn_vfs::GameDir;

use crate::Outcome;

const SHOWN: usize = 6;

pub fn check(game: &GameDir, name: &str, all: bool) -> Outcome {
    let module = module::load(game, name)?;
    let resources = Resources::load(game, name)?;
    println!(
        "{}: {} files read to the last token",
        module.name,
        module.files.len()
    );
    for (file, count) in &module.files {
        println!("  {file:<24} {count:>7}");
    }
    println!("\nBroken references");
    for warning in &resources.warnings {
        println!("  warning: {warning}");
    }
    for (kind, names) in check::references(game, &module, &resources)? {
        let limit = if all { names.len() } else { SHOWN };
        let mut list: Vec<&str> = names.iter().take(limit).map(String::as_str).collect();
        if names.len() > limit {
            list.push("...");
        }
        println!("  {kind}: {} ({})", names.len(), list.join(", "));
    }
    Ok(true)
}

pub fn show_troop(game: &GameDir, name: &str, id: &str, language: &str) -> Outcome {
    let module = module::load(game, name)?;
    let translation = Translation::load(game, &module.name, language)?;
    if translation.is_empty() && !language.eq_ignore_ascii_case("en") {
        eprintln!(
            "warning: {} has no {language:?} translation; showing English",
            module.name
        );
    }
    let wanted = id.trim_start_matches("trp_");
    let Some(troop) = (module.troops.iter())
        .find(|t| t.id.trim_start_matches("trp_").eq_ignore_ascii_case(wanted))
    else {
        eprintln!("error: {} has no troop {id:?}", module.name);
        return Ok(false);
    };
    print_troop(&module, &translation, troop);
    Ok(true)
}

fn print_troop(module: &Module, translation: &Translation, troop: &warhorn_formats::text::Troop) {
    println!(
        "{}: {} ({})",
        troop.id,
        translation.get(&troop.id, &troop.name),
        translation.get(&format!("{}_pl", troop.id), &troop.plural)
    );
    let faction = module.factions.get(troop.faction as usize);
    if let Some(faction) = faction {
        println!("  faction: {}", translation.get(&faction.id, &faction.name));
    }
    let [str_, agi, int, cha, level] = troop.attributes;
    println!("  level {level}: strength {str_}, agility {agi}, intelligence {int}, charisma {cha}");
    println!("  weapon proficiencies: {:?}", troop.proficiencies);
    for upgrade in troop.upgrades.iter().filter(|&&u| u > 0) {
        if let Some(next) = module.troops.get(*upgrade as usize) {
            println!("  upgrades to {}", translation.get(&next.id, &next.name));
        }
    }
    println!("  equipment:");
    for [item, _] in troop.inventory.iter().filter(|slot| slot[0] >= 0) {
        match module.items.get(*item as usize) {
            Some(item) => println!("    {}", translation.get(&item.id, &item.name)),
            None => println!("    {}", decode(&format!("item {item}"))),
        }
    }
}

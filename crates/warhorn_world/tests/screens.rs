//! Menus, conversations and presentations of the real modules.

use std::sync::Arc;

use warhorn_data::{Translation, module};
use warhorn_script::Machine;
use warhorn_vfs::GameDir;
use warhorn_world::screens::{self, Next};
use warhorn_world::{World, campaign, overlays};

const DIPLOMACY: &str = "Diplomacy 4.litdum";

fn started(name: &str, language: &str) -> Machine<World> {
    let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
    let game = GameDir::discover(Some(dir.as_ref())).unwrap();
    let mut loaded = module::load(&game, name).unwrap();
    loaded.translate(&Translation::load(&game, name, language).unwrap());
    let mut machine = campaign(Arc::new(loaded), 1);
    let script = machine.program.script("game_start").unwrap();
    machine.call(script, &[]);
    machine
}

fn menu_index(machine: &Machine<World>, id: &str) -> usize {
    let menus = &machine.host.module.menus;
    menus.iter().position(|m| m.id == id).unwrap()
}

#[test]
#[ignore = "needs the game"]
fn every_menu_opens() {
    let mut machine = started("Native", "en");
    let count = machine.host.module.menus.len();
    assert_eq!(count, 217);
    let mut shown = 0;
    for index in 0..count {
        if screens::open(&mut machine, index).is_ok() {
            shown += 1;
        }
        // Whatever a menu asked for must not leak into the next one.
        machine.host.ui = Default::default();
        machine.host.realm.menu = None;
    }
    println!("{shown} of {count} menus show themselves; the rest move on");
    for (operation, unknown) in &machine.report.unknown {
        println!("unknown {operation}: {unknown:?}");
    }
    assert!(shown > 150, "{shown}");
}

/// Takes the first option of every menu until the campaign map.
fn create_a_character(name: &str, language: &str) -> (Machine<World>, Vec<String>) {
    let mut machine = started(name, language);
    let mut index = menu_index(&machine, "menu_start_game_0");
    let mut texts = Vec::new();
    for _ in 0..30 {
        let menu = screens::open(&mut machine, index).expect("a menu");
        println!(
            "{}\n  {}",
            machine.host.module.menus[menu.index].id, menu.text
        );
        texts.push(menu.text.clone());
        let option = menu.options.iter().find(|o| o.enabled).expect("an option");
        println!("  > {}", option.text);
        texts.push(option.text.clone());
        match screens::choose(&mut machine, menu.index, option.index) {
            Next::Menu(next) => index = next,
            Next::Presentation(id) => {
                overlays::start(&mut machine, id).unwrap();
                let shown = machine.host.ui.presentation.as_ref().unwrap();
                println!("  presentation with {} overlays", shown.overlays.len());
                assert!(shown.overlays.len() > 3);
                // In Native the third overlay is the first ready banner.
                if name == "Native" {
                    overlays::change(&mut machine, 2, 1);
                    assert!(machine.host.ui.presentation.as_ref().unwrap().is_over());
                }
                return (machine, texts);
            }
            other => panic!("{other:?}"),
        }
    }
    panic!("character creation does not end");
}

#[test]
#[ignore = "needs the game"]
fn a_character_can_be_made_in_english() {
    let (machine, _) = create_a_character("Native", "en");
    let player = &machine.host.troops[0];
    assert!(player.attributes.iter().sum::<i64>() > 20);
}

#[test]
#[ignore = "needs the game"]
fn a_character_can_be_made_in_russian() {
    let (_, texts) = create_a_character(DIPLOMACY, "ru");
    let russian = |t: &str| t.chars().any(|c| ('а'..='я').contains(&c));
    let count = texts.iter().filter(|t| russian(t)).count();
    assert!(count * 10 > texts.len() * 9, "{count} of {}", texts.len());
}

#[test]
#[ignore = "needs the game"]
fn every_presentation_loads() {
    let mut machine = started("Native", "en");
    let count = machine.host.module.presentations.len();
    let mut built = 0;
    for id in 0..count {
        machine.host.ui = Default::default();
        overlays::start(&mut machine, id as i64).unwrap();
        let shown = machine.host.ui.presentation.as_ref().unwrap();
        built += usize::from(!shown.overlays.is_empty());
    }
    println!("{built} of {count} presentations have overlays");
    assert!(built > 40, "{built}");
}

#[test]
#[ignore = "needs the game"]
fn people_can_be_talked_to() {
    let mut machine = started("Native", "en");
    let troops = machine.host.module.troops.len();
    let (mut spoke, mut replies) = (0, 0);
    for troop in 1..troops as i64 {
        let talk = screens::talk(&mut machine, troop);
        spoke += usize::from(!talk.text.is_empty() || !talk.replies.is_empty());
        replies += talk.replies.len();
        if !talk.replies.is_empty() {
            screens::answer(&mut machine, &talk, talk.replies.len() - 1);
        } else {
            screens::proceed(&mut machine, &talk);
        }
        machine.host.ui = Default::default();
        machine.host.realm.menu = None;
    }
    println!("{spoke} of {troops} troops have something to say; {replies} replies");
    assert!(spoke > troops / 2, "{spoke}");
}

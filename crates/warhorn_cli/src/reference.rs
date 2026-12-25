//! Compares our script machine with the original game.
//!
//! `make` copies Native from the player's game into a folder of ours and adds
//! small scripts to the copy. When the player starts a new game with it, the
//! original runs them and writes the results to its log. `compare` runs the
//! same scripts here and compares.

mod blows;
mod cases;
mod classes;
mod formulas;
mod rules;
mod speeds;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use warhorn_data::module;
use warhorn_formats::text::{
    Block, Named, Operation, Script, decode, menus, missions, quick_strings, scripts,
    simple_triggers, troops,
};
use warhorn_script::{op, tag};
use warhorn_vfs::{GameDir, OutputDir};
use warhorn_world::campaign;

use crate::Outcome;
use cases::{ANSWER, Case, cases};
use formulas::{events, hands, levels};

const SOURCE: &str = "Native";
const MODULE: &str = "WarhornTest";
/// The same module with other settings in `module.ini` and one more skin.
const CHANGED_MODULE: &str = "WarhornTest2";
const CHANGED_SETTINGS: [(&str, &str); 5] = [
    ("can_run_faster_with_skills", "1"),
    ("melee_damage_speed_power", "1.0"),
    ("missile_damage_speed_power", "1.0"),
    ("extra_penetration_factor_soak", "0.5"),
    ("extra_penetration_factor_reduction", "0.5"),
];
/// Starts every line of results in the log.
const MARK: &str = "WHTEST";
/// What the numbers in the log of the formulas mean.
const KINDS: &str = "kinds.txt";
/// Modules that measure how damage grows with the speed of a blow. The first one
/// keeps the power of Native, 2.
const POWERS: [(&str, &str); 4] = [
    ("WarhornTest0", "0.0"),
    ("WarhornTest1", "1.0"),
    ("WarhornTest15", "1.5"),
    ("WarhornTest4", "4.0"),
];
/// The one among them where damage grows with the speed itself.
const SQUARELESS: &str = "WarhornTest1";
const RUNNER: &str = "warhorn_run_cases";
/// The answer of a script that ended before it could give one.
const NO_ANSWER: i64 = -999;
const NEGATED: u32 = 0x8000_0000;
const THIS_OR_NEXT: u32 = 0x4000_0000;

fn tagged(tag: u8, index: usize) -> i64 {
    i64::from(tag) << 56 | index as i64
}

pub(crate) fn operation(opcode: u32, arguments: &[i64]) -> Operation {
    Operation {
        opcode: opcode & !(NEGATED | THIS_OR_NEXT),
        negated: opcode & NEGATED != 0,
        this_or_next: opcode & THIS_OR_NEXT != 0,
        arguments: arguments.to_vec(),
    }
}

/// The scripts and strings that are added to a module.
struct Additions {
    scripts: Vec<Script>,
    strings: Vec<Named>,
    /// The number of the script that runs all cases.
    runner: usize,
}

/// `scripts` and `strings` are how many the module already has.
fn additions(cases: &[Case], scripts: usize, strings: usize) -> Additions {
    let mut out = Additions {
        scripts: Vec::new(),
        strings: Vec::new(),
        runner: scripts + cases.len(),
    };
    let register = cases::reg(ANSWER);
    let mut runner = Block::new();
    for (index, case) in cases.iter().enumerate() {
        out.scripts.push(Script {
            name: format!("warhorn_case_{index}"),
            operations: case.operations.clone(),
        });
        out.strings.push(Named {
            id: format!("qstr_warhorn_{index}"),
            text: format!("{MARK}_{index}_[{{reg{ANSWER}}}]_[{{s{ANSWER}}}]"),
        });
        runner.extend([
            operation(op::assign, &[register, NO_ANSWER]),
            operation(op::str_clear, &[ANSWER]),
            operation(op::try_begin, &[]),
            operation(op::call_script, &[tagged(tag::SCRIPT, scripts + index)]),
            operation(op::try_end, &[]),
            operation(
                op::display_message,
                &[tagged(tag::QUICK_STRING, strings + index)],
            ),
        ]);
    }
    out.scripts.push(Script {
        name: RUNNER.to_owned(),
        operations: runner,
    });
    out
}

fn write_block(out: &mut String, block: &Block) {
    let _ = write!(out, "{}", block.len());
    for operation in block {
        let mut code = operation.opcode;
        if operation.negated {
            code |= NEGATED;
        }
        if operation.this_or_next {
            code |= THIS_OR_NEXT;
        }
        let _ = write!(out, " {code} {}", operation.arguments.len());
        for argument in &operation.arguments {
            let _ = write!(out, " {argument}");
        }
    }
}

/// Line ends as in the files of the game.
fn windows_lines(text: &str) -> String {
    text.replace('\n', "\r\n")
}

/// Replaces the count on a line of its own and appends records.
fn extend(text: &str, line: usize, added: usize, records: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let count: usize = lines.get(line)?.trim().parse().ok()?;
    lines[line] = (count + added).to_string();
    let mut out = lines.join("\n");
    out.push('\n');
    out.push_str(records);
    Some(windows_lines(&out))
}

fn add_scripts(text: &str, added: &[Script]) -> Option<String> {
    let mut records = String::new();
    for script in added {
        let _ = write!(records, "{} -1\n ", script.name);
        write_block(&mut records, &script.operations);
        records.push('\n');
    }
    extend(text, 1, added.len(), &records)
}

fn add_strings(text: &str, added: &[Named]) -> Option<String> {
    let mut records = String::new();
    for string in added {
        let _ = writeln!(records, "{} {}", string.id, string.text);
    }
    extend(text, 0, added.len(), &records)
}

/// Makes a menu do more as it opens.
fn add_to_menu(text: &str, id: &str, added: &Block) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let is_it = |line: &&mut String| line.split_whitespace().next() == Some(id);
    let menu = lines.iter_mut().find(is_it)?;
    let mut tokens: Vec<String> = menu.split_whitespace().map(str::to_owned).collect();
    // Id, flags, text and mesh come before the block.
    let count: usize = tokens.get(4)?.parse().ok()?;
    tokens[4] = (count + added.len()).to_string();
    let mut block = String::new();
    write_block(&mut block, added);
    let words = block.split_whitespace().skip(1).map(str::to_owned);
    tokens.splice(5..5, words);
    *menu = tokens.join(" ");
    Some(windows_lines(&(lines.join("\n") + "\n")))
}

/// Makes a script do more before it begins.
fn add_to_script(text: &str, name: &str, added: &Block) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let at = lines
        .iter()
        .position(|l| l.split_whitespace().next() == Some(name))?;
    let code = lines.get_mut(at + 1)?;
    let (count, rest) = code.trim_start().split_once(' ')?;
    let count: usize = count.parse().ok()?;
    let mut block = String::new();
    write_block(&mut block, added);
    let (_, block) = block.split_once(' ')?;
    *code = format!(" {} {block} {rest}", count + added.len());
    Some(windows_lines(&(lines.join("\n") + "\n")))
}

fn add_trigger(text: &str, interval: f32, operations: &Block) -> Option<String> {
    let mut record = format!("{interval:.6} ");
    write_block(&mut record, operations);
    record.push_str(" \n");
    extend(text, 1, 1, &record)
}

/// What a module asks the original about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// Operations of scripts, and the speed of parties.
    Scripts,
    Blows,
    /// Who is infantry, an archer or cavalry.
    Classes,
    /// Rules that modders took from the code of the original.
    Formulas,
    /// The same rules for the player, and damage by speed.
    Player,
    /// At what distance simpler meshes are shown.
    Levels,
    /// Blows from horses that gallop, and what was left open.
    Riders,
    /// What soldiers take from what they own.
    Outfits,
    /// Events and what they are told, props, blocks and how far riders turn.
    Events,
    /// What has to be seen, and a few things that the events left open.
    Looks,
    /// Limits of riders for blows and blocks, crushing in motion, and what else
    /// was left open.
    Rest,
    /// Things on the ground, kicks, second forms of weapons and late blocks.
    Hands,
}

pub fn make(game: &GameDir, output: &Path, about: About) -> Outcome {
    match about {
        About::Scripts => {}
        About::Formulas
        | About::Player
        | About::Levels
        | About::Riders
        | About::Outfits
        | About::Events
        | About::Looks
        | About::Rest
        | About::Hands => return make_formulas(game, output, about),
        About::Blows | About::Classes => return make_battle(game, output, about),
    }
    let folder = output.join(MODULE);
    let target = OutputDir::create(game, &folder)?;
    let source = PathBuf::from("Modules").join(SOURCE);
    let read = |file: &str| -> Result<String, warhorn_vfs::Error> {
        Ok(String::from_utf8_lossy(&game.read(&source.join(file))?).into_owned())
    };
    let old = [
        read("scripts.txt")?,
        read("quick_strings.txt")?,
        read("menus.txt")?,
        read("simple_triggers.txt")?,
    ];
    let module = module::load(game, SOURCE)?;
    let cases = cases();
    let added = additions(
        &cases,
        scripts(&old[0])?.len(),
        quick_strings(&old[1])?.len(),
    );
    let strings = quick_strings(&old[1])?.len();
    let speeds = speeds::additions(&module, strings + added.strings.len());
    let mut all_strings = added.strings;
    all_strings.extend(speeds.strings);
    let broken = "a file of the module has an unexpected layout";
    // The first page runs the cases and the last one starts the campaign, so
    // that nobody has to click through the story.
    let first = [operation(
        op::call_script,
        &[tagged(tag::SCRIPT, added.runner)],
    )];
    let last = [
        operation(op::rest_for_hours, &[speeds::HOURS, 5, 0]),
        operation(op::change_screen_return, &[]),
    ];
    let menus_text = add_to_menu(&old[2], "menu_start_game_0", &first.to_vec()).ok_or(broken)?;
    let new = [
        add_scripts(&old[0], &added.scripts).ok_or(broken)?,
        add_strings(&old[1], &all_strings).ok_or(broken)?,
        add_to_menu(&menus_text, "menu_start_phase_2", &last.to_vec()).ok_or(broken)?,
        add_trigger(&old[3], 1.0, &speeds.trigger).ok_or(broken)?,
    ];
    // Whatever we write must be readable before the game sees it.
    scripts(&new[0])?;
    quick_strings(&new[1])?;
    menus(&new[2])?;
    simple_triggers(&new[3])?;

    let mut copied = 0;
    for file in game.files()? {
        if let Ok(relative) = file.strip_prefix(&source) {
            target.write(relative, &game.read(&file)?)?;
            copied += 1;
        }
    }
    let changed = [
        "scripts.txt",
        "quick_strings.txt",
        "menus.txt",
        "simple_triggers.txt",
    ];
    for (file, text) in changed.iter().zip(&new) {
        target.write(Path::new(file), text.as_bytes())?;
    }
    println!(
        "Made {} from {copied} files of your {SOURCE}, with {} cases.\n",
        folder.display(),
        cases.len()
    );
    println!("1. Copy the folder {MODULE} into the Modules folder of the game.");
    println!("2. In the launcher choose {MODULE} and turn on edit mode in Configure, Advanced.");
    println!("3. Start a new game and make a character. On the map, wait four days, then quit.");
    println!("4. Run: warhorn_cli script compare \"<game folder>/rgl_log.txt\"");
    println!("5. Delete {MODULE} from the Modules folder.");
    Ok(true)
}

/// A module that measures something in a scene of its own.
fn make_battle(game: &GameDir, output: &Path, about: About) -> Outcome {
    let folder = output.join(MODULE);
    let source = PathBuf::from("Modules").join(SOURCE);
    let read = |file: &str| -> Result<String, warhorn_vfs::Error> {
        // Every byte becomes a character and back, whatever the encoding.
        let bytes = game.read(&source.join(file))?;
        Ok(bytes.iter().map(|b| char::from(*b)).collect())
    };
    let module = module::load(game, SOURCE)?;
    let broken = "a file of the module has an unexpected layout";
    let (menu_text, mission_text) = (read("menus.txt")?, read("mission_templates.txt")?);
    let strings = read("quick_strings.txt")?;
    let (troop_text, count) = (read("troops.txt")?, quick_strings(&strings)?.len());
    let added = match about {
        About::Classes => classes::additions(&module, &troop_text, count),
        _ => blows::additions(&module, &troop_text, count),
    }
    .ok_or(broken)?;
    let menu_text = add_to_menu(&menu_text, "menu_start_game_0", &added.enter).ok_or(broken)?;
    let new = [
        ("troops.txt", windows_lines(&added.troops)),
        (
            "quick_strings.txt",
            add_strings(&strings, &added.strings).ok_or(broken)?,
        ),
        (
            "menus.txt",
            extend(&menu_text, 1, 1, &added.menu).ok_or(broken)?,
        ),
        (
            "mission_templates.txt",
            extend(&mission_text, 1, 1, &added.mission).ok_or(broken)?,
        ),
    ];
    // Whatever we write must be readable before the game sees it.
    let sizes = [
        troops(&new[0].1)?.len() - module.troops.len(),
        quick_strings(&new[1].1)?.len() - module.quick_strings.len(),
        menus(&new[2].1)?.len() - module.menus.len(),
        missions(&new[3].1)?.len() - module.missions.len(),
    ];
    if sizes != [0, added.strings.len(), 1, 1] {
        return Err(broken.into());
    }

    let target = OutputDir::create(game, &folder)?;
    let mut copied = 0;
    for file in game.files()? {
        if let Ok(relative) = file.strip_prefix(&source) {
            target.write(relative, &game.read(&file)?)?;
            copied += 1;
        }
    }
    for (file, text) in &new {
        let bytes: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c).ok()).collect();
        target.write(Path::new(file), &bytes.ok_or(broken)?)?;
    }
    println!(
        "Made {} from {copied} files of your {SOURCE}.\n",
        folder.display()
    );
    println!("1. Copy the folder {MODULE} into the Modules folder of the game.");
    println!("2. In the launcher choose {MODULE} and turn on edit mode in Configure, Advanced.");
    println!("3. Start a new game and choose \"Begin.\".");
    println!("4. Wait until the battle ends, then quit: blows take four minutes.");
    println!("5. Run: warhorn_cli script compare \"<game folder>/rgl_log.txt\"");
    println!("6. Delete {MODULE} from the Modules folder.");
    Ok(true)
}

/// A module with experiments of its own, one after another.
fn make_formulas(game: &GameDir, output: &Path, about: About) -> Outcome {
    let player = matches!(about, About::Player | About::Riders);
    let source = PathBuf::from("Modules").join(SOURCE);
    let read = |file: &str| -> Result<String, warhorn_vfs::Error> {
        // Every byte becomes a character and back, whatever the encoding.
        let bytes = game.read(&source.join(file))?;
        Ok(bytes.iter().map(|b| char::from(*b)).collect())
    };
    let module = module::load(game, SOURCE)?;
    let broken = "a file of the module has an unexpected layout";
    let added = formulas::additions(&module, module.quick_strings.len(), about).ok_or(broken)?;
    let menu_text = add_to_menu(&read("menus.txt")?, "menu_start_game_0", &added.enter);
    let menu_text = menu_text.ok_or(broken)?;
    let longer = |file: &str, line, count, records: &str| -> Result<String, Box<dyn Error>> {
        Ok(extend(&read(file)?, line, count, records).ok_or(broken)?)
    };
    let strings = add_strings(&read("quick_strings.txt")?, &added.strings).ok_or(broken)?;
    let mut old_scripts = read("scripts.txt")?;
    if about == About::Events {
        let counted = "game_get_skill_modifier_for_troop";
        let counts = events::count_skill_calls();
        old_scripts = add_to_script(&old_scripts, counted, &counts).ok_or(broken)?;
    }
    let new = [
        ("quick_strings.txt", strings),
        (
            "menus.txt",
            extend(&menu_text, 1, 1, &added.menu).ok_or(broken)?,
        ),
        (
            "mission_templates.txt",
            longer(
                "mission_templates.txt",
                1,
                added.mission_count,
                &added.missions,
            )?,
        ),
        (
            "item_kinds1.txt",
            longer("item_kinds1.txt", 1, added.item_count, &added.items)?,
        ),
        (
            "troops.txt",
            longer("troops.txt", 1, added.troop_count, &added.troops)?,
        ),
        ("scenes.txt", longer("scenes.txt", 1, 1, &added.scene)?),
        (
            "scripts.txt",
            add_scripts(&old_scripts, &added.scripts).ok_or(broken)?,
        ),
        (
            "scene_props.txt",
            longer("scene_props.txt", 1, added.prop_count, &added.props)?,
        ),
        (
            "presentations.txt",
            longer(
                "presentations.txt",
                1,
                usize::from(!added.presentation.is_empty()),
                &added.presentation,
            )?,
        ),
        (
            "simple_triggers.txt",
            add_trigger(&read("simple_triggers.txt")?, 1.0, &added.trigger).ok_or(broken)?,
        ),
    ];
    let ini = read("module.ini")?;
    let with = |settings: &[(&str, &str)]| change_settings(&ini, settings).ok_or(broken);
    let mut modules = vec![(MODULE, Vec::new())];
    if about == About::Levels {
        let line = format!("load_mod_resource = {}\r\n", levels::RESOURCE);
        modules[0]
            .1
            .push(("module.ini", format!("{}\r\n{line}", ini.trim_end())));
    } else if player {
        let powers = POWERS.iter();
        let powers = powers.filter(|(n, _)| about == About::Player || *n == SQUARELESS);
        for (name, power) in powers {
            let mut changes = vec![("melee_damage_speed_power", *power)];
            if about == About::Riders {
                changes.push(("couched_lance_damage_multiplier", "1.3"));
            }
            let settings = with(&changes)?;
            modules.push((name, vec![("module.ini", settings)]));
        }
    } else if matches!(about, About::Events | About::Looks) {
        let settings = with(&[("crush_through_treshold", "1.0")])?;
        modules.push((CHANGED_MODULE, vec![("module.ini", settings)]));
    } else if about == About::Hands {
        let settings = with(&[("mission_object_prune_time", hands::PRUNE_TIME)])?;
        modules[0].1.push(("module.ini", settings));
    } else if !matches!(about, About::Outfits | About::Rest) {
        let skins = repeat_last_skin(&read("skins.txt")?).ok_or(broken)?;
        let settings = with(&CHANGED_SETTINGS)?;
        modules.push((
            CHANGED_MODULE,
            vec![("module.ini", settings), ("skins.txt", skins)],
        ));
    }
    for (name, more) in modules {
        let folder = output.join(name);
        let target = OutputDir::create(game, &folder)?;
        for file in game.files()? {
            if let Ok(relative) = file.strip_prefix(&source) {
                target.write(relative, &game.read(&file)?)?;
            }
        }
        for (file, text) in new.iter().chain(&more) {
            let bytes: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c).ok()).collect();
            target.write(Path::new(file), &bytes.ok_or(broken)?)?;
        }
        if about == About::Levels {
            let file = Path::new("Resource").join(format!("{}.brf", levels::RESOURCE));
            target.write(&file, &levels::resource())?;
        }
        let mut kinds = String::new();
        if player {
            let power = POWERS.iter().find(|(n, _)| *n == name);
            let _ = writeln!(kinds, "POWER {}", power.map_or("2.0", |(_, p)| p));
        }
        if name == CHANGED_MODULE {
            kinds.push_str("CHANGED\n");
        }
        for (index, kind) in added.kinds.iter().enumerate() {
            let _ = writeln!(kinds, "KIND {} {kind}", index + 1);
        }
        target.write(Path::new(KINDS), kinds.as_bytes())?;
        println!("Made {}.", folder.display());
    }
    if about == About::Levels {
        println!("1. Copy the folder into the Modules folder of the game.");
        println!("2. In the launcher choose {MODULE}, turn on edit mode in Configure, Advanced,");
        println!("   and start a new game. Eight times it shows soldiers with boxes, 12 seconds");
        println!("   each. Take a picture of every one.");
        println!("3. The first four are at a view of 75 degrees, the others at 40. Everybody");
        println!("   is 7% further away than the one on his left; rgl_log.txt has the distances.");
        println!("4. Red boxes are the full mesh, then come green, blue, yellow and white ones.");
        println!("5. Repeat it with other settings for the detail of characters.");
        return Ok(true);
    }
    if about == About::Outfits {
        println!("1. Copy the folder into the Modules folder of the game.");
        println!("2. In the launcher choose {MODULE}, turn on edit mode in Configure, Advanced,");
        println!("   and start a new game. It runs by itself for four minutes.");
        println!("3. Quit when it is back on the map, and copy rgl_log.txt next to {KINDS}.");
        println!("4. Delete the folder from the Modules folder.");
        return Ok(true);
    }
    if about == About::Rest {
        println!("1. Copy the folder into the Modules folder of the game.");
        println!("2. In the launcher choose {MODULE}, turn on edit mode in Configure, Advanced,");
        println!("   and start a new game. It runs by itself for ten minutes. In the last one");
        println!("   and a half take pictures: four groups of four, six rows of people seen from");
        println!("   behind, and a target that is further away every three seconds.");
        println!("3. Copy rgl_log.txt next to {KINDS}, and delete the folder.");
        return Ok(true);
    }
    if about == About::Hands {
        println!("1. Copy the folder into the Modules folder of the game.");
        println!("2. In the launcher choose {MODULE}, turn on edit mode in Configure, Advanced,");
        println!("   and start a new game. It runs by itself for five minutes. Then the");
        println!("   names of the experiments say which key to press: F while looking at the");
        println!("   thing on the ground, G, X, and in the end E every two seconds.");
        println!("3. Copy rgl_log.txt next to {KINDS}, and delete the folder.");
        return Ok(true);
    }
    if about == About::Looks {
        println!("1. Copy both folders into the Modules folder of the game.");
        println!("2. In the launcher choose {MODULE}, turn on edit mode in Configure, Advanced,");
        println!("   and start a new game. After a minute and a half comes a page: move the");
        println!("   mouse over it and press each button on what is there. Then hit the thing");
        println!("   before you, and take a picture of every group of four that follows.");
        println!("3. {CHANGED_MODULE} has 1.0 for crush_through_treshold.");
        println!("4. Delete the folders from the Modules folder.");
        return Ok(true);
    }
    if about == About::Events {
        println!("1. Copy both folders into the Modules folder of the game.");
        println!("2. In the launcher choose {MODULE}, turn on edit mode in Configure, Advanced,");
        println!("   and start a new game. It runs by itself for eight minutes.");
        println!("3. Quit after an hour on the map, and copy rgl_log.txt next to {KINDS}.");
        println!("4. {CHANGED_MODULE} has 1.0 for crush_through_treshold.");
        println!("5. Delete the folders from the Modules folder.");
        return Ok(true);
    }
    if about == About::Riders {
        println!("1. Copy both folders into the Modules folder of the game.");
        println!(
            "2. In the launcher choose {MODULE} and turn on edit mode in Configure, Advanced."
        );
        println!(
            "3. Start a new game. It runs by itself for a quarter of an hour. Quit when it is"
        );
        println!("   back on the map, and copy rgl_log.txt next to {KINDS} of the module.");
        println!(
            "4. {SQUARELESS} has another power of the speed, and couched lances do twice as much."
        );
        println!("5. Delete the folders from the Modules folder.");
        return Ok(true);
    }
    if player {
        println!("1. Copy the folders into the Modules folder of the game.");
        println!(
            "2. In the launcher choose {MODULE} and turn on edit mode in Configure, Advanced."
        );
        println!(
            "3. In the options of the game give attack and defense a key, and let the position"
        );
        println!("   of the enemy choose the direction of attacks. Then start a new game.");
        println!(
            "4. After three minutes the camera follows a man in brown clothes. Until the last"
        );
        println!(
            "   mission press the keys: attack again and again; when he gets a shield, defend"
        );
        println!("   again and again; when arrows fly, hold it; when nobody is left, run forward.");
        println!(
            "5. Quit, and copy rgl_log.txt from the game folder next to {KINDS} of the module."
        );
        println!("6. The other modules differ in the power of the speed of blows. They only need");
        println!("   the first three minutes, without any key. To compare them write their logs");
        println!("   into one file, each after the {KINDS} of its module.");
        println!("7. Run: warhorn_cli script compare <copy>");
        println!("8. Delete the folders from the Modules folder.");
        return Ok(true);
    }
    println!("1. Copy both folders into the Modules folder of the game.");
    println!("2. In the launcher choose {MODULE} and turn on edit mode in Configure, Advanced.");
    println!(
        "3. Start a new game. It runs by itself for a quarter of an hour: scenes, then the map."
    );
    println!("4. After three days on the map quit, and copy rgl_log.txt from the game folder");
    println!("   next to {KINDS} of the module.");
    println!("5. Run: warhorn_cli script compare <copy>");
    println!("6. Do the same with {CHANGED_MODULE}, then delete both from the Modules folder.");
    Ok(true)
}

/// Gives other values to settings that are already there.
fn change_settings(text: &str, changes: &[(&str, &str)]) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (key, value) in changes {
        let is_it = |line: &&mut String| line.split('=').next().map(str::trim) == Some(key);
        *lines.iter_mut().find(is_it)? = format!("{key} = {value}");
    }
    Some(windows_lines(&(lines.join("\n") + "\n")))
}

/// Appends a copy of the last skin, for the original counts them.
fn repeat_last_skin(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let count: usize = lines.get(1)?.trim().parse().ok()?;
    // A skin begins with its name and flags, and nothing else does.
    let is_start = |line: &&str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.len() == 2 && words[0].parse::<f32>().is_err() && words[1].parse::<u32>().is_ok()
    };
    let starts: Vec<usize> = (2..lines.len()).filter(|&i| is_start(&lines[i])).collect();
    if starts.len() != count {
        return None;
    }
    let copy = lines[*starts.last()?..].join("\n") + "\n";
    extend(text, 1, 1, &copy)
}

/// Results by case, from any text that contains them.
fn results(text: &str) -> BTreeMap<usize, String> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let Some((_, rest)) = line.split_once(MARK) else {
            continue;
        };
        let rest = decode(rest);
        if let Some((index, answer)) = rest.trim_start().split_once(' ')
            && let Ok(index) = index.parse()
        {
            out.insert(index, answer.trim().to_owned());
        }
    }
    out
}

/// Runs the cases on our machine, in a module with the same additions.
fn ours(mut module: warhorn_data::Module) -> BTreeMap<usize, String> {
    let added = additions(&cases(), module.scripts.len(), module.quick_strings.len());
    module.scripts.extend(added.scripts);
    module.quick_strings.extend(added.strings);
    let mut machine = campaign(Arc::new(module), 1);
    machine.call(added.runner, &[]);
    let messages = machine.host.realm.messages.iter();
    let text: Vec<&str> = messages.map(|m| m.text.as_str()).collect();
    results(&text.join("\n"))
}

pub fn compare(game: &GameDir, log: Option<&Path>) -> Outcome {
    let original = match log {
        Some(log) => {
            let bytes = std::fs::read(log).map_err(|e| format!("{}: {e}", log.display()))?;
            let mut text = String::from_utf8_lossy(&bytes).into_owned();
            if let Ok(kinds) = std::fs::read_to_string(log.with_file_name(KINDS)) {
                text.insert_str(0, &kinds);
            }
            if rules::show(&text)
                || blows::show(&text)
                || classes::show(&text, &module::load(game, SOURCE)?)
            {
                return Ok(true);
            }
            results(&text)
        }
        None => BTreeMap::new(),
    };
    if log.is_some() && original.is_empty() {
        eprintln!("error: the log has no results; was edit mode on?");
        return Ok(false);
    }
    let ours = ours(module::load(game, SOURCE)?);
    let mut different = 0;
    println!("{:<62}{:>28}{:>28}", "", "original", "ours");
    for (index, case) in cases().iter().enumerate() {
        let get = |list: &BTreeMap<usize, String>| list.get(&index).cloned();
        let (theirs, ours) = (get(&original), get(&ours));
        let differs = log.is_some() && theirs != ours;
        different += usize::from(differs);
        println!(
            "{} {index:>2} {:<58}{:>28}{:>28}",
            if differs { '!' } else { ' ' },
            case.name,
            theirs.as_deref().unwrap_or("-"),
            ours.as_deref().unwrap_or("-"),
        );
    }
    if log.is_some() {
        println!("\n{different} of {} cases differ", cases().len());
    }
    let text = log.map(std::fs::read).transpose()?;
    let text = text.map(|t| String::from_utf8_lossy(&t).into_owned());
    speeds::compare(module::load(game, SOURCE)?, text.as_deref());
    Ok(different == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additions_can_be_read_back() {
        let old_scripts = "scriptsfile version 1\n1\ngame_start -1\n 1 4 0 \n";
        let old_strings = "2\r\nqstr_a a\r\nqstr_b b\r\n";
        let old_menus = "menusfile version 1\n 1\nmenu_a 0 Text none 1 4 0 0\n";
        let added = additions(&cases(), 1, 2);
        let new = scripts(&add_scripts(old_scripts, &added.scripts).unwrap()).unwrap();
        assert_eq!(new[1..], added.scripts[..]);
        assert_eq!(new[added.runner].name, RUNNER);
        let new = quick_strings(&add_strings(old_strings, &added.strings).unwrap()).unwrap();
        assert_eq!(new[2..], added.strings[..]);
        let call = vec![operation(
            op::call_script,
            &[tagged(tag::SCRIPT, added.runner)],
        )];
        let new = menus(&add_to_menu(old_menus, "menu_a", &call).unwrap()).unwrap();
        assert_eq!(new[0].on_enter.len(), 2);
        assert_eq!(new[0].on_enter[0].opcode, op::call_script);
    }

    #[test]
    fn finds_results_anywhere_in_a_line() {
        let found = results(" 12:01 - WHTEST 3 [5] []\r\nother\nWHTEST 10 [-999] [a b]");
        assert_eq!(found[&3], "[5] []");
        assert_eq!(found[&10], "[-999] [a b]");
    }

    #[test]
    #[ignore = "needs the game"]
    fn answers_are_those_of_the_original() {
        let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
        let game = GameDir::discover(Some(dir.as_ref())).unwrap();
        let log = include_str!("../../../docs/measurements/warband-1.174.log");
        let (theirs, ours) = (results(log), ours(module::load(&game, SOURCE).unwrap()));
        let differ: Vec<&str> = (cases().iter().enumerate())
            .filter(|(index, _)| theirs.get(index) != ours.get(index))
            .map(|(_, case)| case.name)
            .collect();
        // The first is garbage from another script, and the player has no name
        // before a character is made, which this engine cannot do yet.
        let known = ["a local variable that was never set", "name of the player"];
        assert_eq!(differ, known);
    }

    #[test]
    fn every_case_that_needs_no_module_gives_an_answer() {
        let answers = ours(warhorn_data::Module::default());
        assert_eq!(answers.len(), cases().len());
        for (index, case) in cases().iter().enumerate() {
            if let Some(expected) = case.known {
                assert_eq!(answers[&index], expected, "{}", case.name);
            }
        }
    }
}

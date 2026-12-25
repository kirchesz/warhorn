//! Names and shows what is in a module: the numbers of its records, their
//! data, and its code in a readable way.

use std::fmt::Write;

use warhorn_data::Module;
use warhorn_formats::text::{Block, Operation, decode};
use warhorn_script::{Argument, OPERATIONS, name, op, tag};

/// The kinds of records that constants name: their tag, what they are called
/// here, and how their ids begin.
pub const KINDS: [(u8, &str, &str); 19] = [
    (tag::STRING, "string", "str_"),
    (ITEM, "item", "itm_"),
    (TROOP, "troop", "trp_"),
    (FACTION, "faction", "fac_"),
    (QUEST, "quest", "qst_"),
    (TEMPLATE, "party template", "pt_"),
    (PARTY, "party", "p_"),
    (SCENE, "scene", "scn_"),
    (MISSION, "mission", "mst_"),
    (MENU, "menu", "menu_"),
    (tag::SCRIPT, "script", "script_"),
    (PARTICLES, "particles", "psys_"),
    (PROP, "prop", "spr_"),
    (SOUND, "sound", "snd_"),
    (18, "map icon", "icon_"),
    (20, "mesh", "mesh_"),
    (PRESENTATION, "presentation", "prsnt_"),
    (TRACK, "track", "track_"),
    (24, "tableau", "tableau_"),
];

pub const ITEM: u8 = 4;
pub const TROOP: u8 = 5;
pub const FACTION: u8 = 6;
pub const QUEST: u8 = 7;
pub const TEMPLATE: u8 = 8;
pub const PARTY: u8 = 9;
pub const SCENE: u8 = 10;
pub const MISSION: u8 = 11;
pub const MENU: u8 = 12;
pub const PARTICLES: u8 = 14;
pub const PROP: u8 = 15;
pub const SOUND: u8 = 16;
pub const PRESENTATION: u8 = 21;
pub const TRACK: u8 = 23;

/// Calls a macro with the list of the records of a kind.
macro_rules! listed {
    ($module:expr, $tag:expr, $use:ident) => {
        match $tag {
            tag::STRING => $use!($module.strings, id),
            ITEM => $use!($module.items, id),
            TROOP => $use!($module.troops, id),
            FACTION => $use!($module.factions, id),
            QUEST => $use!($module.quests, id),
            TEMPLATE => $use!($module.party_templates, id),
            PARTY => $use!($module.parties, id),
            SCENE => $use!($module.scenes, id),
            MISSION => $use!($module.missions, id),
            MENU => $use!($module.menus, id),
            tag::SCRIPT => $use!($module.scripts, name),
            PARTICLES => $use!($module.particle_systems, id),
            PROP => $use!($module.scene_props, id),
            SOUND => $use!($module.sounds.as_ref()?.sounds, id),
            18 => $use!($module.map_icons, id),
            20 => $use!($module.mesh_resources, id),
            PRESENTATION => $use!($module.presentations, id),
            TRACK => $use!($module.music, file),
            24 => $use!($module.tableaux, id),
            _ => None,
        }
    };
}

/// The id of a record.
pub fn id(module: &Module, tag: u8, index: usize) -> Option<&str> {
    macro_rules! get {
        ($list:expr, $id:ident) => {
            $list.get(index).map(|r| r.$id.as_str())
        };
    }
    listed!(module, tag, get)
}

/// The id of a record by a number of a script, or the number itself.
pub fn called(module: &Module, tag: u8, number: i64) -> String {
    let found = usize::try_from(number)
        .ok()
        .and_then(|n| id(module, tag, n));
    found.map_or_else(|| number.to_string(), str::to_owned)
}

/// All records: their tag, number and id.
pub fn ids(module: &Module) -> impl Iterator<Item = (u8, usize, &str)> {
    (KINDS.iter()).flat_map(move |(tag, ..)| {
        (0..).map_while(move |index| Some((*tag, index, id(module, *tag, index)?)))
    })
}

/// Finds a record of a kind by its number or its id, with or without what ids
/// of this kind begin with.
pub fn locate(module: &Module, tag: u8, text: &str) -> Option<usize> {
    if let Ok(number) = text.parse::<usize>() {
        return id(module, tag, number).map(|_| number);
    }
    let start = KINDS.iter().find(|k| k.0 == tag)?.2;
    let all = || (0..).map_while(|index| id(module, tag, index));
    let same = |id: &str| id.eq_ignore_ascii_case(text);
    all().position(same).or_else(|| {
        all().position(|id| {
            let bare = id
                .get(..start.len())
                .filter(|s| s.eq_ignore_ascii_case(start));
            bare.is_some_and(|_| same(&id[start.len()..]))
        })
    })
}

/// Finds a record by its full id. Scripts are called `script_name`.
pub fn find(module: &Module, text: &str) -> Option<(u8, usize)> {
    let kinds = KINDS.iter().filter(|(_, _, start)| {
        let begins = text.get(..start.len());
        begins.is_some_and(|s| s.eq_ignore_ascii_case(start))
    });
    let mut found = kinds.filter_map(|(tag, ..)| Some((*tag, locate(module, *tag, text)?)));
    found.next()
}

/// The data of a record, without its code.
pub fn record(module: &Module, tag: u8, index: usize) -> Option<String> {
    macro_rules! print {
        ($list:expr, $id:ident) => {
            $list.get(index).map(|r| format!("{r:#?}"))
        };
    }
    listed!(module, tag, print).map(|text| compact(&text))
}

/// Fields with code. It has a better way to be shown.
const CODE: [&str; 7] = [
    "triggers",
    "operations",
    "conditions",
    "consequences",
    "on_enter",
    "options",
    "spawns",
];
/// Lists that are not longer than this go into one line.
const LINE: usize = 100;

/// Makes the long form of `Debug` short: small lists in one line, equal lines
/// only once.
fn compact(text: &str) -> String {
    fn group(lines: &[&str]) -> Vec<String> {
        let indent = |line: &str| line.len() - line.trim_start().len();
        let mut out: Vec<String> = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let line = lines[at];
            let opens = line.ends_with(['{', '[', '(']);
            let close = (lines[at + 1..].iter()).position(|l| indent(l) == indent(line));
            let Some(close) = close.filter(|_| opens).map(|c| at + 1 + c) else {
                out.push(line.to_owned());
                at += 1;
                continue;
            };
            let field = line.trim_start().split(':').next().unwrap_or("");
            let inner = group(&lines[at + 1..close]);
            let joined: Vec<&str> = inner.iter().map(|l| l.trim_start()).collect();
            let joined = joined.join(" ");
            if CODE.contains(&field) {
                let pad = " ".repeat(indent(line));
                out.push(format!("{pad}{field}: see `code`,"));
            } else if line.len() + joined.len() < LINE {
                let joined = joined.trim_end_matches(',');
                out.push(format!("{line}{joined}{}", lines[close].trim_start()));
            } else {
                out.push(line.to_owned());
                out.extend(inner);
                out.push(lines[close].to_owned());
            }
            at = close + 1;
        }
        let mut short: Vec<(String, usize)> = Vec::new();
        for line in out {
            match short.last_mut() {
                Some((last, count)) if *last == line => *count += 1,
                _ => short.push((line, 1)),
            }
        }
        let times = |(line, count): (String, usize)| match count {
            1 => line,
            _ => format!("{line} (x{count})"),
        };
        short.into_iter().map(times).collect()
    }
    let lines: Vec<&str> = text.lines().collect();
    group(&lines).join("\n")
}

/// Reads an argument the way it is printed: a number, `reg5`, `s5`, `pos5`,
/// `$global`, or the id of a record.
pub fn read_argument(module: &Module, text: &str) -> Result<i64, String> {
    if let Ok(number) = text.parse::<i64>() {
        return Ok(number);
    }
    let after = |start: &str| text.strip_prefix(start)?.parse::<usize>().ok();
    if let Some(index) = after("reg") {
        return Ok(Argument::Register(index).raw());
    }
    if let Some(index) = after("pos").or_else(|| after("s")) {
        return Ok(index as i64);
    }
    if let Some(name) = text.strip_prefix('$') {
        let index = global(module, name).ok_or_else(|| format!("there is no {text}"))?;
        return Ok(Argument::Global(index).raw());
    }
    let (tag, index) = find(module, text).ok_or_else(|| format!("what is {text:?}?"))?;
    let value = index as i64;
    Ok(Argument::Constant { tag, value }.raw())
}

/// The number of a global variable, given with or without `$`.
pub fn global(module: &Module, name: &str) -> Option<usize> {
    let name = name.trim_start_matches('$');
    module.variables.iter().position(|v| v == name)
}

/// Reads one operation: its name and its arguments.
pub fn read_operation(module: &Module, words: &[&str]) -> Result<Block, String> {
    let (name, arguments) = words.split_first().ok_or("which operation?")?;
    let known = OPERATIONS.iter().find(|o| o.name == *name);
    let known = known.ok_or_else(|| format!("there is no operation {name:?}"))?;
    let arguments: Result<Vec<i64>, String> = (arguments.iter())
        .map(|a| read_argument(module, a))
        .collect();
    Ok(vec![Operation {
        opcode: known.opcode,
        negated: false,
        this_or_next: false,
        arguments: arguments?,
    }])
}
/// An argument in a readable way.
pub fn argument(module: &Module, raw: i64) -> String {
    match Argument::new(raw) {
        Argument::Register(index) => format!("reg{index}"),
        Argument::Local(index) => format!(":{index}"),
        Argument::Global(index) => {
            let name = module.variables.get(index).map_or("?", String::as_str);
            format!("${name}")
        }
        Argument::Constant { tag, value } => {
            let index = usize::try_from(value).unwrap_or(usize::MAX);
            let text = match tag {
                tag::STRING => module.strings.get(index),
                tag::QUICK_STRING => module.quick_strings.get(index),
                _ => None,
            };
            if let Some(text) = text {
                return format!("{:?}", decode(&text.text));
            }
            match id(module, tag, index) {
                Some(id) => id.to_owned(),
                None if tag == 0 => value.to_string(),
                None => format!("{tag}#{value}"),
            }
        }
    }
}

fn block(out: &mut String, module: &Module, title: &str, block: &Block) {
    if block.is_empty() {
        return;
    }
    _ = writeln!(out, "  {title}:");
    let mut depth = 2usize;
    for operation in block {
        let code = operation.opcode;
        let opens = matches!(
            code,
            op::try_begin
                | op::try_for_range
                | op::try_for_range_backwards
                | op::try_for_parties
                | op::try_for_agents
                | op::try_for_prop_instances
                | op::try_for_players
        );
        if code == op::try_end || code == op::else_try {
            depth = depth.saturating_sub(1).max(2);
        }
        let arguments: Vec<String> = (operation.arguments.iter())
            .map(|&a| argument(module, a))
            .collect();
        _ = writeln!(
            out,
            "{}{}{}{} {}",
            "  ".repeat(depth),
            if operation.this_or_next { "or " } else { "" },
            if operation.negated { "not " } else { "" },
            name(code),
            arguments.join(", ")
        );
        if opens || code == op::else_try {
            depth += 1;
        }
    }
}

/// Everything with code whose name contains `wanted`, or is exactly what
/// follows a `=`. `None` if there is nothing.
pub fn code(module: &Module, wanted: &str) -> Option<String> {
    let mut text = String::new();
    let out = &mut text;
    let wanted = wanted.to_lowercase();
    let fits = |id: &str| match wanted.strip_prefix('=') {
        Some(exact) => id.to_lowercase() == exact,
        None => id.to_lowercase().contains(&wanted),
    };
    for script in module.scripts.iter().filter(|s| fits(&s.name)) {
        _ = writeln!(out, "script {}", script.name);
        block(out, module, "code", &script.operations);
    }
    for menu in module.menus.iter().filter(|m| fits(&m.id)) {
        _ = writeln!(out, "{} {:?}", menu.id, decode(&menu.text));
        block(out, module, "on entry", &menu.on_enter);
        for (at, option) in menu.options.iter().enumerate() {
            let (id, words) = (&option.id, decode(&option.text));
            _ = writeln!(out, "  option {at} {id} {words:?}");
            block(out, module, "if", &option.conditions);
            block(out, module, "then", &option.consequences);
        }
    }
    let state = |index: i64| {
        let index = usize::try_from(index).ok();
        let state = index.and_then(|i| module.dialog_states.get(i));
        state.map_or("?", String::as_str)
    };
    for line in &module.dialogs {
        let (from, to) = (state(line.input_state), state(line.output_state));
        if fits(&line.id) || fits(from) {
            let (id, partner, words) = (&line.id, line.partner, decode(&line.text));
            _ = writeln!(out, "{id} partner {partner:#x}, {from} -> {to} {words:?}");
            block(out, module, "if", &line.conditions);
            block(out, module, "then", &line.consequences);
        }
    }
    for mission in module.missions.iter().filter(|m| fits(&m.id)) {
        _ = writeln!(out, "{} flags {:#x}", mission.id, mission.flags);
        for spawn in &mission.spawns {
            _ = writeln!(out, "  spawn {:x?} {:?}", spawn.values, spawn.equipment);
        }
        for (at, trigger) in mission.triggers.iter().enumerate() {
            _ = writeln!(
                out,
                "  trigger {at} at {}, after {}, again {}",
                trigger.check_interval, trigger.delay_interval, trigger.rearm_interval
            );
            block(out, module, "if", &trigger.conditions);
            block(out, module, "then", &trigger.consequences);
        }
    }
    let owners = (module.presentations.iter())
        .map(|p| (&p.id, p.flags, &p.triggers))
        .chain(module.items.iter().map(|i| (&i.id, i.flags, &i.triggers)))
        .chain((module.scene_props.iter()).map(|p| (&p.id, p.flags, &p.triggers)))
        .chain((module.map_icons.iter()).map(|i| (&i.id, i.flags, &i.triggers)));
    for (id, flags, triggers) in owners.filter(|(id, ..)| fits(id)) {
        _ = writeln!(out, "{id} flags {flags:#x}");
        for trigger in triggers {
            let title = format!("at {}", trigger.interval);
            block(out, module, &title, &trigger.operations);
        }
    }
    for tableau in module.tableaux.iter().filter(|t| fits(&t.id)) {
        let (material, values) = (&tableau.material, tableau.values);
        _ = writeln!(out, "{} {material} {values:?}", tableau.id);
        block(out, module, "code", &tableau.operations);
    }
    for (at, trigger) in module.simple_triggers.iter().enumerate() {
        if fits(&format!("simple_trigger_{at}")) {
            _ = writeln!(out, "simple trigger {at} every {}", trigger.interval);
            block(out, module, "code", &trigger.operations);
        }
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::text::Named;

    fn module() -> Module {
        let named = |id: &str| Named {
            id: id.to_owned(),
            text: "Hello".to_owned(),
        };
        Module {
            strings: vec![named("str_no_string"), named("str_hello")],
            variables: vec!["g_talk".to_owned(), "g_town".to_owned()],
            ..Module::default()
        }
    }

    #[test]
    fn arguments_are_read_as_they_are_printed() {
        let module = module();
        for text in ["17", "-3", "reg5", "$g_town"] {
            let raw = read_argument(&module, text).unwrap();
            assert_eq!(argument(&module, raw), text);
        }
        assert_eq!(read_argument(&module, "s5"), Ok(5));
        assert_eq!(read_argument(&module, "pos12"), Ok(12));
        let raw = read_argument(&module, "str_hello").unwrap();
        assert_eq!(argument(&module, raw), "\"Hello\"");
        assert!(read_argument(&module, "str_what").is_err());
        assert!(read_argument(&module, "$what").is_err());
        assert!(read_argument(&module, "ж").is_err());
    }

    #[test]
    fn records_are_found_by_number_and_name() {
        let module = module();
        for text in ["1", "str_hello", "hello", "STR_Hello"] {
            assert_eq!(locate(&module, tag::STRING, text), Some(1), "{text}");
        }
        assert_eq!(locate(&module, tag::STRING, "2"), None);
        assert_eq!(find(&module, "str_hello"), Some((tag::STRING, 1)));
        assert_eq!(ids(&module).count(), 2);
        assert_eq!(called(&module, tag::STRING, -1), "-1");
    }

    #[test]
    fn data_is_printed_in_few_lines() {
        let text = "A {\n    id: \"x\",\n    sizes: [\n        1,\n        2,\n    ],\n    \
                    triggers: [\n        B,\n    ],\n    rest: [\n        0,\n        0,\n        \
                    0,\n    ],\n}";
        let short = compact(text);
        let wanted = "A {id: \"x\", sizes: [1, 2], triggers: see `code`, rest: [0, (x3)]}";
        assert_eq!(short, wanted);
    }

    #[test]
    fn operations_need_a_known_name() {
        let module = module();
        let block = read_operation(&module, &["assign", "reg1", "7"]).unwrap();
        assert_eq!(block[0].opcode, op::assign);
        assert_eq!(block[0].arguments.len(), 2);
        assert!(read_operation(&module, &["fly"]).is_err());
        assert!(read_operation(&module, &[]).is_err());
    }
}

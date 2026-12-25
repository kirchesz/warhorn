//! Asks the original game who is infantry, an archer or cavalry.
//!
//! Troops with every pair of flags and weapons enter a scene, together with
//! some of Native, and the game writes the class of each of them to its log.
//! Then their horses die, and it writes them once more.

use std::collections::BTreeMap;
use std::fmt::Write;

use warhorn_data::Module;
use warhorn_formats::text::{Block, Named, Operation};
use warhorn_script::{op, tag};

use super::blows::{Additions, at, change_troop, local, marked, write_trigger};
use super::cases::reg;
use super::{NEGATED, operation, tagged};

/// Starts the lines of the results in the log.
pub const MARK: &str = "WHCLASS";

const SCENE: &str = "scn_village_102";
const MIDDLE: [i64; 2] = [141, 286];
const MISSION: &str = "mst_warhorn_classes";
const MENU: &str = "menu_warhorn_classes";
const ONCE: f32 = 100_000_000.0;

/// Tags of constants, see `header_common` of the module system.
const TROOP: u8 = 5;
const SCENE_TAG: u8 = 10;
const MISSION_TAG: u8 = 11;
const MENU_TAG: u8 = 12;

/// Flags of troops. All of ours have their armor for certain.
const ARMOR: i64 = 0x20_0000;
const FLAGS: [(&str, i64); 7] = [
    ("no flags", 0),
    ("ranged", 0x400_0000),
    ("horse", 0x100_0000),
    ("horse, ranged", 0x500_0000),
    ("mounted", 0x400),
    ("mounted, horse", 0x100_0400),
    ("mounted, horse, ranged", 0x500_0400),
];

const SWORD: &str = "itm_sword_medieval_a";
const HORSE: &str = "itm_saddle_horse";
const GEAR: [(&str, &[&str]); 8] = [
    ("sword", &[SWORD]),
    ("sword, javelins", &[SWORD, "itm_javelin"]),
    ("javelins", &["itm_javelin"]),
    ("sword, bow", &[SWORD, "itm_hunting_bow", "itm_arrows"]),
    ("sword, crossbow", &[SWORD, "itm_crossbow", "itm_bolts"]),
    ("sword on a horse", &[SWORD, HORSE]),
    ("javelins on a horse", &[SWORD, "itm_javelin", HORSE]),
    (
        "bow on a horse",
        &[SWORD, "itm_hunting_bow", "itm_arrows", HORSE],
    ),
];
/// How many of each of ours enter in every way.
const EACH: i64 = 2;

/// Troops of Native whose weapons are chosen by chance.
const NATIVE: [&str; 16] = [
    "trp_nord_warrior",
    "trp_nord_veteran",
    "trp_nord_archer",
    "trp_swadian_man_at_arms",
    "trp_swadian_skirmisher",
    "trp_khergit_horseman",
    "trp_khergit_horse_archer",
    "trp_khergit_veteran_horse_archer",
    "trp_sarranid_veteran_footman",
    "trp_rhodok_spearman",
    "trp_forest_bandit",
    "trp_mountain_bandit",
    "trp_desert_bandit",
    "trp_sea_raider",
    "trp_looter",
    "trp_hired_blade",
];
const MANY: i64 = 5;
/// Where the scene lets people in who come with the mission. Others are called
/// by an operation.
const DOORS: [i64; 6] = [1, 2, 3, 4, 9, 10];
/// The flags of the mission: horses come along.
const WITH_HORSES: i64 = 2;

/// Troops that may be changed, because the campaign never uses them.
fn free(module: &Module) -> Vec<usize> {
    let all = module.troops.iter().enumerate();
    let is_free = |id: &str| id.contains("_multiplayer") && !id.starts_with("trp_multiplayer");
    all.filter(|(_, t)| is_free(&t.id))
        .map(|(i, _)| i)
        .collect()
}

/// Puts everyone on the ground in rows.
fn gather(troops: &[(i64, i64)]) -> Block {
    let mut out = vec![
        operation(op::set_fixed_point_multiplier, &[100]),
        operation(op::team_set_relation, &[0, 1, 1]),
    ];
    let mut place = 0;
    for &(troop, count) in troops {
        for _ in 0..count {
            let (x, y) = (place % 18 * 250 - 2100, place / 18 * 300 - 1800);
            place += 1;
            out.extend(at(1, [MIDDLE[0] * 100 + x, MIDDLE[1] * 100 + y], 0));
            out.extend([
                operation(op::set_spawn_position, &[1]),
                operation(op::spawn_agent, &[tagged(TROOP, troop as usize)]),
                operation(op::agent_set_team, &[reg(0), 0]),
            ]);
        }
    }
    out
}

/// Writes down everyone who is there.
fn note(phase: i64, string: i64) -> Block {
    let (agent, horse, item, kind) = (local(0), local(1), local(2), local(3));
    let troop = local(4);
    let mut out: Vec<Operation> = vec![
        operation(op::try_for_agents, &[agent]),
        operation(op::agent_is_human, &[agent]),
        operation(op::agent_get_troop_id, &[troop, agent]),
        operation(op::gt, &[troop, 0]),
        operation(op::assign, &[reg(51), phase]),
        operation(op::assign, &[reg(52), troop]),
        operation(op::troop_get_class, &[reg(53), troop]),
        operation(op::agent_get_class, &[reg(54), agent]),
        operation(op::agent_get_division, &[reg(55), agent]),
        operation(op::assign, &[reg(56), 0]),
        operation(op::agent_get_horse, &[horse, agent]),
        operation(op::try_begin, &[]),
        operation(op::ge, &[horse, 0]),
        operation(op::assign, &[reg(56), 1]),
        operation(op::try_end, &[]),
        // The types of its weapons, two digits for each.
        operation(op::assign, &[reg(57), 0]),
    ];
    for slot in 0..4 {
        out.extend([
            operation(op::val_mul, &[reg(57), 100]),
            operation(op::agent_get_item_slot, &[item, agent, slot]),
            operation(op::try_begin, &[]),
            operation(op::ge, &[item, 0]),
            operation(op::item_get_type, &[kind, item]),
            operation(op::val_add, &[reg(57), kind]),
            operation(op::try_end, &[]),
        ]);
    }
    out.extend([
        operation(op::display_message, &[string]),
        operation(op::try_end, &[]),
    ]);
    out
}

fn kill_horses() -> Block {
    let agent = local(0);
    vec![
        operation(op::try_for_agents, &[agent]),
        operation(op::agent_is_human | NEGATED, &[agent]),
        operation(op::agent_deliver_damage_to_agent, &[agent, agent, 1000]),
        operation(op::try_end, &[]),
    ]
}

/// `strings` is how many the module already has. `None` if it lacks something
/// that Native has.
pub fn additions(module: &Module, troops: &str, strings: usize) -> Option<Additions> {
    let item = |id: &&str| Some(module.items.iter().position(|i| i.id == *id)? as i64);
    let mut lines: Vec<String> = troops.lines().map(str::to_owned).collect();
    let mut all = Vec::new();
    let mut free = free(module).into_iter();
    for (_, flags) in FLAGS {
        for (_, gear) in GEAR {
            let troop = free.next()?;
            let mut items: Vec<i64> = gear.iter().map(item).collect::<Option<_>>()?;
            items.push(item(&"itm_shirt")?);
            let id = &module.troops[troop].id;
            let numbers = [15, 100, 100, 100];
            let skill = "skl_riding 5";
            change_troop(
                &mut lines,
                id,
                flags | ARMOR,
                &items,
                numbers,
                skill,
                module,
            )?;
            all.push((troop as i64, EACH));
        }
    }
    for id in NATIVE {
        let troop = module.troops.iter().position(|t| t.id == id)?;
        all.push((troop as i64, MANY));
    }

    let string = |n: usize| tagged(tag::QUICK_STRING, strings + n);
    let none = Block::new();
    let mut mission = format!(
        "{MISSION} warhorn_classes {WITH_HORSES}  -1\nClasses. \n\n{} 0 0 0 16 1 0  \n",
        DOORS.len() + 1
    );
    for door in DOORS {
        _ = writeln!(mission, "{door} 4112 0 16 1 0  ");
    }
    mission.push_str("6\n");
    let done = vec![
        operation(op::display_message, &[string(1)]),
        operation(op::finish_mission, &[0]),
    ];
    for (seconds, consequences) in [
        (0.9, note(0, string(0))),
        (1.0, gather(&all)),
        (4.0, note(1, string(0))),
        (6.0, kill_horses()),
        (12.0, note(2, string(0))),
        (15.0, done),
    ] {
        write_trigger(&mut mission, [seconds, 0.0, ONCE], &none, &consequences);
    }
    mission.push('\n');

    let scene = module.scenes.iter().position(|s| s.id == SCENE)?;
    let mut start = vec![
        operation(
            op::set_jump_mission,
            &[tagged(MISSION_TAG, module.missions.len())],
        ),
        operation(op::modify_visitors_at_site, &[tagged(SCENE_TAG, scene)]),
        operation(op::reset_visitors, &[]),
    ];
    for (&(troop, count), door) in all.iter().zip(DOORS.iter().cycle()) {
        let who = tagged(TROOP, troop as usize);
        start.push(operation(op::set_visitors, &[*door, who, count]));
    }
    start.extend([
        operation(op::jump_to_scene, &[tagged(SCENE_TAG, scene)]),
        operation(op::change_screen_mission, &[]),
    ]);
    let mut menu = format!(
        "{MENU} 0 Everybody_says_what_they_are. none 0 1\n mno_warhorn_classes  0  Begin.  "
    );
    super::write_block(&mut menu, &start);
    menu.push_str("  . \n");

    let registers: String = (51..=57).map(|r| format!("_{{reg{r}}}")).collect();
    let named = |id: &str, text: String| Named {
        id: format!("qstr_warhorn_{id}"),
        text,
    };
    Some(Additions {
        strings: vec![
            named("class", format!("{MARK}{registers}")),
            named("done", "All_classes_have_been_noted.".to_owned()),
        ],
        mission,
        menu,
        troops: lines.join("\n") + "\n",
        enter: vec![operation(
            op::jump_to_menu,
            &[tagged(MENU_TAG, module.menus.len())],
        )],
    })
}

/// Shows who was what. False if the log has nothing about it.
pub fn show(log: &str, module: &Module) -> bool {
    let found = marked(log, MARK);
    if found.is_empty() {
        return false;
    }
    let ours: Vec<usize> = free(module);
    let cases: Vec<String> = (FLAGS.iter())
        .flat_map(|(flags, _)| GEAR.iter().map(move |(gear, _)| format!("{flags}: {gear}")))
        .collect();
    let mut rows: BTreeMap<(i64, Vec<i64>), usize> = BTreeMap::new();
    for line in found.iter().filter(|l| l.len() == 7) {
        *rows.entry((line[1], line.clone())).or_default() += 1;
    }
    println!("Classes: 0 infantry, 1 archers, 2 cavalry\n");
    println!("when  troop  agent  group  horse     weapons  how many");
    let mut last = -1;
    for ((troop, line), count) in rows {
        if troop != last {
            let index = usize::try_from(troop).unwrap_or(0);
            let case = ours
                .iter()
                .position(|t| *t == index)
                .and_then(|c| cases.get(c));
            let mut title = module.troops.get(index).map_or("?", |t| &t.id).to_owned();
            if let Some(case) = case {
                title.clone_from(case);
            }
            println!("{title}");
            last = troop;
        }
        let [when, _, class, agent, group, horse, weapons] = line[..] else {
            continue;
        };
        let mut text = String::new();
        _ = write!(
            text,
            "{when:>4}  {class:>5}  {agent:>5}  {group:>5}  {horse:>5}"
        );
        println!("{text}  {weapons:>10}  {count:>8}");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the original has said, and what our rules say.
    #[test]
    #[ignore = "needs the game"]
    fn everyone_is_what_they_are_in_the_original() {
        use warhorn_world::agents::class;
        let game = warhorn_vfs::GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let ours = free(&module);
        let flags = |troop: usize| match ours.iter().position(|t| *t == troop) {
            Some(case) if case < FLAGS.len() * GEAR.len() => FLAGS[case / GEAR.len()].1,
            _ => module.troops[troop].flags,
        };
        let log = include_str!("../../../../docs/measurements/classes-1.174.log");
        let lines = marked(log, MARK);
        assert_eq!(lines.len(), 762);
        let mut riders = 0;
        for line in lines {
            let [_, troop, class, agent, group, horse, _] = line[..] else {
                panic!("{line:?}");
            };
            let flags = flags(troop as usize);
            let expected = class::of_troop(flags);
            assert_eq!([class, group], [expected; 2], "{line:?} {flags:#x}");
            let now = match horse {
                1 => class::CAVALRY,
                _ => class::on_foot(flags),
            };
            assert_eq!(agent, now, "{line:?} {flags:#x}");
            riders += horse;
        }
        assert_eq!(riders, 41);
    }

    #[test]
    fn a_log_without_classes_is_for_someone_else() {
        assert!(!show("WHBLOW 1 2 3", &Module::default()));
        assert!(show(" 1:00 - WHCLASS 1 0 2 2 2 1 10", &Module::default()));
    }
}

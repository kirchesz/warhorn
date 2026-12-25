//! Measures how much blows and arrows hurt.
//!
//! The original game lets fighters of known strength strike and shoot at
//! victims in known armor, and a trigger writes every hit to the log. A second
//! trigger asks the game what armor leaves of a given damage.

use std::fmt::Write;

use warhorn_data::Module;
use warhorn_formats::text::{Block, Named, Operation};
use warhorn_script::{op, tag};

use super::cases::reg;
use super::{operation, tagged, write_block};

/// Start the lines of the results in the log.
pub const HIT_MARK: &str = "WHBLOW";
pub const ARMOR_MARK: &str = "WHARMOR";

/// Flat ground without anything on it, around this place in meters.
const SCENE: &str = "scn_village_102";
const MIDDLE: [i64; 2] = [141, 286];
/// Seconds that the measurement takes.
const LENGTH: f32 = 240.0;
/// Positions are in centimeters.
const PRECISION: i64 = 100;
const MISSION: &str = "mst_warhorn_blows";
const MENU: &str = "menu_warhorn_blows";
/// Nobody dies as long as this lasts.
const HIT_POINTS: i64 = 1000;
/// Runs a trigger only once.
const ONCE: f32 = 100_000_000.0;
const ON_HIT: f32 = -28.0;

/// Tags of constants, see `header_common` of the module system.
const TROOP: u8 = 5;
const ITEM: u8 = 4;
const PARTY: u8 = 9;
const SCENE_TAG: u8 = 10;
const MISSION_TAG: u8 = 11;
const MENU_TAG: u8 = 12;

/// Slots of agents: what they are, whom they belong to and where they stand.
/// The mission has no other script that could use them.
const KIND: i64 = 1;
const PARTNER: i64 = 2;
const PLACE: [i64; 2] = [3, 4];
/// Slots of the player's party that hold one agent of each kind.
const FIRST_SLOT: i64 = 960;
/// Registers that nothing else in the mission changes.
const ASKING: i64 = 60;
const QUESTION: i64 = 61;

/// The flags of a troop that always has its armor and its bow.
const GUARANTEED: i64 = 0x20_0000 | 0x400_0000;

struct Striker {
    name: &'static str,
    weapon: &'static str,
    feed: Option<&'static str>,
    strength: i64,
    /// Power strike or power draw.
    power: i64,
    proficiency: i64,
    /// The direction of the blow: thrust, right, left or over the head.
    way: i64,
}

const fn striker(
    name: &'static str,
    weapon: &'static str,
    [strength, power, proficiency]: [i64; 3],
    way: i64,
) -> Striker {
    Striker {
        name,
        weapon,
        feed: None,
        strength,
        power,
        proficiency,
        way,
    }
}

const fn shooter(
    name: &'static str,
    weapon: &'static str,
    feed: &'static str,
    talent: [i64; 3],
) -> Striker {
    Striker {
        feed: Some(feed),
        ..striker(name, weapon, talent, 0)
    }
}

const SWORD: &str = "itm_sword_medieval_a";
const STRIKERS: [Striker; 12] = [
    striker("sword, cut", SWORD, [10, 0, 100], 1),
    striker("sword, thrust", SWORD, [10, 0, 100], 0),
    striker("sword, over the head", SWORD, [10, 0, 100], 3),
    striker("sword, power strike 5", SWORD, [15, 5, 100], 1),
    striker("sword, proficiency 300", SWORD, [10, 0, 300], 1),
    striker("sword, strength 30", SWORD, [30, 0, 100], 1),
    striker(
        "two-handed sword",
        "itm_sword_two_handed_a",
        [15, 0, 100],
        1,
    ),
    striker("mace, blunt", "itm_winged_mace", [10, 0, 100], 1),
    striker("pick, pierce", "itm_military_pick", [10, 0, 100], 1),
    shooter("bow", "itm_war_bow", "itm_arrows", [15, 4, 100]),
    shooter(
        "bow, proficiency 300",
        "itm_war_bow",
        "itm_arrows",
        [15, 4, 300],
    ),
    shooter("crossbow", "itm_crossbow", "itm_bolts", [15, 0, 100]),
];

const VICTIMS: [&str; 4] = [
    "itm_shirt",
    "itm_leather_jerkin",
    "itm_mail_hauberk",
    "itm_plate_armor",
];

/// What the game is asked about armor: damage of these weapons.
const ASKED: [&str; 3] = [SWORD, "itm_military_pick", "itm_winged_mace"];
const AMOUNTS: [i64; 4] = [0, 20, 40, 80];

pub(super) fn local(n: i64) -> i64 {
    17 << 56 | n
}

/// The records that are added to the files of a module, and the texts of its
/// troops.
pub struct Additions {
    pub strings: Vec<Named>,
    pub mission: String,
    pub menu: String,
    pub troops: String,
    /// What the first page after the start has to do.
    pub enter: Block,
}

struct Numbers {
    scene: i64,
    strikers: Vec<i64>,
    victims: Vec<i64>,
    asked: Vec<i64>,
}

pub(super) fn at(register: i64, [x, y]: [i64; 2], turned: i64) -> Vec<Operation> {
    vec![
        operation(op::init_position, &[register]),
        operation(op::position_set_x, &[register, x]),
        operation(op::position_set_y, &[register, y]),
        operation(op::position_rotate_z, &[register, turned]),
        operation(op::position_set_z_to_ground_level, &[register]),
    ]
}

/// Puts everyone in their place, facing each other.
fn gather(numbers: &Numbers) -> Block {
    let (striker, victim) = (local(0), local(1));
    let main = tagged(PARTY, 0);
    let mut out = vec![
        operation(op::set_fixed_point_multiplier, &[PRECISION]),
        operation(op::team_set_relation, &[0, 1, -1]),
    ];
    let mut melee = 0;
    let mut ranged = 0;
    for (kind, troop) in numbers.strikers.iter().enumerate() {
        for (armor, other) in numbers.victims.iter().enumerate() {
            // Meters from the middle of the free place.
            let (x, y, apart) = if STRIKERS[kind].feed.is_some() {
                ranged += 1;
                (ranged * 300 - 1950, -1900, 1000)
            } else {
                melee += 1;
                ((melee - 1) % 9 * 400 - 1600, (melee - 1) / 9 * 400, 110)
            };
            let [x, y] = [MIDDLE[0] * 100 + x, MIDDLE[1] * 100 + y];
            let mut enter = |who, troop, place: [i64; 2], turned, team, kind: usize| {
                out.extend(at(1, place, turned));
                out.extend([
                    operation(op::set_spawn_position, &[1]),
                    operation(op::spawn_agent, &[tagged(TROOP, troop as usize)]),
                    operation(op::assign, &[who, reg(0)]),
                    operation(op::agent_set_team, &[who, team]),
                    operation(op::agent_set_slot, &[who, KIND, kind as i64 + 1]),
                    operation(op::agent_set_slot, &[who, PLACE[0], place[0]]),
                    operation(op::agent_set_slot, &[who, PLACE[1], place[1]]),
                    operation(op::agent_set_max_hit_points, &[who, HIT_POINTS, 1]),
                    operation(op::agent_set_hit_points, &[who, 100, 0]),
                ]);
            };
            enter(striker, *troop, [x, y], 0, 0, kind);
            enter(
                victim,
                *other,
                [x, y + apart],
                180,
                1,
                STRIKERS.len() + armor,
            );
            out.extend([
                operation(op::agent_set_slot, &[striker, PARTNER, victim]),
                operation(op::agent_set_slot, &[victim, PARTNER, striker]),
                operation(op::agent_ai_set_aggressiveness, &[victim, 0]),
                operation(
                    op::party_set_slot,
                    &[main, FIRST_SLOT + armor as i64, victim],
                ),
                operation(op::party_set_slot, &[main, FIRST_SLOT + 10, striker]),
            ]);
        }
    }
    out
}

/// Keeps everyone in place and tells the strikers to strike.
fn drive() -> Block {
    let (agent, kind, x, y, distance) = (local(0), local(1), local(2), local(3), local(4));
    let (turned, partner, act, first_victim) =
        (local(5), local(6), local(7), STRIKERS.len() as i64);
    let mut out = vec![
        operation(op::set_fixed_point_multiplier, &[PRECISION]),
        operation(op::try_for_agents, &[agent]),
        operation(op::agent_get_slot, &[kind, agent, KIND]),
        operation(op::gt, &[kind, 0]),
        operation(op::agent_set_hit_points, &[agent, 100, 0]),
        operation(op::agent_get_slot, &[x, agent, PLACE[0]]),
        operation(op::agent_get_slot, &[y, agent, PLACE[1]]),
        operation(op::agent_get_slot, &[partner, agent, PARTNER]),
        operation(op::assign, &[turned, 0]),
        operation(op::try_begin, &[]),
        operation(op::gt, &[kind, first_victim]),
        operation(op::assign, &[turned, 180]),
        operation(op::try_end, &[]),
    ];
    out.extend(at(1, [x, y], turned));
    out.extend([
        operation(op::agent_get_position, &[2, agent]),
        operation(op::get_distance_between_positions, &[distance, 1, 2]),
        operation(op::try_begin, &[]),
        operation(op::gt, &[distance, 40]),
        operation(op::agent_set_position, &[agent, 1]),
        operation(op::try_end, &[]),
        operation(op::try_begin, &[]),
        operation(op::gt, &[kind, first_victim]),
        operation(op::agent_set_scripted_destination_no_attack, &[agent, 1]),
        operation(op::else_try, &[]),
        operation(op::agent_refill_ammo, &[agent]),
        operation(op::agent_set_look_target_agent, &[agent, partner]),
        operation(op::agent_get_attack_action, &[act, agent]),
        operation(op::eq, &[act, 0]),
    ]);
    for (index, striker) in STRIKERS.iter().enumerate() {
        if striker.feed.is_none() {
            out.extend([
                operation(op::try_begin, &[]),
                operation(op::eq, &[kind, index as i64 + 1]),
                operation(op::agent_set_attack_action, &[agent, striker.way, 0]),
                operation(op::try_end, &[]),
            ]);
        }
    }
    out.extend([operation(op::try_end, &[]), operation(op::try_end, &[])]);
    out
}

/// Writes a hit down and takes its damage away.
fn note(string: i64) -> Block {
    let (victim, striker) = (local(0), local(1));
    let mut out = vec![
        operation(op::assign, &[reg(53), reg(0)]),
        operation(op::eq, &[reg(ASKING), 0]),
        operation(op::store_trigger_param, &[victim, 1]),
        operation(op::store_trigger_param, &[striker, 2]),
        operation(op::store_trigger_param, &[reg(54), 3]),
        operation(op::store_trigger_param, &[reg(55), 4]),
        operation(op::set_trigger_result, &[0]),
        operation(op::set_fixed_point_multiplier, &[PRECISION]),
        operation(op::agent_get_slot, &[reg(51), striker, KIND]),
        operation(op::agent_get_slot, &[reg(52), victim, KIND]),
        operation(op::gt, &[reg(51), 0]),
        operation(op::gt, &[reg(52), 0]),
        operation(op::agent_get_action_dir, &[reg(56), striker]),
        operation(op::agent_get_position, &[1, striker]),
        operation(op::agent_get_position, &[2, victim]),
        operation(op::get_distance_between_positions, &[reg(57), 1, 2]),
    ];
    // How fast they move, forward as they face.
    for (agent, register) in [(striker, 58), (victim, 59)] {
        out.extend([
            operation(op::agent_get_speed, &[3, agent]),
            operation(op::position_get_y, &[reg(register), 3]),
        ]);
    }
    out.push(operation(op::display_message, &[string]));
    out
}

/// Asks what armor leaves of a damage, one question at a time.
fn ask(numbers: &Numbers, string: i64) -> Block {
    let (asker, victim, amount, item, kind) = (local(0), local(1), local(2), local(3), local(4));
    let main = tagged(PARTY, 0);
    let mut out = vec![
        operation(op::party_get_slot, &[asker, main, FIRST_SLOT + 10]),
        operation(op::gt, &[asker, 0]),
    ];
    let mut number = 0;
    for weapon in &numbers.asked {
        for value in AMOUNTS {
            for armor in 0..VICTIMS.len() as i64 {
                out.extend([
                    operation(op::try_begin, &[]),
                    operation(op::eq, &[reg(QUESTION), number]),
                    operation(op::assign, &[item, tagged(ITEM, *weapon as usize)]),
                    operation(op::assign, &[amount, value]),
                    operation(op::assign, &[kind, armor]),
                    operation(op::party_get_slot, &[victim, main, FIRST_SLOT + armor]),
                    operation(op::try_end, &[]),
                ]);
                number += 1;
            }
        }
    }
    out.extend([
        operation(op::assign, &[reg(ASKING), 1]),
        operation(
            op::agent_deliver_damage_to_agent_advanced,
            &[reg(54), asker, victim, amount, item],
        ),
        operation(op::assign, &[reg(ASKING), 0]),
        operation(op::assign, &[reg(51), item]),
        operation(op::assign, &[reg(52), amount]),
        operation(op::assign, &[reg(53), kind]),
        operation(op::display_message, &[string]),
        operation(op::agent_set_hit_points, &[victim, 100, 0]),
        operation(op::val_add, &[reg(QUESTION), 1]),
        operation(op::ge, &[reg(QUESTION), number]),
        operation(op::assign, &[reg(QUESTION), 0]),
    ]);
    out
}

/// Gives a troop other equipment and talents, in the text of `troops.txt`.
pub(super) fn change_troop(
    lines: &mut [String],
    id: &str,
    flags: i64,
    items: &[i64],
    numbers: [i64; 4],
    power: &str,
    module: &Module,
) -> Option<()> {
    let [strength, one, bow, crossbow] = numbers;
    let start = lines.iter().position(|l| l.split(' ').next() == Some(id))?;
    let [head, inventory, attributes, proficiencies, skills] = lines.get_mut(start..start + 5)?
    else {
        return None;
    };
    let mut words: Vec<String> = head.split(' ').map(str::to_owned).collect();
    *words.get_mut(4)? = flags.to_string();
    *head = words.join(" ");
    let mut text = String::from("  ");
    for slot in 0..64 {
        let _ = write!(text, "{} 0 ", items.get(slot).copied().unwrap_or(-1));
    }
    *inventory = text;
    *attributes = format!("  {strength} 10 5 5 10");
    *proficiencies = format!(" {one} {one} {one} {bow} {crossbow} 50 0");
    let mut words = [0_u32; 6];
    let mut raise = |name: &str, level: u32| -> Option<()> {
        let skill = module.skills.iter().position(|s| s.id == name)?;
        words[skill / 8] |= level << (skill % 8 * 4);
        Some(())
    };
    let (name, level) = power.split_once(' ')?;
    raise(name, level.parse().ok()?)?;
    let text: Vec<String> = words.iter().map(u32::to_string).collect();
    *skills = format!("{} ", text.join(" "));
    Some(())
}

/// The numbers that follow a mark, line by line.
pub(super) fn marked(log: &str, mark: &str) -> Vec<Vec<i64>> {
    let after = |line: &str| {
        let start = line.find(mark)? + mark.len();
        let words = line[start..].split_whitespace();
        Some(words.map_while(|w| w.parse().ok()).collect())
    };
    log.lines().filter_map(after).collect()
}

/// Shows what each striker did to each armor. False if the log has no blows.
pub fn show(log: &str) -> bool {
    let hits = marked(log, HIT_MARK);
    if hits.is_empty() {
        return false;
    }
    let row = |name: &str, values: &dyn Fn(usize) -> Vec<i64>| {
        print!("{name:<26}");
        for armor in 0..VICTIMS.len() {
            let values = values(armor);
            let text = match (values.iter().min(), values.iter().max()) {
                (Some(low), Some(high)) => {
                    let mean = values.iter().sum::<i64>() as f64 / values.len() as f64;
                    format!("{mean:.1} ({low}-{high}, {})", values.len())
                }
                _ => "-".to_owned(),
            };
            print!("{text:>24}");
        }
        println!();
    };
    println!("Damage on average (least-most, number of hits)\n");
    println!("{:<26}{}", "", VICTIMS.map(|v| format!("{v:>24}")).concat());
    for (kind, striker) in STRIKERS.iter().enumerate() {
        row(striker.name, &|armor| {
            let wanted = [kind + 1, STRIKERS.len() + armor + 1].map(|n| n as i64);
            (hits.iter())
                .filter(|h| h.len() == 9 && h[..2] == wanted)
                .map(|h| h[3])
                .collect()
        });
    }
    println!();
    let answers = marked(log, ARMOR_MARK);
    let mut weapons: Vec<i64> = answers.iter().filter_map(|a| a.first().copied()).collect();
    weapons.sort_unstable();
    weapons.dedup();
    for weapon in weapons {
        for amount in AMOUNTS {
            row(&format!("item {weapon}, {amount} asked"), &|armor| {
                (answers.iter())
                    .filter(|a| a.len() == 4 && a[..3] == [weapon, amount, armor as i64])
                    .map(|a| a[3])
                    .collect()
            });
        }
    }
    true
}

pub(super) fn write_trigger(
    out: &mut String,
    times: [f32; 3],
    conditions: &Block,
    consequences: &Block,
) {
    let _ = write!(out, "{:.6} {:.6} {:.6}  ", times[0], times[1], times[2]);
    write_block(out, conditions);
    out.push_str("  ");
    write_block(out, consequences);
    out.push_str(" \n");
}

/// `strings` is how many the module already has. `None` if it lacks something
/// that Native has.
pub fn additions(module: &Module, troops: &str, strings: usize) -> Option<Additions> {
    let item = |id: &str| {
        module
            .items
            .iter()
            .position(|i| i.id == id)
            .map(|i| i as i64)
    };
    let free: Vec<usize> = (module.troops.iter().enumerate())
        .filter(|(_, t)| t.id.ends_with("_multiplayer_ai"))
        .map(|(i, _)| i)
        .collect();
    if free.len() < STRIKERS.len() + VICTIMS.len() {
        return None;
    }
    let mut lines: Vec<String> = troops.lines().map(str::to_owned).collect();
    for (striker, troop) in STRIKERS.iter().zip(&free) {
        let mut items = vec![item(striker.weapon)?, item("itm_shirt")?];
        if let Some(feed) = striker.feed {
            items.push(item(feed)?);
        }
        let skill = match striker.feed {
            Some(_) => "skl_power_draw",
            None => "skl_power_strike",
        };
        let numbers = [
            striker.strength,
            striker.proficiency,
            striker.proficiency,
            striker.proficiency,
        ];
        let power = format!("{skill} {}", striker.power);
        change_troop(
            &mut lines,
            &module.troops[*troop].id,
            GUARANTEED,
            &items,
            numbers,
            &power,
            module,
        )?;
    }
    for (armor, troop) in VICTIMS.iter().zip(&free[STRIKERS.len()..]) {
        let id = &module.troops[*troop].id;
        change_troop(
            &mut lines,
            id,
            GUARANTEED,
            &[item(armor)?],
            [30, 10, 10, 10],
            "skl_ironflesh 10",
            module,
        )?;
    }

    let numbers = Numbers {
        scene: module.scenes.iter().position(|s| s.id == SCENE)? as i64,
        strikers: free[..STRIKERS.len()].iter().map(|t| *t as i64).collect(),
        victims: free[STRIKERS.len()..][..VICTIMS.len()]
            .iter()
            .map(|t| *t as i64)
            .collect(),
        asked: ASKED.iter().map(|id| item(id)).collect::<Option<_>>()?,
    };
    let string = |n: usize| tagged(tag::QUICK_STRING, strings + n);
    let none = Block::new();
    let mut mission = format!("{MISSION} warhorn_blows 0  -1\nBlows. \n\n1 0 0 0 16 1 0  \n5\n");
    let mut begin = vec![
        operation(op::assign, &[reg(ASKING), 0]),
        operation(op::assign, &[reg(QUESTION), 0]),
    ];
    begin.extend(gather(&numbers));
    write_trigger(&mut mission, [1.0, 0.0, ONCE], &none, &begin);
    write_trigger(&mut mission, [0.5, 0.0, 0.0], &none, &drive());
    write_trigger(&mut mission, [ON_HIT, 0.0, 0.0], &none, &note(string(0)));
    write_trigger(
        &mut mission,
        [0.05, 0.0, 0.0],
        &none,
        &ask(&numbers, string(1)),
    );
    let done = vec![
        operation(op::display_message, &[string(2)]),
        operation(op::finish_mission, &[0]),
    ];
    write_trigger(&mut mission, [LENGTH, 0.0, ONCE], &none, &done);
    mission.push('\n');

    let start = vec![
        operation(
            op::set_jump_mission,
            &[tagged(MISSION_TAG, module.missions.len())],
        ),
        operation(
            op::jump_to_scene,
            &[tagged(SCENE_TAG, numbers.scene as usize)],
        ),
        operation(op::change_screen_mission, &[]),
    ];
    let mut menu = format!(
        "{MENU} 0 Everybody_strikes_for_four_minutes. none 0 1\n mno_warhorn_blows  0  Begin.  "
    );
    write_block(&mut menu, &start);
    menu.push_str("  . \n");

    let named = |id: &str, text: String| Named {
        id: format!("qstr_warhorn_{id}"),
        text,
    };
    let registers: String = (51..=59).map(|r| format!("_{{reg{r}}}")).collect();
    Some(Additions {
        strings: vec![
            named("blow", format!("{HIT_MARK}{registers}")),
            named(
                "armor",
                format!("{ARMOR_MARK}_{{reg51}}_{{reg52}}_{{reg53}}_{{reg54}}"),
            ),
            named("done", "All_blows_have_been_measured.".to_owned()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_numbers_after_a_mark() {
        let log = " 12:01 - WHBLOW 1 13 434 25\r\nother\nWHARMOR 434 20 0 12\nWHBLOW 2 -5";
        assert_eq!(marked(log, HIT_MARK), [vec![1, 13, 434, 25], vec![2, -5]]);
        assert_eq!(marked(log, ARMOR_MARK), [[434, 20, 0, 12]]);
        assert!(!show("nothing"));
    }

    #[test]
    fn talents_go_where_the_game_reads_them() {
        let mut lines: Vec<String> = ["trp_a A As 0 5 0 0 1 0 0", "items", "1 2", "3", "4", "face"]
            .map(str::to_owned)
            .to_vec();
        let module = Module::default();
        let done = change_troop(
            &mut lines,
            "trp_a",
            GUARANTEED,
            &[7],
            [15, 1, 2, 3],
            "skl_none 5",
            &module,
        );
        assert!(done.is_none(), "an unknown skill is an error");
        assert!(lines[0].starts_with(&format!("trp_a A As 0 {GUARANTEED} ")));
        assert!(lines[1].starts_with("  7 0 -1 0 "));
        assert_eq!(lines[1].split_whitespace().count(), 128);
        assert_eq!(lines[5], "face");
    }
}

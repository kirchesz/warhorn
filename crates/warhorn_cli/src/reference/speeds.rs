//! Measures how fast parties are on the campaign map.
//!
//! A trigger makes parties of different kinds, sends each along a straight line
//! on one kind of ground and, every hour, writes down where it is and puts it
//! back to the start.

use std::collections::BTreeMap;
use std::f32::consts::FRAC_1_SQRT_2 as SLANT;
use std::sync::Arc;

use warhorn_data::Module;
use warhorn_formats::text::{Block, Named};
use warhorn_script::{Machine, op, tag};
use warhorn_world::travel::{self, behavior};
use warhorn_world::{Map, Point, World, campaign, distance};

use super::cases::reg;
use super::{formulas, operation, tagged};

/// Starts every line of these results in the log.
pub const MARK: &str = "WHSPEED";
/// What the troops of the original had learned in one campaign.
const CENSUS: &str = include_str!("../../../../docs/measurements/formulas-1.174.log");
/// The hours to rest in the original.
pub const HOURS: i64 = 96;
/// Positions are written in this part of a unit of the map.
const PRECISION: f32 = 1000.0;
/// The kind of a constant that names a party.
const PARTY: u8 = 9;
/// Slots of the player's party that hold the parties. Native uses none so high.
const FIRST_SLOT: i64 = 900;
/// The way of an hour, the shortest that is still used, and the free land
/// beside it.
const LINES: [f32; 4] = [16.0, 12.0, 9.0, 7.0];
const ASIDE: f32 = 0.8;

const PLAIN: i64 = 3;
/// The kinds of ground, by the numbers of `map.txt`.
const GROUNDS: [(i64, &str); 8] = [
    (PLAIN, "plain"),
    (2, "steppe"),
    (4, "snow"),
    (5, "desert"),
    (10, "steppe forest"),
    (11, "forest"),
    (12, "snow forest"),
    (13, "desert forest"),
];

struct Walker {
    name: String,
    members: Vec<(i64, i64)>,
    prisoners: i64,
    /// Levels of Path-finding to give to the first member.
    raise: i64,
    line: [Point; 2],
}

fn local(n: i64) -> i64 {
    17 << 56 | n
}

/// A straight line that stays on one kind of ground, as long as the first of
/// lengths that fits.
pub(super) fn line(
    module: &Module,
    map: &Map,
    terrain: i64,
    lengths: &[f32],
) -> Option<[Point; 2]> {
    let settled = |place: Point| {
        let near = |p: &warhorn_formats::text::Party| {
            distance([p.positions[0], p.positions[1]], place) < 2.0
        };
        module.parties.iter().any(near)
    };
    for &length in lengths {
        for y in -140..=140 {
            for x in -175..=175 {
                for [dx, dy] in [[1.0, 0.0], [0.0, 1.0], [SLANT, SLANT], [SLANT, -SLANT]] {
                    let place = |along: f32, aside: f32| {
                        [
                            x as f32 + dx * along - dy * aside,
                            y as f32 + dy * along + dx * aside,
                        ]
                    };
                    let free = (0..=(length * 2.0) as i32).all(|i| {
                        let along = i as f32 / 2.0;
                        [-ASIDE, 0.0, ASIDE].iter().all(|&aside| {
                            let [x, y] = place(along, aside);
                            map.at(x, y).is_some_and(|(t, _)| t == terrain)
                        }) && !settled(place(along, 0.0))
                    });
                    if free {
                        return Some([place(0.0, 0.0), place(length, 0.0)]);
                    }
                }
            }
        }
    }
    None
}

fn walkers(module: &Module) -> Vec<Walker> {
    let map = Map::new(module.map.as_ref());
    let find = |id: &str| module.troops.iter().position(|t| t.id == id);
    let (Some(foot), Some(rider), Some(plain)) = (
        find("trp_swadian_footman"),
        find("trp_swadian_knight"),
        line(module, &map, PLAIN, &LINES),
    ) else {
        return Vec::new();
    };
    let (foot, rider) = (foot as i64, rider as i64);
    let mut out = Vec::new();
    let mut add = |name: String, members: &[(i64, i64)], prisoners, raise, line| {
        out.push(Walker {
            name,
            members: members.to_vec(),
            prisoners,
            raise,
            line,
        });
    };
    for count in [1, 2, 3, 5, 10, 20, 40, 80, 150, 300] {
        add(format!("{count} on foot"), &[(foot, count)], 0, 0, plain);
    }
    for count in [1, 5, 10, 20, 40, 80, 150] {
        add(format!("{count} riders"), &[(rider, count)], 0, 0, plain);
    }
    for riders in [5, 10, 15] {
        let members = [(foot, 20 - riders), (rider, riders)];
        add(format!("{riders} riders of 20"), &members, 0, 0, plain);
    }
    for prisoners in [5, 10, 20, 40] {
        let name = |who| format!("20 {who}, {prisoners} prisoners");
        add(name("on foot"), &[(foot, 20)], prisoners, 0, plain);
        add(name("riders"), &[(rider, 20)], prisoners, 0, plain);
    }
    for (hero, raise) in [("trp_npc3", 0), ("trp_npc12", 3), ("trp_npc15", 6)] {
        if let Some(hero) = find(hero) {
            let members = [(hero as i64, 1), (foot, 9)];
            let name = format!(
                "{} (+{raise} path-finding), 9 on foot",
                module.troops[hero].name
            );
            add(name, &members, 0, raise, plain);
        }
    }
    for (terrain, name) in GROUNDS.into_iter().skip(1) {
        if let Some(line) = line(module, &map, terrain, &LINES) {
            add(format!("10 on foot, {name}"), &[(foot, 10)], 0, 0, line);
            add(format!("10 riders, {name}"), &[(rider, 10)], 0, 0, line);
        }
    }
    out
}

fn place(register: i64, [x, y]: Point) -> [warhorn_formats::text::Operation; 3] {
    let part = |v: f32| (v * PRECISION) as i64;
    [
        operation(op::init_position, &[register]),
        operation(op::position_set_x, &[register, part(x)]),
        operation(op::position_set_y, &[register, part(y)]),
    ]
}

/// What is added to a module: a trigger that runs every hour, and its strings.
pub struct Additions {
    pub trigger: Block,
    pub strings: Vec<Named>,
}

/// `strings` is how many the module already has.
pub fn additions(module: &Module, strings: usize) -> Additions {
    let walkers = walkers(module);
    let main = tagged(PARTY, 0);
    let faction = module.factions.iter().position(|f| f.id == "fac_neutral");
    let faction = faction.unwrap_or(0) as i64;
    let skill = module.skills.iter().position(|s| s.id == "skl_pathfinding");
    let (party, hours, daytime) = (local(0), local(1), local(2));
    let (hour, time, x, y, level) = (reg(51), reg(52), reg(53), reg(54), reg(55));
    let mut out = Additions {
        trigger: vec![
            operation(op::set_fixed_point_multiplier, &[PRECISION as i64]),
            operation(op::store_current_hours, &[hours]),
            operation(op::store_time_of_day, &[daytime]),
            operation(op::assign, &[hour, hours]),
            operation(op::assign, &[time, daytime]),
            operation(op::party_get_position, &[1, main]),
            operation(op::position_get_x, &[x, 1]),
            operation(op::position_get_y, &[y, 1]),
            operation(op::display_message, &[tagged(tag::QUICK_STRING, strings)]),
        ],
        strings: vec![Named {
            id: "qstr_warhorn_speed_main".to_owned(),
            text: format!("{MARK}_main_{{reg51}}_{{reg52}}_{{reg53}}_{{reg54}}_0"),
        }],
    };
    let ops = &mut out.trigger;
    for (index, walker) in walkers.iter().enumerate() {
        let slot = FIRST_SLOT + index as i64;
        ops.extend([
            operation(op::party_get_slot, &[party, main, slot]),
            operation(op::try_begin, &[]),
            operation(op::eq, &[party, 0]),
            operation(op::spawn_around_party, &[main, 0]),
            operation(op::assign, &[party, reg(0)]),
            operation(op::party_set_slot, &[main, slot, party]),
            operation(op::party_clear, &[party]),
        ]);
        if let (Some(skill), 1..) = (skill, walker.raise) {
            let raise = [walker.members[0].0, skill as i64, walker.raise];
            ops.push(operation(op::troop_raise_skill, &raise));
        }
        for &(troop, count) in &walker.members {
            ops.push(operation(op::party_add_members, &[party, troop, count]));
        }
        if walker.prisoners > 0 {
            let foot = walkers[0].members[0].0;
            let arguments = [party, foot, walker.prisoners];
            ops.push(operation(op::party_add_prisoners, &arguments));
        }
        ops.extend([
            operation(op::party_set_faction, &[party, faction]),
            operation(op::party_set_ai_initiative, &[party, 0]),
            operation(op::else_try, &[]),
            operation(op::party_get_position, &[1, party]),
            operation(op::position_get_x, &[x, 1]),
            operation(op::position_get_y, &[y, 1]),
            operation(op::assign, &[level, 0]),
        ]);
        if let Some(skill) = skill {
            let arguments = [level, party, skill as i64];
            ops.push(operation(op::party_get_skill_level, &arguments));
        }
        let string = strings + out.strings.len();
        ops.extend([
            operation(op::display_message, &[tagged(tag::QUICK_STRING, string)]),
            operation(op::try_end, &[]),
        ]);
        out.strings.push(Named {
            id: format!("qstr_warhorn_speed_{index}"),
            text: format!("{MARK}_{index}_{{reg51}}_{{reg52}}_{{reg53}}_{{reg54}}_{{reg55}}"),
        });
        let [start, end] = walker.line;
        ops.extend(place(2, start));
        ops.extend(place(3, end));
        ops.extend([
            operation(op::party_set_position, &[party, 2]),
            operation(
                op::party_set_ai_behavior,
                &[party, behavior::TRAVEL_TO_POINT],
            ),
            operation(op::party_set_ai_target_position, &[party, 3]),
        ]);
    }
    out
}

/// What a walker did in the hours of a log.
#[derive(Default)]
struct Walked {
    /// Units in an hour, by day and by night.
    hours: [Vec<f32>; 2],
    skill: i64,
}

impl Walked {
    fn middle(&self, night: bool) -> Option<f32> {
        let mut hours = self.hours[usize::from(night)].clone();
        hours.sort_by(f32::total_cmp);
        // Hours in which something held the party up are left out.
        let hours = &hours[hours.len() / 4..];
        let count = hours.len() as f32;
        (!hours.is_empty()).then(|| hours.iter().sum::<f32>() / count)
    }
}

fn read(text: &str, walkers: &[Walker]) -> BTreeMap<usize, Walked> {
    let mut out: BTreeMap<usize, Walked> = BTreeMap::new();
    for line in text.lines() {
        let Some((_, rest)) = line.split_once(MARK) else {
            continue;
        };
        let rest = rest.replace('_', " ");
        let numbers: Vec<i64> = (rest.split_whitespace())
            .map_while(|n| n.parse().ok())
            .collect();
        let [index, _, time, x, y, skill] = numbers[..] else {
            continue;
        };
        let Some(walker) = walkers.get(index as usize) else {
            continue;
        };
        let place = [x, y].map(|v| v as f32 / PRECISION);
        let walked = out.entry(index as usize).or_default();
        walked.skill = skill;
        // The hour that has just passed; twilight belongs to neither.
        match time {
            8..=19 => walked.hours[0].push(distance(walker.line[0], place)),
            0..=3 | 21..=23 => walked.hours[1].push(distance(walker.line[0], place)),
            _ => {}
        }
    }
    out
}

/// Gives troops the skills that they had in the original. Both engines deal
/// out missing points at random, and here only the speeds are compared.
fn learn(machine: &mut Machine<World>, census: &str) {
    let mark = format!("{} {} ", formulas::MARK, formulas::about::TROOP);
    for line in census.lines() {
        let Some((_, rest)) = line.split_once(&mark) else {
            continue;
        };
        let numbers: Vec<i64> = (rest.split_whitespace())
            .map_while(|n| n.parse().ok())
            .collect();
        // The troop, four attributes and the skills, eight in a word.
        let [troop, _, _, _, _, words @ ..] = &numbers[..] else {
            continue;
        };
        let Some(troop) = machine.host.troops.get_mut(*troop as usize) else {
            continue;
        };
        for (index, skill) in troop.skills.iter_mut().enumerate() {
            if let Some(word) = words.get(index / 8) {
                *skill = word >> (index % 8 * 4) & 0xf;
            }
        }
    }
}

/// The messages of our own engine.
fn ours(mut module: Module) -> String {
    let added = additions(&module, module.quick_strings.len());
    module.quick_strings.extend(added.strings);
    module.simple_triggers.push(warhorn_formats::text::Trigger {
        interval: 1.0,
        operations: added.trigger,
    });
    let mut machine = campaign(Arc::new(module), 1);
    if let Some(start) = machine.program.script("game_start") {
        machine.call(start, &[]);
    }
    learn(&mut machine, CENSUS);
    for _ in 0..HOURS as u64 * travel::STEPS_PER_HOUR {
        travel::step(&mut machine);
        travel::leave(&mut machine.host);
    }
    let messages = machine.host.realm.messages.iter();
    let lines: Vec<&str> = messages.map(|m| m.text.as_str()).collect();
    lines.join("\n")
}

/// Prints how far every party goes in an hour, in the original and here, and
/// gives the largest difference as a part of the original.
pub fn compare(module: Module, log: Option<&str>) -> f32 {
    let walkers = walkers(&module);
    let ours = read(&ours(module), &walkers);
    let original = log.map(|l| read(l, &walkers)).unwrap_or_default();
    println!("\nUnits of the map in an hour by day and by night, and our error:");
    println!(
        "{:<44}{:>6}{:>16}{:>16}{:>16}",
        "", "skill", "original", "ours", "error, %"
    );
    let mut largest: f32 = 0.0;
    let show = |v: Option<f32>| v.map_or("-".to_owned(), |v| format!("{v:.3}"));
    for (index, walker) in walkers.iter().enumerate() {
        let get = |list: &BTreeMap<usize, Walked>, night| list.get(&index)?.middle(night);
        let skill = original.get(&index).or(ours.get(&index));
        let mut error = |night| {
            let (theirs, ours) = (get(&original, night)?, get(&ours, night)?);
            let error = ours / theirs - 1.0;
            largest = largest.max(error.abs());
            Some(format!("{:+.1}", error * 100.0))
        };
        let pair = |list| [false, true].map(|night| show(get(list, night)));
        let ([a, b], [c, d]) = (pair(&original), pair(&ours));
        let [e, f] = [false, true].map(|night| error(night).unwrap_or("-".to_owned()));
        println!(
            "{:<44}{:>6}{a:>8}{b:>8}{c:>8}{d:>8}{e:>8}{f:>8}",
            walker.name,
            skill.map_or(0, |w| w.skill),
        );
    }
    largest
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_data::module;
    use warhorn_vfs::GameDir;

    /// The check of stage 10. With the measured formula no party is more than
    /// 1 percent off on plains and 1.3 percent on all other ground.
    #[test]
    #[ignore = "needs the game"]
    fn parties_are_as_fast_as_in_the_original() {
        let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
        let game = GameDir::discover(Some(dir.as_ref())).unwrap();
        let module = module::load(&game, "Native").unwrap();
        let log = include_str!("../../../../docs/measurements/warband-1.174.log");
        assert_eq!(read(log, &walkers(&module)).len(), 43);
        let error = compare(module, Some(log));
        assert!(error > 0.0 && error < 0.015, "{error}");
    }
}

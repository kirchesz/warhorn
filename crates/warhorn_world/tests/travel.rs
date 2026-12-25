//! Parties on a small map made here, and on the maps of the player's game.

use std::sync::Arc;

use warhorn_data::{Module, module};
use warhorn_formats::text::{
    Faction, MapFace, MapMesh, Operation, Party, PartyTemplate, Script, Skill, Stack, Troop,
};
use warhorn_script::{Kind, Machine, Position, op};
use warhorn_vfs::GameDir;
use warhorn_world::agents::Agent;
use warhorn_world::screens::Next;
use warhorn_world::travel::{self, Order, behavior, flag};
use warhorn_world::{Slot, World, campaign, distance};

const HERO: i64 = 0x10;
const REGISTER: i64 = 1 << 56;
const LOCAL: i64 = 17 << 56;

const TOWN: i64 = 1;
const LOOTERS: i64 = 2;
const PATROL: i64 = 3;

fn troop(flags: i64, level: i64) -> Troop {
    Troop {
        id: "trp".into(),
        name: "Troop".into(),
        plural: "Troops".into(),
        image: "0".into(),
        flags,
        scene: 0,
        reserved: 0,
        faction: 0,
        upgrades: [0, 0],
        inventory: Vec::new(),
        attributes: [7, 6, 5, 4, level],
        proficiencies: [15; 7],
        skills: [0; 6],
        face_keys: [0; 8],
    }
}

fn party(flags: i64, faction: i64, character: i64, at: [f32; 2], stacks: &[(i64, i64)]) -> Party {
    Party {
        id: "p".into(),
        name: "Party".into(),
        values: [flags, 0, 0, faction, character, character, 0, 0, 0],
        positions: [at[0], at[1], at[0], at[1], at[0], at[1]],
        stacks: (stacks.iter())
            .map(|&(troop, count)| Stack {
                troop,
                count,
                wounded: 0,
                flags: 0,
            })
            .collect(),
        bearing: 0.0,
    }
}

fn faction(relations: [f32; 3]) -> Faction {
    Faction {
        id: "fac".into(),
        name: "Faction".into(),
        flags: 0,
        color: 0,
        relations: relations.to_vec(),
        ranks: Vec::new(),
    }
}

/// A script that stores its parameters in the first registers.
fn remembers(name: &str, result: Option<i64>) -> Script {
    let operation = |opcode, arguments: &[i64]| Operation {
        opcode,
        negated: false,
        this_or_next: false,
        arguments: arguments.to_vec(),
    };
    let mut operations = vec![
        operation(op::store_script_param_1, &[LOCAL]),
        operation(op::store_script_param_2, &[LOCAL | 1]),
        operation(op::assign, &[REGISTER | 1, LOCAL]),
        operation(op::assign, &[REGISTER | 2, LOCAL | 1]),
        operation(op::val_add, &[REGISTER | 3, 1]),
    ];
    operations.extend(result.map(|r| operation(op::set_trigger_result, &[r])));
    Script {
        name: name.into(),
        operations,
    }
}

/// A script that only answers.
fn answers(name: &str, result: i64) -> Script {
    Script {
        name: name.into(),
        operations: vec![Operation {
            opcode: op::set_trigger_result,
            negated: false,
            this_or_next: false,
            arguments: vec![result],
        }],
    }
}

/// A river with one ford runs between the player and the town.
fn world(scripts: Vec<Script>) -> Machine<World> {
    campaign(Arc::new(small_module(scripts)), 1)
}

fn small_module(scripts: Vec<Script>) -> Module {
    let (mut vertices, mut faces) = (Vec::new(), Vec::new());
    for y in 0..=10 {
        for x in 0..=10 {
            vertices.push([x as f32 * 5.0, y as f32 * 5.0, 0.0]);
        }
    }
    for y in 0..10 {
        for x in 0..10 {
            let a = y * 11 + x;
            for corners in [[a, a + 1, a + 12], [a, a + 12, a + 11]] {
                faces.push(MapFace {
                    terrain: match (x, y) {
                        (5, 9) => 7,
                        (5, _) => 8,
                        _ => 3,
                    },
                    unknown: 0,
                    vertices: corners.to_vec(),
                });
            }
        }
    }
    Module {
        scripts,
        troops: vec![troop(HERO, 5), troop(0, 3), troop(0, 20)],
        factions: vec![
            faction([1.0, 0.0, -1.0]),
            faction([0.0, 1.0, -1.0]),
            faction([-1.0, -1.0, 1.0]),
        ],
        parties: vec![
            party(0, 0, 0, [10.0, 10.0], &[(0, 1)]),
            party(flag::STATIC, 1, 0, [40.0, 10.0], &[(2, 50)]),
            party(0, 2, 0x38, [12.0, 40.0], &[(1, 10)]),
            party(0, 1, 0x89, [20.0, 40.0], &[(2, 40)]),
        ],
        party_templates: vec![PartyTemplate {
            id: "pt".into(),
            name: "Band".into(),
            flags: 0,
            menu: 0,
            faction: 2,
            personality: 0x38,
            stacks: vec![[1, 5, 5, 0]],
        }],
        map: Some(MapMesh { vertices, faces }),
        ..Module::default()
    }
}

fn hold(machine: &mut Machine<World>, id: i64) {
    let party = machine.host.parties[id as usize].as_mut().unwrap();
    party.flags |= flag::DEFAULT_BEHAVIOR;
}

#[test]
fn the_player_walks_over_the_ford_and_meets_the_town() {
    let mut machine = world(vec![remembers("game_event_party_encounter", None)]);
    for id in [LOOTERS, PATROL] {
        hold(&mut machine, id);
    }
    assert!(machine.host.is_idle());
    machine.host.order(Order::Party(TOWN));
    assert!(!machine.host.is_idle());
    let mut highest: f32 = 0.0;
    let mut walked = 0.0;
    for _ in 0..1000 {
        let before = machine.host.main_party().unwrap().place();
        travel::step(&mut machine);
        let place = machine.host.main_party().unwrap().place();
        walked += distance(before, place);
        highest = highest.max(place[1]);
        let terrain = machine.host.map.at(place[0], place[1]).unwrap().0;
        // The way touches the corner where the river ends.
        assert!(
            terrain != 8 || place[1] > 44.99,
            "in the river at {place:?}"
        );
        if machine.host.travel.encounter.is_some() {
            break;
        }
    }
    assert!(highest >= 45.0, "over the ford, not {highest}");
    assert_eq!(machine.state.registers[1..4], [TOWN, -1, 1]);
    assert!(machine.host.is_idle());
    // The straight way is 30 units, the one over the ford more than twice that.
    assert!(walked > 60.0, "{walked}");

    travel::leave(&mut machine.host);
    assert_eq!(machine.host.travel.encounter, None);
    travel::step(&mut machine);
    assert_eq!(machine.state.registers[3], 1, "met only once");
}

#[test]
fn the_weak_run_and_the_strong_chase() {
    let mut machine = world(Vec::new());
    // Out of the way.
    machine.host.parties[0] = None;
    // Near enough to see each other, too far for a fight within the hour.
    let looters = machine.host.parties[LOOTERS as usize].as_mut().unwrap();
    looters.position.origin[0] = 15.0;
    for _ in 0..8 {
        travel::step(&mut machine);
    }
    let now = |id: i64| machine.host.party(id).unwrap().course.now;
    assert_eq!(now(LOOTERS), [behavior::AVOID_PARTY, PATROL]);
    assert_eq!(now(PATROL), [behavior::ATTACK_PARTY, LOOTERS]);
}

#[test]
fn battles_last_until_the_script_ends_them() {
    let start = |result| {
        let mut machine = world(vec![remembers("game_event_simulate_battle", Some(result))]);
        machine.host.parties[0] = None;
        for (id, x) in [(LOOTERS, 14.0), (PATROL, 14.3)] {
            let party = machine.host.parties[id as usize].as_mut().unwrap();
            party.position.origin = [x, 40.0, 0.0];
        }
        for _ in 0..40 {
            travel::step(&mut machine);
            if result == 1 && machine.state.registers[3] == 1 {
                break;
            }
        }
        machine
    };
    let machine = start(0);
    let battle = &machine.host.travel.battles[0];
    assert_eq!([battle.defender, battle.attacker], [LOOTERS, PATROL]);
    assert_eq!(machine.state.registers[1..3], [LOOTERS, PATROL]);
    assert!(machine.state.registers[3] >= 3, "a round every hour");
    assert_eq!(machine.host.party(PATROL).unwrap().course.opponent, LOOTERS);

    let machine = start(1);
    assert_eq!(machine.state.registers[3], 1);
    assert!(machine.host.travel.battles.is_empty());
    assert_eq!(machine.host.party(PATROL).unwrap().course.opponent, -1);
}

#[test]
fn casualties_use_up_the_damage() {
    let mut script = remembers("test", None);
    // Fifty points; a troop of level 20 takes 24² / 50 = 11.5 of them.
    script.operations[0] = Operation {
        opcode: op::inflict_casualties_to_party_group,
        negated: false,
        this_or_next: false,
        arguments: vec![PATROL, 50, LOOTERS],
    };
    let mut machine = world(vec![script]);
    machine.call(0, &[]);
    let party = machine.host.party(PATROL).unwrap();
    let healthy: i64 = party.members.iter().map(|s| s.count - s.wounded).sum();
    assert!((35..=36).contains(&healthy), "{healthy}");
    let fallen: i64 = (machine.host.party(LOOTERS).unwrap().members.iter())
        .map(|s| s.count)
        .sum();
    let left: i64 = party.members.iter().map(|s| s.count).sum();
    assert_eq!(fallen + left, 40);
}

#[test]
fn a_rest_ends_and_time_adds_up() {
    let mut script = remembers("test", None);
    script.operations[0] = Operation {
        opcode: op::rest_for_hours,
        negated: false,
        this_or_next: false,
        arguments: vec![2, 5, 0],
    };
    let mut machine = world(vec![script]);
    machine.call(0, &[]);
    let rest = machine.host.travel.rest.unwrap();
    assert_eq!((rest.speed, rest.attackable), (5, false));
    // A captive cannot walk away.
    machine.host.order(Order::Place([30.0, 30.0]));
    assert_eq!(machine.host.travel.rest, Some(rest));
    for step in 0..16 {
        assert!(!machine.host.is_idle(), "after {step} steps");
        assert_eq!(travel::step(&mut machine), Next::Stay);
    }
    assert!(machine.host.is_idle());
    // The clock starts at six.
    assert_eq!(machine.host.realm.hours, 6 + 2);

    machine.host.travel.rest = Some(travel::Rest {
        interactive: true,
        ..rest
    });
    machine.host.order(Order::Place([30.0, 30.0]));
    assert_eq!(machine.host.travel.rest, None);
}

fn game_campaign(name: &str) -> Machine<World> {
    let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
    let game = GameDir::discover(Some(dir.as_ref())).unwrap();
    let mut machine = campaign(Arc::new(module::load(&game, name).unwrap()), 1);
    let script = machine.program.script("game_start").unwrap();
    machine.call(script, &[]);
    machine
}

/// Every town can be reached from every other one without wading.
#[test]
#[ignore = "needs the game"]
fn all_towns_are_connected() {
    for name in ["Native", "Diplomacy 4.litdum"] {
        let machine = game_campaign(name);
        let world = &machine.host;
        let towns: Vec<_> = (world.parties.iter().flatten())
            .filter(|p| p.has(flag::LABEL_LARGE) && p.has(flag::STATIC))
            .map(|p| p.place())
            .collect();
        assert!(towns.len() >= 20, "{name} has {} towns", towns.len());
        for &to in &towns {
            let way = world.map.way(towns[0], to);
            let end = *way.last().unwrap();
            assert!(distance(end, to) < 0.6, "{name}: {to:?} is cut off");
            let mut from = towns[0];
            for next in way {
                let clear = distance(from, next) as usize;
                for i in 1..clear {
                    let part = i as f32 / clear as f32;
                    let place = [0, 1].map(|a| from[a] + (next[a] - from[a]) * part);
                    let terrain = world.map.at(place[0], place[1]).unwrap().0;
                    assert_ne!(terrain, 8, "{name}: through the river at {place:?}");
                }
                from = next;
            }
        }
    }
}

/// The check of stage 10, in a few days: no errors, and the same campaign twice.
#[test]
#[ignore = "needs the game"]
fn the_same_seed_gives_the_same_days() {
    let run = || {
        let mut machine = game_campaign("Native");
        for _ in 0..8 * 24 * 5 {
            travel::step(&mut machine);
            travel::leave(&mut machine.host);
        }
        assert!(
            machine.report.faults.is_empty(),
            "{:?}",
            machine.report.faults
        );
        assert!(machine.report.stopped.is_empty());
        machine.hash()
    };
    assert_eq!(run(), run());
}

/// What was saved can be read back, and goes on in the same way.
#[test]
#[ignore = "needs the game"]
fn a_saved_campaign_goes_on_the_same() {
    use warhorn_world::save;
    let mut machine = game_campaign("Native");
    let days = |machine: &mut Machine<World>| {
        for _ in 0..3 * 24 * 8 {
            travel::step(machine);
            travel::leave(&mut machine.host);
        }
    };
    machine.host.order(Order::Place([30.0, 30.0]));
    days(&mut machine);
    let bytes = save::save(&machine, "three days");
    assert_eq!(save::read_header(&bytes).unwrap().title, "three days");
    let mut loaded = save::load(&machine.host.module.clone(), &bytes).unwrap();
    assert_eq!(loaded.hash(), machine.hash());
    days(&mut machine);
    days(&mut loaded);
    assert_eq!(loaded.hash(), machine.hash());

    // A damaged file is an error, not a crash.
    for at in (0..bytes.len()).step_by(bytes.len() / 40) {
        assert!(save::load(&machine.host.module.clone(), &bytes[..at]).is_err());
        let mut spoiled = bytes.clone();
        spoiled[at] ^= 0x55;
        let _ = save::load(&machine.host.module.clone(), &spoiled);
    }
}

/// Diplomacy has scripts for how fast a party is and what it sees.
#[test]
fn scripts_of_the_module_change_speed_and_sight() {
    let run = |scripts| {
        let mut machine = world(scripts);
        machine.host.parties[0] = None;
        let looters = machine.host.parties[LOOTERS as usize].as_mut().unwrap();
        looters.position.origin[0] = 15.0;
        for _ in 0..8 {
            travel::step(&mut machine);
        }
        assert!(machine.report.faults.is_empty(), "{:?}", machine.report);
        machine
    };
    let plain = run(Vec::new());
    let slow = run(vec![answers("game_get_party_speed_multiplier", 50)]);
    let speed = |m: &Machine<World>| m.host.party(PATROL).unwrap().course.speed;
    assert_eq!(speed(&slow), speed(&plain) * 0.5);
    // Nobody sees anybody, so nobody runs and nobody chases.
    let blind = run(vec![answers("game_check_party_sees_party", 0)]);
    for id in [LOOTERS, PATROL] {
        let now = blind.host.party(id).unwrap().course.now[0];
        assert!(![behavior::AVOID_PARTY, behavior::ATTACK_PARTY].contains(&now));
    }
}

/// A book of reference adds to a party skill what the script of the module
/// says, and the saved game keeps it.
#[test]
fn books_of_reference_add_to_party_skills() {
    let mut module = small_module(vec![answers("game_get_skill_modifier_for_troop", 1)]);
    module.skills = vec![Skill {
        id: "skl_surgery".into(),
        name: "Surgery".into(),
        flags: 0x10,
        max_level: 10,
        description: String::new(),
    }];
    let module = Arc::new(module);
    let mut machine = campaign(Arc::clone(&module), 1);
    let level = |m: &Machine<World>| m.host.party_skill(m.host.main_party().unwrap(), 0);
    assert_eq!(level(&machine), 0);
    warhorn_world::read_books(&mut machine);
    assert_eq!(machine.host.book_skills, [[0, 0, 1]]);
    assert_eq!(level(&machine), 1);
    let bytes = warhorn_world::save::save(&machine, "books");
    let loaded = warhorn_world::save::load(&module, &bytes).unwrap();
    assert_eq!(loaded.host.book_skills, machine.host.book_skills);
    assert_eq!(loaded.hash(), machine.hash());
}

/// The keys for levels and for the size of the party, which modules made for
/// Viking Conquest have, and the numbers that stand in for missing scripts.
#[test]
fn module_ini_says_what_a_level_gives_and_how_large_the_party_is() {
    let keys = [
        "attribute_points_per_level = 2",
        "skill_points_per_level = 3",
        "weapon_points_per_level = 5",
        "attribute_required_per_skill_level = 2",
        "level_boundary_multiplier = 2",
        "base_companion_limit = 7",
        "skill_leadership_bonus = 4",
        "skill_prisoner_management_bonus = 6",
    ];
    let skill = |id: &str| Skill {
        id: id.into(),
        name: id.into(),
        flags: 0,
        max_level: 10,
        description: String::new(),
    };
    let experience = Script {
        name: "give".into(),
        operations: vec![Operation {
            opcode: op::add_xp_to_troop,
            negated: false,
            this_or_next: false,
            arguments: vec![1_000_000, 0],
        }],
    };
    let made = |ini: &str, scripts: Vec<Script>| {
        let mut module = small_module(scripts);
        module.ini = warhorn_formats::ini::ModuleIni::parse(ini);
        module.skills = vec![skill("skl_leadership"), skill("skl_prisoner_management")];
        // Leadership 2 and prisoner management 3.
        module.troops[0].skills[0] = 0x32;
        campaign(Arc::new(module), 1)
    };
    let mut machine = made(&keys.join("\n"), vec![experience.clone()]);
    let script = machine.program.script("give").unwrap();
    let level = machine.host.troops[0].level;
    machine.call(script, &[]);
    let gained = machine.host.troops[0].level - level;
    assert!(gained > 1);
    let points = machine.host.troops[0].points;
    assert_eq!(points, [2 * gained, 3 * gained, 5 * gained]);
    // Strength 7 carries a skill to 3 with 2 for each level, to 2 with 3.
    let levels = machine.host.rules.levels;
    let player = &mut machine.host.troops[0];
    assert!(player.improve_skill(0, 0, levels));
    assert!(!player.can_improve_skill(0, 0, levels));
    assert_eq!(player.skills[0], 3);
    assert_eq!(machine.host.rules.upgrade_cost(100), 200);
    warhorn_world::windows::refresh(&mut machine);
    assert_eq!(machine.host.realm.limits, [7 + 4 * 3, 6 * 3]);
    // A script has the last word, and without the keys nothing is limited.
    let limit = answers("game_get_party_companion_limit", 40);
    let mut scripted = made(&keys.join("\n"), vec![limit]);
    warhorn_world::windows::refresh(&mut scripted);
    assert_eq!(scripted.host.realm.limits[0], 40);
    let mut plain = made("", Vec::new());
    let before = plain.host.realm.limits;
    warhorn_world::windows::refresh(&mut plain);
    assert_eq!(plain.host.realm.limits, before);
    assert_eq!(plain.host.rules.upgrade_cost(100), 100);
}

/// `show_quest_notes = 0` keeps the lines of the module out of the window of
/// quests.
#[test]
fn module_ini_hides_the_notes_of_quests() {
    let shown = |ini: &str| {
        let line = Script {
            name: "game_get_quest_note".into(),
            operations: vec![
                Operation {
                    opcode: op::str_store_string,
                    negated: false,
                    this_or_next: false,
                    arguments: vec![0, 22 << 56],
                },
                Operation {
                    opcode: op::set_trigger_result,
                    negated: false,
                    this_or_next: false,
                    arguments: vec![1],
                },
            ],
        };
        let mut module = small_module(vec![line]);
        module.ini = warhorn_formats::ini::ModuleIni::parse(ini);
        module.quick_strings = vec![warhorn_formats::text::Named {
            id: "qstr_Noted".into(),
            text: "Noted".into(),
        }];
        let mut machine = campaign(Arc::new(module), 1);
        warhorn_world::windows::note(&mut machine, Kind::Quest, 0).len()
    };
    assert_eq!(shown("show_quest_notes = 0"), 0);
    assert!(shown("") > 0);
}

/// What the player has done in scenes stays with the campaign, and scripts ask
/// for killed and wounded apart.
#[test]
fn the_saved_game_keeps_what_the_player_has_done() {
    let ask = |opcode, register: i64, wounded: i64| Operation {
        opcode,
        negated: false,
        this_or_next: false,
        arguments: vec![REGISTER | register, wounded],
    };
    let script = Script {
        name: "game_get_statistics_line".into(),
        operations: vec![
            ask(op::get_player_agent_kill_count, 1, 0),
            ask(op::get_player_agent_kill_count, 2, 1),
            ask(op::get_player_agent_own_troop_kill_count, 3, 0),
            ask(op::get_player_agent_own_troop_kill_count, 4, 1),
        ],
    };
    let module = Arc::new(small_module(vec![script]));
    let mut machine = campaign(Arc::clone(&module), 1);
    let before = machine.hash();
    machine.host.tally = [4, 3, 2, 1];
    assert_ne!(machine.hash(), before);
    let bytes = warhorn_world::save::save(&machine, "tally");
    let mut loaded = warhorn_world::save::load(&module, &bytes).unwrap();
    assert_eq!(loaded.host.tally, [4, 3, 2, 1]);
    assert_eq!(loaded.hash(), machine.hash());
    warhorn_world::windows::statistics(&mut loaded);
    assert_eq!(loaded.state.registers[1..5], [4, 3, 2, 1]);
}

/// The player fights on with less health than other heroes, and in an arena
/// there is a tenth of the experience.
#[test]
fn the_player_and_other_heroes_differ() {
    let mut module = small_module(Vec::new());
    module.troops.push(troop(HERO, 5));
    let entry = ("hero_xp_multiplier".to_owned(), "3".to_owned());
    module.ini.entries.push(entry);
    let mut machine = campaign(Arc::new(module), 1);
    let world = &mut machine.host;
    // Some hit points: enough for the player, too few for others.
    for troop in &mut world.troops {
        troop.health = 20;
    }
    let [left, _] = world.troops[0].hit_points();
    assert!((5..15).contains(&left), "{left}");
    assert!(!world.is_wounded(0));
    assert!(world.is_wounded(3));
    // The player, a companion, and someone to beat.
    for (troop, team) in [(0, 0), (3, 0), (2, 1)] {
        let mut agent = Agent::new(troop, Position::default(), true);
        (agent.team, agent.party) = (team, team);
        world.stage.agents.push(agent);
    }
    let before: Vec<i64> = [0, 3].map(|t| world.troops[t].experience).into();
    for (killer, in_arena) in [(0, false), (0, true), (1, false)] {
        world.reward(killer, 2, in_arena);
    }
    let gained = |t: usize| world.troops[t].experience - before[usize::from(t != 0)];
    // (20 + 10) squared, over 10, is 90.
    assert_eq!(gained(0), 2 * 90 + 2 * 9);
    assert_eq!(gained(3), 3 * 90);
}

/// The scripts that the engine calls by name run without a fault in a real
/// campaign, and a book of surgery adds a level.
#[test]
#[ignore = "needs the game"]
fn books_speed_and_sight_work_with_the_scripts_of_the_modules() {
    let game = GameDir::discover(None).unwrap();
    for name in ["Native", "Diplomacy 4.litdum"] {
        let Ok(module) = module::load(&game, name) else {
            continue;
        };
        let module = Arc::new(module);
        let mut machine = campaign(Arc::clone(&module), 1);
        let start = machine.program.script("game_start").unwrap();
        machine.call(start, &[]);
        let book = module
            .items
            .iter()
            .position(|i| i.id == "itm_book_surgery_reference");
        let skill = module
            .skills
            .iter()
            .position(|s| s.id == "skl_surgery")
            .unwrap();
        let level = |m: &Machine<World>| m.host.party_skill(m.host.main_party().unwrap(), skill);
        warhorn_world::read_books(&mut machine);
        let before = level(&machine);
        machine.host.troops[0].bag.push(Some(Slot {
            item: book.unwrap() as i64,
            modifier: 0,
            amount: 0,
        }));
        warhorn_world::read_books(&mut machine);
        assert_eq!(level(&machine), before + 1, "{name}");
        for _ in 0..48 {
            travel::step(&mut machine);
        }
        let faults = &machine.report.faults;
        assert!(faults.is_empty(), "{name}: {faults:?}");
    }
}

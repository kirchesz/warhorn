//! Campaigns: a tiny one made here, and the ones of the player's game.

use std::sync::Arc;

use warhorn_data::{Module, module};
use warhorn_formats::text::{
    Faction, Item, Operation, Party, PartyTemplate, Quest, Script, Skill, Stack, Troop,
};
use warhorn_script::{Machine, Position, op};
use warhorn_vfs::GameDir;
use warhorn_world::agents::{Agent, Demand};
use warhorn_world::spawns::Newcomer;
use warhorn_world::stage::{Lay, Prop, Thing};
use warhorn_world::{World, campaign, save};

const HERO: i64 = 0x10;
const MERCHANDISE: i64 = 0x1_0000;

const fn reg(n: i64) -> i64 {
    (1 << 56) | n
}

fn troop(id: &str, flags: i64, level: i64, upgrades: [i64; 2]) -> Troop {
    Troop {
        id: id.into(),
        name: id.into(),
        plural: format!("{id}s"),
        image: "0".into(),
        flags,
        scene: 0,
        reserved: 0,
        faction: 0,
        upgrades,
        inventory: vec![[0, 0], [1, 0], [-1, 0]],
        attributes: [7, 6, 5, 4, level],
        proficiencies: [15; 7],
        skills: [0x32, 0, 0, 0, 0, 0],
        face_keys: [0; 8],
    }
}

fn item(id: &str, kind: i64, value: i64, abundance: i64) -> Item {
    Item {
        id: id.into(),
        name: id.into(),
        plural: id.into(),
        meshes: Vec::new(),
        flags: kind | MERCHANDISE,
        capabilities: 0,
        value,
        modifiers: 0,
        weight: 1.5,
        abundance,
        stats: [0; 11],
        factions: Vec::new(),
        triggers: Vec::new(),
    }
}

fn faction(id: &str) -> Faction {
    Faction {
        id: id.into(),
        name: id.into(),
        flags: 0,
        color: 0,
        relations: vec![0.9, -0.25],
        ranks: Vec::new(),
    }
}

/// Two swords, three troops, two factions, one party and one template.
fn small_module(operations: &[(u32, &[i64])]) -> Module {
    let operation = |&(opcode, arguments): &(u32, &[i64])| Operation {
        opcode,
        negated: false,
        this_or_next: false,
        arguments: arguments.to_vec(),
    };
    Module {
        scripts: vec![Script {
            name: "test".into(),
            operations: operations.iter().map(operation).collect(),
        }],
        troops: vec![
            troop("player", HERO, 1, [0, 0]),
            troop("recruit", 0, 4, [2, 0]),
            troop("soldier", 0, 9, [0, 0]),
        ],
        items: vec![item("sword", 2, 50, 100), item("better_sword", 2, 80, 0)],
        factions: vec![faction("us"), faction("them")],
        quests: vec![Quest {
            id: "qst_a".into(),
            name: "Quest".into(),
            flags: 0,
            description: String::new(),
        }],
        parties: vec![Party {
            id: "p_main_party".into(),
            name: "Main_Party".into(),
            values: [0, 0, 0, 0, 7, 0, 0, 0, 0],
            positions: [3.0, 4.0, 0.0, 0.0, 0.0, 0.0],
            stacks: vec![Stack {
                troop: 0,
                count: 1,
                wounded: 0,
                flags: 0,
            }],
            bearing: 0.0,
        }],
        party_templates: vec![PartyTemplate {
            id: "pt_men".into(),
            name: "Men".into(),
            flags: 0,
            menu: 0,
            faction: 1,
            personality: 0x89,
            stacks: vec![[1, 10, 20, 0], [2, 3, 3, 1]],
        }],
        ..Module::default()
    }
}

fn run(operations: &[(u32, &[i64])]) -> Machine<World> {
    let mut machine = campaign(Arc::new(small_module(operations)), 1);
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert!(machine.report.unknown.is_empty(), "{:?}", machine.report);
    machine
}

fn registers(machine: &Machine<World>) -> [i64; 6] {
    std::array::from_fn(|i| machine.state.registers[i])
}

#[test]
fn a_spawned_party_follows_its_template() {
    let machine = run(&[
        (op::set_spawn_radius, &[0]),
        (op::spawn_around_party, &[0, 0]),
        (op::assign, &[reg(9), reg(0)]),
        (op::party_set_slot, &[reg(9), 5, 42]),
        (op::party_get_num_companions, &[reg(1), reg(9)]),
        (op::party_get_num_prisoners, &[reg(2), reg(9)]),
        (op::store_faction_of_party, &[reg(3), reg(9)]),
        (op::store_distance_to_party_from_party, &[reg(4), 0, reg(9)]),
        (op::store_num_parties_of_template, &[reg(5), 0]),
    ]);
    let [id, members, prisoners, faction, distance, _] = registers(&machine);
    assert_eq!((id, prisoners, faction, distance), (1, 3, 1, 0));
    assert!((10..=20).contains(&members));
    let ai = &machine.host.party(1).unwrap().ai;
    assert_eq!((ai.courage, ai.aggressiveness), (9, 8));
}

#[test]
fn a_removed_party_is_gone_with_its_slots() {
    let machine = run(&[
        (op::spawn_around_party, &[0, 0]),
        (op::party_set_slot, &[1, 5, 42]),
        (op::party_attach_to_party, &[0, 1]),
        (op::remove_party, &[1]),
        (op::party_get_attached_to, &[reg(0), 0]),
        (op::assign, &[reg(2), 0]),
        (op::try_for_parties, &[reg(1)]),
        (op::val_add, &[reg(2), 1]),
        (op::try_end, &[]),
    ]);
    assert_eq!(registers(&machine)[..3], [-1, 0, 1]);
    assert!(machine.state.slots.is_empty());
    assert!(!machine.host.is_active(1));
}

#[test]
fn members_come_go_and_learn() {
    let machine = run(&[
        (op::party_add_members, &[0, 1, 10]),
        (op::party_remove_members, &[0, 1, 4]),
        (op::assign, &[reg(1), reg(0)]),
        (op::party_upgrade_with_xp, &[0, 1_000_000, 0]),
        (op::party_count_members_of_type, &[reg(2), 0, 1]),
        (op::party_count_members_of_type, &[reg(3), 0, 2]),
        (op::party_add_leader, &[0, 2]),
        (op::party_stack_get_troop_id, &[reg(4), 0, 0]),
    ]);
    assert_eq!(registers(&machine)[1..5], [4, 0, 6, 2]);
}

#[test]
fn heroes_leave_no_place_for_a_weapon_free() {
    let machine = run(&[
        (op::troop_get_inventory_slot, &[reg(0), 0, 0]),
        (op::troop_get_inventory_slot, &[reg(1), 0, 1]),
        (op::troop_get_inventory_slot, &[reg(2), 0, 10]),
        (op::troop_add_items, &[0, 0, 3]),
        (op::store_item_kind_count, &[reg(3), 0]),
        (op::troop_add_merchandise, &[1, 2, 5]),
        (op::store_item_kind_count, &[reg(4), 0, 1]),
        (op::store_item_kind_count, &[reg(5), 1, 1]),
    ]);
    // An item with no abundance never appears in a shop.
    assert_eq!(registers(&machine), [1, 0, -1, 4, 6, 1]);
}

/// Two agents of different teams, 5 m apart, who have run the operations.
fn meet(operations: &[(u32, &[i64])]) -> Machine<World> {
    let mut machine = campaign(Arc::new(small_module(operations)), 1);
    for (team, x) in [(0, 0.0), (1, 5.0)] {
        let mut agent = Agent::new(1, Position::at(x, 0.0), true);
        agent.team = team;
        machine.host.stage.agents.push(agent);
    }
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert!(machine.report.unknown.is_empty(), "{:?}", machine.report);
    machine
}

#[test]
fn scripts_give_and_take_weapons() {
    let machine = meet(&[
        (op::agent_get_item_slot, &[reg(0), 0, 0]),
        (op::agent_equip_item, &[0, 1]),
        (op::agent_equip_item, &[0, 0, 3]),
        (op::agent_get_item_slot, &[reg(1), 0, 0]),
        (op::agent_get_item_slot, &[reg(2), 0, 2]),
        (op::agent_has_item_equipped, &[0, 1]),
        (op::agent_unequip_item, &[0, 1]),
        (op::agent_get_item_slot, &[reg(3), 0, 0]),
        // The slot has something in it already.
        (op::agent_equip_item, &[0, 1, 3]),
        (op::agent_get_item_slot, &[reg(4), 0, 2]),
        (op::agent_get_item_id, &[reg(5), 0]),
    ]);
    assert_eq!(registers(&machine), [-1, 1, 0, -1, 0, -1]);
    assert!(machine.host.stage.agents[0].rearmed);
}

#[test]
fn scripts_guard_strike_and_look_around() {
    let machine = meet(&[
        (op::agent_set_defend_action, &[0, 3, 1500]),
        (op::agent_set_attack_action, &[1, 2, 1]),
        (op::agent_set_horse_speed_factor, &[1, 40]),
        (op::agent_ai_get_num_cached_enemies, &[reg(0), 0]),
        (op::agent_ai_get_cached_enemy, &[reg(1), 0, 0]),
        (op::agent_ai_get_cached_enemy, &[reg(2), 0, 1]),
        (op::agent_get_attack_action, &[reg(3), 0]),
        (op::agent_get_action_dir, &[reg(4), 0]),
        (op::team_get_weapon_usage_order, &[reg(5), 0, 0]),
    ]);
    assert_eq!(registers(&machine), [1, 1, -1, 0, -1, 0]);
    let agents = &machine.host.stage.agents;
    let guard = Demand::Guard {
        direction: 3,
        seconds: 1.5,
    };
    let strike = Demand::Strike {
        direction: 2,
        holds: true,
    };
    assert_eq!(agents[0].demand, Some(guard));
    assert_eq!(agents[1].demand, Some(strike));
    assert_eq!(agents[1].horse_quickness, 40);

    let machine = meet(&[(op::agent_set_defend_action, &[0, -2, 1])]);
    assert_eq!(machine.host.stage.agents[0].demand, Some(Demand::Cancel));
}

#[test]
fn a_battle_begins_when_everyone_is_there() {
    let operations: &[(u32, &[i64])] = &[(op::mission_tpl_are_all_agents_spawned, &[])];
    let mut machine = campaign(Arc::new(small_module(operations)), 1);
    assert!(!machine.call(0, &[]));
    machine.host.stage.field.mustered = true;
    assert!(machine.call(0, &[]));
}

#[test]
fn relations_skills_and_quests() {
    let machine = run(&[
        (op::store_relation, &[reg(0), 0, 1]),
        (op::set_relation, &[1, 0, 40]),
        (op::store_relation, &[reg(1), 0, 1]),
        (op::store_skill_level, &[reg(2), 1, 0]),
        (op::add_xp_as_reward, &[1500]),
        (op::store_character_level, &[reg(3), 0]),
        (op::start_quest, &[0]),
        (op::check_quest_active, &[0]),
        (op::complete_quest, &[0]),
        (op::check_quest_finished, &[0]),
        (op::str_store_party_name, &[1, 0]),
        (op::display_message, &[1]),
    ]);
    assert_eq!(registers(&machine)[..4], [-25, 40, 3, 3]);
    // A plain number is a string register, not a string of the module.
    assert_eq!(machine.host.realm.messages[0].text, "Main Party");
}

#[test]
#[ignore = "needs the game"]
fn game_start_runs_to_the_end_and_repeats() {
    let game = GameDir::discover(None).unwrap();
    for name in ["Native", "Diplomacy 4.litdum"] {
        if !game.modules().unwrap().iter().any(|m| m == name) {
            continue;
        }
        let module = Arc::new(module::load(&game, name).unwrap());
        let run = |seed| {
            let mut machine = campaign(Arc::clone(&module), seed);
            assert_eq!(machine.program.unbalanced().count(), 0);
            let script = machine.program.script("game_start").unwrap();
            assert!(machine.call(script, &[]), "{name}");
            assert!(machine.report.unknown.is_empty(), "{name}");
            for _ in 0..12 {
                machine.pass(2.0);
            }
            let report = &machine.report;
            assert!(report.faults.is_empty(), "{name}: {:?}", report.faults);
            assert!(report.stopped.is_empty(), "{name}: {:?}", report.stopped);
            machine.hash()
        };
        let first = run(1);
        assert_eq!(first, run(1), "{name}");
        assert_ne!(first, run(2), "{name}");
    }
}

/// Level 9 with 22 points of attributes and 5 of skills: 29 and 12 are due.
#[test]
fn missing_points_are_given_out_when_a_campaign_begins() {
    let module = || {
        let mut module = small_module(&[]);
        module.skills = (0..42)
            .map(|i| Skill {
                id: format!("skl_{i}"),
                name: String::new(),
                flags: 0,
                max_level: 10,
                description: String::new(),
            })
            .collect();
        // Level 0 counts as level 1, and more points than that are kept.
        module.troops.push(troop("zero", 0, 0, [0, 0]));
        module.troops.push(troop("strong", 0, 1, [0, 0]));
        module.troops[4].attributes = [20, 20, 20, 20, 1];
        Arc::new(module)
    };
    let machine = campaign(module(), 1);
    let sums = |id: i64| {
        let troop = machine.host.troop(id).unwrap();
        [
            troop.attributes.iter().sum::<i64>(),
            troop.skills.iter().sum::<i64>(),
        ]
    };
    assert_eq!(sums(0), [22, 5], "the player chooses for themselves");
    assert_eq!(sums(1), [24, 7]);
    assert_eq!(sums(2), [29, 12]);
    assert_eq!(
        sums(3),
        [22, 5],
        "22 are more than 21, but 5 is more than 4"
    );
    assert_eq!(sums(4), [80, 5]);
    // Only the skills of the module, and the same in every campaign.
    let other = campaign(module(), 2);
    for (a, b) in machine.host.troops.iter().zip(&other.host.troops) {
        assert_eq!((a.attributes, a.skills), (b.attributes, b.skills));
        assert!(a.skills[42..].iter().all(|&level| level == 0));
    }
}

#[test]
fn scripts_choose_the_troop_of_the_player_and_it_stays() {
    let machine = run(&[(op::set_player_troop, &[2])]);
    assert_eq!(machine.host.player_troop, 2);
    let bytes = save::save(&machine, "test");
    let back = save::load(&machine.host.module, &bytes).unwrap();
    assert_eq!(back.host.player_troop, 2);
}

#[test]
fn scripts_ask_for_the_mouse_and_omit_keys() {
    let mut machine = campaign(
        Arc::new(small_module(&[
            (op::mouse_get_position, &[0]),
            (op::set_fixed_point_multiplier, &[1000]),
            (op::position_get_x, &[reg(0), 0]),
            (op::position_get_y, &[reg(1), 0]),
            (op::omit_key_once, &[238]),
            (op::omit_key_once, &[2]),
            (op::game_key_get_mapped_key_name, &[0, 4]),
            (op::close_order_menu, &[]),
        ])),
        1,
    );
    machine.host.ui.mouse = [0.5, 0.25];
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert_eq!(registers(&machine)[..2], [500, 250]);
    assert_eq!(machine.host.ui.omitted, [238, 2]);
    assert_eq!(machine.state.strings[0], "F");
    assert!(machine.host.ui.close_order_menu);
}

#[test]
fn scripts_set_the_ammunition_and_silence_a_prop() {
    let mut machine = campaign(
        Arc::new(small_module(&[
            (op::agent_set_ammo, &[0, 1, 20]),
            (op::agent_set_ammo, &[0, 1, 5]),
            (op::prop_instance_stop_sound, &[0]),
        ])),
        1,
    );
    let stage = &mut machine.host.stage;
    stage
        .agents
        .push(Agent::new(1, Position::at(0.0, 0.0), true));
    stage.props.push(Prop::new(0, Position::at(1.0, 1.0), 0));
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert!(machine.report.unknown.is_empty(), "{:?}", machine.report);
    assert_eq!(machine.host.stage.agents[0].loads, [(1, 5)]);
    assert_eq!(machine.host.cues.stops, [0]);
}

/// The small module with a horse that the soldier rides, and a winch.
fn stable(operations: &[(u32, &[i64])]) -> Machine<World> {
    let mut module = small_module(operations);
    module.items.push(item("horse", 1, 100, 100));
    // Mounted, and never without a horse.
    module.troops[2].flags = 0x100_0400;
    module.troops[2].inventory = vec![[2, 0]];
    module.scene_props = vec![warhorn_formats::text::SceneProp {
        id: "spr_winch".into(),
        flags: 0,
        hit_points: 0,
        mesh: "0".into(),
        body: "0".into(),
        triggers: Vec::new(),
    }];
    campaign(Arc::new(module), 1)
}

#[test]
fn scripts_spawn_people_horses_and_props() {
    let mut machine = stable(&[
        (op::init_position, &[1]),
        (op::position_set_x, &[1, 300]),
        (op::set_spawn_position, &[1]),
        (op::spawn_agent, &[2]),
        (op::agent_get_horse, &[reg(1), reg(0)]),
        (op::agent_set_hit_points, &[reg(0), 40, 1]),
        (op::spawn_horse, &[2]),
        (op::spawn_scene_prop, &[0]),
        (op::scene_prop_set_team, &[reg(0), 1]),
        (op::scene_prop_get_team, &[reg(2), reg(0)]),
        (op::spawn_item, &[0]),
    ]);
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert!(machine.report.unknown.is_empty(), "{:?}", machine.report);
    let stage = &machine.host.stage;
    // The soldier, its horse, and the horse without a rider.
    let agents: Vec<_> = stage.agents.iter().map(|a| (a.troop, a.human)).collect();
    assert_eq!(agents, [(2, true), (2, false), (2, false)]);
    assert_eq!(stage.agents[0].partner, Some(1));
    assert_eq!(stage.agents[0].position.origin, [300.0, 0.0, 0.0]);
    assert_eq!(stage.agents[0].asked_health, Some((40, true)));
    assert_eq!(registers(&machine)[1..3], [1, 1]);
    assert_eq!(
        stage.field.newcomers,
        [
            Newcomer::Person {
                agent: 0,
                horse: Some(2)
            },
            Newcomer::Horse { agent: 2, item: 2 },
        ]
    );
    // The item lies where the horse was spawned, and is a thing among the props.
    assert_eq!(stage.field.new_props, [0, 1]);
    assert_eq!(stage.props[0].hit_points, 100);
    let things: Vec<_> = stage.things().map(|(n, p, t)| (n, p.kind, t)).collect();
    let [(1, -1, thing)] = things[..] else {
        panic!("{things:?}");
    };
    assert_eq!((thing.item, thing.lay), (0, Lay::Script));
    assert!(!thing.lay.goes());
}

#[test]
fn scripts_find_and_replace_the_items_of_a_scene() {
    let mut machine = stable(&[
        (op::scene_item_get_num_instances, &[reg(0), 0]),
        (op::scene_item_get_instance, &[reg(1), 0, 1]),
        (op::scene_spawned_item_get_num_instances, &[reg(2), 0]),
        (op::replace_scene_items_with_scene_props, &[0, 0]),
        (op::scene_item_get_num_instances, &[reg(3), 0]),
        (op::spawn_item, &[0, 3]),
        (op::scene_spawned_item_get_instance, &[reg(4), 0, 0]),
        (op::scene_spawned_item_get_instance, &[reg(5), 0, 1]),
        // What scripts put there is moved like a prop.
        (op::init_position, &[2]),
        (op::position_set_z, &[2, 700]),
        (op::prop_instance_set_position, &[reg(4), 2]),
    ]);
    let stage = &mut machine.host.stage;
    for x in [1.0, 2.0] {
        let thing = Thing {
            item: 0,
            modifier: 0,
            left: None,
            lay: Lay::Scene,
            since: 0.0,
        };
        stage.lay(thing, Position::at(x, 0.0));
    }
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert!(machine.report.unknown.is_empty(), "{:?}", machine.report);
    // Two in the scene, the second of them is prop 1, none spawned yet.
    assert_eq!(registers(&machine)[..4], [2, 1, 0, 0]);
    let stage = &machine.host.stage;
    // The two are gone, and two props of the kind stand where they lay.
    let kinds: Vec<i64> = stage.props.iter().map(|p| p.kind).collect();
    assert_eq!(kinds, [-1, -1, 0, 0, -1]);
    assert_eq!(stage.props[2].position.origin, [1.0, 0.0, 0.0]);
    assert!(!stage.props[0].visible && stage.props[0].thing.is_none());
    assert_eq!(stage.field.gone, [0, 1]);
    // The spawned one, with its modifier, and there is no second.
    assert_eq!(registers(&machine)[4..6], [4, -1]);
    assert_eq!(stage.props[4].thing.map(|t| t.modifier), Some(3));
    assert_eq!(stage.props[4].position.origin, [0.0, 0.0, 700.0]);
}

#[test]
fn a_spawned_troop_of_the_player_takes_over() {
    let mut machine = stable(&[
        (op::set_player_troop, &[1]),
        (op::spawn_agent, &[1]),
        (op::get_player_agent_no, &[reg(1)]),
        // Someone is there already, so the next one is only a soldier.
        (op::spawn_agent, &[1]),
        (op::get_player_agent_no, &[reg(2)]),
    ]);
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert_eq!(registers(&machine)[1..3], [0, 0]);
}

#[test]
fn scripts_ask_who_stands_on_a_prop() {
    let mut machine = stable(&[
        (op::scene_prop_has_agent_on_it, &[0, 0]),
        (op::assign, &[reg(0), 1]),
        (op::scene_prop_has_agent_on_it, &[0, 0]),
    ]);
    let stage = &mut machine.host.stage;
    let mut prop = Prop::new(0, Position::default(), 0);
    prop.reach = Some([[-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]]);
    stage.props.push(prop);
    stage
        .agents
        .push(Agent::new(1, Position::at(0.5, 0.5), true));
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    assert_eq!(registers(&machine)[0], 1);
    let prop = &machine.host.stage.props[0];
    assert!(prop.carries([0.0, 0.0, 1.4]) && !prop.carries([0.0, 0.0, 1.6]));
    assert!(!prop.carries([1.2, 0.0, 0.5]));
}

#[test]
fn scripts_change_how_agents_behave() {
    let machine = meet(&[
        (op::agent_set_no_death_knock_down_only, &[0, 1]),
        (op::agent_set_stand_animation, &[0, 7]),
        (op::agent_set_animation_progress, &[0, 150]),
        (op::agent_set_no_dynamics, &[0, 1]),
        (op::agent_set_is_alarmed, &[0, 1]),
        (op::agent_set_damage_modifier, &[1, 50]),
        (op::agent_set_max_hit_points, &[1, 80, 1]),
        (op::agent_add_relation_with_agent, &[1, 0, -1]),
        (op::str_store_agent_name, &[0, 0]),
    ]);
    let stage = &machine.host.stage;
    let first = &stage.agents[0];
    assert!(first.immortal && first.stays);
    assert_eq!(first.stand_animation, Some(7));
    assert_eq!(first.animation_progress, Some(100));
    assert_eq!(first.alarm, Some(true));
    assert_eq!(stage.agents[1].damage_percent, 50);
    assert_eq!(stage.agents[1].asked_full, Some((80, true)));
    assert_eq!(stage.field.grudges.get(&(0, 1)), Some(&-1));
    assert_eq!(machine.state.strings[0], "recruit");

    let machine = meet(&[
        (op::agent_add_relation_with_agent, &[0, 1, -1]),
        (op::agent_clear_relations_with_agents, &[1]),
    ]);
    assert!(machine.host.stage.field.grudges.is_empty());
}

#[test]
fn a_loop_over_things_lists_them_by_their_sort() {
    // for p in props of no kind and of the sort: reg0 += 1, reg(sort) = p.
    let mut machine = stable(&[
        (op::try_for_prop_instances, &[reg(1), -1, 7]),
        (op::val_add, &[reg(2), 1]),
        (op::try_end, &[]),
        (op::try_for_prop_instances, &[reg(1), -1, 9]),
        (op::val_add, &[reg(3), 1]),
        (op::assign, &[reg(4), reg(1)]),
        (op::try_end, &[]),
        (op::scene_spawned_item_get_num_instances, &[reg(5), 0]),
    ]);
    let stage = &mut machine.host.stage;
    for (number, lay) in [
        Lay::Scene,
        Lay::Script,
        Lay::Dropped,
        Lay::Body,
        Lay::Missile,
    ]
    .into_iter()
    .enumerate()
    {
        let thing = Thing {
            item: 0,
            modifier: 0,
            left: None,
            lay,
            since: 0.0,
        };
        stage.lay(thing, Position::at(number as f32, 0.0));
    }
    assert!(machine.call(0, &[]), "{:?}", machine.report);
    // Placed and dropped; the one that the fallen have left, which is prop 3;
    // spawned items are those placed and dropped.
    assert_eq!(registers(&machine)[2..6], [2, 1, 3, 2]);
}

//! What came up while the events of modules were built: in which order they
//! come and what they are told, what a script may answer, what props endure,
//! which blows crush through a block, how far riders turn, and a few numbers of
//! equipment and health.
use warhorn_formats::text::SceneProp;

use super::*;

const AFTER_START: f32 = -20.0;
const BEFORE_START: f32 = -19.0;
const ON_WINDOW: f32 = -24.0;
const ON_SPAWN: f32 = -25.0;
const ON_FALL: f32 = -26.0;
const ON_STUN: f32 = -27.0;
const ON_MOUNT: f32 = -55.0;
const ON_DISMOUNT: f32 = -56.0;
pub(super) const ON_PROP_HIT: f32 = -42.0;
pub(super) const ON_PROP_END: f32 = -43.0;
const ON_PROP_MOVES: f32 = -45.0;
const ON_PROP_ARRIVES: f32 = -46.0;

/// Slots of agents, after those of the other experiments.
pub(super) const ANGLE: i64 = 30;
const TURN: i64 = 31;
pub(super) const BLOCKS: i64 = 32;
pub(super) const FAR: i64 = 33;
const STEP_BY: i64 = 34;

/// Slots of the player's party.
const DONE: i64 = 960;
const TICKS: i64 = 961;
/// Calls of the script about skills: for the player, others, and the last skill.
const SKILL_CALLS: [i64; 2] = [962, 963];
/// Calls of the script about sight: the player looks, is looked at, others.
const SIGHT_CALLS: [i64; 3] = [965, 966, 967];
/// The greatest distance in each of these cases.
const SIGHT_FAR: [i64; 3] = [968, 969, 970];
const HOURS: i64 = 971;

/// Properties of props.
pub(super) const BAR: i64 = 0x800;
pub(super) const BREAKS: i64 = 0x8000;
pub(super) const MOVES: i64 = 0x1_0000;
pub(super) const CRUSHES: i64 = 1 << 32;

const EVERYONE: i64 = 9;
const MOUNT: i64 = 3;
const DISMOUNT: i64 = 4;

/// The item modifiers by their line in the list.
const LORDLY: i64 = 29;
pub(super) const LARGE_BAG: i64 = 42;

const LEFT: i64 = 2;

fn main_party() -> i64 {
    tagged(PARTY, 0)
}

/// Adds to a slot of the player's party.
fn count(slot: i64, value: i64) -> Block {
    code![
        party_get_slot(value, main_party(), slot);
        val_add(value, 1);
        party_set_slot(main_party(), slot, value);
    ]
}

/// Writes down that an event came, when, and its first parameters.
pub(super) fn note_event(text: i64, event: f32) -> Block {
    let now = local(0);
    let told: Vec<i64> = (1..=4).map(local).collect();
    let mut out = code![store_mission_timer_a_msec(now);];
    for (number, value) in (1..).zip(&told) {
        out.extend(code![assign(*value, -7); store_trigger_param(*value, number);]);
    }
    let mut values = vec![event as i64, now];
    values.extend(told);
    out.extend(say(text, about::EVENT, &values));
    out
}

/// Does things at certain milliseconds of a mission, in this order.
fn stages(steps: Vec<(i64, Block)>) -> Block {
    let (now, done) = (local(0), local(9));
    let mut out = code![store_mission_timer_a_msec(now);];
    for (index, (when, block)) in steps.into_iter().enumerate() {
        out.extend(code![
            party_get_slot(done, main_party(), DONE);
            try_begin();
            eq(done, index as i64);
            ge(now, when);
            party_set_slot(main_party(), DONE, index as i64 + 1);
        ]);
        out.extend(block);
        out.extend(code![try_end();]);
    }
    out
}

/// All who do not strike have to block with what they have in the hands.
pub(super) fn block_all() -> Block {
    let agent = local(0);
    code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, slot::KIND, 1);
        agent_slot_eq(agent, slot::WAY, 0);
        agent_set_slot(agent, BLOCKS, 1);
        try_end();
    ]
}

/// Those who have to block hold their guard up, and nothing wears out. 1 is the
/// block against blows from above, from 2 on come all four directions.
pub(super) fn hold_blocks() -> Block {
    let (agent, blocks) = (local(0), local(1));
    code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(blocks, agent, BLOCKS);
        gt(blocks, 0);
        val_sub(blocks, 2);
        try_begin();
        eq(blocks, -1);
        assign(blocks, 3);
        try_end();
        agent_set_defend_action(agent, blocks, 500);
        agent_refill_wielded_shield_hit_points(agent);
        try_end();
    ]
}

/// Lets a victim stand somewhere else around its rider, and keeps the horse as
/// it stood.
fn walk_round() -> Block {
    let (agent, angle, partner, far, by, turn) =
        (local(0), local(1), local(2), local(3), local(4), local(5));
    let (x, y) = (local(6), local(7));
    code![
        set_fixed_point_multiplier(100);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(far, agent, FAR);
        gt(far, 0);
        agent_get_slot(angle, agent, ANGLE);
        agent_get_slot(by, agent, STEP_BY);
        agent_get_slot(turn, agent, TURN);
        val_add(turn, 1);
        agent_set_slot(agent, TURN, turn);
        val_add(angle, by);
        try_begin();
        // The second time round between the angles of the first.
        eq(turn, 9);
        store_mul(x, by, 9);
        val_sub(angle, x);
        val_div(by, 2);
        val_add(angle, by);
        try_end();
        agent_set_slot(agent, ANGLE, angle);
        agent_get_slot(partner, agent, slot::PARTNER);
        agent_get_slot(x, agent, slot::PLACE[0]);
        agent_get_slot(y, agent, slot::PLACE[1]);
        init_position(1);
        position_set_x(1, x);
        position_set_y(1, y);
        // Positive is left, as everywhere in the original.
        position_rotate_z(1, angle);
        position_move_y(1, far);
        position_rotate_z(1, 180);
        position_set_z_to_ground_level(1);
        position_get_x(x, 1);
        position_get_y(y, 1);
        agent_set_slot(partner, slot::PLACE[0], x);
        agent_set_slot(partner, slot::PLACE[1], y);
        agent_set_position(partner, 1);
        try_end();
    ]
}

/// Horses that turned under their riders are put back.
pub(super) fn hold_horses() -> Block {
    let (agent, horse, turned) = (local(0), local(1), local(2));
    code![
        set_fixed_point_multiplier(100);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, FAR, 1);
        agent_get_horse(horse, agent);
        ge(horse, 0);
        agent_get_position(3, horse);
        position_get_rotation_around_z(turned, 3);
        val_mul(turned, turned);
        gt(turned, 9);
        agent_get_slot(turned, agent, slot::PLACE[0]);
        init_position(1);
        position_set_x(1, turned);
        agent_get_slot(turned, agent, slot::PLACE[1]);
        position_set_y(1, turned);
        position_set_z_to_ground_level(1);
        agent_set_position(horse, 1);
        try_end();
    ]
}

/// Writes down which way a rider lets go: the angle of the victim, of the
/// weapon and of the horse. `what` says from which event it is.
fn note_limit(text: i64, what: i64, agent: i64) -> Block {
    let (kind, angle, horse, weapon, turned, looks) = (
        local(20),
        local(21),
        local(22),
        local(23),
        local(24),
        local(25),
    );
    let mut out = code![
        agent_slot_ge(agent, FAR, 1);
        set_fixed_point_multiplier(100);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_slot(angle, agent, ANGLE);
        position_get_rotation_around_z(weapon, 1);
        agent_get_look_position(3, agent);
        position_get_rotation_around_z(looks, 3);
        assign(turned, 0);
        try_begin();
        agent_get_horse(horse, agent);
        ge(horse, 0);
        agent_get_position(3, horse);
        position_get_rotation_around_z(turned, 3);
        try_end();
    ];
    let values = [what, kind, angle, weapon, looks, turned];
    out.extend(say(text, about::LIMIT, &values));
    out
}

/// Where something landed, seen from the rider who sent it.
fn note_landing(text: i64) -> Block {
    let (agent, what, kind, angle, x, y) =
        (local(0), local(1), local(2), local(3), local(4), local(5));
    let mut out = code![
        store_trigger_param(agent, 1);
        store_trigger_param(what, 2);
        ge(agent, 0);
        agent_slot_ge(agent, FAR, 1);
        set_fixed_point_multiplier(100);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_slot(angle, agent, ANGLE);
        copy_position(4, 1);
        agent_get_slot(x, agent, slot::PLACE[0]);
        agent_get_slot(y, agent, slot::PLACE[1]);
        init_position(5);
        position_set_x(5, x);
        position_set_y(5, y);
        position_get_x(x, 4);
        position_get_y(y, 4);
        position_get_x(what, 5);
        val_sub(x, what);
        position_get_y(what, 5);
        val_sub(y, what);
    ];
    out.extend(say(text, about::LANDING, &[kind, angle, x, y]));
    out
}

/// A blow at a rider's victim, whose damage is taken away.
fn note_limit_hit(text: i64) -> Block {
    let (agent, victim) = (local(0), local(1));
    let mut out = code![
        store_trigger_param(victim, 1);
        store_trigger_param(agent, 2);
        set_trigger_result(0);
        ge(agent, 0);
        agent_is_human(victim);
        set_fixed_point_multiplier(100);
        agent_get_position(1, agent);
    ];
    out.extend(note_limit(text, 2, agent));
    out
}

/// What a prop is told, and how many hit points it has then.
pub(super) fn note_prop(text: i64, event: f32) -> Block {
    let (instance, second, kind, left, now) = (local(0), local(1), local(2), local(3), local(4));
    let places: Vec<i64> = (10..14).map(local).collect();
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_trigger_param(instance, 1);
        store_trigger_param(second, 2);
        scene_prop_get_slot(kind, instance, slot::KIND);
        scene_prop_get_hit_points(left, instance);
        store_mission_timer_a_msec(now);
        position_get_x(places[0], 1);
        position_get_y(places[1], 1);
        position_get_z(places[2], 1);
        position_get_x(places[3], 2);
    ];
    let mut values = vec![event as i64, kind, instance, second, left, now];
    values.extend(places);
    out.extend(say(text, about::PROP, &values));
    out
}

/// Asks how many shots somebody has, all together and in each place.
pub(super) fn note_ammunition(text: i64) -> Block {
    let (agent, kind, all) = (local(0), local(1), local(2));
    let mut out = code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, slot::KIND, 1);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_ammo(all, agent, 0);
    ];
    let mut values = vec![kind, all];
    for place in 0..4 {
        out.extend(code![agent_get_ammo_for_slot(local(10 + place), agent, place);]);
        values.push(local(10 + place));
    }
    out.extend(say(text, about::AMMUNITION, &values));
    out.extend(code![try_end();]);
    out
}

/// Counts whom the original asks about, before the script does its work.
pub fn count_skill_calls() -> Block {
    let (troop, value) = (local(40), local(41));
    let mut out = code![
        store_script_param(troop, 1);
        try_begin();
        eq(troop, tagged(TROOP, 0));
    ];
    out.extend(count(SKILL_CALLS[0], value));
    out.extend(code![else_try();]);
    out.extend(count(SKILL_CALLS[1], value));
    out.extend(code![try_end();]);
    out
}

/// A script that lets everybody see, and counts who asked.
pub fn sight_script() -> Script {
    let (looker, other, value, far, old) = (local(0), local(1), local(2), local(3), local(4));
    let mut out = code![
        store_script_param(looker, 1);
        store_script_param(other, 2);
        set_fixed_point_multiplier(100);
        party_get_position(1, looker);
        party_get_position(2, other);
        get_distance_between_positions(far, 1, 2);
    ];
    let conditions = [code![eq(looker, 0);], code![eq(other, 0);], Block::new()];
    out.extend(code![try_begin();]);
    for (index, condition) in conditions.into_iter().enumerate() {
        if index > 0 {
            out.extend(code![else_try();]);
        }
        out.extend(condition);
        out.extend(count(SIGHT_CALLS[index], value));
        out.extend(code![
            party_get_slot(old, main_party(), SIGHT_FAR[index]);
            gt(far, old);
            party_set_slot(main_party(), SIGHT_FAR[index], far);
        ]);
    }
    out.extend(code![try_end(); set_trigger_result(1);]);
    Script {
        name: "game_check_party_sees_party".to_owned(),
        operations: out,
    }
}

/// Writes the counters down and starts again. `when` is an hour of the map, or
/// a number below 0 for a moment before it.
fn tell_calls(text: i64, when: i64) -> Block {
    let values: Vec<i64> = (10..18).map(local).collect();
    let slots: Vec<i64> = (SKILL_CALLS.iter().chain(&SIGHT_CALLS).chain(&SIGHT_FAR))
        .copied()
        .collect();
    let mut out = Block::new();
    for (value, slot) in values.iter().zip(&slots) {
        out.extend(code![
            party_get_slot(*value, main_party(), *slot);
            party_set_slot(main_party(), *slot, 0);
        ]);
    }
    let mut told = vec![when];
    told.extend(values);
    out.extend(say(text, about::CALLS, &told));
    out
}

impl Builder<'_> {
    fn duel(&mut self, name: &str, [striker, victim]: [Person; 2], way: i64) -> Pair {
        Pair {
            name: name.to_owned(),
            striker,
            victim,
            ahead: [0, 110],
            victim_turned: 180,
            way,
            hold: 700,
        }
    }

    /// In which order events come, and whether riders who appear mounted count
    /// as mounting.
    fn beginning(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let rider = person(&[rack.base, rack.clothes])
            .with(flag::HORSE, rack.horse)
            .skilled("skl_riding", 5);
        let rider = self.troop(&rider)?;
        let walker = self.troop(&person(&[rack.base, rack.clothes]))?;
        let visitors = [rider, rider, walker].map(|troop| Visitor {
            troop,
            alter: 0,
            dna: None,
        });
        let (agent, horse, other) = (local(1), local(2), local(3));
        // All in one team, so that nobody fights before a script wants it.
        let mut peace = code![
            try_for_agents(agent);
            agent_is_human(agent);
            agent_set_team(agent, 0);
            agent_get_horse(horse, agent);
        ];
        peace.extend(say(line, about::EVENT, &[1, agent, horse]));
        peace.extend(code![try_end();]);
        let mut late = code![set_fixed_point_multiplier(100);];
        late.extend(self.enter(agent, rider, 0, 0, [9000, 9000, 0]));
        late.extend(say(line, about::EVENT, &[2, agent]));
        // Two blows without a hand, one of which kills, and one at a horse.
        let hurt = code![
            agent_set_max_hit_points(agent, 50, 1);
            agent_set_hit_points(agent, 100, 0);
            agent_deliver_damage_to_agent(agent, agent, 20);
            agent_deliver_damage_to_agent(agent, agent, 90);
        ];
        let mut blows = late.clone();
        blows.extend(hurt);
        blows.extend(self.enter(other, rider, 0, 0, [9500, 9000, 0]));
        blows.extend(code![
            agent_get_horse(horse, other);
            agent_deliver_damage_to_agent(other, horse, 2000);
        ]);
        let steps = vec![
            (1000, peace),
            (3000, late),
            (
                5000,
                code![team_give_order(tagged(0, 0), EVERYONE, DISMOUNT);],
            ),
            (
                12_000,
                code![team_give_order(tagged(0, 0), EVERYONE, MOUNT);],
            ),
            (22_000, blows),
        ];
        let mut tick = code![party_get_slot(local(5), main_party(), TICKS);];
        tick.push(not(operation(op::ge, &[local(5), 4])));
        tick.extend(count(TICKS, local(5)));
        tick.extend(note_event(line, 0.0));
        let events = [
            BEFORE_START,
            AFTER_START,
            ON_WINDOW,
            ON_SPAWN,
            ON_FALL,
            ON_STUN,
            ON_HIT,
            ON_MOUNT,
            ON_DISMOUNT,
        ];
        let mut triggers: Vec<(f32, f32, Block)> = (events.into_iter())
            .map(|event| (event, ALWAYS, note_event(line, event)))
            .collect();
        triggers.push((0.0, ALWAYS, tick));
        triggers.push((0.0, ALWAYS, stages(steps)));
        self.missions.push(Mission {
            id: "beginning",
            flags: 0,
            visitors: visitors.into(),
            player: None,
            seconds: 28,
            triggers,
        });
        Some(())
    }

    /// Shields whose script always answers the same, until they break, and
    /// blows at armor with a modifier.
    fn answers(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut pairs = Vec::new();
        for answer in [None, Some(100), Some(0)] {
            for resistance in [0, 40] {
                for skill in [0, 5] {
                    if answer == Some(0) && skill == 5 {
                        continue;
                    }
                    let mut note = note_shield_hit(line, false);
                    if let Some(answer) = answer {
                        note.splice(0..0, code![set_trigger_result(answer);]);
                    }
                    let shield = self.shop.make("itm_tab_shield_round_a", |item| {
                        item.stats[stat::BODY] = resistance;
                        item.stats[stat::HIT_POINTS] = 1000;
                        item.stats[stat::DIFFICULTY] = 0;
                        item.stats[stat::SPEED] = 100;
                        item.weight = 0.25;
                        item.triggers = vec![Trigger {
                            interval: ON_SHIELD_HIT,
                            operations: note,
                        }];
                    })?;
                    let said = answer.map_or("nothing".to_owned(), |a| a.to_string());
                    let name =
                        format!("answers {said}: resistance {resistance}, skill {skill}, 1000");
                    let victim = person(&[rack.base, rack.clothes])
                        .with(flag::SHIELD, shield)
                        .skilled("skl_shield", skill);
                    let striker = person(&[rack.base, rack.clothes]);
                    pairs.push(self.duel(&name, [striker, victim], OVER));
                }
            }
        }
        let gather = self.duels(&pairs)?;
        self.missions.push(Mission {
            id: "answers",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 70,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (0.1, ALWAYS, keep_guard(false)),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// Weapons that crush through blocks, and what helps them.
    fn crushing(&mut self, rack: &Rack) -> Option<()> {
        struct Blow {
            name: &'static str,
            weapon: [i64; 3],
            shield: Option<(i64, f32)>,
            block: Option<f32>,
            strength: i64,
            power: i64,
            way: i64,
        }
        /// Damage 100, 2 kg, speed 100, at a light shield without resistance.
        fn blow(name: &'static str) -> Blow {
            Blow {
                name,
                weapon: [100, 2000, 100],
                shield: Some((0, 0.25)),
                block: None,
                strength: 10,
                power: 0,
                way: OVER,
            }
        }
        let mut blows = vec![
            Blow {
                shield: None,
                ..blow("no block")
            },
            blow("shield, damage 100, 2 kg"),
        ];
        let weights = [
            ("shield, 0.5 kg", 500),
            ("shield, 1 kg", 1000),
            ("shield, 4 kg", 4000),
            ("shield, 8 kg", 8000),
        ];
        for (name, weight) in weights {
            blows.push(Blow {
                weapon: [100, weight, 100],
                ..blow(name)
            });
        }
        let harms = [
            ("shield, damage 20", 20),
            ("shield, damage 50", 50),
            ("shield, damage 200", 200),
        ];
        for (name, damage) in harms {
            blows.push(Blow {
                weapon: [damage, 2000, 100],
                ..blow(name)
            });
        }
        let shields = [
            ("shield, resistance 20", 20, 0.25),
            ("shield, resistance 60", 60, 0.25),
            ("shield, 2 kg", 0, 2.0),
            ("shield, 8 kg", 0, 8.0),
        ];
        for (name, resistance, weight) in shields {
            blows.push(Blow {
                shield: Some((resistance, weight)),
                ..blow(name)
            });
        }
        blows.push(Blow {
            weapon: [100, 2000, 60],
            ..blow("shield, speed 60")
        });
        blows.push(Blow {
            strength: 40,
            ..blow("shield, strength 40")
        });
        blows.push(Blow {
            power: 10,
            ..blow("shield, power strike 10")
        });
        blows.push(Blow {
            way: RIGHT,
            ..blow("shield, from the right")
        });
        blows.push(Blow {
            way: THRUST,
            ..blow("shield, thrust")
        });
        let blocks = [
            ("weapon of 1 kg", 2000, 1.0),
            ("weapon of 2 kg", 2000, 2.0),
            ("weapon of 8 kg", 2000, 8.0),
            ("weapon of 2 kg, 8 kg strikes", 8000, 2.0),
            ("weapon of 2 kg, 0.5 kg strikes", 500, 2.0),
        ];
        for (name, weight, block) in blocks {
            blows.push(Blow {
                weapon: [100, weight, 100],
                shield: None,
                block: Some(block),
                ..blow(name)
            });
        }
        let line = self.line;
        let mut pairs = Vec::new();
        for (index, blow) in blows.iter().enumerate() {
            let [damage, weight, speed] = blow.weapon;
            for crushes in [CRUSHES, 0] {
                // Without the property two are enough.
                if crushes == 0 && index != 1 && blow.name != "weapon of 2 kg" {
                    continue;
                }
                let weapon = self.shop.make(SWORD, |item| {
                    item.flags = ONE_HANDED | PRIMARY | crushes;
                    item.weight = weight as f32 / 1000.0;
                    item.stats = [0; 11];
                    item.stats[stat::SPEED] = speed;
                    item.stats[stat::LENGTH] = 100;
                    item.stats[stat::THRUST] = damage;
                    item.stats[stat::SWING] = damage;
                })?;
                let mut victim = person(&[rack.clothes]);
                if let Some((resistance, weight)) = blow.shield {
                    let shield = self.shop.make("itm_tab_shield_round_a", |item| {
                        item.stats[stat::BODY] = resistance;
                        item.stats[stat::HIT_POINTS] = 5000;
                        item.stats[stat::DIFFICULTY] = 0;
                        item.stats[stat::SPEED] = 100;
                        item.weight = weight;
                        item.triggers = vec![Trigger {
                            interval: ON_SHIELD_HIT,
                            operations: note_shield_hit(line, false),
                        }];
                    })?;
                    victim = person(&[rack.base, rack.clothes]).with(flag::SHIELD, shield);
                } else if let Some(weight) = blow.block {
                    let block = self.shop.make(SWORD, |item| {
                        item.flags = ONE_HANDED | PRIMARY;
                        item.weight = weight;
                        item.stats = [0; 11];
                        item.stats[stat::SPEED] = 100;
                        item.stats[stat::LENGTH] = 100;
                        item.stats[stat::SWING] = 30;
                        item.stats[stat::THRUST] = 30;
                    })?;
                    victim = person(&[block, rack.clothes]);
                }
                let striker = person(&[weapon, rack.clothes])
                    .strong(blow.strength)
                    .skilled("skl_power_strike", blow.power);
                let how = if crushes == 0 { "no crushing" } else { "crush" };
                let name = format!("{how}: {}", blow.name);
                pairs.push(self.duel(&name, [striker, victim], blow.way));
            }
        }
        let mut gather = self.duels(&pairs)?;
        gather.extend(block_all());
        self.missions.push(Mission {
            id: "crushing",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 150,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (0.1, ALWAYS, hold_blocks()),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// Riders on horses that stand still, and somebody who walks round them.
    fn turning(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let shot = |more: Block| {
            let agent = local(0);
            let mut out = code![store_trigger_param(agent, 1); ge(agent, 0);];
            out.extend(more);
            Trigger {
                interval: ON_SHOT,
                operations: out,
            }
        };
        let landing = || Trigger {
            interval: ON_IMPACT,
            operations: note_landing(line),
        };
        let mut arms = |like: &str, feed: Option<&str>| -> Option<Vec<i64>> {
            let thrown = like == "itm_javelin";
            let weapon = self.shop.make(like, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.stats[stat::NUMBER] = item.stats[stat::NUMBER].max(1);
                item.triggers = vec![shot(note_limit(line, 1, local(0)))];
                if thrown {
                    item.triggers.push(landing());
                }
            })?;
            let mut out = vec![weapon];
            if let Some(feed) = feed {
                out.push(self.shop.make(feed, |item| {
                    item.stats[stat::DIFFICULTY] = 0;
                    item.triggers = vec![landing()];
                })?);
            }
            Some(out)
        };
        let bow = arms("itm_war_bow", Some("itm_arrows"))?;
        let crossbow = arms("itm_crossbow", Some("itm_bolts"))?;
        let light_crossbow = arms("itm_hunting_crossbow", Some("itm_bolts"))?;
        let javelin = arms("itm_javelin", None)?;
        let pistol = arms("itm_flintlock_pistol", Some("itm_cartridges"))?;
        let near = 170;
        let far = 700;
        let blade = vec![rack.base];
        let spear = vec![rack.polearm];
        let great = vec![rack.two_handed];
        let ways = [
            ("bow", &bow, THRUST, far),
            ("crossbow", &crossbow, THRUST, far),
            ("light crossbow", &light_crossbow, THRUST, far),
            ("javelin", &javelin, THRUST, far),
            ("pistol", &pistol, THRUST, far),
            ("one-handed thrust", &blade, THRUST, near),
            ("one-handed from the right", &blade, RIGHT, near),
            ("one-handed from the left", &blade, LEFT, near),
            ("one-handed from above", &blade, OVER, near),
            ("polearm thrust", &spear, THRUST, near),
            ("polearm from the right", &spear, RIGHT, near),
            ("polearm from the left", &spear, LEFT, near),
            ("polearm from above", &spear, OVER, near),
            ("two-handed from the right", &great, RIGHT, near),
            ("two-handed from the left", &great, LEFT, near),
        ];
        let naked = self.troop(&person(&[rack.clothes]))?;
        let (rider, victim, team, other) = (local(0), local(1), local(2), local(3));
        let mut gather = code![
            set_fixed_point_multiplier(100);
            try_for_range(team, 0, 8);
            try_for_range(other, 0, 8);
        ];
        gather.push(not(operation(op::eq, &[team, other])));
        gather.extend(code![
            team_set_relation(team, other, 0);
            try_end();
            try_end();
            team_set_relation(0, 1, -1);
        ]);
        let mut number = 0;
        let mut place = || {
            let at = [3000 + number % 10 * 2000, 3000 + number / 10 * 2200, 0];
            number += 1;
            at
        };
        let mount = |items: &[i64]| {
            let mut all = items.to_vec();
            all.push(rack.clothes);
            person(&all)
                .with(flag::HORSE | flag::RANGED, rack.horse)
                .skilled("skl_riding", 10)
                .skilled("skl_horse_archery", 10)
                .skilled("skl_power_draw", 10)
                .skilled("skl_power_throw", 10)
                .strong(30)
                .trained(400)
        };
        struct Turner {
            name: String,
            items: Vec<i64>,
            /// The direction of the blow plus one, 0 for their own choice.
            way: i64,
            far: i64,
            /// The first angle of the victim and the way to the next.
            angles: [i64; 2],
            teams: [i64; 2],
        }
        let mut pairs = Vec::new();
        for (name, items, way, far) in ways {
            for start in [-180, -90, 0, 90] {
                pairs.push(Turner {
                    name: format!("turns: {name}"),
                    items: items.clone(),
                    way: way + 1,
                    far,
                    angles: [start, 10],
                    teams: [0, 1],
                });
            }
        }
        // Three who decide for themselves, each with an enemy of its own.
        let own = [
            ("bow", &bow),
            ("crossbow", &light_crossbow),
            ("javelin", &javelin),
        ];
        for (index, (name, items)) in (0..).zip(own) {
            pairs.push(Turner {
                name: format!("turns by itself: {name}"),
                items: items.clone(),
                way: 0,
                far,
                angles: [-180, 20],
                teams: [2 + 2 * index, 3 + 2 * index],
            });
        }
        for pair in pairs {
            let Turner {
                name,
                items,
                way,
                far,
                angles: [start, by],
                teams,
            } = pair;
            let troop = self.troop(&mount(&items))?;
            let kind = self.kind(name);
            let at = place();
            gather.extend(self.enter(rider, troop, kind, teams[0], at));
            let there = [at[0], at[1] + far, 180];
            gather.extend(self.enter(victim, naked, kind, teams[1], there));
            gather.extend(code![
                agent_ai_set_aggressiveness(victim, 0);
                agent_set_slot(rider, slot::PARTNER, victim);
                agent_set_slot(rider, slot::WAY, way);
                agent_set_slot(rider, slot::HOLD, 1200);
                agent_set_slot(rider, slot::ARMED, items[0]);
                agent_set_slot(rider, FAR, far);
                agent_set_slot(rider, ANGLE, start - by);
                agent_set_slot(rider, STEP_BY, by);
                agent_set_slot(rider, TURN, -1);
                team_set_relation(teams[0], teams[1], -1);
            ]);
        }
        self.missions.push(Mission {
            id: "turning",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 115,
            triggers: vec![
                (0.5, ONCE, gather),
                (6.0, ALWAYS, walk_round()),
                (0.45, ALWAYS, hold_places()),
                (0.2, ALWAYS, hold_horses()),
                (0.0, ALWAYS, order_blows(Some(line))),
                (ON_HIT, ALWAYS, note_limit_hit(line)),
            ],
        });
        Some(())
    }

    /// Things that can be hit, and one that moves.
    fn things(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        // Flags, hit points of the kind, hit points that a script sets, and
        // what the script answers.
        let kinds: [(&str, i64, i64, i64, Option<i64>); 12] = [
            ("breaks, 0", BREAKS, 0, 0, None),
            ("breaks, moves, 0", BREAKS | MOVES, 0, 0, None),
            ("breaks, 350", BREAKS, 350, 0, None),
            ("breaks, bar, 350", BREAKS | BAR, 350, 0, None),
            ("350", 0, 350, 0, None),
            ("0", 0, 0, 0, None),
            ("breaks, 1", BREAKS, 1, 0, None),
            ("breaks, 0, script 350", BREAKS, 0, 350, None),
            ("0, script 350", 0, 0, 350, None),
            ("breaks, 350, answers 0", BREAKS, 350, 0, Some(0)),
            ("breaks, 350, answers 10", BREAKS, 350, 0, Some(10)),
            ("breaks, 5000", BREAKS, 5000, 0, None),
        ];
        let first = self.shop.module.scene_props.len() as i64;
        for (index, (_, flags, hit_points, _, answer)) in kinds.iter().enumerate() {
            let mut hit = note_prop(line, ON_PROP_HIT);
            if let Some(answer) = answer {
                hit.extend(code![set_trigger_result(*answer);]);
            }
            let on = |interval, operations| Trigger {
                interval,
                operations,
            };
            self.props.push(SceneProp {
                id: format!("spr_warhorn_{index}"),
                flags: *flags,
                hit_points: *hit_points,
                mesh: "arena_archery_target_b".to_owned(),
                body: "bo_arena_archery_target_b".to_owned(),
                triggers: vec![
                    on(ON_PROP_HIT, hit),
                    on(ON_PROP_END, note_prop(line, ON_PROP_END)),
                    on(ON_PROP_MOVES, note_prop(line, ON_PROP_MOVES)),
                    on(ON_PROP_ARRIVES, note_prop(line, ON_PROP_ARRIVES)),
                ],
            });
        }
        let with = |weapon: i64| person(&[weapon, rack.clothes]);
        let naked = self.troop(&person(&[rack.clothes]))?;
        let base = self.troop(&with(rack.base))?;
        let axe = self.troop(&with(rack.axe_2))?;
        let (striker, victim, thing) = (local(0), local(1), local(2));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut add = |builder: &mut Self, index: usize, troop: i64, more: &str| {
            let (name, _, _, given, _) = kinds[index];
            let number = builder.kinds.len() as i64 % 8;
            let kind = builder.kind(format!("thing: {name}{more}"));
            let place = [4000 + number * 1200, 4000 + kind / 8 % 6 * 1500, 0];
            let [x, y, _] = place;
            gather.extend(at(1, [x, y + 110], 180));
            gather.extend(code![
                set_spawn_position(1);
                spawn_scene_prop(first + index as i64);
                assign(thing, reg(0));
                scene_prop_set_slot(thing, slot::KIND, kind);
            ]);
            if given > 0 {
                gather.extend(code![scene_prop_set_hit_points(thing, given);]);
            }
            if more == ", moves" {
                gather.extend(at(1, [x + 200, y + 110], 180));
                gather.extend(code![prop_instance_animate_to_position(thing, 1, 200);]);
                return;
            }
            gather.extend(builder.enter(striker, troop, kind, 0, place));
            gather.extend(builder.enter(victim, naked, 0, 1, [x, y + 700, 180]));
            gather.extend(code![
                agent_ai_set_aggressiveness(victim, 0);
                agent_set_slot(striker, slot::PARTNER, victim);
                agent_set_slot(striker, slot::WAY, OVER + 1);
                agent_set_slot(striker, slot::HOLD, 700);
            ]);
        };
        for index in 0..kinds.len() {
            add(self, index, base, "");
        }
        add(self, 11, axe, ", weapon against shields");
        add(self, 1, naked, ", moves");
        // Which agent has which number, to find it in what props are told.
        gather.extend(code![
            try_for_agents(striker);
            agent_is_human(striker);
            agent_get_slot(victim, striker, slot::KIND);
            gt(victim, 0);
        ]);
        gather.extend(say(line, about::PROP, &[0, victim, striker]));
        gather.extend(code![try_end();]);
        self.missions.push(Mission {
            id: "things",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 45,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
            ],
        });
        Some(())
    }

    /// The numbers that scripts read from the objects of a scene. Only this
    /// scene of Native has props with a second one.
    fn variations(&mut self) -> Option<()> {
        let module = self.shop.module;
        let scene = module.scenes.iter();
        let scene = scene
            .clone()
            .position(|s| s.id == "scn_tutorial_training_ground")?;
        let kinds = [
            "spr_dummy_a_undestructable",
            "spr_archery_target_with_hit_a",
        ];
        let (thing, x, y, one, two) = (local(0), local(1), local(2), local(3), local(4));
        let mut look = code![set_fixed_point_multiplier(100);];
        for name in kinds {
            let kind = module.scene_props.iter().position(|p| p.id == name)? as i64;
            look.extend(code![
                try_for_prop_instances(thing, kind);
                prop_instance_get_position(1, thing);
                position_get_x(x, 1);
                position_get_y(y, 1);
                prop_instance_get_variation_id(one, thing);
                prop_instance_get_variation_id_2(two, thing);
            ]);
            look.extend(say(self.line, about::VARIATION, &[kind, x, y, one, two]));
            look.extend(code![try_end();]);
        }
        self.places.push(("variations", scene));
        self.missions.push(Mission {
            id: "variations",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 3,
            triggers: vec![(0.5, ONCE, look)],
        });
        Some(())
    }

    /// Bags and armor with a modifier. What must be done before goes to
    /// `prepare`.
    fn pieces(&mut self, rack: &Rack, prepare: &mut Block) -> Option<()> {
        let line = self.line;
        let mut feed = |like: &str, number: i64| {
            self.shop.make(like, |item| {
                item.stats[stat::NUMBER] = number;
                item.stats[stat::DIFFICULTY] = 0;
            })
        };
        let bags = [
            ("arrows", feed("itm_arrows", 30)?, 30),
            ("arrows", feed("itm_arrows", 100)?, 100),
            ("arrows", feed("itm_arrows", 200)?, 200),
            ("bolts", feed("itm_bolts", 29)?, 29),
            ("javelins", feed("itm_javelin", 4)?, 4),
            ("javelins", feed("itm_javelin", 100)?, 100),
        ];
        let bow = self.shop.make("itm_war_bow", |item| {
            item.stats[stat::DIFFICULTY] = 0;
        })?;
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut number = 0;
        for (how, flags) in [("hero", flag::HERO), ("soldier", 0)] {
            for (what, item, amount) in bags {
                for modifier in [0, LARGE_BAG] {
                    let name = format!("bag, {how}: {amount} {what}, modifier {modifier}");
                    let kind = self.kind(name);
                    let who = Person {
                        flags: flags | flag::ARMOR | flag::RANGED,
                        ..person(&[bow, rack.clothes])
                    };
                    let troop = self.troop(&who)?;
                    let place = [2000 + number % 12 * 400, 20_000 + number / 12 * 500, 0];
                    number += 1;
                    prepare.extend(code![
                        troop_add_item(tagged(TROOP, troop as usize), item, modifier);
                        troop_equip_items(tagged(TROOP, troop as usize));
                    ]);
                    gather.extend(self.enter(agent, troop, kind, 0, place));
                }
            }
        }
        // Weak blows at armor of 0, 6, 10 and 16, and with a modifier of 6.
        let knife = self.shop.make(SWORD, |item| {
            item.flags = ONE_HANDED | PRIMARY;
            item.stats = [0; 11];
            item.stats[stat::SPEED] = 100;
            item.stats[stat::LENGTH] = 100;
            item.stats[stat::SWING] = 40;
        })?;
        let mut pairs = Vec::new();
        for (armor, modifier) in [(0, 0), (6, 0), (0, LORDLY), (10, 0), (16, 0), (10, LORDLY)] {
            for (how, flags) in [("hero", flag::HERO), ("soldier", 0)] {
                if modifier == 0 && flags == 0 {
                    continue;
                }
                let coat = self.shop.make("itm_leather_jerkin", |item| {
                    item.stats = [0; 11];
                    item.stats[stat::BODY] = armor;
                    item.stats[stat::LEGS] = armor;
                    item.weight = 0.0;
                })?;
                let name = format!("coat, {how}: armor {armor}, modifier {modifier}");
                let mut victim = person(&[]);
                victim.flags |= flags;
                let striker = person(&[knife, rack.clothes]);
                // The pair makes the troops in this order.
                let troop =
                    (self.shop.module.troops.len() + self.troops.len() + pairs.len() * 2 + 1)
                        as i64;
                prepare.extend(code![
                    troop_add_item(tagged(TROOP, troop as usize), coat, modifier);
                    troop_equip_items(tagged(TROOP, troop as usize));
                ]);
                pairs.push(self.duel(&name, [striker, victim], RIGHT));
            }
        }
        gather.extend(self.duels(&pairs)?);
        self.missions.push(Mission {
            id: "pieces",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 75,
            triggers: vec![
                (0.5, ONCE, gather),
                (3.0, ONCE, note_ammunition(line)),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// Below which health heroes do not help their party any more.
    fn wounds(&mut self) -> Option<Block> {
        let line = self.line;
        let surgery = self.shop.module.skills.iter();
        let surgery = surgery.clone().position(|s| s.id == "skl_surgery")?;
        let skill = tagged(SKILL, surgery);
        let (health, points, percent, level) = (local(0), local(1), local(2), local(3));
        let main = main_party();
        let mut out = code![
            troop_raise_attribute(tagged(TROOP, 0), 0, 40);
            troop_raise_attribute(tagged(TROOP, 0), 2, 40);
        ];
        let mut heroes = vec![(0, false)];
        for (strength, iron) in [(5, 0), (60, 10)] {
            let who = Person {
                flags: flag::HERO,
                ..person(&[])
                    .strong(strength)
                    .skilled("skl_surgery", 7)
                    .skilled("skl_ironflesh", iron)
            };
            heroes.push((self.troop(&who)?, true));
        }
        out.extend(tell_calls(line, -1));
        for (troop, joins) in heroes {
            let who = tagged(TROOP, troop as usize);
            if joins {
                out.extend(code![party_add_members(main, who, 1);]);
            } else {
                out.extend(code![troop_raise_skill(who, skill, 6);]);
            }
            out.extend(code![
                try_for_range(health, 1, 41);
                troop_set_health(who, health);
                store_troop_health(points, who, 1);
                store_troop_health(percent, who, 0);
                party_get_skill_level(level, main, skill);
            ]);
            let values = [troop, health, points, percent, level];
            out.extend(say(line, about::HEALTH, &values));
            out.extend(code![try_end(); troop_set_health(who, 100);]);
            if joins {
                out.extend(code![party_remove_members(main, who, 1);]);
            } else {
                out.extend(code![troop_raise_skill(who, skill, -6);]);
            }
        }
        out.extend(tell_calls(line, -2));
        // One of them stays, so that the map has somebody to ask about.
        out.extend(code![store_skill_level(level, skill, tagged(TROOP, 0));]);
        out.extend(tell_calls(line, -3));
        Some(out)
    }

    /// Everything of this kind. Returns what the first page has to do, and what
    /// happens every hour on the map.
    pub(super) fn events(&mut self, rack: &Rack) -> Option<[Block; 2]> {
        let mut enter = self.wounds()?;
        self.beginning(rack)?;
        self.variations()?;
        self.things(rack)?;
        self.answers(rack)?;
        self.pieces(rack, &mut enter)?;
        self.turning(rack)?;
        self.crushing(rack)?;
        let hour = local(0);
        let mut trigger = count(HOURS, hour);
        trigger.extend(tell_calls(self.line, hour));
        Some([enter, trigger])
    }
}

/// Starts every mission with its counters at zero.
pub fn reset() -> Block {
    code![
        party_set_slot(main_party(), DONE, 0);
        party_set_slot(main_party(), TICKS, 0);
    ]
}

pub fn write_prop(out: &mut String, prop: &SceneProp) {
    let _ = writeln!(
        out,
        "{} {} {} {} {} {}",
        prop.id,
        prop.flags,
        prop.hit_points,
        prop.mesh,
        prop.body,
        prop.triggers.len()
    );
    for trigger in &prop.triggers {
        let _ = write!(out, "{:.6}  ", trigger.interval);
        write_block(out, &trigger.operations);
        out.push_str(" \n");
    }
    out.push_str("\n\n");
}

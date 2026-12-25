//! Weapons that leave the hand or change their form, and kicks: what the dead
//! leave behind, from how far things are picked up and by whom, what a kick
//! does, and how soon somebody blocks after a heavy blow.
//!
//! Computer players do the first part by themselves. For the second part
//! somebody has to press keys again and again: kick, use, drop, and change the
//! way a weapon is held. The names of the experiments say which.

use super::*;

/// The lines of the log that only these experiments write.
mod tells {
    /// An event of an item, the item, milliseconds, its first three parameters,
    /// kind of the agent.
    pub const THING: i64 = 31;
    /// Kind, item, how many of them lie on the ground, milliseconds, where the
    /// first one lies from the place of the kind in cm: x, y, z.
    pub const LIES: i64 = 32;
    /// Kind, who (0 the one who acts, 1 the other), animations of the body and
    /// of its upper half, milliseconds since the order, distance in cm.
    pub const MOVES: i64 = 33;
    /// Kind, step, item, damage, bone, milliseconds since the kick began,
    /// distance in cm, what the victim does to block, victim.
    pub const KICK: i64 = 34;
    /// Kind, step, milliseconds since the kick began, distance in cm, speed of
    /// the victim in cm/s along its look, animations of both, body then upper
    /// half.
    pub const AFTER: i64 = 35;
    /// Kind, step, milliseconds, items in the places 0 to 3, in the right hand
    /// and in the left.
    pub const OWNS: i64 = 36;
    /// Kind, step, angle to the left, distance in cm, item, milliseconds.
    pub const OFFER: i64 = 37;
    /// Kind, milliseconds, distance to the partner in cm, item in the hand,
    /// shots left.
    pub const RANGE: i64 = 38;
    /// Kind, milliseconds since the order to let go, what the striker does to
    /// attack and to block, animation of the upper half.
    pub const GUARDS: i64 = 39;
    /// Kind of somebody who falls, milliseconds, whether they were only stunned,
    /// items in the right hand and in the left.
    pub const FALLS: i64 = 40;
    /// Sort of a thing that lies there, item, its number, milliseconds, where it
    /// is from the first of the fallen in cm: x, y, z.
    pub const REMAINS: i64 = 41;
}

/// Slots of agents, after those of the other experiments.
mod more {
    /// 1 for those whose animations are written down, 2 for their partners.
    pub const WATCHED: i64 = 50;
    pub const BODY: i64 = 51;
    pub const UPPER: i64 = 52;
    /// What was in the six places of the last line.
    pub const OWNED: i64 = 53;
    pub const STEP: i64 = 60;
    /// The animation that a script asks for.
    pub const ACTS: i64 = 62;
    /// How long after the order to let go the block begins. One more than that.
    pub const DELAY: i64 = 63;
    pub const ATTACKS: i64 = 64;
    pub const DEFENDS: i64 = 65;
    /// 1 for the victim without a shield, 2 for the one with it.
    pub const VICTIM: i64 = 66;
    pub const WRITES: i64 = 67;
}

const ON_PICK_UP: f32 = -53.0;
const ON_DROP: f32 = -54.0;
const ON_FALL: f32 = -26.0;
/// The sort of things that people leave when they fall.
const LEFT_BY_THE_DEAD: i64 = 9;
/// The order to break a blow off.
const NO_BLOW: i64 = -2;
/// A blow cannot be broken off.
const UNBALANCED: i64 = 0x8_0000_0000;
/// The next item is the form for the hand.
const NEXT_IS_MELEE: i64 = 0x2000_0000;
/// How many milliseconds after its beginning a kick lands.
const LANDS: i64 = 350;
/// The flags that the battles of Native have.
const BATTLE: i64 = 0x1_0002;
/// How long things lie on the ground in this module, in seconds.
pub const PRUNE_TIME: &str = "45";

/// Something that lies on the ground if somebody leaves it there.
#[derive(Clone, Copy)]
struct Left {
    kind: i64,
    item: i64,
    place: [i64; 2],
}

const USUAL_FALL: Fall = Fall {
    id: "fallen",
    flags: BATTLE,
    invited: false,
    by_player: true,
    blunt: false,
    after: 5000,
    seconds: 13,
};

/// Lists all that lies there: things of the scene, then what was dropped, shot
/// and left by the dead.
fn list_remains(text: i64, [from_x, from_y]: [i64; 2]) -> Block {
    let (now, one, item, sort) = (local(2), local(1), local(3), local(5));
    let (x, y, z) = (local(7), local(8), local(9));
    let mut out = code![set_fixed_point_multiplier(100); store_mission_timer_a_msec(now);];
    for number in [3, 7, 8, LEFT_BY_THE_DEAD, 10, 11] {
        out.extend(code![
            assign(sort, number);
            try_for_prop_instances(one, -1, number);
            prop_instance_get_scene_prop_kind(item, one);
            prop_instance_get_position(5, one);
            position_get_x(x, 5);
            position_get_y(y, 5);
            position_get_z(z, 5);
            val_sub(x, from_x);
            val_sub(y, from_y);
        ]);
        out.extend(say(text, tells::REMAINS, &[sort, item, one, now, x, y, z]));
        out.extend(code![try_end();]);
    }
    out
}

/// How the people of a mission fall.
#[derive(Clone, Copy)]
struct Fall {
    id: &'static str,
    flags: i64,
    /// Whether they come through the entries of the mission.
    invited: bool,
    /// As enemies by the player, or as friends by themselves.
    by_player: bool,
    blunt: bool,
    /// When, in milliseconds.
    after: i64,
    seconds: i64,
}

fn note_thing(text: i64, event: f32, item: i64) -> Block {
    let now = local(0);
    let told: Vec<i64> = (1..=3).map(local).collect();
    let kind = local(4);
    let mut out = code![store_mission_timer_a_msec(now); assign(kind, 0);];
    for (number, value) in (1..).zip(&told) {
        out.extend(code![assign(*value, -7); store_trigger_param(*value, number);]);
    }
    out.extend(code![
        try_begin();
        ge(told[0], 0);
        agent_is_active(told[0]);
        agent_get_slot(kind, told[0], slot::KIND);
        try_end();
    ]);
    let mut values = vec![event as i64, item, now];
    values.extend(told);
    values.push(kind);
    out.extend(say(text, tells::THING, &values));
    out
}

/// Which of these things lie on the ground, and where the first one is.
fn note_ground(text: i64, things: &[Left]) -> Block {
    let (now, number, one) = (local(0), local(1), local(2));
    let (x, y, z) = (local(3), local(4), local(5));
    let mut out = code![set_fixed_point_multiplier(100); store_mission_timer_a_msec(now);];
    for thing in things {
        let item = tagged(ITEM, thing.item as usize);
        out.extend(code![
            try_begin();
            scene_spawned_item_get_num_instances(number, item);
            gt(number, 0);
            assign(x, -9999);
            assign(y, -9999);
            assign(z, -9999);
            scene_spawned_item_get_instance(one, item, 0);
            prop_instance_get_position(5, one);
            position_get_x(x, 5);
            position_get_y(y, 5);
            position_get_z(z, 5);
            val_sub(x, thing.place[0]);
            val_sub(y, thing.place[1]);
        ]);
        let values = [thing.kind, thing.item, number, now, x, y, z];
        out.extend(say(text, tells::LIES, &values));
        out.extend(code![try_end();]);
    }
    out
}

/// Writes a line whenever somebody begins another animation.
fn watch_moves(text: i64) -> Block {
    let (agent, now, body, upper, old) = (local(0), local(1), local(2), local(3), local(4));
    let (who, kind, since, partner, far) = (local(5), local(6), local(7), local(8), local(9));
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_get_slot(who, agent, more::WATCHED);
        gt(who, 0);
        agent_get_animation(body, agent, 0);
        agent_get_animation(upper, agent, 1);
        assign(far, 0);
        agent_get_slot(old, agent, more::BODY);
        val_sub(old, body);
        val_mul(old, old);
        val_add(far, old);
        agent_get_slot(old, agent, more::UPPER);
        val_sub(old, upper);
        val_mul(old, old);
        val_add(far, old);
        gt(far, 0);
        agent_set_slot(agent, more::BODY, body);
        agent_set_slot(agent, more::UPPER, upper);
        agent_get_slot(partner, agent, slot::PARTNER);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_slot(since, agent, slot::RELEASED);
        store_sub(since, now, since);
        agent_get_position(1, agent);
        agent_get_position(2, partner);
        get_distance_between_positions(far, 1, 2);
        val_sub(who, 1);
    ];
    let values = [kind, who, body, upper, since, far];
    out.extend(say(text, tells::MOVES, &values));
    out.extend(code![try_end();]);
    out
}

/// Writes down hits without a weapon. Their damage stays.
fn note_kick(text: i64) -> Block {
    let (item, victim, striker, damage, bone) = (local(0), local(1), local(2), local(3), local(4));
    let (kind, step, now, since, far) = (local(5), local(6), local(7), local(8), local(9));
    let guard = local(10);
    let mut out = code![
        assign(item, reg(0));
        store_trigger_param(victim, 1);
        store_trigger_param(striker, 2);
        store_trigger_param(damage, 3);
        store_trigger_param(bone, 4);
        gt(0, item);
        ge(striker, 0);
        agent_is_human(striker);
        agent_get_slot(kind, striker, slot::KIND);
        gt(kind, 0);
        set_fixed_point_multiplier(100);
        agent_get_slot(step, striker, more::STEP);
        store_mission_timer_a_msec(now);
        agent_get_slot(since, striker, slot::RELEASED);
        store_sub(since, now, since);
        agent_get_position(1, striker);
        agent_get_position(2, victim);
        get_distance_between_positions(far, 1, 2);
        agent_get_defend_action(guard, victim);
    ];
    let values = [
        kind, step, item, damage, bone, since, far, guard, victim, striker,
    ];
    out.extend(say(text, tells::KICK, &values));
    out
}

/// Whoever strikes the player does nothing.
fn spare_player() -> Block {
    let (victim, player) = (local(0), local(1));
    code![
        store_trigger_param(victim, 1);
        get_player_agent_no(player);
        eq(victim, player);
        set_trigger_result(0);
    ]
}

/// Writes a line whenever the things that somebody has with them change.
fn watch_belongings(text: i64) -> Block {
    let (agent, now, kind, step, off) = (local(0), local(1), local(2), local(3), local(4));
    let old = local(5);
    let owned: Vec<i64> = (10..16).map(local).collect();
    let mut out = code![
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, more::WRITES, 1);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_slot(step, agent, more::STEP);
        assign(off, 0);
        agent_get_wielded_item(owned[4], agent, 0);
        agent_get_wielded_item(owned[5], agent, 1);
    ];
    for (place, value) in (0..4).zip(&owned) {
        out.extend(code![agent_get_item_slot(*value, agent, place);]);
    }
    for (slot, value) in (more::OWNED..).zip(&owned) {
        out.extend(code![
            agent_get_slot(old, agent, slot);
            val_sub(old, *value);
            val_mul(old, old);
            val_add(off, old);
            agent_set_slot(agent, slot, *value);
        ]);
    }
    out.extend(code![gt(off, 0);]);
    let mut values = vec![kind, step, now];
    values.extend(owned);
    out.extend(say(text, tells::OWNS, &values));
    out.extend(code![try_end();]);
    out
}

impl Builder<'_> {
    /// An item that writes down when it is picked up and dropped.
    fn thing(&mut self, like: &str, change: impl FnOnce(&mut Item)) -> Option<i64> {
        let line = self.line;
        let number = (self.shop.module.items.len() + self.shop.items.len()) as i64;
        self.shop.make(like, |item| {
            item.stats[stat::DIFFICULTY] = 0;
            if matches!(item.flags & 0xff, 2..=4 | 8..=10) {
                item.flags |= PRIMARY;
            }
            item.triggers = [ON_PICK_UP, ON_DROP]
                .map(|event| Trigger {
                    interval: event,
                    operations: note_thing(line, event, number),
                })
                .into();
            change(item);
        })
    }

    fn action(&self, name: &str) -> Option<i64> {
        let mut all = self.shop.module.actions.iter();
        all.position(|a| a.name == name).map(|n| n as i64)
    }

    /// Whether somebody kicks if a script asks for the animation.
    fn asked_kicks(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let who = self.troop(&person(&[rack.base, rack.clothes]))?;
        let naked = self.troop(&person(&[rack.clothes]))?;
        let (agent, other) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut number = 0;
        for name in [
            "prepare_kick_0",
            "prepare_kick_1",
            "prepare_kick_2",
            "prepare_kick_3",
            "kick_right_leg",
            "kick_left_leg",
        ] {
            let action = self.action(name)?;
            for far in [60, 90, 120] {
                let kind = self.kind(format!("script asks for {name} at {far} cm"));
                let [x, y] = [4000 + number % 9 * 700, 4000 + number / 9 * 900];
                number += 1;
                gather.extend(self.enter(agent, who, kind, 0, [x, y, 0]));
                gather.extend(self.enter(other, naked, kind, 1, [x, y + far, 180]));
                gather.extend(code![
                    agent_ai_set_aggressiveness(agent, 0);
                    agent_ai_set_aggressiveness(other, 0);
                    agent_set_slot(agent, slot::PARTNER, other);
                    agent_set_slot(other, slot::PARTNER, agent);
                    agent_set_slot(agent, more::ACTS, action);
                    agent_set_slot(agent, more::WATCHED, 1);
                    agent_set_slot(other, more::WATCHED, 2);
                ]);
            }
        }
        let (acts, now, partner) = (local(2), local(3), local(1));
        let ask = code![
            store_mission_timer_a_msec(now);
            try_for_agents(agent);
            agent_get_slot(acts, agent, more::ACTS);
            gt(acts, 0);
            agent_get_slot(partner, agent, slot::PARTNER);
            agent_set_slot(agent, slot::RELEASED, now);
            agent_set_slot(partner, slot::RELEASED, now);
            agent_set_animation(agent, acts, 0);
            try_end();
        ];
        self.missions.push(Mission {
            id: "asked_kicks",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 16,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (3.0, ALWAYS, ask),
                (0.0, ALWAYS, watch_moves(line)),
                (ON_HIT, ALWAYS, note_kick(line)),
            ],
        });
        Some(())
    }

    /// Two crowds that fight, to see whether anybody kicks.
    fn crowd(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let first = self.action("prepare_kick_0")?;
        let last = self.action("kick_left_leg")?;
        let (first, last) = (first.min(last), first.max(last));
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let sword = person(&[rack.base, rack.clothes]);
        let groups = [
            ("a sword", sword.clone()),
            (
                "a sword and a shield",
                sword.clone().with(flag::SHIELD, rack.shield),
            ),
            ("both hands", person(&[rack.two_handed_both, rack.clothes])),
            (
                "skills 10 and a shield",
                sword
                    .with(flag::SHIELD, rack.shield)
                    .strong(30)
                    .agile(30)
                    .level(40)
                    .trained(300)
                    .skilled("skl_athletics", 10),
            ),
        ];
        for (row, (name, who)) in (0_i64..).zip(groups) {
            let troop = self.troop(&who)?;
            for team in 0..2 {
                let kind = self.kind(format!("fights with {name}, team {team}"));
                for number in 0..10 {
                    let x = 5000 + row * 2500 + number * 120;
                    let place = [x, 5000 + team * 700, team * 180];
                    gather.extend(self.enter(agent, troop, kind, team, place));
                }
            }
        }
        let (now, body, old, kind) = (local(1), local(2), local(3), local(4));
        let (other, far, best, near, guard) = (local(5), local(6), local(7), local(8), local(9));
        let mut watch = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a_msec(now);
            try_for_agents(agent);
            agent_is_human(agent);
            agent_get_slot(kind, agent, slot::KIND);
            gt(kind, 0);
            agent_get_animation(body, agent, 0);
            agent_get_slot(old, agent, more::BODY);
            agent_set_slot(agent, more::BODY, body);
            is_between(body, first, last + 1);
        ];
        watch.push(not(operation(op::eq, &[body, old])));
        watch.extend(code![
            assign(best, 9999);
            assign(near, -1);
            agent_get_position(1, agent);
            try_for_agents(other);
            agent_is_human(other);
            agent_slot_ge(other, slot::KIND, 1);
            agent_get_position(2, other);
            get_distance_between_positions(far, 1, 2);
            is_between(far, 1, best);
            assign(best, far);
            assign(near, other);
            try_end();
            assign(guard, -1);
            try_begin();
            ge(near, 0);
            agent_get_defend_action(guard, near);
            try_end();
            agent_set_slot(agent, slot::RELEASED, now);
        ]);
        watch.extend(say(line, tells::MOVES, &[kind, 0, body, guard, now, best]));
        watch.extend(code![try_end();]);
        let heal = code![
            try_for_agents(agent);
            agent_is_human(agent);
            agent_slot_ge(agent, slot::KIND, 1);
            agent_set_hit_points(agent, 100, 0);
            agent_refill_wielded_shield_hit_points(agent);
            try_end();
        ];
        self.missions.push(Mission {
            id: "crowd",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 60,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.5, ALWAYS, heal),
                (0.0, ALWAYS, watch),
                (ON_HIT, ALWAYS, note_kick(line)),
            ],
        });
        Some(())
    }

    /// How soon somebody blocks after a blow, and whether a block breaks off a
    /// blow that is still held.
    fn late_blocks(&mut self, rack: &Rack) -> Option<()> {
        const RELEASE: i64 = 700;
        const ROUND: i64 = 4000;
        let line = self.line;
        let mut blade = |kind: i64, more: i64| {
            self.shop.make(SWORD, |item| {
                item.flags = kind | PRIMARY | more;
                item.weight = 2.0;
                item.stats = [0; 11];
                item.stats[stat::SPEED] = 100;
                item.stats[stat::LENGTH] = 100;
                item.stats[stat::THRUST] = 100;
                item.stats[stat::SWING] = 100;
            })
        };
        let weapons = [
            ("one hand", blade(ONE_HANDED, 0)?),
            ("one hand, unbalanced", blade(ONE_HANDED, UNBALANCED)?),
            ("both hands", blade(TWO_HANDED, BOTH_HANDS)?),
            (
                "both hands, unbalanced",
                blade(TWO_HANDED, BOTH_HANDS | UNBALANCED)?,
            ),
        ];
        let mut pairs = Vec::new();
        let mut delays = Vec::new();
        for (name, weapon) in weapons {
            for (what, far) in [("hits", 110), ("in the air", 900)] {
                // Less than 0 is before the order to let go, which never comes.
                // From 5000 on the blow is to be broken off without a block.
                for delay in [100, 200, 250, 300, 350, 400, 4800, 5100, 5200] {
                    if far < 900 && delay > 200 {
                        continue;
                    }
                    pairs.push(Pair {
                        name: format!("blocks {delay} ms after a blow, {name}, {what}"),
                        striker: person(&[weapon, rack.clothes]),
                        victim: person(&[rack.clothes]),
                        ahead: [0, far],
                        victim_turned: 180,
                        way: RIGHT,
                        hold: RELEASE,
                    });
                    delays.push((weapon, delay));
                }
            }
        }
        let mut gather = self.duels(&pairs)?;
        let agent = local(0);
        // Kinds and pairs have the same order.
        let kinds = self.kinds.len() as i64 - pairs.len() as i64 + 1;
        for (kind, (weapon, delay)) in (kinds..).zip(delays) {
            gather.extend(code![
                try_for_agents(agent);
                agent_slot_eq(agent, slot::KIND, kind);
                agent_slot_ge(agent, slot::WAY, 1);
                agent_set_slot(agent, slot::WAY, 0);
                agent_set_slot(agent, more::DELAY, delay + 1000);
                agent_set_slot(agent, slot::ARMED, weapon);
                agent_ai_set_aggressiveness(agent, 0);
                try_end();
            ]);
        }
        let (now, delay, partner, attack, defend) =
            (local(1), local(2), local(3), local(4), local(5));
        let (old, off, upper, kind, phase) = (local(6), local(7), local(8), local(9), local(10));
        let mut order = code![
            store_mission_timer_a_msec(now);
            ge(now, 2000);
            store_mod(phase, now, ROUND);
            val_sub(phase, RELEASE);
            try_for_agents(agent);
            agent_get_slot(delay, agent, more::DELAY);
            gt(delay, 0);
            val_sub(delay, 1000);
            agent_get_slot(partner, agent, slot::PARTNER);
            agent_set_look_target_agent(agent, partner);
            try_begin();
            ge(phase, 2600);
            agent_set_attack_action(agent, NO_BLOW, 0);
            else_try();
            ge(delay, 4000);
            store_sub(upper, delay, 5000);
            ge(phase, upper);
            agent_set_attack_action(agent, NO_BLOW, 0);
            else_try();
            ge(phase, delay);
            agent_set_defend_action(agent, 3, 300);
            else_try();
            ge(phase, 0);
            agent_set_attack_action(agent, RIGHT, 0);
            else_try();
            agent_set_attack_action(agent, RIGHT, 1);
            try_end();
            agent_get_attack_action(attack, agent);
            agent_get_defend_action(defend, agent);
            agent_get_animation(upper, agent, 1);
            assign(off, 0);
        ];
        for (slot, value) in [
            (more::ATTACKS, attack),
            (more::DEFENDS, defend),
            (more::UPPER, upper),
        ] {
            order.extend(code![
                agent_get_slot(old, agent, slot);
                val_sub(old, value);
                val_mul(old, old);
                val_add(off, old);
                agent_set_slot(agent, slot, value);
            ]);
        }
        order.extend(code![gt(off, 0); agent_get_slot(kind, agent, slot::KIND);]);
        let values = [kind, phase, attack, defend, upper];
        order.extend(say(line, tells::GUARDS, &values));
        order.extend(code![try_end();]);
        self.missions.push(Mission {
            id: "late_blocks",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 34,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// Missiles that go into the ground, to see what scripts count of them.
    fn missiles(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        let mut things = Vec::new();
        let (bow, arrows) = ("itm_war_bow", "itm_arrows");
        let (crossbow, bolts, spears) = ("itm_crossbow", "itm_bolts", "itm_javelin");
        for (number, (name, weapon, feed)) in (0..).zip([
            ("arrows shot into the ground", bow, Some(arrows)),
            ("bolts shot into the ground", crossbow, Some(bolts)),
            ("javelins thrown into the ground", spears, None),
        ]) {
            let kind = self.kind(name);
            let [x, y] = [4000 + number * 350, 4000];
            let weapon = self.thing(weapon, |_| {})?;
            let feed = match feed {
                Some(feed) => self.thing(feed, |_| {})?,
                None => weapon,
            };
            things.push(Left {
                kind,
                item: feed,
                place: [x, y],
            });
            let shooter = person(&[weapon, rack.clothes]).with(flag::RANGED, feed);
            let troop = self.troop(&shooter)?;
            gather.extend(self.enter(agent, troop, kind, 0, [x, y, 0]));
            gather.extend(code![
                agent_ai_set_aggressiveness(agent, 0);
                agent_set_slot(agent, slot::ARMED, weapon);
                agent_set_slot(agent, more::WRITES, 1);
                agent_set_slot(agent, more::ACTS, 3);
            ]);
        }
        let now = local(3);
        // The shooters look at the ground a few steps ahead.
        let shoot = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a_msec(now);
            is_between(now, 2000, 14_500);
            val_mod(now, 2500);
            try_for_agents(agent);
            agent_slot_eq(agent, more::ACTS, 3);
            agent_get_position(1, agent);
            position_move_y(1, 500);
            position_set_z_to_ground_level(1);
            agent_set_look_target_position(agent, 1);
            try_begin();
            ge(now, 1900);
            agent_set_attack_action(agent, THRUST, 0);
            else_try();
            agent_set_attack_action(agent, THRUST, 1);
            try_end();
            try_end();
        ];
        self.missions.push(Mission {
            id: "missiles",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 20,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.0, ALWAYS, watch_belongings(line)),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, shoot),
                (2.0, ALWAYS, note_ground(line, &things)),
            ],
        });
        Some(())
    }
    /// People who lack something, with that thing on the ground near them.
    fn finders(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let (agent, other) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let shield = "itm_tab_shield_round_a";
        // What they have, what lies there, how far ahead, and whether a friend
        // has left it.
        type Case<'a> = (&'a str, &'a [&'a str], &'a [&'a str], i64, bool);
        let cases: [Case; 10] = [
            ("nothing, a sword", &[], &[SWORD], 100, false),
            ("nothing, a sword", &[], &[SWORD], 300, false),
            ("nothing, a sword", &[], &[SWORD], 700, false),
            ("a sword, a shield", &[SWORD], &[shield], 100, false),
            (
                "a bow, arrows",
                &["itm_war_bow"],
                &["itm_arrows"],
                100,
                false,
            ),
            ("nothing, javelins", &[], &["itm_javelin"], 100, false),
            (
                "a sword, a great sword",
                &[SWORD],
                &["itm_great_sword"],
                100,
                false,
            ),
            (
                "nothing, a friend dies with a sword and a shield",
                &[],
                &[SWORD, shield],
                100,
                true,
            ),
            (
                "nothing, a friend dies with a sword and a shield",
                &[],
                &[SWORD, shield],
                300,
                true,
            ),
            (
                "a sword, a friend dies with a sword and a shield",
                &[SWORD],
                &[SWORD, shield],
                100,
                true,
            ),
        ];
        let passive = self.troop(&person(&[rack.clothes]))?;
        let mut number = 0;
        for enemy in [600, 2500] {
            for (name, has, lies, ahead, dies) in cases {
                let kind = self.kind(format!(
                    "has {name} {ahead} cm ahead, an enemy at {enemy} cm"
                ));
                let [x, y] = [2500 + number % 10 * 1900, 3000 + number / 10 * 6000];
                number += 1;
                let mut own = Vec::new();
                for like in has {
                    own.push(self.thing(like, |_| {})?);
                }
                own.push(rack.clothes);
                let troop = self.troop(&person(&own))?;
                gather.extend(self.enter(agent, troop, kind, 0, [x, y, 0]));
                gather.extend(code![agent_set_slot(agent, more::WRITES, 1);]);
                let mut found = Vec::new();
                for like in lies {
                    found.push(self.thing(like, |_| {})?);
                }
                if dies {
                    let mut friend = person(&found);
                    friend.items.push(rack.clothes);
                    friend.flags |= flag::SHIELD;
                    let friend = self.troop(&friend)?;
                    gather.extend(self.enter(other, friend, kind, 0, [x, y + ahead, 0]));
                    gather.extend(code![
                        agent_ai_set_aggressiveness(other, 0);
                        agent_set_wielded_item(other, found[0]);
                        agent_set_slot(other, more::ACTS, 1);
                    ]);
                } else {
                    gather.extend(at(1, [x, y + ahead], 0));
                    gather.extend(code![set_spawn_position(1); spawn_item(found[0], 0, 0);]);
                }
                gather.extend(self.enter(other, passive, kind, 1, [x, y + enemy, 180]));
                gather.extend(code![agent_ai_set_aggressiveness(other, 0);]);
            }
        }
        let sword = tagged(ITEM, rack.base as usize);
        let now = local(2);
        let kill = code![
            store_mission_timer_a_msec(now);
            ge(now, 2000);
            try_for_agents(agent);
            agent_slot_eq(agent, more::ACTS, 1);
            agent_set_slot(agent, more::ACTS, 0);
            agent_set_hit_points(agent, 1, 0);
            agent_deliver_damage_to_agent(agent, agent, 30_000, sword);
            try_end();
        ];
        self.missions.push(Mission {
            id: "finders",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 30,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.0, ALWAYS, kill),
                (0.0, ALWAYS, watch_belongings(line)),
                (5.0, ALWAYS, list_remains(line, [0, 0])),
            ],
        });
        Some(())
    }

    /// Soldiers with javelins that are spears in the hand, and enemies at
    /// growing distances.
    fn second_forms(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let spears = self.two_forms(5)?;
        let some = self.two_forms(2)?;
        let few = self.two_forms(1)?;
        let (agent, other) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let passive = self.troop(&person(&[rack.clothes]))?;
        let mut number = 0;
        for (name, [thrown, _]) in [
            ("five javelins", spears),
            ("two javelins", some),
            ("one javelin", few),
        ] {
            let who = person(&[rack.clothes]).with(flag::RANGED, thrown);
            let troop = self.troop(&who)?;
            for far in [200, 400, 800, 1200].repeat(3) {
                let kind = self.kind(format!("{name}, an enemy at {far} cm"));
                let [x, y] = [2500 + number % 12 * 1700, 3000 + number / 12 * 5000];
                number += 1;
                gather.extend(self.enter(agent, troop, kind, 0, [x, y, 0]));
                gather.extend(code![
                    agent_set_slot(agent, more::WRITES, 1);
                    agent_set_slot(agent, more::WATCHED, 1);
                ]);
                gather.extend(self.enter(other, passive, kind, 1, [x, y + far, 180]));
                gather.extend(code![
                    agent_ai_set_aggressiveness(other, 0);
                    agent_set_slot(agent, slot::PARTNER, other);
                ]);
            }
        }
        // Whether a script can choose the other form.
        for (name, asked) in [("the spear", spears[1]), ("the javelin", spears[0])] {
            let kind = self.kind(format!("a script puts {name} into the hand"));
            let [x, y] = [2500 + number % 12 * 1700, 3000 + number / 12 * 5000];
            number += 1;
            let troop = self.troop(&person(&[spears[0], rack.clothes]))?;
            gather.extend(self.enter(agent, troop, kind, 2, [x, y, 0]));
            gather.extend(code![
                agent_ai_set_aggressiveness(agent, 0);
                agent_set_slot(agent, more::WRITES, 1);
                agent_set_slot(agent, slot::GUARD, asked);
            ]);
        }
        let (now, kind, partner, far) = (local(1), local(2), local(3), local(4));
        let (held, shots) = (local(5), local(6));
        let mut watch = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a_msec(now);
            try_for_agents(agent);
            agent_slot_eq(agent, more::WATCHED, 1);
            agent_get_slot(kind, agent, slot::KIND);
            agent_get_slot(partner, agent, slot::PARTNER);
            agent_set_hit_points(partner, 100, 0);
            agent_get_position(1, agent);
            agent_get_position(2, partner);
            get_distance_between_positions(far, 1, 2);
            agent_get_wielded_item(held, agent, 0);
            agent_get_ammo(shots, agent, 0);
        ];
        watch.extend(say(line, tells::RANGE, &[kind, now, far, held, shots]));
        watch.extend(code![try_end();]);
        let choose = code![
            try_for_agents(agent);
            agent_get_slot(held, agent, slot::GUARD);
            gt(held, 0);
            agent_set_wielded_item(agent, held);
            try_end();
        ];
        self.missions.push(Mission {
            id: "second_forms",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 35,
            triggers: vec![
                (0.5, ONCE, gather),
                (3.0, ONCE, choose),
                (0.5, ALWAYS, watch),
                (0.0, ALWAYS, watch_belongings(line)),
            ],
        });
        Some(())
    }

    /// A javelin and right after it the spear that it is in the hand.
    fn two_forms(&mut self, number: i64) -> Option<[i64; 2]> {
        let thrown = self.thing("itm_javelin", |item| {
            item.flags |= NEXT_IS_MELEE;
            item.stats[stat::NUMBER] = number;
        })?;
        let spear = self.thing("itm_javelin_melee", |_| {})?;
        Some([thrown, spear])
    }

    /// Puts the player somewhere, with everything in hand.
    fn begin_player(&self, kind: i64, place: [i64; 2], held: &[i64]) -> Block {
        let player = local(20);
        let mut out = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        out.extend(at(1, place, 0));
        out.extend(code![
            get_player_agent_no(player);
            agent_set_position(player, 1);
            agent_set_team(player, 0);
            agent_set_slot(player, slot::KIND, kind);
            agent_set_slot(player, more::WRITES, 1);
            agent_set_max_hit_points(player, 20_000, 1);
            agent_set_hit_points(player, 100, 0);
        ]);
        for &item in held {
            out.extend(code![agent_set_wielded_item(player, item);]);
        }
        out
    }

    /// The player kicks somebody who stands elsewhere every time. A step is
    /// distance, angle to the left, and what the victim does: 0 nothing, 1
    /// blocks with a sword, 2 with a shield, 3 holds a blow ready.
    fn kicks(
        &mut self,
        name: &str,
        striker: Person,
        armor: i64,
        steps: &[[i64; 3]],
        seconds: i64,
    ) -> Option<()> {
        let line = self.line;
        let kick = [
            self.action("prepare_kick_0")?,
            self.action("prepare_kick_3")?,
            self.action("kick_right_leg")?,
            self.action("kick_left_leg")?,
        ];
        let (first, last) = (*kick.iter().min()?, *kick.iter().max()?);
        let weapon = striker.items[0];
        let bare = person(&[weapon, armor]);
        let shield = self.shop.make("itm_tab_shield_round_a", |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::HIT_POINTS] = 5000;
        })?;
        let covered = self.troop(&bare.clone().with(flag::SHIELD, shield))?;
        let bare = self.troop(&bare)?;
        let hero = self.player_troop(&striker)?;
        let kind = self.kind(format!("kick (E): {name}"));
        let agent = local(0);
        let [x, y] = [6000, 6000];
        let mut gather = self.begin_player(kind, [x, y], &[weapon]);
        for (number, troop) in [(1, bare), (2, covered)] {
            gather.extend(self.enter(agent, troop, kind, 1, [x, y + 3000 * number, 180]));
            gather.extend(code![
                agent_ai_set_aggressiveness(agent, 0);
                agent_set_slot(agent, more::VICTIM, number);
                agent_set_slot(agent, slot::KIND, 0);
                agent_set_wielded_item(agent, weapon);
            ]);
        }
        let (player, now, step, state) = (local(1), local(2), local(3), local(4));
        let (body, upper, far, angle, mode) = (local(5), local(6), local(7), local(8), local(9));
        let (since, victim, one, two, fast) =
            (local(10), local(11), local(12), local(13), local(14));
        // What this step asks for.
        let mut turn = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a_msec(now);
            ge(now, 1500);
            get_player_agent_no(player);
            agent_set_hit_points(player, 100, 0);
            agent_get_slot(step, player, more::STEP);
            agent_get_slot(state, player, slot::STATE);
            assign(far, 80);
            assign(angle, 0);
            assign(mode, 0);
            try_begin();
        ];
        for (index, [a, b, c]) in (0_i64..).zip(steps) {
            if index > 0 {
                turn.extend(code![else_try();]);
            }
            turn.extend(code![
                eq(step, index);
                assign(far, *a);
                assign(angle, *b);
                assign(mode, *c);
            ]);
        }
        turn.extend(code![
            try_end();
            agent_get_animation(body, player, 0);
            agent_get_animation(upper, player, 1);
            assign(victim, -1);
            try_for_agents(agent);
            agent_get_slot(one, agent, more::VICTIM);
            gt(one, 0);
            agent_set_hit_points(agent, 100, 0);
            agent_refill_wielded_shield_hit_points(agent);
            assign(two, 1);
            try_begin();
            eq(mode, 2);
            assign(two, 2);
            try_end();
            try_begin();
            eq(one, two);
            assign(victim, agent);
            try_begin();
            is_between(mode, 1, 3);
            assign(fast, 0);
            try_begin();
            eq(mode, 2);
            assign(fast, OVER);
            try_end();
            agent_set_defend_action(agent, fast, 300);
            else_try();
            eq(mode, 3);
            agent_set_attack_action(agent, RIGHT, 1);
            try_end();
            try_end();
            try_end();
            agent_get_position(1, player);
            position_rotate_z(1, angle);
            position_move_y(1, far);
            position_rotate_z(1, 180);
            position_set_z_to_ground_level(1);
            try_begin();
            // Waiting: the victim stays where it should be until a kick begins.
            eq(state, 0);
            agent_get_position(2, victim);
            get_distance_between_positions(one, 1, 2);
            try_begin();
            gt(one, 2);
            agent_set_no_dynamics(victim, 0);
            agent_set_position(victim, 1);
            try_end();
            agent_set_no_dynamics(victim, 1);
            is_between(body, first, last + 1);
            agent_set_slot(player, slot::STATE, 1);
            agent_set_slot(player, slot::RELEASED, now);
            else_try();
            eq(state, 1);
            agent_get_slot(since, player, slot::RELEASED);
            store_sub(since, now, since);
            try_begin();
            ge(since, LANDS - 30);
            agent_set_no_dynamics(victim, 0);
            try_end();
            ge(since, 1900);
            val_add(step, 1);
            agent_set_slot(player, more::STEP, step);
            agent_set_slot(player, slot::STATE, 0);
            // Both victims go away, and the next one comes.
            try_for_agents(agent);
            agent_slot_ge(agent, more::VICTIM, 1);
        ]);
        turn.extend(at(3, [x, y + 5000], 180));
        turn.extend(code![
            agent_set_position(agent, 3);
            try_end();
            try_end();
        ]);
        let mut watch = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a_msec(now);
            get_player_agent_no(player);
            agent_slot_eq(player, slot::STATE, 1);
            agent_get_slot(step, player, more::STEP);
            agent_get_slot(since, player, slot::RELEASED);
            store_sub(since, now, since);
            agent_get_animation(body, player, 0);
            agent_get_animation(upper, player, 1);
            agent_get_position(1, player);
            assign(far, 9999);
            assign(victim, -1);
            try_for_agents(agent);
            agent_slot_ge(agent, more::VICTIM, 1);
            agent_get_position(2, agent);
            get_distance_between_positions(one, 1, 2);
            gt(far, one);
            assign(far, one);
            assign(victim, agent);
            try_end();
            ge(victim, 0);
            agent_get_speed(3, victim);
            position_get_y(fast, 3);
            agent_get_animation(one, victim, 0);
            agent_get_animation(two, victim, 1);
        ];
        let values = [kind, step, since, far, fast, body, upper, one, two];
        watch.extend(say(line, tells::AFTER, &values));
        self.missions.push(Mission {
            id: "kicks",
            flags: 0,
            visitors: Vec::new(),
            player: Some(hero),
            seconds,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.0, ALWAYS, turn),
                (0.05, ALWAYS, watch),
                (ON_HIT, ALWAYS, note_kick(line)),
                (ON_HIT, ALWAYS, spare_player()),
            ],
        });
        Some(())
    }

    /// Something lies before the player, further away every time.
    fn reach_down(&mut self, rack: &Rack, places: &[[i64; 2]], pace: i64) -> Option<()> {
        let line = self.line;
        let hero = self.player_troop(&person(&[rack.clothes]))?;
        let kind = self.kind("picks up (F)");
        let mut gather = self.begin_player(kind, [3000, 3000], &[]);
        gather.extend(code![agent_set_slot(local(20), more::STEP, -1);]);
        let (now, player, step, old) = (local(0), local(1), local(2), local(3));
        let mut walk = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a_msec(now);
            ge(now, 2000);
            store_sub(step, now, 2000);
            val_div(step, pace);
            get_player_agent_no(player);
            agent_get_slot(old, player, more::STEP);
        ];
        walk.push(not(operation(op::eq, &[old, step])));
        walk.extend(code![agent_set_slot(player, more::STEP, step);]);
        let mut items = Vec::new();
        for _ in places {
            items.push(self.thing(SWORD, |_| {})?);
        }
        for item in &items {
            walk.extend(code![
                try_begin();
                agent_has_item_equipped(player, *item);
                agent_unequip_item(player, *item);
                try_end();
            ]);
        }
        walk.extend(code![try_begin();]);
        for (index, ([far, angle], item)) in (0_i64..).zip(places.iter().zip(&items)) {
            if index > 0 {
                walk.extend(code![else_try();]);
            }
            walk.extend(code![eq(step, index);]);
            walk.extend(code![
                agent_get_position(1, player);
                position_set_x(1, 3000 + index % 10 * 1500);
                position_set_y(1, 3000 + index / 10 * 1500);
                position_set_z_to_ground_level(1);
                agent_set_position(player, 1);
                position_rotate_z(1, *angle);
                position_move_y(1, *far);
                position_set_z_to_ground_level(1);
                set_spawn_position(1);
                spawn_item(*item, 0, 0);
            ]);
            let values = [kind, step, *angle, *far, *item, now];
            walk.extend(say(line, tells::OFFER, &values));
        }
        walk.extend(code![try_end();]);
        self.missions.push(Mission {
            id: "reach_down",
            flags: 0,
            visitors: Vec::new(),
            player: Some(hero),
            seconds: 2 + pace * places.len() as i64 / 1000,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.0, ALWAYS, walk),
                (0.0, ALWAYS, watch_belongings(line)),
            ],
        });
        Some(())
    }

    /// The player with these things, who drops them, picks up others or turns
    /// them round. `lies` is on the ground, 80 cm ahead.
    fn handles(
        &mut self,
        rack: &Rack,
        name: &str,
        has: &[i64],
        lies: &[i64],
        held: &[i64],
    ) -> Option<()> {
        let line = self.line;
        let mut who = person(has);
        who.items.push(rack.clothes);
        let hero = self.player_troop(&who)?;
        let kind = self.kind(name);
        let place = [6000, 6000];
        let mut gather = self.begin_player(kind, place, held);
        for &item in lies {
            gather.extend(at(1, [place[0], place[1] + 80], 0));
            gather.extend(code![set_spawn_position(1); spawn_item(item, 0, 0);]);
        }
        let things: Vec<Left> = [has, lies]
            .concat()
            .into_iter()
            .map(|item| Left { kind, item, place })
            .collect();
        let (player, kinds) = (local(1), local(2));
        let mut shots = code![get_player_agent_no(player); assign(kinds, kind);];
        let left: Vec<i64> = (10..14).map(local).collect();
        for (number, value) in (0..).zip(&left) {
            shots.extend(code![agent_get_ammo_for_slot(*value, player, number);]);
        }
        let mut values = vec![kinds, 0];
        values.extend(left);
        shots.extend(say(line, about::AMMUNITION, &values));
        self.missions.push(Mission {
            id: "handles",
            flags: 0,
            visitors: Vec::new(),
            player: Some(hero),
            seconds: 9,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.0, ALWAYS, watch_belongings(line)),
                (1.0, ALWAYS, note_ground(line, &things)),
                (1.0, ALWAYS, shots),
            ],
        });
        Some(())
    }

    fn soldier(&self, id: &str) -> Option<i64> {
        let mut all = self.shop.module.troops.iter();
        all.position(|t| t.id == id).map(|n| n as i64)
    }

    /// Usual soldiers and ours fall, in missions that differ in one thing, and a
    /// script lists all that lies there.
    fn fallen(&mut self, rack: &Rack) -> Option<()> {
        let looter = ("looter", self.soldier("trp_looter")?);
        let footman = ("footman", self.soldier("trp_swadian_footman")?);
        let warrior = ("warrior", self.soldier("trp_nord_warrior")?);
        let mut ours = |likes: &[&str]| {
            let mut items = Vec::new();
            for like in likes {
                items.push(self.thing(like, |_| {})?);
            }
            items.push(rack.clothes);
            let mut who = person(&items);
            who.flags |= flag::SHIELD | flag::RANGED;
            self.troop(&who)
        };
        let shield = "itm_tab_shield_round_a";
        let made = ("sword and shield", ours(&[SWORD, shield])?);
        let great = (
            "great sword, shield",
            ours(&["itm_sword_two_handed_a", shield])?,
        );
        let bow = (
            "bow, arrows, sword",
            ours(&["itm_war_bow", "itm_arrows", SWORD])?,
        );
        let spears = ("javelins, sword", ours(&["itm_javelin", SWORD])?);
        let all = [made, great, bow, spears, looter, looter, footman, warrior];
        let fall = USUAL_FALL;
        let falls = [
            fall,
            Fall {
                id: "fallen_early",
                after: 1000,
                ..fall
            },
            Fall {
                id: "fallen_visitors",
                invited: true,
                ..fall
            },
            Fall {
                id: "fallen_visitors_early",
                invited: true,
                after: 1000,
                ..fall
            },
            Fall {
                id: "fallen_alone",
                by_player: false,
                ..fall
            },
            Fall {
                id: "fallen_stunned",
                blunt: true,
                ..fall
            },
            Fall {
                id: "fallen_plain",
                flags: 0,
                ..fall
            },
            Fall {
                id: "fallen_long",
                seconds: 65,
                ..fall
            },
        ];
        for fall in falls {
            self.fall(rack, fall, &all)?;
        }
        Some(())
    }

    /// The player stands before somebody who falls, and from the tenth second
    /// on so close to one thing after another that a look straight down meets
    /// it.
    fn takes(&mut self, rack: &Rack) -> Option<()> {
        for (id, name, who) in [
            ("take_from_looter", "looter", "trp_looter"),
            ("take_from_footman", "footman", "trp_swadian_footman"),
        ] {
            let who = (name, self.soldier(who)?);
            let how = Fall {
                id,
                seconds: 22,
                ..USUAL_FALL
            };
            self.fall(rack, how, &[who])?;
        }
        Some(())
    }

    /// These troops fall in one mission.
    fn fall(&mut self, rack: &Rack, how: Fall, all: &[(&str, i64)]) -> Option<()> {
        const APART: i64 = 300;
        const PLACE: [i64; 2] = [6000, 6000];
        let line = self.line;
        let alone = all.len() == 1;
        let team = i64::from(how.by_player);
        let agent = local(0);
        let (now, player, held, entry) = (local(2), local(4), local(5), local(6));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut visitors = Vec::new();
        for (number, &(name, troop)) in (0_i64..).zip(all) {
            let kind = self.kind(format!("{}: {name}", how.id));
            let [x, y] = [PLACE[0] + number * APART, PLACE[1]];
            if how.invited {
                visitors.push(Visitor {
                    troop,
                    alter: 0,
                    dna: None,
                });
                gather.extend(at(1, [x, y], 180));
                gather.extend(code![
                    try_for_agents(agent);
                    agent_get_entry_no(entry, agent);
                    eq(entry, number + 1);
                    agent_set_position(agent, 1);
                    agent_set_team(agent, team);
                    agent_set_slot(agent, slot::KIND, kind);
                ]);
            } else {
                gather.extend(self.enter(agent, troop, kind, team, [x, y, 180]));
            }
            gather.extend(code![
                agent_ai_set_aggressiveness(agent, 0);
                agent_set_slot(agent, more::ACTS, 1);
                agent_set_slot(agent, more::WRITES, 1);
                agent_get_item_slot(held, agent, 0);
                agent_set_wielded_item(agent, held);
                agent_set_no_dynamics(agent, 1);
            ]);
            if how.invited {
                gather.extend(code![try_end();]);
            }
        }
        let blunt = self.shop.make(SWORD, |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::SWING] = 100 | 2 << 8;
            item.stats[stat::THRUST] = 100 | 2 << 8;
        })?;
        let weapon = if how.blunt { blunt } else { rack.base };
        let weapon = tagged(ITEM, weapon as usize);
        let striker = if how.by_player { player } else { agent };
        // The clock is asked, because a trigger with an interval begins at
        // random.
        let kill = code![
            store_mission_timer_a_msec(now);
            ge(now, how.after);
            get_player_agent_no(player);
            try_for_agents(agent);
            agent_slot_eq(agent, more::ACTS, 1);
            agent_set_slot(agent, more::ACTS, 0);
            agent_set_no_dynamics(agent, 0);
            agent_set_hit_points(agent, 1, 1);
            agent_deliver_damage_to_agent(striker, agent, 30_000, weapon);
            try_end();
        ];
        let (dead, wounded, kind, right, left) = (local(0), local(1), local(3), local(5), local(6));
        let mut falls = code![
            store_trigger_param(dead, 1);
            store_trigger_param(wounded, 3);
            store_mission_timer_a_msec(now);
            agent_get_slot(kind, dead, slot::KIND);
            agent_get_wielded_item(right, dead, 0);
            agent_get_wielded_item(left, dead, 1);
        ];
        falls.extend(say(line, tells::FALLS, &[kind, now, wounded, right, left]));
        let mut triggers = vec![
            (0.3, ONCE, gather),
            (0.0, ALWAYS, kill),
            (0.0, ALWAYS, watch_belongings(line)),
            (ON_FALL, ALWAYS, falls),
            (1.0, ALWAYS, list_remains(line, PLACE)),
        ];
        if alone {
            let mut stand = code![set_fixed_point_multiplier(100); get_player_agent_no(player);];
            stand.extend(at(1, [PLACE[0], PLACE[1] - 130], 0));
            stand.extend(code![
                agent_set_team(player, 0);
                agent_set_position(player, 1);
            ]);
            triggers.push((0.4, ONCE, stand));
            let (step, one, old) = (local(7), local(1), local(8));
            let mut next = code![
                set_fixed_point_multiplier(100);
                store_mission_timer_a_msec(now);
                ge(now, 10_000);
                store_sub(step, now, 10_000);
                val_div(step, 6000);
                val_add(step, 1);
                get_player_agent_no(player);
                agent_get_slot(old, player, more::STEP);
            ];
            next.push(not(operation(op::eq, &[old, step])));
            next.extend(code![
                agent_set_slot(player, more::STEP, step);
                try_for_prop_instances(one, -1, LEFT_BY_THE_DEAD);
                val_sub(step, 1);
                eq(step, 0);
                prop_instance_get_position(5, one);
                position_get_x(held, 5);
                position_get_y(entry, 5);
                init_position(1);
                position_set_x(1, held);
                val_sub(entry, 30);
                position_set_y(1, entry);
                position_set_z_to_ground_level(1);
                agent_set_position(player, 1);
                try_end();
            ]);
            triggers.push((0.0, ALWAYS, next));
        } else {
            let mut film = code![set_fixed_point_multiplier(100);];
            film.extend(at(1, [PLACE[0] + APART * 7 / 2, PLACE[1] - 900], 0));
            film.extend(code![
                position_set_z_to_ground_level(1);
                position_move_z(1, 800);
                position_rotate_x(1, -40);
                mission_cam_set_mode(1, 0, 0);
                mission_cam_set_position(1);
                mission_cam_set_aperture(75);
            ]);
            triggers.push((0.2, ALWAYS, film));
        }
        self.missions.push(Mission {
            id: how.id,
            flags: how.flags,
            visitors,
            player: None,
            seconds: how.seconds,
            triggers,
        });
        Some(())
    }
    /// Everything that needs nobody at the keys.
    pub(super) fn hands(&mut self, rack: &Rack) -> Option<()> {
        self.asked_kicks(rack)?;
        self.crowd(rack)?;
        self.finders(rack)?;
        self.late_blocks(rack)?;
        self.second_forms(rack)?;
        self.missiles(rack)?;
        self.fallen(rack)
    }

    /// Everything that the player has to do: look at the ground and pick up (F),
    /// drop (G), turn a weapon round (X), take from the dead (F), kick (E).
    pub(super) fn keys(&mut self, rack: &Rack) -> Option<()> {
        let far = [100, 150, 200, 250, 300, 350, 400, 500];
        self.reach_down(rack, &far.map(|far| [far, 0]), 6000)?;
        self.belongings(rack)?;
        self.takes(rack)?;
        self.every_kick(rack)
    }

    /// What goes into the hands and out of them.
    fn belongings(&mut self, rack: &Rack) -> Option<()> {
        let mut new = |like: &str| self.thing(like, |_| {});
        let swords = [
            new(SWORD)?,
            new(SWORD)?,
            new(SWORD)?,
            new(SWORD)?,
            new(SWORD)?,
        ];
        let shields = [
            new("itm_tab_shield_round_a")?,
            new("itm_tab_shield_round_a")?,
        ];
        let bow = [new("itm_war_bow")?, new("itm_arrows")?, new("itm_arrows")?];
        let crossbow = [new("itm_crossbow")?, new("itm_bolts")?];
        let spears = [new("itm_javelin")?, new("itm_javelin")?];
        let great = new("itm_sword_two_handed_a")?;
        let own = &swords[..4];
        let next = &swords[4..];
        self.handles(rack, "picks up (F) with four swords", own, next, &own[1..2])?;
        let armed = [swords[0], shields[0]];
        let other = &shields[1..];
        self.handles(rack, "picks up (F) a second shield", &armed, other, &armed)?;
        self.handles(rack, "picks up (F) arrows", &bow[..2], &bow[2..], &bow[..1])?;

        self.handles(rack, "drops (G) sword and shield", &armed, &[], &armed)?;
        let name = "drops (G) a bow with two quivers";
        self.handles(rack, name, &bow, &[], &bow[..1])?;
        let two = [crossbow[0], crossbow[1], swords[0]];
        self.handles(rack, "drops (G) a crossbow", &two, &[], &two[..1])?;
        self.handles(rack, "drops (G) javelins", &spears, &[], &spears[..1])?;
        let two = [great, bow[0], bow[1]];
        self.handles(rack, "drops (G) a great sword", &two, &[], &two[..1])?;
        let both = self.two_forms(5)?;
        let has = [both[0], shields[0]];
        self.handles(rack, "turns (X) javelins", &has, &[], &has)?;
        let any = self.thing("itm_sword_two_handed_a", |item| item.flags &= !BOTH_HANDS)?;
        let has = [any, shields[0]];
        let name = "turns (X) a sword for one or two hands";
        self.handles(rack, name, &has, &[], &has)
    }

    /// Kicks (E) at every distance, angle and guard, and of others.
    fn every_kick(&mut self, rack: &Rack) -> Option<()> {
        let base = || person(&[rack.base, rack.clothes]);
        let mut steps: Vec<[i64; 3]> = Vec::new();
        for far in [40, 50, 60, 70, 80, 85, 90, 95, 100, 105, 110, 120, 130] {
            steps.push([far, 0, 0]);
        }
        for angle in [15, 30, 45, 60, 90] {
            steps.extend([[70, angle, 0], [70, -angle, 0]]);
        }
        for mode in 1..=3 {
            steps.extend([[70, 0, mode]; 2]);
        }
        let clothes = rack.clothes;
        self.kicks(
            "every distance, angle and guard",
            base(),
            clothes,
            &steps,
            80,
        )?;
        let near = [[70, 0, 0]; 4];
        for strength in [3, 20, 30, 40] {
            let who = base().strong(strength);
            self.kicks(&format!("strength {strength}"), who, clothes, &near, 11)?;
        }
        let expert = base().skilled("skl_power_strike", 10).trained(450);
        self.kicks(
            "power strike 10, proficiency 450",
            expert,
            clothes,
            &near,
            11,
        )?;
        for armor in [5, 10, 20] {
            let wears = self.shop.make("itm_leather_jerkin", |item| {
                item.stats = [0; 11];
                item.stats[stat::HEAD] = armor;
                item.stats[stat::BODY] = armor;
                item.stats[stat::LEGS] = armor;
                item.weight = 0.0;
            })?;
            let who = base().strong(40);
            let name = format!("strength 40, victim with armor of {armor}");
            self.kicks(&name, who, wears, &near, 11)?;
        }
        Some(())
    }
}

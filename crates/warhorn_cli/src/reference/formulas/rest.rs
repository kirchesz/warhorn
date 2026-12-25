//! What the runs before this one left open: how far riders turn with blows,
//! blocks and lances, what crushes a block on horseback and at a run, what a
//! script about hits is told and which answer counts, and a few things that have
//! to be seen.
use warhorn_formats::text::SceneProp;

use super::events::{
    ANGLE, BAR, BLOCKS, BREAKS, CRUSHES, FAR, LARGE_BAG, ON_PROP_END, ON_PROP_HIT, hold_blocks,
    hold_horses, note_prop,
};
use super::looks::{ABDOMEN, Way, X, Y, Z, rad};
use super::riders::{
    BETWEEN_ROWS, BOTTOM, FIRST, FIRST_ROW, GAP, NO_LIMIT, PEOPLE, drive, note_ride, order_riders,
    speed_of, strike_when_ready,
};
use super::*;

/// Slots of agents, after those of the other experiments.
mod more {
    /// 1 holds a weapon ready, 2 strikes, 3 blocks, 4 only looks.
    pub const MODE: i64 = 40;
    /// The direction of the blow or block.
    pub const HOW: i64 = 41;
    /// The strike that was written down last.
    pub const TOLD: i64 = 42;
    /// What the two triggers about hits answer, plus one.
    pub const ANSWERS: [i64; 2] = [43, 44];
    pub const HEALTH: i64 = 45;
    /// The horse of this rider dies at a gallop.
    pub const FALLS: i64 = 46;
    /// The bone of the item that is looked at.
    pub const BONE: i64 = 47;
}

const LEFT: i64 = 2;
const CHEST: i64 = 8;
const LEFT_ITEM: i64 = 14;
const RIGHT_ITEM: i64 = 19;
const RIGHT_THIGH: i64 = 4;
const COUCHES: i64 = 0x8000_0000;
/// What register 0 holds while no trigger has put an item there.
const NO_ITEM: i64 = -5;

/// The four ways to carry something that no item of Native uses.
const WAYS: [(&str, Way); 4] = [
    (
        "itm_flintlock_pistol",
        Way {
            number: 0x0a,
            bone: ABDOMEN,
            offset: [-7, 25, 15],
            turns: &[Y(9.0), Z(rad(-1.5)), Y(rad(-0.05))],
            shift: None,
        },
    ),
    (
        "itm_arrows",
        Way {
            number: 0x05,
            bone: ABDOMEN,
            offset: [-21, 15, 0],
            turns: &[Y(82.8), Z(rad(-2.5)), Y(rad(-0.2))],
            shift: None,
        },
    ),
    (
        "itm_tab_shield_small_round_a",
        Way {
            number: 0x14,
            bone: ABDOMEN,
            offset: [18, -10, -10],
            turns: &[Y(126.0), X(0.0)],
            shift: None,
        },
    ),
    (
        "itm_flintlock_pistol",
        Way {
            number: 0x09,
            bone: RIGHT_THIGH,
            offset: [-10, 0, 5],
            turns: &[Y(-90.0), Z(54.0), Y(rad(-0.1))],
            shift: None,
        },
    ),
];

/// Lets somebody on a horse look this many degrees to the left of its head.
fn aim(agent: i64, angle: i64) -> Block {
    let horse = local(30);
    code![
        agent_get_horse(horse, agent);
        try_begin();
        ge(horse, 0);
        agent_get_position(2, horse);
        position_rotate_z(2, angle);
        position_move_y(2, 1000);
        position_move_z(2, 150);
        agent_set_look_target_position(agent, 2);
        try_end();
    ]
}

/// Where the axes of a bone point, seen from above and from the horse.
fn note_pose(text: i64, [agent, kind, bone, angle, state]: [i64; 5]) -> Block {
    let horse = local(30);
    let places: Vec<i64> = (31..39).map(local).collect();
    let mut out = code![
        agent_get_horse(horse, agent);
        try_begin();
        ge(horse, 0);
        agent_get_position(2, horse);
        agent_get_bone_position(5, agent, bone, 1);
    ];
    let axes = [
        None,
        Some(op::position_move_x),
        Some(op::position_move_y),
        Some(op::position_move_z),
    ];
    for (axis, place) in axes.into_iter().zip(places.chunks(2)) {
        out.extend(code![copy_position(6, 5);]);
        if let Some(axis) = axis {
            out.push(operation(axis, &[6, 100]));
        }
        out.extend(code![
            position_transform_position_to_local(4, 2, 6);
            position_get_x(place[0], 4);
            position_get_y(place[1], 4);
        ]);
    }
    let (what, limb) = (local(39), bone);
    out.extend(code![store_mul(what, kind, 100); val_add(what, limb);]);
    let mut values = vec![what, angle, state];
    values.extend(places);
    out.extend(say(text, about::POSE, &values));
    out.extend(code![try_end();]);
    out
}

/// The angle goes from the back over the left to the back again, and then the
/// same way home. Everybody holds, strikes or blocks meanwhile.
fn turn_round(text: i64) -> Block {
    const START: i64 = 3000;
    const PACE: i64 = 600;
    let (agent, now, mode, how, angle) = (local(0), local(1), local(2), local(3), local(4));
    let (old, action, kind, bone, since) = (local(5), local(6), local(7), local(8), local(9));
    let chest = CHEST;
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        ge(now, START);
        store_sub(angle, now, START);
        val_div(angle, PACE);
        val_mul(angle, 5);
        try_begin();
        gt(angle, 360);
        val_sub(angle, 720);
        val_mul(angle, -1);
        try_end();
        val_sub(angle, 180);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(mode, agent, more::MODE);
        gt(mode, 0);
        agent_get_slot(how, agent, more::HOW);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_slot(bone, agent, more::BONE);
        agent_get_slot(old, agent, ANGLE);
        agent_get_attack_action(action, agent);
        try_begin();
        eq(mode, 2);
        agent_get_slot(since, agent, slot::RELEASED);
        eq(action, 2);
    ];
    // Once in every strike, in the middle of it.
    out.push(not(operation(
        op::agent_slot_eq,
        &[agent, more::TOLD, since],
    )));
    out.extend(code![
        store_sub(old, now, since);
        ge(old, 250);
        agent_set_slot(agent, more::TOLD, since);
    ]);
    out.extend(note_pose(text, [agent, kind, chest, angle, action]));
    out.extend(note_pose(text, [agent, kind, bone, angle, action]));
    out.extend(code![else_try();]);
    out.push(not(operation(op::eq, &[mode, 2])));
    out.push(not(operation(op::eq, &[old, angle])));
    out.extend(note_pose(text, [agent, kind, chest, old, action]));
    out.extend(note_pose(text, [agent, kind, bone, old, action]));
    out.extend(code![try_end(); agent_set_slot(agent, ANGLE, angle);]);
    out.extend(aim(agent, angle));
    out.extend(code![
        try_begin();
        eq(mode, 1);
        agent_set_attack_action(agent, how, 1);
        else_try();
        eq(mode, 3);
        agent_set_defend_action(agent, how, 500);
        else_try();
        eq(mode, 2);
        assign(since, 1);
    ]);
    out.extend(strike_when_ready([agent, how, since, now]));
    out.extend(code![try_end(); try_end();]);
    out
}

/// Lets riders with a lance look to one side, and writes down where it points.
fn look_aside(text: i64) -> Block {
    let (agent, angle, action, kind, fast) = (local(0), local(1), local(2), local(3), local(4));
    let (now, last) = (local(5), local(6));
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, more::BONE, 1);
        agent_get_slot(angle, agent, ANGLE);
    ];
    out.extend(aim(agent, angle));
    out.extend(speed_of(fast, agent));
    out.extend(code![
        ge(fast, 700);
        agent_get_slot(last, agent, more::TOLD);
        store_sub(last, now, last);
        ge(last, 500);
        agent_set_slot(agent, more::TOLD, now);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_animation(action, agent, 1);
    ]);
    let chest = CHEST;
    let hand = RIGHT_ITEM;
    out.extend(note_pose(text, [agent, kind, chest, angle, action]));
    out.extend(note_pose(text, [agent, kind, hand, angle, action]));
    out.extend(code![try_end();]);
    out
}

/// Those who block look at whom they fear.
fn face_partners() -> Block {
    let (agent, partner) = (local(0), local(1));
    code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, BLOCKS, 1);
        agent_get_slot(partner, agent, slot::PARTNER);
        gt(partner, 0);
        agent_set_look_target_agent(agent, partner);
        try_end();
    ]
}

/// What a trigger about hits is told, and what it answers.
fn note_told(text: i64, trigger: usize) -> Block {
    let (victim, striker, damage, bone) = (local(0), local(1), local(2), local(3));
    let (kind, item, last, answer) = (local(4), local(5), local(6), local(7));
    let human = local(8);
    let mut out = code![
        assign(item, reg(0));
        store_trigger_param(victim, 1);
        store_trigger_param(striker, 2);
        store_trigger_param(damage, 3);
        store_trigger_param(bone, 4);
        store_trigger_param(last, 5);
        agent_get_slot(kind, victim, slot::KIND);
        gt(kind, 0);
        assign(human, -1);
        try_begin();
        ge(striker, 0);
        assign(human, 0);
        agent_is_human(striker);
        assign(human, 1);
        try_end();
        try_begin();
        eq(striker, victim);
        assign(human, 2);
        try_end();
    ];
    let values = [trigger as i64 + 1, kind, damage, item, human, bone, last];
    out.extend(say(text, about::TOLD, &values));
    out.extend(code![
        agent_get_slot(answer, victim, more::ANSWERS[trigger]);
        gt(answer, 0);
        val_sub(answer, 1);
        set_trigger_result(answer);
    ]);
    out
}

/// Writes down who has lost health since the last frame, and how much.
fn note_losses(text: i64) -> Block {
    let (agent, now, old, kind) = (local(0), local(1), local(2), local(3));
    let mut out = code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(kind, agent, slot::KIND);
        gt(kind, 0);
        store_agent_hit_points(now, agent, 1);
        agent_get_slot(old, agent, more::HEALTH);
        agent_set_slot(agent, more::HEALTH, now);
        val_sub(old, now);
        gt(old, 0);
    ];
    out.extend(say(text, about::LOSS, &[kind, old]));
    out.extend(code![try_end(); assign(reg(0), NO_ITEM);]);
    out
}

/// Kills the horses of those who have to fall.
fn trip() -> Block {
    let (agent, horse) = (local(0), local(1));
    code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_eq(agent, more::FALLS, 1);
        agent_get_horse(horse, agent);
        ge(horse, 0);
        agent_set_hit_points(horse, 1, 0);
        agent_deliver_damage_to_agent(horse, horse, 5000);
        try_end();
    ]
}
/// Hurts those whom only a script hurts.
fn hurt(items: [i64; 2]) -> Block {
    let (agent, how) = (local(0), local(1));
    let [sword, _] = items.map(|i| tagged(ITEM, i as usize));
    code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(how, agent, slot::ASIDE);
        try_begin();
        eq(how, 1);
        agent_deliver_damage_to_agent(agent, agent, 30);
        else_try();
        eq(how, 2);
        agent_deliver_damage_to_agent(agent, agent, 30, sword);
        try_end();
        try_end();
    ]
}

/// Whether somebody who is hit holds a block just then, and with what, and
/// where they see the striker.
fn note_guard(text: i64, stopped: i64) -> Block {
    let (victim, striker, kind, state) = (local(0), local(1), local(2), local(3));
    let (shield, aside, ahead) = (local(4), local(5), local(6));
    let mut out = code![
        store_trigger_param(victim, 1);
        store_trigger_param(striker, 2);
        agent_is_human(victim);
        agent_get_slot(kind, striker, slot::KIND);
        gt(kind, 0);
        set_fixed_point_multiplier(100);
        agent_get_defend_action(state, victim);
        agent_get_wielded_item(shield, victim, 1);
        agent_get_position(1, victim);
        agent_get_position(2, striker);
        position_transform_position_to_local(4, 1, 2);
        position_get_x(aside, 4);
        position_get_y(ahead, 4);
    ];
    out.extend(say(
        text,
        about::HELD,
        &[kind, stopped, state, shield, aside, ahead],
    ));
    out
}

/// A rider or runner who goes round a row of people with shields.
struct Charge {
    name: String,
    who: Person,
    lead: i64,
    side: i64,
    limit: i64,
    /// Without it they have no shield and block nothing.
    blocked: bool,
}

impl Builder<'_> {
    /// Riders who stand still and look at every angle, with a weapon held
    /// ready, in the strike, or in a block.
    fn poses(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut plain = |like: &str| {
            self.shop.make(like, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.flags |= PRIMARY;
            })
        };
        let sword = plain(SWORD)?;
        let lance = plain("itm_lance")?;
        let spear = plain("itm_spear")?;
        let great = plain("itm_sword_two_handed_a")?;
        let glaive = plain("itm_glaive")?;
        let bow = plain("itm_war_bow")?;
        let arrows = plain("itm_arrows")?;
        let javelin = plain("itm_javelin")?;
        let crossbow = plain("itm_crossbow")?;
        let bolts = plain("itm_bolts")?;
        let (hold, strike, block, idle) = (1, 2, 3, 4);
        let mut all: Vec<(String, Vec<i64>, i64, i64)> = Vec::new();
        let mut add = |name: &str, items: &[i64], mode: i64, how: i64| {
            let what = ["", "ready", "strikes", "blocks", "looks"][mode as usize];
            let way = ["thrust or down", "right", "left", "above"][how as usize];
            let name = if mode == idle {
                format!("pose: {name}, {what}")
            } else {
                format!("pose: {name}, {what}, {way}")
            };
            all.push((name, items.to_vec(), mode, how));
        };
        add("nothing", &[], idle, 0);
        add("sword", &[sword], idle, 0);
        for mode in [hold, strike] {
            for (name, item, ways) in [
                ("sword", sword, &[THRUST, RIGHT, LEFT, OVER][..]),
                ("lance", lance, &[THRUST]),
                ("spear", spear, &[THRUST]),
                ("great sword", great, &[RIGHT, LEFT]),
                ("glaive", glaive, &[RIGHT, LEFT]),
            ] {
                for &way in ways {
                    add(name, &[item], mode, way);
                }
            }
        }
        // These are known, and show what the angles of the chest mean.
        add("bow", &[bow, arrows], hold, THRUST);
        add("javelin", &[javelin], hold, THRUST);
        add("crossbow", &[crossbow, bolts], hold, THRUST);
        for way in [THRUST, RIGHT, LEFT, OVER] {
            add("sword", &[sword], block, way);
        }
        add("glaive", &[glaive], block, OVER);
        add("shield", &[sword, rack.shield], block, OVER);
        add("shield", &[sword, rack.shield], idle, 0);

        let rider = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        for (index, (name, items, mode, how)) in (0_i64..).zip(all) {
            let mut who = person(&items);
            who.items.push(rack.clothes);
            who.flags |= flag::RANGED | flag::SHIELD;
            let who = who
                .with(flag::HORSE, rack.horse)
                .skilled("skl_riding", 10)
                .skilled("skl_horse_archery", 10)
                .strong(30);
            let troop = self.troop(&who)?;
            let shielded = items.contains(&rack.shield);
            let kind = self.kind(name);
            let place = [3000 + index % 10 * 900, 3000 + index / 10 * 900, 0];
            gather.extend(self.enter(rider, troop, kind, 0, place));
            let bone = if shielded { LEFT_ITEM } else { RIGHT_ITEM };
            gather.extend(code![
                agent_ai_set_aggressiveness(rider, 0);
                agent_set_slot(rider, more::MODE, mode);
                agent_set_slot(rider, more::HOW, how);
                agent_set_slot(rider, more::BONE, bone);
                agent_set_slot(rider, FAR, 1);
                agent_set_slot(rider, ANGLE, -180);
            ]);
            if let Some(weapon) = items.first() {
                gather.extend(code![agent_set_slot(rider, slot::ARMED, *weapon);]);
            }
        }
        self.missions.push(Mission {
            id: "poses",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 91,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.2, ALWAYS, hold_horses()),
                (0.0, ALWAYS, turn_round(line)),
            ],
        });
        Some(())
    }

    /// Riders with couched lances who look to the side.
    fn couched(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let lance = self.shop.make("itm_lance", |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::THRUST] = 20;
            item.flags |= COUCHES | PRIMARY;
        })?;
        let naked = self.troop(&person(&[rack.clothes]))?;
        let (rider, other) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let angles = [
            -120, -90, -60, -45, -35, -25, -10, 0, 10, 25, 35, 45, 60, 90, 120,
        ];
        let who = person(&[lance, rack.clothes])
            .with(flag::HORSE, rack.horse)
            .skilled("skl_riding", 5);
        let troop = self.troop(&who)?;
        for (index, angle) in (0_i64..).zip(angles) {
            let row = FIRST_ROW + index * BETWEEN_ROWS;
            let kind = self.kind(format!("couches, looks at {angle}"));
            gather.extend(self.enter(rider, troop, kind, 0, [row - 100, BOTTOM, 0]));
            gather.extend(code![
                agent_set_slot(rider, slot::ROW, row);
                agent_set_slot(rider, slot::SIDE, 100);
                agent_set_slot(rider, slot::LIMIT, NO_LIMIT);
                agent_set_slot(rider, slot::ARMED, lance);
                agent_set_slot(rider, more::BONE, RIGHT_ITEM);
                agent_set_slot(rider, ANGLE, angle);
            ]);
            for number in 0..PEOPLE {
                let place = [row, FIRST + number * GAP, 180];
                gather.extend(self.enter(other, naked, kind, 1, place));
                gather.extend(code![agent_ai_set_aggressiveness(other, 0);]);
            }
        }
        self.missions.push(Mission {
            id: "couched",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 70,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.1, ALWAYS, drive()),
                (0.0, ALWAYS, look_aside(line)),
                (ON_HIT, ALWAYS, note_ride(line, false)),
            ],
        });
        Some(())
    }

    /// Riders who block blows from all sides.
    fn guards(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let pike = self.shop.make("itm_spear", |item| {
            item.flags |= PRIMARY;
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::LENGTH] = 200;
        })?;
        let striker = self.troop(&person(&[pike, rack.clothes]))?;
        let shield = self.shop.make("itm_tab_shield_round_a", |item| {
            item.stats[stat::HIT_POINTS] = 5000;
            item.stats[stat::DIFFICULTY] = 0;
            item.triggers = vec![Trigger {
                interval: ON_SHIELD_HIT,
                operations: note_ride(line, true),
            }];
        })?;
        let mount = |who: Person| who.with(flag::HORSE, rack.horse).skilled("skl_riding", 5);
        let bare = self.troop(&mount(person(&[rack.base, rack.clothes])))?;
        let covered = person(&[rack.base, rack.clothes]).with(flag::SHIELD, shield);
        let covered = self.troop(&mount(covered))?;
        let (who, rider) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut number = 0;
        for (name, troop, guard) in [("a sword", bare, THRUST), ("a shield", covered, OVER)] {
            for angle in (-180_i64..180).step_by(20) {
                let kind = self.kind(format!("rider blocks with {name}, blow from {angle}"));
                let [x, y] = [3000 + number % 12 * 1100, 4000 + number / 12 * 1100];
                number += 1;
                let radians = (angle as f64).to_radians();
                let far = if angle.abs() % 180 < 40 || angle.abs() > 140 {
                    230.0
                } else {
                    190.0
                };
                let [left, ahead] = [radians.sin(), radians.cos()].map(|v| (v * far) as i64);
                let there = [x - left, y + ahead, (angle + 180) % 360];
                gather.extend(self.enter(who, striker, kind, 0, there));
                gather.extend(self.enter(rider, troop, kind, 1, [x, y, 0]));
                gather.extend(code![
                    agent_ai_set_aggressiveness(rider, 0);
                    agent_set_slot(rider, BLOCKS, guard + 2);
                    agent_set_slot(rider, FAR, 1);
                    agent_set_slot(rider, slot::ARMED, rack.base);
                    agent_set_slot(rider, slot::PARTNER, who);
                    agent_set_slot(who, slot::PARTNER, rider);
                    agent_set_slot(who, slot::WAY, THRUST + 1);
                    agent_set_slot(who, slot::HOLD, 700);
                ]);
            }
        }
        self.missions.push(Mission {
            id: "guards",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 45,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.2, ALWAYS, hold_horses()),
                (0.0, ALWAYS, order_blows(Some(line))),
                (0.1, ALWAYS, hold_blocks()),
                (0.0, ALWAYS, face_partners()),
                (ON_HIT, ALWAYS, note_ride(line, false)),
            ],
        });
        Some(())
    }

    /// A shield that writes down everything about a blow that it stops.
    fn told_shield(&mut self, weight: f32) -> Option<i64> {
        let line = self.line;
        self.shop.make("itm_tab_shield_round_a", |item| {
            item.stats[stat::BODY] = 0;
            item.stats[stat::HIT_POINTS] = 5000;
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::SPEED] = 100;
            item.weight = weight;
            item.triggers = vec![Trigger {
                interval: ON_SHIELD_HIT,
                operations: [note_guard(line, 1), note_ride(line, true)].concat(),
            }];
        })
    }

    /// Something blunt of 6 kg that crushes, with the moves of a sword.
    fn hammer(&mut self, kind: i64, damage: i64, length: i64) -> Option<i64> {
        self.shop.make(SWORD, |item| {
            item.flags = kind | PRIMARY | CRUSHES;
            item.weight = 6.0;
            item.stats = [0; 11];
            item.stats[stat::SPEED] = 100;
            item.stats[stat::LENGTH] = length;
            item.stats[stat::SWING] = damage | 2 << 8;
        })
    }

    /// Riders who stand still and strike at blocks from above.
    fn mounted_hammers(&mut self, rack: &Rack) -> Option<()> {
        const STEPS: [i64; 10] = [26, 38, 50, 64, 75, 90, 110, 140, 180, 255];
        let line = self.line;
        let shield = self.told_shield(0.25)?;
        let mount = |who: Person| who.with(flag::HORSE, rack.horse).skilled("skl_riding", 5);
        let guard = person(&[rack.base, rack.clothes]).with(flag::SHIELD, shield);
        let mut pairs = Vec::new();
        for (what, kind) in [("one hand", ONE_HANDED), ("two hands", TWO_HANDED)] {
            for (where_, mounted, ahead) in [
                ("at somebody on foot", false, [80, 30]),
                ("at a rider", true, [120, 0]),
            ] {
                for damage in STEPS {
                    let weapon = self.hammer(kind, damage, 120)?;
                    let victim = guard.clone();
                    pairs.push(Pair {
                        name: format!("mounted hammer, {what}, {where_}; {damage}"),
                        striker: mount(person(&[weapon, rack.clothes])),
                        victim: if mounted { mount(victim) } else { victim },
                        ahead,
                        victim_turned: if mounted { 180 } else { 90 },
                        way: OVER,
                        hold: 700,
                    });
                }
            }
        }
        // The same on foot, to compare.
        for (what, kind) in [("one hand", ONE_HANDED), ("two hands", TWO_HANDED)] {
            for damage in STEPS {
                let weapon = self.hammer(kind, damage, 120)?;
                pairs.push(Pair {
                    name: format!("hammer on foot, {what}; {damage}"),
                    striker: person(&[weapon, rack.clothes]),
                    victim: guard.clone(),
                    ahead: [0, 110],
                    victim_turned: 180,
                    way: OVER,
                    hold: 700,
                });
            }
        }
        let mut gather = self.duels(&pairs)?;
        gather.extend(events::block_all());
        let (agent, partner) = (local(0), local(1));
        gather.extend(code![
            try_for_agents(agent);
            agent_is_human(agent);
            agent_get_slot(partner, agent, slot::PARTNER);
            gt(partner, 0);
            agent_set_slot(partner, slot::PARTNER, agent);
            agent_set_slot(partner, slot::ARMED, rack.base);
            agent_set_slot(agent, FAR, 1);
            agent_set_slot(partner, FAR, 0);
            try_end();
        ]);
        self.missions.push(Mission {
            id: "mounted_hammers",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 75,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.2, ALWAYS, hold_horses()),
                (0.0, ALWAYS, order_blows(None)),
                (0.1, ALWAYS, hold_blocks()),
                (0.0, ALWAYS, face_partners()),
                (ON_HIT, ALWAYS, note_ride(line, false)),
            ],
        });
        Some(())
    }

    /// The same at a gallop and at a run.
    fn charges(&mut self, rack: &Rack, id: &'static str, charges: &[Charge]) -> Option<()> {
        let line = self.line;
        let shield = self.told_shield(0.25)?;
        let guard = person(&[rack.base, rack.clothes]).with(flag::SHIELD, shield);
        let guard = self.troop(&guard)?;
        let open = self.troop(&person(&[rack.clothes]))?;
        let (rider, other) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        for (index, charge) in charges.iter().enumerate() {
            let row = FIRST_ROW + index as i64 * BETWEEN_ROWS;
            let troop = self.troop(&charge.who)?;
            let kind = self.kind(charge.name.clone());
            let place = [row - charge.side, BOTTOM, 0];
            gather.extend(self.enter(rider, troop, kind, 0, place));
            gather.extend(code![
                agent_set_slot(rider, slot::ROW, row);
                agent_set_slot(rider, slot::SIDE, charge.side);
                agent_set_slot(rider, slot::LIMIT, charge.limit);
                agent_set_slot(rider, slot::LEAD, charge.lead);
                agent_set_slot(rider, slot::WAY, OVER + 1);
                agent_set_slot(rider, slot::ARMED, charge.who.items[0]);
            ]);
            for number in 0..PEOPLE {
                let place = [row, FIRST + number * GAP, 180];
                let who = if charge.blocked { guard } else { open };
                gather.extend(self.enter(other, who, kind, 1, place));
                gather.extend(code![
                    agent_ai_set_aggressiveness(other, 0);
                    agent_set_slot(other, slot::PARTNER, rider);
                ]);
                if charge.blocked {
                    gather.extend(code![
                        agent_set_slot(other, BLOCKS, 1);
                        agent_set_slot(other, slot::ARMED, rack.base);
                    ]);
                }
            }
        }
        self.missions.push(Mission {
            id,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 85,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.1, ALWAYS, drive()),
                (0.0, ALWAYS, order_riders()),
                (0.1, ALWAYS, hold_blocks()),
                (0.0, ALWAYS, face_partners()),
                (ON_HIT, ALWAYS, note_guard(line, 0)),
                (ON_HIT, ALWAYS, note_ride(line, false)),
            ],
        });
        Some(())
    }

    fn moving_hammers(&mut self, rack: &Rack) -> Option<()> {
        let mut gallops = Vec::new();
        let mut runs = Vec::new();
        // Nearer than this the horse knocks the people about, and they drop
        // their guard.
        for side in [165, 205] {
            for (what, kind, steps) in [
                ("one hand", ONE_HANDED, [38, 50, 75, 110]),
                ("two hands", TWO_HANDED, [18, 26, 38, 90]),
            ] {
                for damage in steps {
                    let weapon = self.hammer(kind, damage, 200)?;
                    gallops.push(Charge {
                        name: format!("gallops with a hammer, {what}, {side} cm aside; {damage}"),
                        who: person(&[weapon, rack.clothes])
                            .with(flag::HORSE, rack.horse)
                            .skilled("skl_riding", 5),
                        lead: 400,
                        side,
                        limit: NO_LIMIT,
                        blocked: true,
                    });
                }
            }
        }
        // Blocks, and the same blows at people without one.
        for (what, kind, blocked, steps) in [
            ("one hand", ONE_HANDED, true, &[18, 26, 38, 50, 75][..]),
            ("one hand", ONE_HANDED, false, &[26, 50]),
            ("two hands", TWO_HANDED, true, &[10, 14, 18, 26, 38]),
            ("two hands", TWO_HANDED, false, &[14, 26]),
        ] {
            for &damage in steps {
                let weapon = self.hammer(kind, damage, 150)?;
                let how = if blocked { "blocked" } else { "open" };
                runs.push(Charge {
                    name: format!("runs with a hammer, {what}, {how}; {damage}"),
                    who: person(&[weapon, rack.clothes]),
                    lead: 900,
                    side: 60,
                    limit: NO_LIMIT,
                    blocked,
                });
            }
        }
        self.charges(rack, "gallops_hammers", &gallops)?;
        self.charges(rack, "runs_hammers", &runs)
    }

    /// Everything that can hurt somebody, with two triggers that listen.
    fn told(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut plain = |like: &str| {
            self.shop.make(like, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.flags |= PRIMARY;
            })
        };
        let bow = plain("itm_war_bow")?;
        let arrows = plain("itm_arrows")?;
        let crossbow = plain("itm_crossbow")?;
        let bolts = plain("itm_bolts")?;
        let javelin = plain("itm_javelin")?;
        let lance = self.shop.make("itm_lance", |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.flags |= COUCHES | PRIMARY;
        })?;
        for (name, item) in [
            ("bow", bow),
            ("arrows", arrows),
            ("crossbow", crossbow),
            ("bolts", bolts),
            ("javelin", javelin),
            ("lance", lance),
            ("sword", rack.base),
            ("horse", rack.horse),
        ] {
            self.kind(format!("item {item}: {name}"));
        }
        enum By {
            Blow(i64),
            Shot,
            Launched,
            Rider(i64),
            Script(i64),
            Fall,
        }
        let sword = vec![rack.base];
        let silent = [None, None];
        type Case = (String, By, Vec<i64>, [Option<i64>; 2]);
        let mut cases: Vec<Case> = vec![
            ("fists".into(), By::Blow(RIGHT), vec![], silent),
            ("bow".into(), By::Shot, vec![bow, arrows], silent),
            ("crossbow".into(), By::Shot, vec![crossbow, bolts], silent),
            ("javelin".into(), By::Shot, vec![javelin], silent),
            ("missile of a script".into(), By::Launched, vec![], silent),
            ("horse".into(), By::Rider(0), vec![], silent),
            ("couched lance".into(), By::Rider(120), vec![lance], silent),
            ("script".into(), By::Script(1), vec![], silent),
            ("script with a sword".into(), By::Script(2), vec![], silent),
            ("fall".into(), By::Fall, vec![], silent),
        ];
        for answers in [
            [None, None],
            [Some(10), Some(20)],
            [Some(20), Some(10)],
            [Some(10), None],
            [None, Some(10)],
            [Some(0), None],
            [None, Some(0)],
            [Some(0), Some(10)],
        ] {
            let [a, b] = answers.map(|a| a.map_or("nothing".to_owned(), |a| a.to_string()));
            let name = format!("sword, answers {a} and {b}");
            cases.push((name, By::Blow(OVER), sword.clone(), answers));
        }
        for (name, by, answers) in [
            ("script", By::Script(1), [Some(10), Some(20)]),
            ("fall", By::Fall, [Some(10), Some(20)]),
        ] {
            cases.push((format!("{name}, answers 10 and 20"), by, vec![], answers));
        }
        let naked = self.troop(&person(&[rack.clothes]))?;
        let (one, victim) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        for (index, (name, by, items, answers)) in (0_i64..).zip(cases) {
            let kind = self.kind(format!("told: {name}"));
            let x = 2500 + index * 1000;
            let mut who = person(&items);
            who.items.push(rack.clothes);
            who.flags |= flag::RANGED;
            let mounted = matches!(by, By::Rider(_) | By::Fall);
            if mounted {
                who = who.with(flag::HORSE, rack.horse).skilled("skl_riding", 5);
            }
            let troop = self.troop(&who)?;
            let far = match by {
                By::Blow(_) => 110,
                // The missiles of scripts fly in a high arc.
                By::Launched => 4900,
                _ => 900,
            };
            // Whoever does it has no kind, so that only hits at victims count.
            let mut victims = 1;
            match by {
                By::Script(_) | By::Fall => {}
                By::Rider(side) => {
                    victims = PEOPLE;
                    gather.extend(self.enter(one, troop, 0, 0, [x - side, BOTTOM, 0]));
                    gather.extend(code![
                        agent_set_slot(one, slot::ROW, x);
                        agent_set_slot(one, slot::SIDE, side);
                        agent_set_slot(one, slot::LIMIT, NO_LIMIT);
                    ]);
                }
                _ => {
                    // Nobody without a kind is held in place.
                    let idle = self.kind(format!("does it: {name}"));
                    gather.extend(self.enter(one, troop, idle, 0, [x, 5000, 0]));
                }
            }
            for number in 0..victims {
                let y = if mounted {
                    FIRST + number * GAP
                } else {
                    5000 + far
                };
                let falls = matches!(by, By::Fall);
                let (who, y) = if falls { (troop, BOTTOM) } else { (naked, y) };
                gather.extend(self.enter(victim, who, kind, 1, [x, y, 180]));
                gather.extend(code![
                    agent_ai_set_aggressiveness(victim, 0);
                    store_agent_hit_points(local(2), victim, 1);
                    agent_set_slot(victim, more::HEALTH, local(2));
                ]);
                for (answer, slot) in answers.iter().zip(more::ANSWERS) {
                    let answer = answer.map_or(0, |a| a + 1);
                    gather.extend(code![agent_set_slot(victim, slot, answer);]);
                }
            }
            match by {
                By::Blow(way) => gather.extend(code![
                    agent_set_slot(one, slot::PARTNER, victim);
                    agent_set_slot(one, slot::WAY, way + 1);
                    agent_set_slot(one, slot::HOLD, 700);
                ]),
                By::Launched => gather.extend(code![agent_set_slot(one, slot::SPEED, 60);]),
                By::Script(how) => gather.extend(code![agent_set_slot(victim, slot::ASIDE, how);]),
                By::Fall => gather.extend(code![
                    agent_set_slot(victim, more::FALLS, 1);
                    agent_set_slot(victim, slot::ROW, x);
                    agent_set_slot(victim, slot::LIMIT, NO_LIMIT);
                ]),
                By::Shot | By::Rider(_) => {}
            }
        }
        self.missions.push(Mission {
            id: "told",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 50,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.1, ALWAYS, drive()),
                (0.0, ALWAYS, order_blows(None)),
                (4.0, ALWAYS, launch([bow, arrows])),
                (9.0, ONCE, trip()),
                (3.0, ALWAYS, hurt([rack.base, bow])),
                (ON_HIT, ALWAYS, note_told(line, 0)),
                (ON_HIT, ALWAYS, note_told(line, 1)),
                (0.0, ALWAYS, note_losses(line)),
            ],
        });
        Some(())
    }

    /// Bolts and bullets in large bags, for those who have a weapon for them.
    fn bolts(&mut self, rack: &Rack) -> Option<()> {
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        let mut number = 0;
        for (what, like, weapon) in [
            ("bolts", "itm_bolts", "itm_crossbow"),
            ("bullets", "itm_cartridges", "itm_flintlock_pistol"),
        ] {
            let weapon = self.shop.make(weapon, |item| {
                item.stats[stat::DIFFICULTY] = 0;
            })?;
            for amount in [1, 3, 5, 9, 11, 12, 20, 29, 40, 60, 100] {
                let feed = self.shop.make(like, |item| {
                    item.stats[stat::NUMBER] = amount;
                    item.stats[stat::DIFFICULTY] = 0;
                })?;
                let who = person(&[weapon, rack.clothes]).with(flag::RANGED, feed);
                let troop = self.troop(&who)?;
                let kind = self.kind(format!("large bag: {amount} {what}"));
                let place = [2000 + number % 12 * 400, 8000 + number / 12 * 500, 0];
                number += 1;
                let tag = tagged(TROOP, troop as usize);
                gather.extend(code![
                    troop_remove_item(tag, feed);
                    troop_add_item(tag, feed, LARGE_BAG);
                ]);
                gather.extend(self.enter(agent, troop, kind, 0, place));
            }
        }
        self.missions.push(Mission {
            id: "bolts",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 4,
            triggers: vec![
                (0.0, ONCE, gather),
                (1.5, ONCE, events::note_ammunition(self.line)),
            ],
        });
        Some(())
    }

    /// People seen from behind, who own a shield or a quiver and one weapon,
    /// with the weapon in the hand or put away.
    fn backs_of(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut plain = |like: &str, both: Option<bool>| {
            self.shop.make(like, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.flags |= PRIMARY;
                if let Some(both) = both {
                    item.flags &= !BOTH_HANDS;
                    item.flags |= if both { BOTH_HANDS } else { 0 };
                }
            })
        };
        let shield = plain("itm_tab_shield_round_a", None)?;
        let weapons = [
            ("nothing", None),
            ("sword", Some(plain(SWORD, None)?)),
            (
                "two hands",
                Some(plain("itm_sword_two_handed_a", Some(false))?),
            ),
            (
                "only two hands",
                Some(plain("itm_sword_two_handed_a", Some(true))?),
            ),
            ("polearm", Some(plain("itm_spear", Some(false))?)),
            (
                "only two hands, polearm",
                Some(plain("itm_glaive", Some(true))?),
            ),
            ("bow", Some(plain("itm_war_bow", None)?)),
            ("crossbow", Some(plain("itm_crossbow", None)?)),
            ("javelins", Some(plain("itm_javelin", None)?)),
        ];
        let arrows = plain("itm_arrows", None)?;
        let bolts = plain("itm_bolts", None)?;
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        let mut row = 0;
        for (what, thing) in [("shield", shield), ("arrows", arrows), ("bolts", bolts)] {
            for in_hand in [false, true] {
                for (index, (name, weapon)) in (0_i64..).zip(weapons) {
                    let how = if in_hand { "in the hand" } else { "put away" };
                    let kind = self.kind(format!(
                        "back: {what} and {name} {how}, row {row}, place {index}"
                    ));
                    let mut who = person(&[rack.clothes, thing]);
                    who.items.extend(weapon);
                    who.flags |= flag::SHIELD | flag::RANGED | flag::POLEARM;
                    let troop = self.troop(&who)?;
                    let place = [5000 + index * 110, 3000 + row * 900, 0];
                    gather.extend(self.enter(agent, troop, kind, 0, place));
                    let held = weapon.filter(|_| in_hand).unwrap_or(-1);
                    gather.extend(code![
                        agent_ai_set_aggressiveness(agent, 0);
                        agent_set_slot(agent, more::HOW, held + 2);
                    ]);
                    let slots: Vec<i64> = (0..6).map(|s| local(10 + s)).collect();
                    for (at, slot) in slots.iter().enumerate() {
                        gather.extend(code![agent_get_item_slot(*slot, agent, at as i64);]);
                    }
                    gather.extend(say(line, about::EQUIPMENT, &[vec![kind], slots].concat()));
                }
                row += 1;
            }
        }
        let held = local(1);
        let mut hold = code![
            set_fixed_point_multiplier(100);
            try_for_agents(agent);
            agent_get_slot(held, agent, more::HOW);
            gt(held, 0);
            val_sub(held, 2);
            agent_set_wielded_item(agent, held);
            try_end();
        ];
        hold.extend(self.film([5000 + 110 * 4, 3000 - 560], 900, row, 5));
        self.missions.push(Mission {
            id: "backs",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 4 + row * 5,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.2, ALWAYS, hold),
            ],
        });
        Some(())
    }

    /// Moves the camera along y, from one group to the next.
    fn film(&self, [x, y]: [i64; 2], step: i64, groups: i64, seconds: i64) -> Block {
        let (now, player) = (local(3), local(4));
        let mut out = code![
            store_mission_timer_a(now);
            val_sub(now, 4);
            val_max(now, 0);
            val_div(now, seconds);
            val_min(now, groups - 1);
            val_mul(now, step);
            val_add(now, y);
            get_player_agent_no(player);
        ];
        out.extend(at(1, [24_000, 500], 0));
        out.extend(code![agent_set_position(player, 1);]);
        out.extend(at(1, [x, 0], 0));
        out.extend(code![
            position_set_y(1, now);
            position_set_z_to_ground_level(1);
            position_move_z(1, 125);
            mission_cam_set_mode(1, 0, 0);
            mission_cam_set_position(1);
            mission_cam_set_aperture(75);
        ]);
        out
    }

    /// The player before a thing with a bar, further away every time. The
    /// second thing has no scripts of its own.
    fn far_bar(&mut self, rack: &Rack) -> Option<()> {
        const PLACES: [(i64, i64); 12] = [
            (110, 0),
            (110, 1),
            (150, 0),
            (200, 0),
            (250, 0),
            (300, 0),
            (350, 0),
            (400, 0),
            (500, 0),
            (700, 0),
            (1000, 0),
            (150, 1),
        ];
        let line = self.line;
        let first = self.shop.module.scene_props.len() as i64 + self.props.len() as i64;
        let on = |interval| Trigger {
            interval,
            operations: note_prop(line, interval),
        };
        for triggers in [vec![on(ON_PROP_HIT), on(ON_PROP_END)], Vec::new()] {
            self.props.push(SceneProp {
                id: format!("spr_warhorn_far_bar_{}", triggers.len()),
                flags: BREAKS | BAR,
                hit_points: 0,
                mesh: "arena_archery_target_b".to_owned(),
                body: "bo_arena_archery_target_b".to_owned(),
                triggers,
            });
        }
        let sword = self
            .shop
            .make(SWORD, |item| item.stats[stat::DIFFICULTY] = 0)?;
        let hero = self.troop(&Person {
            flags: flag::HERO | flag::ARMOR,
            ..person(&[sword, rack.clothes])
        })?;
        let (now, player, step, old) = (local(0), local(1), local(2), local(3));
        let mut gather = code![set_fixed_point_multiplier(100);];
        for thing in 0..2 {
            gather.extend(at(1, [5000 + thing * 2000, 8000], 180));
            gather.extend(code![
                set_spawn_position(1);
                spawn_scene_prop(first + thing);
                scene_prop_set_hit_points(reg(0), 300);
            ]);
        }
        let mut walk = code![
            set_fixed_point_multiplier(100);
            store_mission_timer_a(now);
            ge(now, 3);
            store_sub(step, now, 3);
            val_div(step, 3);
            get_player_agent_no(player);
            ge(player, 0);
            agent_get_slot(old, player, more::TOLD);
            val_add(step, 1);
        ];
        walk.push(not(operation(op::eq, &[old, step])));
        walk.extend(code![agent_set_slot(player, more::TOLD, step); try_begin();]);
        for (index, (far, thing)) in PLACES.into_iter().enumerate() {
            if index > 0 {
                walk.extend(code![else_try();]);
            }
            walk.extend(code![eq(step, index as i64 + 1);]);
            walk.extend(at(1, [5000 + thing * 2000, 8000 - far], 0));
            walk.extend(code![
                agent_set_position(player, 1);
                agent_equip_item(player, sword);
                agent_set_wielded_item(player, sword);
            ]);
            walk.extend(say(line, about::BAR, &[far, thing]));
        }
        walk.extend(code![try_end();]);
        self.missions.push(Mission {
            id: "far_bar",
            flags: 0,
            visitors: Vec::new(),
            player: Some(hero),
            seconds: 3 + 3 * PLACES.len() as i64,
            triggers: vec![(0.5, ONCE, gather), (0.1, ALWAYS, walk)],
        });
        Some(())
    }

    pub(super) fn rest(&mut self, rack: &Rack) -> Option<()> {
        self.poses(rack)?;
        self.couched(rack)?;
        self.guards(rack)?;
        self.mounted_hammers(rack)?;
        self.moving_hammers(rack)?;
        self.told(rack)?;
        self.bolts(rack)?;
        let ways: Vec<_> = WAYS.iter().map(|(like, way)| (*way, Some(*like))).collect();
        self.carry("carry_rest", &ways)?;
        self.backs_of(rack)?;
        self.far_bar(rack)
    }
}

//! What the speed of a horse adds to a blow, and what the first experiments
//! left open.
//!
//! Riders go round and round a row of people who only stand there, and strike
//! at each of them. How fast they ride and how early they let go differs, so
//! the blows land at many speeds and at many moments of the strike.
use super::*;

/// The people in a row, along y.
pub(super) const FIRST: i64 = 6500;
pub(super) const GAP: i64 = 2400;
pub(super) const PEOPLE: i64 = 5;
const LAST: i64 = FIRST + GAP * (PEOPLE - 1);
/// Where riders turn round.
pub(super) const BOTTOM: i64 = 3500;
const TOP: i64 = 19_500;
/// The rows next to each other, along x.
pub(super) const FIRST_ROW: i64 = 2200;
pub(super) const BETWEEN_ROWS: i64 = 1500;
/// Riders head for a point this far ahead of them.
const CARROT: i64 = 1500;
/// Faster than any horse, in km/h.
pub(super) const NO_LIMIT: i64 = 200;

struct Ride {
    name: String,
    who: Person,
    /// The direction of the blow, if the rider strikes at all.
    way: Option<i64>,
    /// How many milliseconds before they meet the weapon is let go.
    lead: i64,
    /// How far from the row the rider passes.
    side: i64,
    limit: i64,
    /// Those in the row strike at the rider instead, in this direction.
    row: Option<(Person, i64)>,
}

/// Sends the riders round their rows, and keeps them alive and armed.
pub(super) fn drive() -> Block {
    let (agent, row, side, leg, limit) = (local(0), local(1), local(2), local(3), local(4));
    let (x, y, horse) = (local(5), local(6), local(7));
    let mut out = code![
        set_fixed_point_multiplier(100);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(row, agent, slot::ROW);
        gt(row, 0);
        agent_set_hit_points(agent, 100, 0);
    ];
    out.extend(keep_armed(agent));
    out.extend(code![
        agent_get_slot(side, agent, slot::SIDE);
        agent_get_slot(leg, agent, slot::LEG);
        agent_get_slot(limit, agent, slot::LIMIT);
        agent_set_speed_limit(agent, limit);
        agent_get_horse(horse, agent);
        try_begin();
        ge(horse, 0);
        agent_set_hit_points(horse, 100, 0);
        try_end();
        agent_get_position(2, agent);
        position_get_y(y, 2);
        try_begin();
        eq(leg, 0);
        ge(y, TOP);
        assign(leg, 1);
        else_try();
        eq(leg, 1);
    ]);
    out.push(not(operation(op::ge, &[y, BOTTOM])));
    out.extend(code![
        assign(leg, 0);
        try_end();
        agent_set_slot(agent, slot::LEG, leg);
        try_begin();
        eq(leg, 0);
        store_sub(x, row, side);
        val_add(y, CARROT);
        else_try();
        store_add(x, row, side);
        val_sub(y, CARROT);
        try_end();
    ]);
    out.extend(at(1, [x, y], 0));
    out.extend(code![agent_set_scripted_destination(agent, 1, 0); try_end();]);
    out
}

/// Draws the weapon back, holds it, and lets go when `ready` allows it. Before
/// this, `ready` is 1 if the moment has come.
pub(super) fn strike_when_ready([agent, way, ready, now]: [i64; 4]) -> Block {
    let (action, state, since) = (local(20), local(21), local(22));
    code![
        agent_get_attack_action(action, agent);
        agent_get_slot(state, agent, slot::STATE);
        try_begin();
        eq(state, 0);
        eq(action, 0);
        agent_get_slot(since, agent, slot::RELEASED);
        store_sub(since, now, since);
        ge(since, 300);
        agent_set_slot(agent, slot::ORDERED, now);
        agent_set_slot(agent, slot::STATE, 1);
        agent_set_attack_action(agent, way, 1);
        else_try();
        eq(state, 1);
        agent_get_slot(since, agent, slot::ORDERED);
        store_sub(since, now, since);
        try_begin();
        ge(since, 450);
        eq(ready, 1);
        agent_set_attack_action(agent, way, 0);
        agent_set_slot(agent, slot::RELEASED, now);
        agent_set_slot(agent, slot::STATE, 2);
        else_try();
        agent_set_attack_action(agent, way, 1);
        try_end();
        else_try();
        eq(state, 2);
        eq(action, 0);
        agent_get_slot(since, agent, slot::RELEASED);
        store_sub(since, now, since);
        ge(since, 250);
        agent_set_slot(agent, slot::STATE, 0);
        try_end();
    ]
}

/// The speed forward of somebody, or of the horse below.
pub(super) fn speed_of(fast: i64, agent: i64) -> Block {
    let mover = local(25);
    code![
        agent_get_horse(mover, agent);
        try_begin();
        ge(mover, 0);
        else_try();
        assign(mover, agent);
        try_end();
        agent_get_speed(3, mover);
        position_get_y(fast, 3);
    ]
}

/// Lets riders strike at the next one in their row.
pub(super) fn order_riders() -> Block {
    let (agent, way, now, row, leg) = (local(0), local(1), local(2), local(3), local(4));
    let (y, far, fast, ready, lead) = (local(5), local(6), local(7), local(8), local(9));
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(row, agent, slot::ROW);
        gt(row, 0);
        agent_get_slot(way, agent, slot::WAY);
        gt(way, 0);
        val_sub(way, 1);
        agent_get_slot(leg, agent, slot::LEG);
        agent_get_slot(lead, agent, slot::LEAD);
    ];
    out.extend(speed_of(fast, agent));
    out.extend(code![
        agent_get_position(2, agent);
        position_get_y(y, 2);
        store_sub(far, y, FIRST - 2 * GAP);
        val_mod(far, GAP);
        assign(ready, 0);
        try_begin();
        eq(leg, 0);
        store_sub(far, GAP, far);
    ]);
    out.push(not(operation(op::ge, &[y, LAST])));
    out.extend(code![
        gt(y, FIRST - GAP);
        assign(ready, 1);
        else_try();
        eq(leg, 1);
        gt(y, FIRST);
    ]);
    out.push(not(operation(op::ge, &[y, LAST + GAP])));
    out.extend(code![
        assign(ready, 1);
        try_end();
        // Whoever thrusts looks at the victim, all others straight ahead.
        try_begin();
        eq(way, THRUST);
        eq(ready, 1);
        try_begin();
        eq(leg, 0);
        val_add(y, far);
        else_try();
        val_sub(y, far);
        try_end();
    ]);
    out.extend(at(4, [row, y], 0));
    out.extend(code![
        position_move_z(4, 130);
        agent_set_look_target_position(agent, 4);
        else_try();
        position_move_y(2, 3000);
        position_move_z(2, 160);
        agent_set_look_target_position(agent, 2);
        try_end();
        try_begin();
        eq(ready, 1);
        val_mul(far, 1000);
        val_mul(lead, fast);
        gt(far, lead);
        assign(ready, 0);
        try_end();
    ]);
    out.extend(strike_when_ready([agent, way, ready, now]));
    out.extend(code![try_end();]);
    out
}

/// Lets those who stand strike at a rider who comes towards them.
fn order_standing() -> Block {
    let (agent, way, now, rider, leg) = (local(0), local(1), local(2), local(3), local(4));
    let (ahead, far, fast, ready, lead) = (local(5), local(6), local(7), local(8), local(9));
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_eq(agent, slot::ROW, 0);
        agent_get_slot(way, agent, slot::WAY);
        gt(way, 0);
        val_sub(way, 1);
        agent_get_slot(rider, agent, slot::PARTNER);
        agent_set_look_target_agent(agent, rider);
        agent_get_slot(leg, rider, slot::LEG);
        agent_get_slot(lead, agent, slot::LEAD);
    ];
    out.extend(speed_of(fast, rider));
    out.extend(code![
        agent_get_position(1, agent);
        agent_get_position(2, rider);
        position_get_y(ahead, 1);
        position_get_y(far, 2);
        store_sub(far, ahead, far);
        assign(ready, 0);
        try_begin();
        eq(leg, 0);
        gt(far, 0);
        val_sub(far, 80);
        val_mul(far, 1000);
        val_mul(lead, fast);
        ge(lead, far);
        assign(ready, 1);
        try_end();
    ]);
    out.extend(strike_when_ready([agent, way, ready, now]));
    out.extend(code![try_end();]);
    out
}

/// Writes down a hit with the speeds of both and where the victim was, or one
/// that a shield has stopped, with the bone -1.
pub(super) fn note_ride(text: i64, stopped: bool) -> Block {
    let (victim, striker, damage, bone, item) = (local(0), local(1), local(2), local(3), local(4));
    let (now, released, ordered, kind) = (local(5), local(6), local(7), local(8));
    let (fast, slow, turn) = (local(9), local(10), local(11));
    let (aside, ahead, turned) = (local(12), local(13), local(14));
    let mut out = code![
        assign(item, reg(0));
        store_trigger_param(victim, 1);
        store_trigger_param(striker, 2);
        store_trigger_param(damage, 3);
    ];
    out.extend(if stopped {
        code![assign(bone, -1);]
    } else {
        code![store_trigger_param(bone, 4); set_trigger_result(0);]
    });
    out.extend(code![
        set_fixed_point_multiplier(100);
        agent_get_slot(kind, striker, slot::KIND);
        gt(kind, 0);
        store_mission_timer_a_msec(now);
        agent_get_slot(released, striker, slot::RELEASED);
        agent_get_slot(ordered, striker, slot::ORDERED);
        store_sub(ordered, released, ordered);
        store_sub(released, now, released);
    ]);
    out.extend(speed_of(fast, striker));
    out.extend(speed_of(slow, victim));
    out.extend(code![
        agent_get_position(1, striker);
        agent_get_position(2, victim);
        position_transform_position_to_local(4, 1, 2);
        position_get_x(aside, 4);
        position_get_y(ahead, 4);
        position_get_rotation_around_z(turn, 1);
        position_get_rotation_around_z(turned, 2);
        val_sub(turn, turned);
        try_begin();
    ]);
    out.push(not(operation(op::agent_is_human, &[victim])));
    out.extend(code![
        // Hits at horses have bones from 100 on.
        val_add(bone, 100);
        try_end();
    ]);
    let values = [
        kind, bone, damage, released, ordered, fast, slow, turn, aside, ahead, item,
    ];
    out.extend(say(text, about::RIDE, &values));
    out
}

impl Builder<'_> {
    fn rides(&mut self, rack: &Rack, id: &'static str, rides: &[Ride]) -> Option<()> {
        let line = self.line;
        let naked = self.troop(&person(&[rack.clothes]))?;
        let (rider, other) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        for (index, ride) in rides.iter().enumerate() {
            let row = FIRST_ROW + index as i64 * BETWEEN_ROWS;
            let troop = self.troop(&ride.who)?;
            let kind = self.kind(ride.name.clone());
            let place = [row - ride.side, BOTTOM, 0];
            // Riders who only pass have no kind, for their horses may hit too.
            gather.extend(self.enter(rider, troop, kind, 0, place));
            gather.extend(code![
                agent_set_slot(rider, slot::ROW, row);
                agent_set_slot(rider, slot::SIDE, ride.side);
                agent_set_slot(rider, slot::LIMIT, ride.limit);
                agent_set_slot(rider, slot::LEAD, ride.lead);
                agent_set_slot(rider, slot::WAY, ride.way.map_or(0, |w| w + 1));
            ]);
            if ride.way.is_some() {
                let weapon = ride.who.items[0];
                gather.extend(code![agent_set_slot(rider, slot::ARMED, weapon);]);
            }
            let (troop, turned) = match &ride.row {
                Some((who, _)) => (self.troop(who)?, 180),
                None => (naked, 180),
            };
            for number in 0..PEOPLE {
                let place = [row, FIRST + number * GAP, turned];
                gather.extend(self.enter(other, troop, kind, 1, place));
                gather.extend(code![agent_ai_set_aggressiveness(other, 0);]);
                if let Some((_, way)) = &ride.row {
                    gather.extend(code![
                        agent_set_slot(other, slot::PARTNER, rider);
                        agent_set_slot(other, slot::WAY, way + 1);
                        agent_set_slot(other, slot::LEAD, ride.lead);
                    ]);
                }
            }
        }
        self.missions.push(Mission {
            id,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 110,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.1, ALWAYS, drive()),
                (0.0, ALWAYS, order_riders()),
                (0.0, ALWAYS, order_standing()),
                (ON_HIT, ALWAYS, note_ride(line, false)),
            ],
        });
        Some(())
    }

    /// Blows from horses that gallop, and at them.
    fn gallops(&mut self, rack: &Rack) -> Option<()> {
        let mut blade = |kind: i64| {
            self.shop.make(SWORD, |item| {
                item.flags = kind | PRIMARY;
                item.weight = 2.0;
                item.stats = [0; 11];
                item.stats[stat::SPEED] = 100;
                item.stats[stat::LENGTH] = 150;
                item.stats[stat::THRUST] = 100;
                item.stats[stat::SWING] = 100;
            })
        };
        let long = blade(ONE_HANDED)?;
        const COUCHES: i64 = 0x8000_0000;
        let mut lance = |couches: bool, damage: i64, speed: i64, weight: f32| {
            self.shop.make("itm_lance", |item| {
                item.flags &= !COUCHES;
                if couches {
                    item.flags |= COUCHES;
                }
                item.weight = weight;
                item.stats = [0; 11];
                item.stats[stat::SPEED] = speed;
                item.stats[stat::LENGTH] = 180;
                item.stats[stat::THRUST] = damage;
            })
        };
        let spear = lance(false, 100, 100, 2.0)?;
        const COUCHED: [i64; 5] = [10, 20, 30, 40, 60];
        let mut lances = [0; COUCHED.len()];
        for (item, damage) in lances.iter_mut().zip(COUCHED) {
            *item = lance(true, damage, 100, 2.0)?;
        }
        let heavy = lance(true, 100, 100, 2.0)?;
        let weighty = lance(true, 20, 100, 6.0)?;
        let slow = lance(true, 20, 60, 2.0)?;
        let fast_horse = self.shop.make("itm_courser", |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::HIT_POINTS] = 200;
            item.stats[stat::SHOT_SPEED] = 60;
        })?;
        let rider = |items: &[i64], horse: i64| {
            person(&[items, &[rack.clothes]].concat())
                .with(flag::HORSE, horse)
                .skilled("skl_riding", 5)
        };
        let limits = [10, 20, 35, NO_LIMIT];
        let ride = |name: &str, who: Person, way: Option<i64>, lead, side, limit| Ride {
            name: format!("{name}, lead {lead}, limit {limit}"),
            who,
            way,
            lead,
            side,
            limit,
            row: None,
        };

        // Light lances, because a heavy one reaches the limit of all damage.
        let mut couches = Vec::new();
        let mut add = |name: &str, who: Person, limit| {
            let name = format!("couches, {name}");
            couches.push(ride(&name, who, None, 0, 70, limit));
        };
        for limit in [22, 24, 27, 31] {
            add("20 damage", rider(&[lances[1]], rack.horse), limit);
        }
        for (lance, damage) in lances.into_iter().zip(COUCHED) {
            let name = format!("{damage} damage");
            add(&name, rider(&[lance], rack.horse), NO_LIMIT);
        }
        let fast = rider(&[lances[1]], fast_horse);
        add("20 damage, fast horse", fast, NO_LIMIT);
        let base = || rider(&[lances[1]], rack.horse);
        let strong = base().skilled("skl_power_strike", 10);
        add("20 damage, power strike 10", strong, NO_LIMIT);
        add("20 damage, strength 60", base().strong(60), NO_LIMIT);
        add("20 damage, 6 kg", rider(&[weighty], rack.horse), NO_LIMIT);
        add("20 damage, speed 60", rider(&[slow], rack.horse), NO_LIMIT);
        self.rides(rack, "couches", &couches)?;

        let mut chops = Vec::new();
        for limit in [10, 20, NO_LIMIT] {
            for lead in [250, 350, 450, 550] {
                let who = rider(&[long], rack.horse);
                chops.push(ride(
                    "rides near, from above",
                    who,
                    Some(OVER),
                    lead,
                    70,
                    limit,
                ));
            }
        }
        self.rides(rack, "chops", &chops)?;

        let mut slashes = Vec::new();
        for limit in limits {
            for lead in [250, 400, 550] {
                let who = rider(&[long], rack.horse);
                slashes.push(ride("rides, slash", who, Some(RIGHT), lead, 150, limit));
            }
        }
        for lead in [300, 500] {
            let who = rider(&[long], fast_horse);
            let name = "rides fast, slash";
            slashes.push(ride(name, who, Some(RIGHT), lead, 150, NO_LIMIT));
        }
        self.rides(rack, "slashes", &slashes)?;

        let mut thrusts = Vec::new();
        for limit in limits {
            for lead in [400, 600, 800] {
                let who = rider(&[spear], rack.horse);
                thrusts.push(ride("rides, lance", who, Some(THRUST), lead, 120, limit));
            }
        }
        for lead in [450, 650] {
            let who = rider(&[spear], fast_horse);
            let name = "rides fast, lance";
            thrusts.push(ride(name, who, Some(THRUST), lead, 120, NO_LIMIT));
        }
        self.rides(rack, "thrusts", &thrusts)?;

        let mut others = Vec::new();
        for limit in [20, NO_LIMIT] {
            for lead in [350, 500] {
                let who = rider(&[long], rack.horse);
                others.push(ride("rides, from above", who, Some(OVER), lead, 130, limit));
            }
        }
        for (horse, limit) in [
            (rack.horse, 35),
            (rack.horse, NO_LIMIT),
            (fast_horse, NO_LIMIT),
        ] {
            let mut who = ride("couches", rider(&[heavy], horse), None, 0, 120, limit);
            if horse == fast_horse {
                who.name.push_str(", fast horse");
            }
            others.push(who);
        }
        for (name, way) in [("slash", RIGHT), ("from above", OVER), ("thrust", THRUST)] {
            for athletics in [0, 10] {
                let who = person(&[rack.base, rack.clothes]).skilled("skl_athletics", athletics);
                let name = format!("runs with athletics {athletics}, {name}");
                others.push(ride(&name, who, Some(way), 350, 80, NO_LIMIT));
            }
        }
        self.rides(rack, "others", &others)?;

        let mut meetings = Vec::new();
        for (name, way) in [("thrust", THRUST), ("from above", OVER), ("slash", RIGHT)] {
            for lead in [300, 450, 600] {
                let mut one = ride(name, rider(&[], rack.horse), None, lead, 120, NO_LIMIT);
                one.name = format!("stands, a rider comes, {}", one.name);
                one.row = Some((person(&[long, rack.clothes]), way));
                meetings.push(one);
            }
        }
        for lead in [300, 450] {
            let mut one = ride("thrust", rider(&[], rack.horse), None, lead, 120, 15);
            one.name = format!("stands, a rider comes, {}", one.name);
            one.row = Some((person(&[long, rack.clothes]), THRUST));
            meetings.push(one);
        }
        self.rides(rack, "meetings", &meetings)
    }

    /// At which moments of the strike other weapons than the one-handed one
    /// are fast, and the same for riders who stand still.
    fn moments(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let naked = person(&[rack.clothes]);
        let mounted = |who: Person| who.with(flag::HORSE, rack.horse).skilled("skl_riding", 5);
        let ways = [(OVER, "from above"), (RIGHT, "slash"), (THRUST, "thrust")];
        let mut on_foot = Vec::new();
        let mut on_horses = Vec::new();
        let pair = |name: String, striker: Person, victim: &Person, ahead, way| Pair {
            name,
            striker,
            victim: victim.clone(),
            ahead,
            victim_turned: 180,
            way,
            hold: 700,
        };
        for (weapon, what) in [
            (Some(rack.two_handed_both), "two-handed"),
            (Some(rack.polearm_both), "polearm"),
            (None, "fists"),
        ] {
            let reach = if weapon.is_some() { 190 } else { 110 };
            for (way, how) in ways {
                for far in (50..=reach).step_by(20) {
                    let mut items: Vec<i64> = weapon.into_iter().collect();
                    items.push(rack.clothes);
                    let name = format!("moment, {what}, {how}, {far} cm");
                    let who = person(&items);
                    on_foot.push(pair(name, who, &naked, [0, far], way));
                }
            }
        }
        let still = mounted(naked.clone());
        for (way, how) in ways {
            for far in (-60..=150).step_by(30) {
                let name = format!("moment, rider, {how}, {far} cm");
                let who = mounted(person(&[rack.base, rack.clothes]));
                on_horses.push(pair(name, who, &still, [130, far], way));
            }
        }
        for (id, pairs) in [("on_foot", on_foot), ("on_horses", on_horses)] {
            let gather = self.duels(&pairs)?;
            self.missions.push(Mission {
                id,
                flags: 0,
                visitors: Vec::new(),
                player: None,
                seconds: 90,
                triggers: vec![
                    (0.5, ONCE, gather),
                    (0.45, ALWAYS, hold_places()),
                    (0.0, ALWAYS, order_blows(None)),
                    (ON_HIT, ALWAYS, note_hit(line)),
                ],
            });
        }
        Some(())
    }

    /// Slashes at people who stand to the side of somebody who looks ahead.
    fn angles(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let naked = self.troop(&person(&[rack.clothes]))?;
        let troop = self.troop(&person(&[rack.base, rack.clothes]))?;
        let (striker, victim) = (local(0), local(1));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut number = 0;
        for (way, how) in [(RIGHT, "from the right"), (2, "from the left")] {
            for angle in (-75_i64..=75).step_by(15) {
                let kind = self.kind(format!("side, {how}, victim at {angle} degrees"));
                let place = [3000 + number % 12 * 1200, 4000 + number / 12 * 2500];
                number += 1;
                let radians = (angle as f64).to_radians();
                let [right, ahead] = [radians.sin(), radians.cos()].map(|v| (v * 110.0) as i64);
                gather.extend(self.enter(striker, troop, kind, 0, [place[0], place[1], 0]));
                let there = [place[0] + right, place[1] + ahead, 180];
                gather.extend(self.enter(victim, naked, kind, 1, there));
                gather.extend(code![agent_ai_set_aggressiveness(victim, 0);]);
                // Somebody far ahead holds the look of the striker.
                let there = [place[0], place[1] + 1200, 180];
                gather.extend(self.enter(victim, naked, kind, 1, there));
                gather.extend(code![
                    agent_ai_set_aggressiveness(victim, 0);
                    agent_set_slot(striker, slot::PARTNER, victim);
                    agent_set_slot(striker, slot::WAY, way + 1);
                    agent_set_slot(striker, slot::HOLD, 700);
                ]);
            }
        }
        self.missions.push(Mission {
            id: "angles",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 70,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// The property "penalty with shield", and whether the grip or the option
    /// for the speed of combat counts first.
    fn penalties(&mut self, rack: &Rack) -> Option<()> {
        const PENALTY: i64 = 1 << 27;
        let line = self.line;
        let naked = person(&[rack.clothes]);
        let mut pairs = Vec::new();
        for (kind, what) in [
            (ONE_HANDED, "one-handed"),
            (TWO_HANDED, "two-handed"),
            (POLEARM, "polearm"),
        ] {
            for (flags, property) in [(0, "plain"), (PENALTY, "penalty with shield")] {
                let weapon = self.shop.make(SWORD, |item| {
                    item.flags = kind | PRIMARY | flags;
                    item.weight = 2.0;
                    item.stats = [0; 11];
                    item.stats[stat::SPEED] = 100;
                    item.stats[stat::LENGTH] = 100;
                    item.stats[stat::THRUST] = 100;
                    item.stats[stat::SWING] = 100;
                })?;
                let who = person(&[weapon, rack.clothes]);
                for (hand, who) in [
                    ("alone", who.clone()),
                    ("shield", who.with(flag::SHIELD, rack.shield)),
                ] {
                    for _ in 0..2 {
                        pairs.push(Pair {
                            name: format!("grip, {what}, {property}, {hand}"),
                            striker: who.clone(),
                            victim: naked.clone(),
                            ahead: [0, 110],
                            victim_turned: 180,
                            way: OVER,
                            hold: 700,
                        });
                    }
                }
            }
        }
        let gather = self.duels(&pairs)?;
        let mission = |id, seconds, gather| Mission {
            id,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(Some(line))),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        };
        self.missions.push(mission("penalties", 60, gather));
        for (id, speed) in [("slow_grip", 0), ("fast_grip", 4)] {
            let pairs = [
                (
                    "polearm of speed 60",
                    person(&[rack.slow_polearm, rack.clothes]),
                ),
                (
                    "polearm of speed 60, shield",
                    person(&[rack.slow_polearm, rack.clothes]).with(flag::SHIELD, rack.shield),
                ),
            ]
            .map(|(what, striker)| Pair {
                name: format!("in the air: {what}, combat speed {speed}"),
                striker,
                victim: naked.clone(),
                ahead: [0, 900],
                victim_turned: 180,
                way: OVER,
                hold: 0,
            });
            let mut gather = code![options_set_combat_speed(speed);];
            gather.extend(self.duels(&pairs)?);
            self.missions.push(mission(id, 30, gather));
        }
        Some(())
    }

    /// Shots in weak rain and in snow, and by riders with little skill.
    fn weather(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let (shooters, _) = self.shooters(rack)?;
        let find = |name: &str| shooters.iter().find(|s| s.name == name);
        let mut people = Vec::new();
        for name in ["bow, power draw 0", "crossbow"] {
            for _ in 0..2 {
                people.push((name.to_owned(), find(name)?.who.clone()));
            }
        }
        for what in ["bow", "crossbow", "javelin"] {
            let rider = find(&format!("{what} on a horse, horse archery 5"))?;
            for level in [0, 1, 2, 3, 4, 5] {
                let mut who = rider.who.clone();
                for skill in &mut who.skills {
                    if skill.0 == "skl_horse_archery" {
                        skill.1 = level;
                    }
                }
                people.push((format!("{what} on a horse, horse archery {level}"), who));
            }
        }
        let naked = self.troop(&person(&[rack.clothes]))?;
        let mut troops = Vec::new();
        for (_, who) in &people {
            troops.push(self.troop(who)?);
        }
        let (archer, victim) = (local(0), local(1));
        for (id, name, kind_of_rain, strength) in [
            ("no_rain", "no rain", 0, 0),
            ("weak_rain", "rain 25", 1, 25),
            ("snow", "snow 100", 2, 100),
        ] {
            let mut gather = code![
                set_fixed_point_multiplier(100);
                team_set_relation(0, 1, -1);
            ];
            for (index, ((what, _), troop)) in people.iter().zip(&troops).enumerate() {
                let kind = self.kind(format!("weather, {what}, {name}"));
                let x = 2000 + index as i64 * 450;
                gather.extend(self.enter(archer, *troop, kind, 0, [x, 5000, 0]));
                gather.extend(self.enter(victim, naked, kind, 1, [x, 6500, 180]));
                gather.extend(code![
                    agent_set_slot(archer, slot::PARTNER, victim);
                    agent_ai_set_aggressiveness(victim, 0);
                ]);
            }
            self.missions.push(Mission {
                id,
                flags: 0,
                visitors: Vec::new(),
                player: None,
                seconds: 45,
                triggers: vec![
                    (0.3, ALWAYS, code![set_rain(kind_of_rain, strength);]),
                    (0.5, ONCE, gather),
                    (0.45, ALWAYS, hold_places()),
                    (0.0, ALWAYS, watch_shooters(line)),
                    (ON_HIT, ALWAYS, note_hit(line)),
                ],
            });
        }
        Some(())
    }

    /// How people stop who arrive.
    fn stops(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100); reset_mission_timer_b();];
        for (index, athletics) in [0, 5, 10].into_iter().enumerate() {
            let who = person(&[rack.clothes]).agile(3);
            let troop = self.troop(&who.skilled("skl_athletics", athletics))?;
            let kind = self.kind(format!("stops: athletics {athletics}"));
            let x = 4000 + index as i64 * 900;
            gather.extend(self.enter(agent, troop, kind, 0, [x, 2500, 0]));
            gather.extend(at(1, [x, 4500], 0));
            gather.extend(code![
                agent_set_scripted_destination(agent, 1, 0);
                agent_set_speed_limit(agent, 100);
            ]);
        }
        self.missions.push(Mission {
            id: "stops",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 12,
            triggers: vec![(0.5, ONCE, gather), (0.0, ALWAYS, watch_runners(line))],
        });
        Some(())
    }

    pub(super) fn riders(&mut self, rack: &Rack) -> Option<()> {
        self.weather(rack)?;
        self.gallops(rack)?;
        self.moments(rack)?;
        self.angles(rack)?;
        self.penalties(rack)?;
        self.stops(rack)
    }
}

//! The same rules for the player, and how damage depends on speed.
//!
//! Computer players may follow other rules than the player does. So the player
//! becomes one troop after another and does what they did. Scripts cannot give
//! the player orders, so somebody has to press the keys: attack again and again
//! in the first missions, then defend, and forward in the last three. The module
//! sees by itself when a blow or a parry begins.
use super::*;

/// What the player does in a mission.
enum Act {
    /// Strikes or shoots at somebody this many centimeters ahead.
    Attack(i64),
    /// Raises the shield again and again.
    Guard,
    /// Holds the shield up while arrows look for its edge.
    Edge,
    /// Holds the shield up until it breaks.
    Wear,
    /// Runs.
    Run,
}

/// Keeps somebody in front of the player, face to face, wherever the player
/// looks.
fn stand_before_player() -> Block {
    let (player, agent, ahead, far) = (local(0), local(1), local(2), local(3));
    let mut out = code![
        set_fixed_point_multiplier(100);
        get_player_agent_no(player);
        agent_set_hit_points(player, 100, 0);
        agent_refill_ammo(player);
    ];
    out.extend(keep_armed(player));
    out.extend(keep_in_hand(player, slot::GUARD, 1));
    out.extend(code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(ahead, agent, slot::AHEAD);
        gt(ahead, 0);
        agent_set_hit_points(agent, 100, 0);
        agent_get_position(1, player);
        position_move_y(1, ahead);
        position_rotate_z(1, 180);
        agent_get_position(2, agent);
        get_distance_between_positions(far, 1, 2);
        agent_set_scripted_destination(agent, 1, 0);
        gt(far, 15);
        agent_set_position(agent, 1);
        try_end();
    ]);
    out
}

/// Writes down how high the left hand of the player is from the moment on when
/// the shield begins to rise.
fn watch_guard(text: i64) -> Block {
    let (agent, now, height, ground, since, kind) =
        (local(0), local(1), local(2), local(3), local(4), local(5));
    let (state, old) = (local(6), local(7));
    let mut out = code![
        store_mission_timer_a_msec(now);
        set_fixed_point_multiplier(1000);
        get_player_agent_no(agent);
        agent_get_slot(kind, agent, slot::KIND);
        gt(kind, 0);
        agent_get_defend_action(state, agent);
        agent_get_slot(old, agent, slot::STATE);
        agent_set_slot(agent, slot::STATE, state);
        gt(state, 0);
        try_begin();
        eq(old, 0);
        agent_set_slot(agent, slot::ORDERED, now);
        try_end();
        agent_get_slot(since, agent, slot::ORDERED);
        store_sub(since, now, since);
        is_between(since, 0, 600);
        agent_get_position(1, agent);
        position_get_z(ground, 1);
        agent_get_bone_position(2, agent, LEFT_HAND, 1);
        position_get_z(height, 2);
        val_sub(height, ground);
    ];
    out.extend(say(text, about::GUARD, &[kind, since, height, agent]));
    out
}

fn refill_players_shield() -> Block {
    let player = local(0);
    code![
        get_player_agent_no(player);
        agent_refill_wielded_shield_hit_points(player);
    ]
}

/// Sends an arrow at the player from somebody ahead, a little further to the
/// side each time.
fn look_for_players_edges([bow, arrows]: [i64; 2]) -> Block {
    let (agent, aside, player) = (local(0), local(1), local(2));
    let [bow, arrows] = [bow, arrows].map(|i| tagged(ITEM, i as usize));
    let mut out = code![
        set_fixed_point_multiplier(100);
        get_player_agent_no(player);
        try_for_agents(agent);
        agent_is_human(agent);
    ];
    out.push(not(operation(op::agent_slot_eq, &[agent, slot::ASIDE, 0])));
    out.extend(code![
        agent_get_slot(aside, agent, slot::ASIDE);
        val_add(aside, 4);
        try_begin();
        gt(aside, WIDEST);
        assign(aside, -WIDEST);
        try_end();
        agent_set_slot(agent, slot::ASIDE, aside);
        agent_get_position(1, player);
        position_move_y(1, 800);
        position_rotate_z(1, 180);
        position_move_z(1, 125);
        position_move_x(1, aside);
        add_missile(agent, 1, 6000, bow, 0, arrows, 0);
        try_end();
    ]);
    out
}
impl Builder<'_> {
    /// Blows from every distance that reach their victims early or late, so
    /// fast and slow. Three modules have three powers of the speed.
    pub(super) fn reaches(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut pairs = Vec::new();
        for way in [OVER, RIGHT, THRUST] {
            for ahead in (50..=190).step_by(10) {
                pairs.push(Pair {
                    name: format!("reach {ahead}, way {way}"),
                    striker: person(&[rack.base, rack.clothes]),
                    victim: person(&[rack.clothes]),
                    ahead: [0, ahead],
                    victim_turned: 180,
                    way,
                    hold: 700,
                });
            }
        }
        let gather = self.duels(&pairs)?;
        self.missions.push(Mission {
            id: "reaches",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 150,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// How long blows of all directions take.
    pub(super) fn ways(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut pairs = Vec::new();
        for way in 0..4 {
            for points in [100, 450] {
                pairs.push(Pair {
                    name: format!("in the air: way {way}, proficiency {points}"),
                    striker: person(&[rack.base, rack.clothes]).trained(points),
                    victim: person(&[rack.clothes]),
                    ahead: [0, 900],
                    victim_turned: 180,
                    way,
                    hold: 0,
                });
            }
        }
        let gather = self.duels(&pairs)?;
        self.missions.push(Mission {
            id: "ways",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 15,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(Some(line))),
            ],
        });
        Some(())
    }

    /// A troop for the player. What the player owns is worn as it lies in the
    /// bag: weapons in the first four places, armor in the sixth.
    pub(super) fn player_troop(&mut self, who: &Person) -> Option<i64> {
        const BODY_ARMOR: i64 = 0xd;
        let mut who = who.clone();
        who.flags |= flag::HERO;
        let troop = self.troop(&who)?;
        let first = self.shop.module.items.len();
        let mut bag = vec![[-1, 0]; 64];
        let mut weapons = 0;
        for &item in &who.items {
            let kind = self.shop.items.get(item as usize - first)?.flags & 0xff;
            if kind == BODY_ARMOR {
                bag[5] = [item, 0];
            } else {
                bag[weapons] = [item, 0];
                weapons += 1;
            }
        }
        self.troops.last_mut()?.inventory = bag;
        Some(troop)
    }

    fn player(
        &mut self,
        rack: &Rack,
        bow: [i64; 2],
        [name, seconds]: [&str; 2],
        who: Person,
        act: Act,
    ) -> Option<()> {
        let line = self.line;
        let speed = name.strip_prefix("combat speed ");
        let speed = speed.and_then(|s| s.parse().ok()).unwrap_or(2);
        let naked = self.troop(&person(&[rack.clothes]))?;
        let striker = self.troop(&person(&[rack.base, rack.clothes]))?;
        let troop = self.player_troop(&who)?;
        let kind = self.kind(format!("{name}, the player"));
        let (player, other) = (local(0), local(1));
        let [x, y] = [6000, 4000];
        let mut gather = code![
            set_fixed_point_multiplier(100);
            options_set_combat_speed(speed);
            team_set_relation(0, 1, -1);
            reset_mission_timer_b();
        ];
        gather.extend(at(1, [x, y], 0));
        gather.extend(code![
            get_player_agent_no(player);
            agent_set_position(player, 1);
            agent_set_team(player, 0);
            agent_set_slot(player, slot::KIND, kind);
            agent_set_slot(player, slot::PLACE[0], x);
            agent_set_slot(player, slot::PLACE[1], y);
            agent_set_max_hit_points(player, 20_000, 1);
            agent_set_hit_points(player, 100, 0);
        ]);
        // The player comes in with empty hands.
        let first = self.shop.module.items.len();
        for &item in &who.items {
            let slot = match self.shop.items.get(item as usize - first)?.flags & 0xff {
                2..=4 | 8..=10 => slot::ARMED,
                7 => slot::GUARD,
                _ => continue,
            };
            gather.extend(code![
                agent_set_slot(player, slot, item);
                agent_set_wielded_item(player, item);
            ]);
        }
        let slots: Vec<i64> = (0..6).map(|s| local(10 + s)).collect();
        for (at, slot) in slots.iter().enumerate() {
            gather.extend(code![agent_get_item_slot(*slot, player, at as i64);]);
        }
        gather.extend(say(line, about::EQUIPMENT, &[vec![kind], slots].concat()));

        let (who, speed) = (local(20), local(21));
        gather.extend(code![
            agent_get_troop_id(who, player);
            options_get_combat_speed(speed);
        ]);
        let mut questions = vec![
            (op::store_proficiency_level, 0),
            (op::store_attribute_level, 0),
        ];
        for skill in ["power_strike", "power_draw", "shield", "athletics"] {
            let id = format!("skl_{skill}");
            let number = (self.shop.module.skills.iter()).position(|s| s.id == id)?;
            questions.push((op::store_skill_level, tagged(SKILL, number)));
        }
        let mut values = vec![kind, speed];
        for (place, (read, what)) in (22..).zip(questions) {
            // Skills are asked the other way round.
            let arguments = if read == op::store_skill_level {
                [local(place), what, who]
            } else {
                [local(place), who, what]
            };
            gather.push(operation(read, &arguments));
            values.push(local(place));
        }
        gather.extend(say(line, about::PLAYER, &values));

        let mut triggers = Vec::new();
        let ahead = match act {
            Act::Attack(ahead) => ahead,
            Act::Edge => 900,
            Act::Wear => 110,
            Act::Guard | Act::Run => 0,
        };
        if ahead > 0 {
            let troop = if matches!(act, Act::Wear) {
                striker
            } else {
                naked
            };
            gather.extend(self.enter(other, troop, kind, 1, [x, y + ahead, 180]));
            gather.extend(code![
                agent_ai_set_aggressiveness(other, 0);
                agent_set_slot(other, slot::AHEAD, ahead);
                agent_set_slot(other, slot::PARTNER, player);
            ]);
        }
        let look = match act {
            Act::Attack(_) => {
                gather.extend(code![
                    agent_set_slot(other, slot::PARTNER, 0);
                    agent_set_slot(player, slot::PARTNER, other);
                ]);
                watch_shooters(line)
            }
            Act::Guard => watch_guard(line),
            Act::Edge => {
                gather.extend(code![agent_set_slot(other, slot::ASIDE, -WIDEST);]);
                triggers.push((0.25, ALWAYS, look_for_players_edges(bow)));
                refill_players_shield()
            }
            Act::Wear => {
                gather.extend(code![
                    agent_set_slot(other, slot::WAY, OVER + 1);
                    agent_set_slot(other, slot::HOLD, 700);
                ]);
                order_blows(None)
            }
            Act::Run => watch_runners(line),
        };
        triggers.insert(0, (0.5, ONCE, gather));
        triggers.push((0.45, ALWAYS, stand_before_player()));
        triggers.push((0.0, ALWAYS, look));
        triggers.push((ON_HIT, ALWAYS, note_hit(line)));
        self.missions.push(Mission {
            id: "player",
            flags: 0,
            visitors: Vec::new(),
            player: Some(troop),
            seconds: seconds.parse().ok()?,
            triggers,
        });
        Some(())
    }

    pub(super) fn players(&mut self, rack: &Rack) -> Option<()> {
        let (shooters, bow) = self.shooters(rack)?;
        let base = || person(&[rack.base, rack.clothes]);
        let long = || person(&[rack.polearm, rack.clothes]).with(flag::SHIELD, rack.shield);
        let air = || Act::Attack(900);
        let near = || Act::Attack(110);
        let strike = "skl_power_strike";
        let mut add = |name: &str, seconds: &str, who: Person, act: Act| {
            self.player(rack, bow, [name, seconds], who, act)
        };
        for speed in 0..=4 {
            add(&format!("combat speed {speed}"), "14", base(), air())?;
        }
        let master = base().trained(450);
        add("in the air: proficiency 450", "14", master.clone(), air())?;
        add("in the air: polearm, shield", "14", long(), air())?;

        add("base", "36", base(), near())?;
        add("power strike 10", "36", base().skilled(strike, 10), near())?;
        add("proficiency 450", "36", master, near())?;
        add("strength 60", "36", base().strong(60), near())?;
        add("polearm, shield", "36", long(), near())?;

        let names = [
            "bow, power draw 0",
            "bow, power draw 10",
            "bow that needs 3, power draw 10",
            "crossbow",
            "javelin, power throw 10",
        ];
        for shooter in shooters.iter().filter(|s| names.contains(&s.name.as_str())) {
            add(&shooter.name, "36", shooter.who.clone(), Act::Attack(1500))?;
        }

        for (speed, shield) in [
            (100, rack.shield),
            (60, rack.slow_shield),
            (150, rack.fast_shield),
        ] {
            for level in [0, 10] {
                let name = format!("raises a shield of speed {speed}, skill {level}");
                let who = base().with(flag::SHIELD, shield);
                let who = who.skilled("skl_shield", level);
                add(&name, "14", who, Act::Guard)?;
            }
        }
        for level in [0, 10] {
            let who = base().with(flag::SHIELD, rack.shield);
            let who = who.skilled("skl_shield", level);
            let name = format!("width of a shield, skill {level}");
            add(&name, "44", who, Act::Edge)?;
        }
        let (_, worn) = rack.worn_shields[0];
        let who = base().with(flag::SHIELD, worn).skilled("skl_shield", 3);
        add("wears out: resistance 0, skill 3", "75", who, Act::Wear)?;
        let bare = || person(&[rack.clothes]).agile(3);
        let mut runners = vec![("nothing", bare())];
        runners.push(("athletics 10", bare().skilled("skl_athletics", 10)));
        runners.push(("agility 30", bare().agile(30)));
        for (name, who) in runners {
            add(&format!("runs: {name}"), "12", who, Act::Run)?;
        }
        Some(())
    }
}

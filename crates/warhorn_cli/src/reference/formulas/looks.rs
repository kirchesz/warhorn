//! What has to be seen: where sheathed items sit, the bar of things that are
//! hit, and a presentation that listens to the mouse. And what the first run
//! about events left open: blows that crush, and the hit points of props that
//! stand in scenes of Native.
use warhorn_formats::text::SceneProp;

use super::events::{
    BAR, BREAKS, CRUSHES, LARGE_BAG, MOVES, ON_PROP_END, ON_PROP_HIT, hold_blocks, note_prop,
};
use super::*;

const ON_LOAD: f32 = -60.0;
const ON_FRAME: f32 = -61.0;
const ON_HOVER: f32 = -63.0;
const ON_CLICK: f32 = -64.0;
const ON_CHANGE: f32 = -65.0;

pub(super) const ABDOMEN: i64 = 0;
const THORAX: i64 = 8;

/// The people before the camera: seconds for each group, and where they are.
const SHOW: i64 = 4;
const APART: i64 = 110;
const ROWS: i64 = 900;

/// Slots of agents for strikers who run at their victims.
const START: i64 = 35;

fn global(number: i64) -> i64 {
    reg(OVERLAYS + number)
}
/// The first register for the numbers of overlays. Nothing else uses them.
const OVERLAYS: i64 = 55;

/// A turn round an axis, in hundredths of a degree.
#[derive(Clone, Copy)]
pub(super) enum Turn {
    X(f64),
    Y(f64),
    Z(f64),
}
pub(super) use Turn::{X, Y, Z};

/// Radians as degrees.
pub(super) const fn rad(angle: f64) -> f64 {
    angle * 180.0 / std::f64::consts::PI
}

#[derive(Clone, Copy)]
pub(super) struct Way {
    /// The number among the capabilities of an item.
    pub number: i64,
    pub bone: i64,
    /// In centimeters.
    pub offset: [i64; 3],
    pub turns: &'static [Turn],
    /// Moves along the item: this part of its length and centimeters.
    pub shift: Option<[i64; 2]>,
}

/// The table of `docs/specs/items.md`, "Where sheathed items sit".
const WAYS: [Way; 19] = [
    Way {
        number: 0x01,
        bone: ABDOMEN,
        offset: [24, 10, 10],
        turns: &[Y(88.2), Z(rad(-2.2)), X(rad(0.12)), Y(rad(-0.2))],
        shift: None,
    },
    Way {
        number: 0x02,
        bone: ABDOMEN,
        offset: [21, 12, 14],
        turns: &[Y(82.8), Z(rad(1.0)), Y(rad(3.34))],
        shift: Some([-1, 30]),
    },
    Way {
        number: 0x0c,
        bone: ABDOMEN,
        offset: [21, 12, 14],
        turns: &[Y(82.8), Z(rad(1.0)), Y(rad(3.34))],
        shift: Some([-1, 10]),
    },
    Way {
        number: 0x03,
        bone: ABDOMEN,
        offset: [4, 25, 15],
        turns: &[Y(9.0), Z(rad(-2.5)), Y(rad(-0.05))],
        shift: None,
    },
    Way {
        number: 0x04,
        bone: ABDOMEN,
        offset: [-4, 25, 15],
        turns: &[Y(-189.0), Z(rad(-2.5)), Y(rad(0.05))],
        shift: None,
    },
    Way {
        number: 0x21,
        bone: ABDOMEN,
        offset: [23, 15, 23],
        turns: &[Y(-82.8), Z(rad(1.5)), Y(rad(-0.2))],
        shift: None,
    },
    Way {
        number: 0x22,
        bone: ABDOMEN,
        offset: [5, 19, 24],
        turns: &[Y(-126.0), Z(rad(1.8)), Y(rad(-0.2))],
        shift: None,
    },
    Way {
        number: 0x0b,
        bone: ABDOMEN,
        offset: [25, 3, -10],
        turns: &[Y(-252.0), X(rad(-0.25)), Z(-48.6)],
        shift: None,
    },
    Way {
        number: 0x07,
        bone: ABDOMEN,
        offset: [-23, 5, 0],
        turns: &[Y(82.8), Z(rad(0.5)), Y(rad(-0.05)), X(rad(0.2))],
        shift: None,
    },
    Way {
        number: 0x06,
        bone: ABDOMEN,
        offset: [-5, 3, -19],
        turns: &[Y(9.0), Z(rad(1.1)), Y(180.0)],
        shift: None,
    },
    Way {
        number: 0x08,
        bone: THORAX,
        offset: [-5, 2, -17],
        turns: &[Z(21.6)],
        shift: None,
    },
    Way {
        number: 0x11,
        bone: THORAX,
        offset: [-19, 29, -17],
        turns: &[Z(-147.6)],
        shift: None,
    },
    Way {
        number: 0x10,
        bone: THORAX,
        offset: [-19, 29, -17],
        turns: &[Z(32.4), Y(180.0)],
        shift: Some([-1, 30]),
    },
    Way {
        number: 0x17,
        bone: THORAX,
        offset: [-19, 29, -17],
        turns: &[Z(32.4)],
        shift: Some([0, -67]),
    },
    Way {
        number: 0x16,
        bone: THORAX,
        offset: [-5, 0, -19],
        turns: &[Z(-32.4), Y(-90.0)],
        shift: None,
    },
    Way {
        number: 0x15,
        bone: THORAX,
        offset: [19, 34, -15],
        turns: &[Z(-32.4), Y(81.0), Z(rad(0.1))],
        shift: Some([-1, -50]),
    },
    Way {
        number: 0x12,
        bone: THORAX,
        offset: [-19, 4, -18],
        turns: &[Y(189.0), Z(63.0)],
        shift: None,
    },
    Way {
        number: 0x13,
        bone: THORAX,
        offset: [-22, -6, -20],
        turns: &[Y(-179.82), Z(63.0)],
        shift: None,
    },
    Way {
        number: 0x18,
        bone: THORAX,
        offset: [-6, 18, -20],
        turns: &[Y(-189.0), Z(90.0)],
        shift: None,
    },
];

/// How the turns may be meant: one after another round the axes of the item or
/// those of the bone, each way round.
const MEANINGS: i64 = 4;

/// Moves position 1 from a bone to where the item should be.
fn hang(way: &Way, length: i64, meaning: i64) -> Block {
    let [x, y, z] = way.offset;
    let mut out = code![position_move_x(1, x); position_move_y(1, y); position_move_z(1, z);];
    let mut turns = way.turns.to_vec();
    // Turns round fixed axes are the same as those round moving ones backwards.
    if meaning % 2 == 1 {
        turns.reverse();
    }
    let sign = if meaning >= 2 { -100.0 } else { 100.0 };
    for turn in turns {
        let (code, angle) = match turn {
            X(a) => (op::position_rotate_x_floating, a),
            Y(a) => (op::position_rotate_y_floating, a),
            Z(a) => (op::position_rotate_z_floating, a),
        };
        out.push(operation(code, &[1, (angle * sign).round() as i64]));
    }
    if let Some([part, more]) = way.shift {
        out.extend(code![position_move_y(1, part * length + more);]);
    }
    out
}

/// Like a maul with damage 100 and 6 kg, at a light shield.
#[derive(Clone, Copy)]
struct Hammer {
    like: &'static str,
    kind: i64,
    damage: i64,
    /// 0 cuts, 1 pierces, 2 is blunt.
    sort: i64,
    thrust: i64,
    weight: f32,
    speed: i64,
    strength: i64,
    power: i64,
    proficiency: i64,
    way: i64,
    /// Resistance and weight of the shield, or else a sword blocks.
    shield: Option<(i64, f32)>,
    sword: f32,
}

const MAUL: Hammer = Hammer {
    like: "itm_maul",
    kind: TWO_HANDED | BOTH_HANDS,
    damage: 100,
    sort: 0,
    thrust: 0,
    weight: 6.0,
    speed: 100,
    strength: 10,
    power: 0,
    proficiency: 100,
    way: OVER,
    shield: Some((0, 0.25)),
    sword: 1.5,
};

impl Builder<'_> {
    /// Four people for each way to carry something, and at each of them a prop
    /// with the same mesh where the table says, once for each meaning. Beside a
    /// way stands the item that has to be carried so, if no item is by itself.
    pub(super) fn carry(&mut self, id: &'static str, ways: &[(Way, Option<&str>)]) -> Option<()> {
        let clothes = self.shop.make("itm_leather_jerkin", |item| {
            item.stats = [0; 11];
        })?;
        let mut plain = |like: &str| {
            self.shop.make(like, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                // Never seen while it is put away.
                item.capabilities &= !(0x7f << 28);
            })
        };
        let bow = plain("itm_war_bow")?;
        let crossbow = plain("itm_crossbow")?;
        let sword = plain(SWORD)?;
        let (agent, thing, hour) = (local(0), local(1), local(2));
        let mut gather = code![set_fixed_point_multiplier(100);];
        let mut follow = code![set_fixed_point_multiplier(100);];
        let first = self.shop.module.scene_props.len() as i64;
        for (group, (way, like)) in (0_i64..).zip(ways) {
            let items = self.shop.module.items.iter();
            let (item, picture) = items.clone().enumerate().find_map(|(index, item)| {
                let carried = match like {
                    Some(like) => item.id == *like,
                    None => item.capabilities >> 28 & 0x7f == way.number,
                };
                let sheath = item.meshes.iter().find(|(_, bits)| *bits as u64 >> 60 == 3);
                let mesh = sheath.or(item.meshes.first())?;
                // Shields with a coat of arms are gray as props.
                let plain = !mesh.0.starts_with("tableau") || way.number == 0x18 || like.is_some();
                (carried && plain).then(|| (index, mesh.0.clone()))
            })?;
            let length = self.shop.module.items[item].stats[stat::LENGTH];
            let kind = self.shop.module.items[item].flags & 0xff;
            let name = self.shop.module.items[item].id.clone();
            let copy = self.shop.make(&name, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.capabilities &= !(0x7f << 28);
                item.capabilities |= way.number << 28;
            })?;
            let prop = first + self.props.len() as i64;
            self.props.push(SceneProp {
                id: format!("spr_warhorn_{id}_{group}"),
                flags: MOVES,
                hit_points: 0,
                mesh: picture.clone(),
                body: "0".to_owned(),
                triggers: Vec::new(),
            });
            // Quivers and shields only show on those who have a weapon for them.
            let mut things = vec![copy, clothes];
            match kind {
                5 => things.push(bow),
                6 => things.push(crossbow),
                7 => things.push(sword),
                _ => {}
            }
            let who = Person {
                flags: flag::ARMOR | flag::SHIELD | flag::RANGED,
                ..person(&things)
            };
            let troop = self.troop(&who)?;
            self.kind(format!(
                "way {:#x}: {name}, mesh {picture}, length {length}, type {kind}, group {group}",
                way.number
            ));
            let back = way.bone == THORAX || way.number == 0x06;
            for meaning in 0..MEANINGS {
                let place = [5000 + meaning * APART, 3000 + group * ROWS];
                // Things on the back are shown from behind.
                let turned = if back { 0 } else { 180 };
                gather.extend(self.enter(agent, troop, 0, 0, [place[0], place[1], turned]));
                let slot = group * MEANINGS + meaning;
                gather.extend(code![
                    agent_set_wielded_item(agent, -1);
                    agent_set_slot(agent, slot::STATE, slot + 1);
                    agent_ai_set_aggressiveness(agent, 0);
                    spawn_scene_prop(prop);
                    assign(thing, reg(0));
                    agent_set_slot(agent, slot::PARTNER, thing);
                ]);
            }
            follow.extend(code![
                try_for_agents(agent);
                agent_is_human(agent);
                agent_get_slot(hour, agent, slot::STATE);
                is_between(hour, group * MEANINGS + 1, (group + 1) * MEANINGS + 1);
                val_sub(hour, group * MEANINGS + 1);
                agent_get_slot(thing, agent, slot::PARTNER);
                agent_get_bone_position(1, agent, way.bone, 1);
                try_begin();
            ]);
            for meaning in 0..MEANINGS {
                if meaning > 0 {
                    follow.extend(code![else_try();]);
                }
                follow.extend(code![eq(hour, meaning);]);
                follow.extend(hang(way, length, meaning));
            }
            follow.extend(code![
                try_end();
                prop_instance_set_position(thing, 1);
                try_end();
            ]);
        }
        let groups = ways.len() as i64;
        // Keeps them where they are, with nothing in the hands.
        let mut hold = code![
            set_fixed_point_multiplier(100);
            try_for_agents(agent);
            agent_is_human(agent);
            agent_slot_ge(agent, slot::STATE, 1);
            agent_set_wielded_item(agent, -1);
            agent_get_slot(thing, agent, slot::PLACE[0]);
            init_position(1);
            position_set_x(1, thing);
            agent_get_slot(thing, agent, slot::PLACE[1]);
            position_set_y(1, thing);
            agent_get_slot(thing, agent, slot::TURNED);
            position_rotate_z(1, thing);
            position_set_z_to_ground_level(1);
            agent_set_position(agent, 1);
            agent_set_scripted_destination(agent, 1, 0);
            try_end();
        ];
        let (now, player) = (local(3), local(4));
        hold.extend(code![
            store_mission_timer_a(now);
            val_sub(now, 4);
            val_max(now, 0);
            val_div(now, SHOW);
            val_min(now, groups - 1);
            val_mul(now, ROWS);
            val_add(now, 3000 - 330);
            get_player_agent_no(player);
        ]);
        hold.extend(at(1, [24_000, 500], 0));
        hold.extend(code![agent_set_position(player, 1);]);
        hold.extend(at(1, [5000 + APART * 3 / 2, 0], 0));
        hold.extend(code![
            position_set_y(1, now);
            position_set_z_to_ground_level(1);
            position_move_z(1, 125);
            mission_cam_set_mode(1, 0, 0);
            mission_cam_set_position(1);
            mission_cam_set_aperture(60);
        ]);
        self.missions.push(Mission {
            id,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 4 + groups * SHOW + 4,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.2, ALWAYS, hold),
                (0.0, ALWAYS, follow),
            ],
        });
        Some(())
    }

    /// Things with and without a bar, close to the player, who may strike too.
    fn bars(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let first = self.shop.module.scene_props.len() as i64 + self.props.len() as i64;
        let kinds = [("with a bar", BREAKS | BAR), ("without a bar", BREAKS)];
        for (index, (_, flags)) in kinds.iter().enumerate() {
            let on = |interval| Trigger {
                interval,
                operations: note_prop(line, interval),
            };
            self.props.push(SceneProp {
                id: format!("spr_warhorn_bar_{index}"),
                flags: *flags,
                hit_points: 0,
                mesh: "arena_archery_target_b".to_owned(),
                body: "bo_arena_archery_target_b".to_owned(),
                triggers: vec![on(ON_PROP_HIT), on(ON_PROP_END)],
            });
        }
        let knife = self.shop.make(SWORD, |item| {
            item.flags = ONE_HANDED | PRIMARY;
            item.stats = [0; 11];
            item.stats[stat::SPEED] = 100;
            item.stats[stat::LENGTH] = 100;
            item.stats[stat::SWING] = 20;
        })?;
        let feed =
            |shop: &mut Shop, like: &str| shop.make(like, |item| item.stats[stat::DIFFICULTY] = 0);
        let bow = feed(&mut self.shop, "itm_war_bow")?;
        let arrows = feed(&mut self.shop, "itm_arrows")?;
        let striker = self.troop(&person(&[knife, rack.clothes]))?;
        let naked = self.troop(&person(&[rack.clothes]))?;
        let player = self.troop(&Person {
            flags: flag::HERO | flag::ARMOR,
            ..person(&[knife, rack.clothes])
        })?;
        let (agent, victim, thing) = (local(0), local(1), local(2));
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let mut put = |kind: i64, number: i64, x: i64, y: i64| {
            gather.extend(at(1, [x, y], 180));
            gather.extend(code![
                set_spawn_position(1);
                spawn_scene_prop(first + kind);
                assign(thing, reg(0));
                scene_prop_set_slot(thing, slot::KIND, number);
                scene_prop_set_hit_points(thing, 300);
            ]);
        };
        // Before the player, before two strikers, and one for arrows.
        put(0, 1, 5000, 5110);
        put(0, 2, 5300, 5510);
        put(1, 3, 5600, 5510);
        put(0, 4, 4600, 5510);
        for (x, shoots) in [(5300, false), (5600, false), (4600, true)] {
            let back = if shoots { 4900 } else { 5400 };
            gather.extend(self.enter(agent, striker, 1, 0, [x, back, 0]));
            gather.extend(self.enter(victim, naked, 0, 1, [x, 6200, 180]));
            gather.extend(code![
                agent_ai_set_aggressiveness(victim, 0);
                agent_set_slot(agent, slot::PARTNER, victim);
                agent_set_slot(agent, slot::HOLD, 700);
            ]);
            if shoots {
                gather.extend(code![agent_set_slot(agent, slot::SPEED, 60);]);
            } else {
                gather.extend(code![agent_set_slot(agent, slot::WAY, OVER + 1);]);
            }
        }
        gather.extend(code![get_player_agent_no(agent);]);
        gather.extend(at(1, [5000, 5000], 0));
        gather.extend(code![
            agent_set_position(agent, 1);
            agent_equip_item(agent, knife);
            agent_set_wielded_item(agent, knife);
        ]);
        self.missions.push(Mission {
            id: "bars",
            flags: 0,
            visitors: Vec::new(),
            player: Some(player),
            seconds: 40,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (4.0, ALWAYS, launch([bow, arrows])),
            ],
        });
        Some(())
    }

    /// Blows that may crush, with weapons of Native and from a run.
    fn crushers(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut shield = |weight: f32| {
            self.shop.make("itm_tab_shield_round_a", |item| {
                item.stats[stat::BODY] = 0;
                item.stats[stat::HIT_POINTS] = 5000;
                item.stats[stat::DIFFICULTY] = 0;
                item.stats[stat::SPEED] = 100;
                item.weight = weight;
                item.triggers = vec![Trigger {
                    interval: ON_SHIELD_HIT,
                    operations: note_shield_hit(line, false),
                }];
            })
        };
        let (light, heavy) = (shield(0.25)?, shield(6.0)?);
        let mut hammer = |kind: i64, both: i64, damage: i64, weight: f32, blunt: i64| {
            self.shop.make("itm_maul", |item| {
                item.flags = kind | PRIMARY | both | CRUSHES;
                item.weight = weight;
                item.stats = [0; 11];
                item.stats[stat::SPEED] = 100;
                item.stats[stat::LENGTH] = 100;
                item.stats[stat::SWING] = damage | blunt << 8;
            })
        };
        const BLUNT: i64 = 2;
        let hammers = [
            (
                "two hands, 2 kg",
                hammer(TWO_HANDED, BOTH_HANDS, 100, 2.0, BLUNT)?,
            ),
            (
                "two hands, 6 kg",
                hammer(TWO_HANDED, BOTH_HANDS, 100, 6.0, BLUNT)?,
            ),
            (
                "two hands, 20 kg",
                hammer(TWO_HANDED, BOTH_HANDS, 100, 20.0, BLUNT)?,
            ),
            (
                "two hands, 6 kg, damage 30",
                hammer(TWO_HANDED, BOTH_HANDS, 30, 6.0, BLUNT)?,
            ),
            (
                "two hands, 6 kg, cuts",
                hammer(TWO_HANDED, BOTH_HANDS, 100, 6.0, 0)?,
            ),
            (
                "one hand, 6 kg, blunt",
                hammer(ONE_HANDED, 0, 100, 6.0, BLUNT)?,
            ),
            (
                "polearm, 6 kg",
                hammer(POLEARM, BOTH_HANDS, 100, 6.0, BLUNT)?,
            ),
        ];
        let mut arms: Vec<(String, i64)> = Vec::new();
        for (name, item) in hammers {
            arms.push((name.to_owned(), item));
        }
        for name in ["itm_maul", "itm_sledgehammer", "itm_warhammer"] {
            let item = self.shop.make(name, |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.flags |= PRIMARY;
            })?;
            arms.push((name.to_owned(), item));
        }
        let with = |weapon: i64, strength: i64| person(&[weapon, rack.clothes]).strong(strength);
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        let (striker, victim) = (local(0), local(1));
        let mut number = 0;
        for (name, weapon) in &arms {
            for (how, run, guard) in [
                ("standing, light shield", 0, Some(light)),
                ("running, light shield", 1, Some(light)),
                ("running, heavy shield", 1, Some(heavy)),
                ("running, sword", 1, None),
            ] {
                let kind = self.kind(format!("crush again: {name}, {how}"));
                let place = [4000 + number % 10 * 900, 4000 + number / 10 * 1200, 0];
                number += 1;
                let troop = self.troop(&with(*weapon, 15))?;
                let other = match guard {
                    Some(shield) => with(rack.base, 10).with(flag::SHIELD, shield),
                    None => with(rack.base, 10),
                };
                let other = self.troop(&other)?;
                gather.extend(self.enter(striker, troop, kind, 0, place));
                let ahead = if run == 1 { 500 } else { 110 };
                let there = [place[0], place[1] + ahead, 180];
                gather.extend(self.enter(victim, other, kind, 1, there));
                gather.extend(code![
                    agent_ai_set_aggressiveness(victim, 0);
                    agent_set_slot(victim, events::BLOCKS, 1);
                    agent_set_slot(victim, slot::ARMED, rack.base);
                    agent_set_slot(striker, slot::PARTNER, victim);
                    agent_set_slot(striker, slot::HOLD, 700);
                ]);
                if run == 1 {
                    gather.extend(code![
                        agent_set_slot(striker, START, 1);
                        agent_set_slot(striker, slot::ROW, 1);
                    ]);
                } else {
                    gather.extend(code![agent_set_slot(striker, slot::WAY, OVER + 1);]);
                }
            }
        }
        self.missions.push(Mission {
            id: "crushers",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 75,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (0.0, ALWAYS, run_and_strike()),
                (0.1, ALWAYS, hold_blocks()),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// Standing strikers whose weapons differ in one thing each, to find what
    /// decides that a blow crushes.
    fn hammers(&mut self, rack: &Rack) -> Option<()> {
        let base = MAUL;
        let mut all = vec![("maul".to_owned(), base)];
        let mut add = |name: String, hammer: Hammer| all.push((name, hammer));
        let sword = Hammer {
            like: SWORD,
            ..base
        };
        add("moves of a sword".to_owned(), sword);
        let kind = ONE_HANDED;
        add(
            "one hand, moves of a sword".to_owned(),
            Hammer { kind, ..sword },
        );
        add(
            "one hand, moves of a maul".to_owned(),
            Hammer { kind, ..base },
        );
        add(
            "thrust 100".to_owned(),
            Hammer {
                thrust: 100,
                ..base
            },
        );
        for way in [RIGHT, 2] {
            add(format!("way {way}"), Hammer { way, ..base });
        }
        for damage in [36, 40, 44, 48, 52, 60, 75, 150, 250] {
            add(format!("damage {damage}"), Hammer { damage, ..base });
        }
        for weight in [1.0, 2.0, 4.0, 9.0, 15.0] {
            let damage = 44;
            add(
                format!("damage 44, {weight} kg"),
                Hammer {
                    damage,
                    weight,
                    ..base
                },
            );
        }
        for strength in [30, 60] {
            let damage = 40;
            add(
                format!("damage 40, strength {strength}"),
                Hammer {
                    damage,
                    strength,
                    ..base
                },
            );
        }
        let power = 5;
        add(
            "damage 40, power strike 5".to_owned(),
            Hammer {
                damage: 40,
                power,
                ..base
            },
        );
        for speed in [60, 80, 130] {
            let damage = 48;
            add(
                format!("damage 48, speed {speed}"),
                Hammer {
                    damage,
                    speed,
                    ..base
                },
            );
        }
        for (resistance, weight) in [(20, 0.25), (50, 0.25), (0, 2.0), (0, 6.0), (0, 20.0)] {
            for damage in [48, 100] {
                let shield = Some((resistance, weight));
                add(
                    format!("damage {damage}, shield of {weight} kg, resistance {resistance}"),
                    Hammer {
                        damage,
                        shield,
                        ..base
                    },
                );
            }
        }
        for sword in [0.5, 1.5, 6.0] {
            for damage in [25, 48, 100] {
                add(
                    format!("damage {damage}, sword of {sword} kg"),
                    Hammer {
                        damage,
                        sword,
                        shield: None,
                        ..base
                    },
                );
            }
        }
        self.swing(rack, "hammers", all, 100)
    }

    /// The same with more and more damage, for one change after another.
    fn ladders(&mut self, rack: &Rack) -> Option<()> {
        const STEPS: [i64; 14] = [20, 26, 32, 38, 44, 50, 56, 64, 75, 90, 110, 140, 180, 255];
        const BLUNT: i64 = 2;
        const ONE: i64 = ONE_HANDED;
        const POLE: i64 = POLEARM | BOTH_HANDS;
        let changes = [
            (
                "2 kg",
                Hammer {
                    weight: 2.0,
                    ..MAUL
                },
            ),
            (
                "4 kg",
                Hammer {
                    weight: 4.0,
                    ..MAUL
                },
            ),
            ("6 kg", MAUL),
            (
                "10 kg",
                Hammer {
                    weight: 10.0,
                    ..MAUL
                },
            ),
            (
                "15 kg",
                Hammer {
                    weight: 15.0,
                    ..MAUL
                },
            ),
            (
                "25 kg",
                Hammer {
                    weight: 25.0,
                    ..MAUL
                },
            ),
            (
                "blunt",
                Hammer {
                    sort: BLUNT,
                    ..MAUL
                },
            ),
            ("pierces", Hammer { sort: 1, ..MAUL }),
            (
                "one hand, blunt",
                Hammer {
                    kind: ONE,
                    sort: BLUNT,
                    ..MAUL
                },
            ),
            (
                "one hand, blunt, 2 kg",
                Hammer {
                    kind: ONE,
                    sort: BLUNT,
                    weight: 2.0,
                    ..MAUL
                },
            ),
            (
                "one hand, 25 kg",
                Hammer {
                    kind: ONE,
                    weight: 25.0,
                    ..MAUL
                },
            ),
            ("polearm", Hammer { kind: POLE, ..MAUL }),
            (
                "shield of 3 kg",
                Hammer {
                    shield: Some((0, 3.0)),
                    ..MAUL
                },
            ),
            (
                "shield of 6 kg",
                Hammer {
                    shield: Some((0, 6.0)),
                    ..MAUL
                },
            ),
            (
                "shield of 10 kg",
                Hammer {
                    shield: Some((0, 10.0)),
                    ..MAUL
                },
            ),
            (
                "shield of 20 kg",
                Hammer {
                    shield: Some((0, 20.0)),
                    ..MAUL
                },
            ),
            (
                "strength 30",
                Hammer {
                    strength: 30,
                    ..MAUL
                },
            ),
            ("power strike 10", Hammer { power: 10, ..MAUL }),
            (
                "proficiency 300",
                Hammer {
                    proficiency: 300,
                    ..MAUL
                },
            ),
            ("speed 70", Hammer { speed: 70, ..MAUL }),
            ("speed 130", Hammer { speed: 130, ..MAUL }),
            (
                "a sword blocks",
                Hammer {
                    shield: None,
                    ..MAUL
                },
            ),
            (
                "a sword of 6 kg blocks",
                Hammer {
                    shield: None,
                    sword: 6.0,
                    ..MAUL
                },
            ),
            (
                "a sword blocks, 2 kg",
                Hammer {
                    shield: None,
                    weight: 2.0,
                    ..MAUL
                },
            ),
        ];
        let ids = ["ladders_1", "ladders_2", "ladders_3", "ladders_4"];
        for (id, part) in ids.into_iter().zip(changes.chunks(6)) {
            let steps = part.iter().flat_map(|(name, hammer)| {
                let hammer = *hammer;
                STEPS.map(|damage| {
                    (
                        format!("ladder {name}; {damage}"),
                        Hammer { damage, ..hammer },
                    )
                })
            });
            self.swing(rack, id, steps.collect(), 45)?;
        }
        Some(())
    }

    /// A mission in which everybody of these strikes at a block.
    fn swing(
        &mut self,
        rack: &Rack,
        id: &'static str,
        all: Vec<(String, Hammer)>,
        seconds: i64,
    ) -> Option<()> {
        let line = self.line;
        let mut pairs = Vec::new();
        for (name, hammer) in all {
            let weapon = self.shop.make(hammer.like, |item| {
                item.flags = hammer.kind | PRIMARY | CRUSHES;
                item.weight = hammer.weight;
                item.stats = [0; 11];
                item.stats[stat::SPEED] = hammer.speed;
                item.stats[stat::LENGTH] = 100;
                item.stats[stat::SWING] = hammer.damage | hammer.sort << 8;
                item.stats[stat::THRUST] = hammer.thrust;
            })?;
            let victim = if let Some((resistance, weight)) = hammer.shield {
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
                person(&[rack.base, rack.clothes]).with(flag::SHIELD, shield)
            } else {
                let sword = self.shop.make(SWORD, |item| {
                    item.flags = ONE_HANDED | PRIMARY;
                    item.weight = hammer.sword;
                    item.stats[stat::DIFFICULTY] = 0;
                })?;
                person(&[sword, rack.clothes])
            };
            let striker = person(&[weapon, rack.clothes])
                .strong(hammer.strength)
                .trained(hammer.proficiency)
                .skilled("skl_power_strike", hammer.power);
            pairs.push(Pair {
                name: format!("hammer: {name}"),
                striker,
                victim,
                ahead: [0, 110],
                victim_turned: 180,
                way: hammer.way,
                hold: 700,
            });
        }
        let mut gather = self.duels(&pairs)?;
        gather.extend(events::block_all());
        self.missions.push(Mission {
            id,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds,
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

    /// Hit points of what can break in scenes of Native, and bags of other
    /// sizes.
    fn standing(&mut self, rack: &Rack) -> Option<()> {
        let module = self.shop.module;
        let scenes = [
            ("breakable_1", "scn_multi_scene_14"),
            ("breakable_2", "scn_training_ground_horse_track_1"),
            ("breakable_3", "scn_castle_21_exterior"),
        ];
        let kinds = [
            "spr_dummy_a",
            "spr_catapult_destructible",
            "spr_trebuchet_destructible",
            "spr_prison_cart_door_right",
            "spr_gourd",
        ];
        let (thing, left, full, count) = (local(0), local(1), local(2), local(3));
        for (id, scene) in scenes {
            let scene = module.scenes.iter().position(|s| s.id == scene)?;
            let mut look = Block::new();
            for name in kinds {
                let kind = module.scene_props.iter().position(|p| p.id == name)? as i64;
                look.extend(code![
                    assign(count, 0);
                    try_for_prop_instances(thing, kind);
                    val_add(count, 1);
                    is_between(count, 0, 5);
                    scene_prop_get_hit_points(left, thing);
                    scene_prop_get_max_hit_points(full, thing);
                ]);
                look.extend(say(self.line, about::PROP, &[-1, kind, thing, left, full]));
                look.extend(code![try_end();]);
            }
            self.places.push((id, scene));
            self.missions.push(Mission {
                id,
                flags: 0,
                visitors: Vec::new(),
                player: None,
                seconds: 3,
                triggers: vec![(0.5, ONCE, look)],
            });
        }
        let agent = local(0);
        let bow = self.shop.make("itm_war_bow", |item| {
            item.stats[stat::DIFFICULTY] = 0;
        })?;
        let mut gather = code![set_fixed_point_multiplier(100);];
        for (index, amount) in [1, 3, 5, 7, 9, 10, 11, 12, 20, 40, 50, 60]
            .into_iter()
            .enumerate()
        {
            let arrows = self.shop.make("itm_arrows", |item| {
                item.stats[stat::NUMBER] = amount;
                item.stats[stat::DIFFICULTY] = 0;
            })?;
            let troop = self.troop(&person(&[bow, rack.clothes]).with(flag::RANGED, arrows))?;
            let kind = self.kind(format!("large bag: {amount} arrows"));
            let place = [2000 + index as i64 * 400, 8000, 0];
            let troop_tag = tagged(TROOP, troop as usize);
            gather.extend(code![
                troop_remove_item(troop_tag, arrows);
                troop_add_item(troop_tag, arrows, LARGE_BAG);
            ]);
            gather.extend(self.enter(agent, troop, kind, 0, place));
        }
        self.missions.push(Mission {
            id: "bags",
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

    /// A page that writes down what the mouse does, and shows a box about an
    /// item with different third numbers.
    fn clicks(&mut self) -> Option<()> {
        let sword = self.shop.module.items.iter();
        let sword = sword.clone().position(|i| i.id == "itm_sword_medieval_a")?;
        let sword = tagged(ITEM, sword);
        let now = local(1);
        let place = |x: i64, y: i64| code![position_set_x(1, x); position_set_y(1, y);];
        let mut load = code![
            set_fixed_point_multiplier(1000);
            presentation_set_duration(999_999);
            init_position(1);
        ];
        for (number, x) in [(0, 250), (1, 600)] {
            load.extend(code![create_button_overlay(global(number), self.line, 0);]);
            load.extend(place(x, 600));
            load.extend(code![overlay_set_position(global(number), 1);]);
        }
        load.extend(code![create_mesh_overlay_with_item_id(global(2), sword);]);
        load.extend(place(300, 300));
        load.extend(code![overlay_set_position(global(2), 1);]);
        load.extend(place(600, 600));
        load.extend(code![overlay_set_size(global(2), 1);]);
        load.extend(say(
            self.line,
            about::EVENT,
            &[-60, global(0), global(1), global(2)],
        ));
        let mut frame = code![
            store_trigger_param(now, 1);
            set_fixed_point_multiplier(1000);
            init_position(1);
        ];
        frame.extend(place(600, 450));
        frame.extend(code![try_begin();]);
        for (index, price) in [0, 50, 100, 200].into_iter().enumerate() {
            let from = 4000 + index as i64 * 4000;
            if index > 0 {
                frame.extend(code![else_try();]);
            }
            frame.extend(code![
                is_between(now, from, from + 4000);
                show_item_details(sword, 1, price);
            ]);
        }
        frame.extend(code![
            else_try();
            is_between(now, 20_000, 20_500);
            close_item_details();
            else_try();
            ge(now, 35_000);
            presentation_set_duration(0);
            try_end();
        ]);
        let note = |event: f32| events::note_event(self.line, event);
        let triggers = [
            (ON_LOAD, load),
            (ON_FRAME, frame),
            (ON_HOVER, note(ON_HOVER)),
            (ON_CLICK, note(ON_CLICK)),
            (ON_CHANGE, note(ON_CHANGE)),
        ];
        let page = &mut self.presentation;
        let _ = writeln!(page, "prsnt_warhorn_clicks 2 0 {}", triggers.len());
        for (interval, block) in triggers {
            let _ = write!(page, "{interval:.6}  ");
            write_block(page, &block);
            page.push_str(" \n");
        }
        page.push_str("\n\n");
        let number = self.shop.module.presentations.len();
        self.missions.push(Mission {
            id: "clicks",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 38,
            triggers: vec![(
                0.5,
                ONCE,
                code![start_presentation(tagged(PRESENTATION, number));],
            )],
        });
        Some(())
    }

    pub(super) fn looks(&mut self, rack: &Rack) -> Option<()> {
        self.ladders(rack)?;
        self.hammers(rack)?;
        self.bars(rack)?;
        let ways: Vec<_> = WAYS.iter().map(|way| (*way, None)).collect();
        self.carry("carry", &ways)?;
        self.standing(rack)?;
        self.crushers(rack)?;
        self.clicks()
    }
}

/// The tag of a presentation.
const PRESENTATION: u8 = 21;

/// Those with a start run at their victims, strike from above when they are
/// near, and go back.
fn run_and_strike() -> Block {
    let (agent, partner, state, since, now) = (local(0), local(1), local(2), local(3), local(4));
    let (far, x) = (local(5), local(6));
    code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, START, 1);
        agent_set_hit_points(agent, 100, 0);
        agent_get_slot(partner, agent, slot::PARTNER);
        agent_set_look_target_agent(agent, partner);
        agent_get_slot(state, agent, slot::STATE);
        agent_get_slot(since, agent, slot::SINCE);
        store_sub(since, now, since);
        agent_get_position(2, partner);
        agent_get_position(3, agent);
        get_distance_between_positions(far, 2, 3);
        try_begin();
        eq(state, 0);
        agent_get_slot(x, agent, slot::PLACE[0]);
        init_position(1);
        position_set_x(1, x);
        agent_get_slot(x, agent, slot::PLACE[1]);
        position_set_y(1, x);
        position_set_z_to_ground_level(1);
        agent_set_position(agent, 1);
        agent_clear_scripted_mode(agent);
        agent_set_slot(agent, slot::STATE, 1);
        agent_set_slot(agent, slot::SINCE, now);
        else_try();
        eq(state, 1);
        ge(since, 200);
        agent_set_attack_action(agent, OVER, 1);
        agent_set_scripted_destination(agent, 2, 1);
        try_begin();
        is_between(far, 0, 190);
        ge(since, 700);
        agent_set_attack_action(agent, OVER, 0);
        agent_set_slot(agent, slot::ORDERED, now);
        agent_set_slot(agent, slot::RELEASED, now);
        agent_set_slot(agent, slot::STATE, 2);
        agent_set_slot(agent, slot::SINCE, now);
        try_end();
        else_try();
        eq(state, 2);
        ge(since, 900);
        agent_set_slot(agent, slot::STATE, 0);
        try_end();
        try_end();
    ]
}

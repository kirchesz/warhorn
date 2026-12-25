//! Measures the rules that modders took from the code of the original.
//!
//! A module with weapons, armor and troops of its own runs one experiment after
//! another in an empty flat scene. Those who are compared differ in one number
//! only, so the ratio of two means shows what this number does. Every line in
//! the log starts with [`MARK`], the number of the experiment and what it says.

use std::fmt::Write;

use warhorn_data::Module;
use warhorn_formats::text::{Block, Item, Named, Operation, SceneProp, Script, Trigger, Troop};
use warhorn_script::{op, tag};
use warhorn_world::Map;
use warhorn_world::travel::behavior;

use super::blows::{at, local, write_trigger};
use super::cases::reg;
use super::{About, operation, speeds, tagged, write_block};

/// Starts the lines of the results in the log.
pub const MARK: &str = "WHFORM";
/// Starts the lines with face codes.
pub const FACE_MARK: &str = "WHFACE";

/// Tags of constants, see `header_common` of the module system.
const TROOP: u8 = 5;
const ITEM: u8 = 4;
const SKILL: u8 = 19;
const PARTY: u8 = 9;
const SCENE_TAG: u8 = 10;
const MISSION_TAG: u8 = 11;
const MENU_TAG: u8 = 12;

const ONCE: f32 = 100_000_000.0;
const ALWAYS: f32 = 0.0;
const ON_HIT: f32 = -28.0;
const ON_SHOT: f32 = -51.0;
const ON_SHIELD_HIT: f32 = -80.0;
const ON_IMPACT: f32 = -52.0;

/// 250 by 250 meters of plain without a single hill, tree or blade of grass.
const TERRAIN: &str = "0x00000005300000000003e8fa000000000000000000000001";
/// The flag of an entry of a mission that waits for visitors.
const VISITORS: i64 = 0x10;
/// The property of missiles that go through shields.
const THROUGH_SHIELDS: i64 = 0x100_0000;
/// The flag of a party that travels on water.
const SHIP: i64 = 0x200;
/// The scene makes its own entry points.
const SCENE_FLAGS: i64 = 0x100 | 0x400;

/// Lines of the log by what they tell.
pub mod about {
    /// Kind, bone, item, damage, milliseconds since the release and since the
    /// order, speeds of both and their distance.
    pub const HIT: i64 = 1;
    /// Kind, old and new action, milliseconds that the old one took.
    pub const ACTION: i64 = 2;
    /// Kind, what was hit, milliseconds in the air and distance.
    pub const IMPACT: i64 = 4;
    /// Kind, milliseconds, speed and distance from the start.
    pub const RUN: i64 = 5;
    /// Kind, the items in the slots 0 to 5.
    pub const EQUIPMENT: i64 = 6;
    /// Troop, points spent so far, proficiency.
    pub const PRACTICE: i64 = 8;
    /// Kind of who killed, level of the victim, experience gained.
    pub const EXPERIENCE: i64 = 9;
    /// Troop, four attributes and six words of skills.
    pub const TROOP: i64 = 10;
    /// Kind, hour, x and y of a party.
    pub const PARTY: i64 = 11;
    /// Kind, milliseconds since the order, height of the left hand.
    pub const GUARD: i64 = 12;
    /// Kind, damage to a shield, and how far to the side the missile started.
    pub const SHIELD_HIT: i64 = 13;
    /// Kind and milliseconds since the mission began.
    pub const TICK: i64 = 14;
    /// Kind of the player, combat speed, and what the troop of the player has:
    /// proficiency, strength, power strike, power draw, shield, athletics.
    pub const PLAYER: i64 = 15;
    /// Kind, distance from the camera.
    pub const LEVEL: i64 = 16;
    /// A hit by or at a rider: kind, bone, damage, milliseconds since the
    /// release and from the order to it, speeds of both, how far the victim is
    /// turned, where it is to the side and ahead, item.
    pub const RIDE: i64 = 17;
    /// An event of a mission, milliseconds, its first four parameters. 1 and 2
    /// are remarks of ours: an agent and its horse.
    pub const EVENT: i64 = 18;
    /// 1 for a shot and 2 for a hit, kind, then angles: of the victim, the
    /// weapon, the look and the horse. Positive is left.
    pub const LIMIT: i64 = 19;
    /// Kind, angle of the victim, where the missile landed.
    pub const LANDING: i64 = 20;
    /// An event of a prop: its number, kind, both parameters, hit points,
    /// milliseconds, `pos1` and x of `pos2`. 0 is a remark: kind and agent.
    pub const PROP: i64 = 21;
    /// Kind of prop, x, y and its two variation numbers.
    pub const VARIATION: i64 = 22;
    /// Kind, all shots, and those of the slots 0 to 3.
    pub const AMMUNITION: i64 = 23;
    /// Troop, health that was set, in points, in percent, skill of the party.
    pub const HEALTH: i64 = 24;
    /// Hour, calls of the script about skills for the player and others, of the
    /// script about sight where the player looks, is looked at and neither, and
    /// the greatest distance of these three.
    pub const CALLS: i64 = 25;
    /// 100 times the kind and a bone, angle of the look, action, then seen from
    /// above and from the horse: the place of the bone and the points 1 m along
    /// its axes, x and y of each.
    pub const POSE: i64 = 26;
    /// What a trigger about hits is told: which trigger, kind of the victim,
    /// damage, register 0, whether a horse, a human or the victim itself did it
    /// (0, 1, 2), and the parameters 4 and 5.
    pub const TOLD: i64 = 27;
    /// Kind, health that was lost.
    pub const LOSS: i64 = 28;
    /// How far the player stands from a thing with a bar.
    pub const BAR: i64 = 29;
    /// Kind, whether the block stopped it, what the victim does to block, what is
    /// in their left hand, where they see the striker.
    pub const HELD: i64 = 30;
}

/// The mission whose triggers have delays.
const CLOCK: &str = "clock";
/// The first register of a line. Nothing else in our missions uses them.
const FIELDS: i64 = 40;
const MOST_FIELDS: i64 = 12;

/// Slots of agents.
mod slot {
    pub const KIND: i64 = 1;
    pub const PARTNER: i64 = 2;
    pub const PLACE: [i64; 2] = [3, 4];
    pub const TURNED: i64 = 5;
    /// The direction of the blow plus one.
    pub const WAY: i64 = 6;
    pub const HOLD: i64 = 7;
    pub const STATE: i64 = 8;
    pub const ORDERED: i64 = 9;
    pub const RELEASED: i64 = 10;
    pub const ACTION: i64 = 11;
    pub const SINCE: i64 = 12;
    pub const SHOT: i64 = 13;
    pub const FROM: [i64; 3] = [14, 15, 16];
    /// Speed of the missiles that a script sends from here.
    pub const SPEED: i64 = 17;
    /// The weapon that has to stay in the hand.
    pub const ARMED: i64 = 18;
    /// How far to the side of its sender a missile starts, in centimeters.
    pub const ASIDE: i64 = 19;
    /// How far before the player somebody has to stand.
    pub const AHEAD: i64 = 20;
    /// The shield that the player has to hold.
    pub const GUARD: i64 = 21;
    /// The row that a rider goes round, on which leg of the way, how far from
    /// it and how fast at most.
    pub const ROW: i64 = 22;
    pub const LEG: i64 = 23;
    pub const SIDE: i64 = 24;
    pub const LIMIT: i64 = 25;
    /// How many milliseconds before two meet a weapon is let go.
    pub const LEAD: i64 = 26;
}
/// The slot of the player's party that counts the missions.
const NEXT: i64 = 959;
/// Slots of the player's party that hold parties on the map.
const FIRST_PARTY: i64 = 900;
/// The slot of a party that holds what the script about its speed answers.
const PACE: i64 = 950;
/// After the last mission the counter jumps to this, and the map begins.
const ON_THE_MAP: i64 = 1000;

macro_rules! code {
    ($($name:ident($($argument:expr),*);)*) => {
        vec![$(operation(op::$name, &[$($argument),*])),*]
    };
}

pub mod events;
pub mod hands;
pub mod levels;
mod looks;
mod outfits;
mod player;
mod rest;
mod riders;

fn not(mut operation: Operation) -> Operation {
    operation.negated = true;
    operation
}

/// Writes a line with these values.
fn say(text: i64, about: i64, values: &[i64]) -> Block {
    let mut out = code![assign(reg(FIELDS), about);];
    for (value, field) in values.iter().zip(FIELDS + 1..) {
        out.extend(code![assign(reg(field), *value);]);
    }
    out.extend(code![display_message(text);]);
    out
}

struct Shop<'a> {
    module: &'a Module,
    items: Vec<Item>,
}

impl Shop<'_> {
    /// A new item that is like another one, except for what `change` does.
    fn make(&mut self, like: &str, change: impl FnOnce(&mut Item)) -> Option<i64> {
        let mut item = self.module.items.iter().find(|i| i.id == like)?.clone();
        let number = self.items.len();
        item.id = format!("itm_warhorn_{number}");
        item.name = format!("Test {number}");
        item.plural = item.name.clone();
        item.factions.clear();
        item.triggers.clear();
        change(&mut item);
        self.items.push(item);
        Some((self.module.items.len() + number) as i64)
    }
}

fn write_item(out: &mut String, item: &Item) {
    let word = |text: &str| text.replace(' ', "_");
    let _ = write!(
        out,
        " {} {} {} {} ",
        item.id,
        word(&item.name),
        word(&item.plural),
        item.meshes.len()
    );
    for (mesh, bits) in &item.meshes {
        let _ = write!(out, " {mesh} {} ", *bits as u64);
    }
    let _ = write!(
        out,
        " {} {} {} {} {:.6} {}",
        item.flags as u64,
        item.capabilities as u64,
        item.value,
        item.modifiers as u64,
        item.weight,
        item.abundance
    );
    for stat in item.stats {
        let _ = write!(out, " {stat}");
    }
    let _ = write!(out, "\n 0\n{}\n", item.triggers.len());
    for trigger in &item.triggers {
        let _ = write!(out, "{:.6}  ", trigger.interval);
        write_block(out, &trigger.operations);
        out.push_str(" \n");
    }
    out.push('\n');
}

/// Places in [`Item::stats`].
mod stat {
    pub const HEAD: usize = 0;
    pub const BODY: usize = 1;
    pub const LEGS: usize = 2;
    pub const DIFFICULTY: usize = 3;
    pub const HIT_POINTS: usize = 4;
    pub const SPEED: usize = 5;
    pub const SHOT_SPEED: usize = 6;
    pub const LENGTH: usize = 7;
    pub const NUMBER: usize = 8;
    pub const THRUST: usize = 9;
    pub const SWING: usize = 10;
}

const ONE_HANDED: i64 = 2;
const TWO_HANDED: i64 = 3;
const POLEARM: i64 = 4;
/// Properties of items.
const PRIMARY: i64 = 0x40_0000;
const BOTH_HANDS: i64 = 0x20_0000;
const PENETRATES: i64 = 0x1000_0000_0000;

/// Flags of troops.
mod flag {
    pub const HERO: i64 = 0x10;
    pub const MOUNTED: i64 = 0x400;
    pub const ARMOR: i64 = 0x20_0000;
    pub const HORSE: i64 = 0x100_0000;
    pub const SHIELD: i64 = 0x200_0000;
    pub const RANGED: i64 = 0x400_0000;
    pub const POLEARM: i64 = 0x800_0000;
}

#[derive(Clone)]
struct Person {
    flags: i64,
    items: Vec<i64>,
    /// Strength, agility, intelligence, charisma, level.
    attributes: [i64; 5],
    proficiency: i64,
    skills: Vec<(&'static str, i64)>,
}

fn person(items: &[i64]) -> Person {
    Person {
        flags: flag::ARMOR,
        items: items.to_vec(),
        attributes: [10, 10, 5, 5, 1],
        proficiency: 100,
        skills: Vec::new(),
    }
}

impl Person {
    fn strong(mut self, strength: i64) -> Self {
        self.attributes[0] = strength;
        self
    }

    fn agile(mut self, agility: i64) -> Self {
        self.attributes[1] = agility;
        self
    }

    fn level(mut self, level: i64) -> Self {
        self.attributes[4] = level;
        self
    }

    fn skilled(mut self, name: &'static str, level: i64) -> Self {
        self.skills.push((name, level));
        self
    }

    fn trained(mut self, proficiency: i64) -> Self {
        self.proficiency = proficiency;
        self
    }

    fn with(mut self, flags: i64, item: i64) -> Self {
        self.flags |= flags;
        self.items.push(item);
        self
    }
}

/// Everything that is added to the module.
struct Builder<'a> {
    shop: Shop<'a>,
    troops: Vec<Troop>,
    /// What the numbers of kinds in the log mean.
    kinds: Vec<String>,
    missions: Vec<Mission>,
    props: Vec<SceneProp>,
    /// The scenes of missions that do not take place in ours.
    places: Vec<(&'static str, usize)>,
    /// Records of presentations.
    presentation: String,
    /// The string that writes a line.
    line: i64,
    face: i64,
}

/// Somebody whom the menu sends into a mission.
struct Visitor {
    troop: i64,
    /// Flags for what must not be worn.
    alter: i64,
    /// The seed of face and equipment.
    dna: Option<i64>,
}

struct Mission {
    id: &'static str,
    flags: i64,
    /// They come at the entries from 1 on.
    visitors: Vec<Visitor>,
    /// Who the player is, if not the hero of the campaign.
    player: Option<i64>,
    seconds: i64,
    /// Interval, rearm interval and what happens.
    triggers: Vec<(f32, f32, Block)>,
}

impl Builder<'_> {
    fn troop(&mut self, who: &Person) -> Option<i64> {
        let number = self.troops.len();
        let mut skills = [0_i64; 6];
        // The original gives skills at random to soldiers who have fewer points
        // than their level allows, so ours have plenty that do not matter.
        let idle = ["skl_trade", "skl_persuasion", "skl_prisoner_management"].map(|s| (s, 10));
        for &(name, level) in idle.iter().chain(&who.skills) {
            let skill = (self.shop.module.skills.iter()).position(|s| s.id == name)?;
            skills[skill / 8] |= level << (skill % 8 * 4);
        }
        let mut inventory: Vec<[i64; 2]> = who.items.iter().map(|i| [*i, 0]).collect();
        inventory.resize(64, [-1, 0]);
        self.troops.push(Troop {
            id: format!("trp_warhorn_{number}"),
            name: format!("Test {number}"),
            plural: format!("Tests {number}"),
            image: "0".to_owned(),
            flags: who.flags,
            scene: 0,
            reserved: 0,
            faction: 0,
            upgrades: [0; 2],
            inventory,
            attributes: who.attributes,
            proficiencies: [who.proficiency; 7],
            skills,
            face_keys: [0; 8],
        });
        Some((self.shop.module.troops.len() + number) as i64)
    }

    fn kind(&mut self, name: impl Into<String>) -> i64 {
        self.kinds.push(name.into());
        self.kinds.len() as i64
    }

    /// Puts somebody on the ground. The number of the agent goes to `who`.
    fn enter(&self, who: i64, troop: i64, kind: i64, team: i64, place: [i64; 3]) -> Block {
        let [x, y, turned] = place;
        let mut out = at(1, [x, y], turned);
        out.extend(code![
            set_spawn_position(1);
            spawn_agent(tagged(TROOP, troop as usize));
            assign(who, reg(0));
            agent_set_team(who, team);
            agent_set_slot(who, slot::KIND, kind);
            agent_set_slot(who, slot::PLACE[0], x);
            agent_set_slot(who, slot::PLACE[1], y);
            agent_set_slot(who, slot::TURNED, turned);
            agent_set_max_hit_points(who, 20_000, 1);
            agent_set_hit_points(who, 100, 0);
        ]);
        out
    }
}

/// Draws the weapon that somebody has to hold, if it is not in the hand.
fn keep_armed(agent: i64) -> Block {
    keep_in_hand(agent, slot::ARMED, 0)
}

/// Draws the item of a slot, if it is not in this hand: 0 is the right one,
/// 1 the left.
fn keep_in_hand(agent: i64, slot: i64, hand: i64) -> Block {
    let (held, wanted) = (local(30), local(31));
    code![
        try_begin();
        agent_get_slot(wanted, agent, slot);
        gt(wanted, 0);
        agent_get_wielded_item(held, agent, hand);
        val_sub(held, wanted);
        val_mul(held, held);
        gt(held, 0);
        agent_set_wielded_item(agent, wanted);
        try_end();
    ]
}

/// Keeps everybody of a kind in place and alive.
fn hold_places() -> Block {
    let (agent, x, y, turned, far, horse) =
        (local(0), local(1), local(2), local(3), local(4), local(5));
    let mut out = code![
        set_fixed_point_multiplier(100);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, slot::KIND, 1);
        agent_slot_eq(agent, slot::ROW, 0);
        agent_set_hit_points(agent, 100, 0);
        agent_refill_ammo(agent);
    ];
    out.extend(keep_armed(agent));
    out.extend(code![
        agent_get_slot(x, agent, slot::PLACE[0]);
        agent_get_slot(y, agent, slot::PLACE[1]);
        agent_get_slot(turned, agent, slot::TURNED);
    ]);
    out.extend(at(1, [x, y], turned));
    out.extend(code![
        agent_set_scripted_destination(agent, 1, 0);
        agent_get_horse(horse, agent);
        try_begin();
        ge(horse, 0);
        agent_set_hit_points(horse, 100, 0);
        agent_set_speed_limit(agent, 0);
        try_end();
        agent_get_position(2, agent);
        get_distance_between_positions(far, 1, 2);
        gt(far, 40);
        try_begin();
        ge(horse, 0);
        agent_set_position(horse, 1);
        else_try();
        agent_set_position(agent, 1);
        try_end();
        try_end();
    ]);
    out
}

/// Tells the strikers when to draw back and when to let go. If there is a string
/// for it, writes down how long each of their actions takes.
fn order_blows(text: Option<i64>) -> Block {
    let (agent, way, now, action, old) = (local(0), local(1), local(2), local(3), local(4));
    let (kind, state, since, hold, partner) = (local(5), local(6), local(7), local(8), local(9));
    let mut out = code![
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(way, agent, slot::WAY);
        gt(way, 0);
        val_sub(way, 1);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_slot(partner, agent, slot::PARTNER);
        agent_set_look_target_agent(agent, partner);
        agent_get_attack_action(action, agent);
        agent_get_slot(old, agent, slot::ACTION);
        try_begin();
    ];
    out.push(not(operation(op::eq, &[action, old])));
    out.extend(code![
        agent_get_slot(since, agent, slot::SINCE);
        store_sub(since, now, since);
    ]);
    if let Some(text) = text {
        out.extend(say(text, about::ACTION, &[kind, old, action, since]));
    }
    out.extend(code![
        agent_set_slot(agent, slot::ACTION, action);
        agent_set_slot(agent, slot::SINCE, now);
        try_end();
        agent_get_slot(state, agent, slot::STATE);
        agent_get_slot(hold, agent, slot::HOLD);
        try_begin();
        eq(state, 0);
        eq(action, 0);
        agent_get_slot(since, agent, slot::RELEASED);
        store_sub(since, now, since);
        ge(since, 600);
        agent_set_slot(agent, slot::ORDERED, now);
        agent_set_slot(agent, slot::STATE, 1);
        agent_set_attack_action(agent, way, 1);
        else_try();
        eq(state, 1);
        agent_get_slot(since, agent, slot::ORDERED);
        store_sub(since, now, since);
        try_begin();
        ge(since, hold);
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
        try_end();
    ]);
    out
}

/// Writes a hit down and takes its damage away.
fn note_hit(text: i64) -> Block {
    let (victim, striker, damage, bone, item) = (local(0), local(1), local(2), local(3), local(4));
    let (now, released, ordered, kind) = (local(5), local(6), local(7), local(8));
    let (fast, slow, far) = (local(9), local(10), local(11));
    let mut out = code![
        assign(item, reg(0));
        store_trigger_param(victim, 1);
        store_trigger_param(striker, 2);
        store_trigger_param(damage, 3);
        store_trigger_param(bone, 4);
        set_trigger_result(0);
        set_fixed_point_multiplier(100);
        agent_get_slot(kind, striker, slot::KIND);
        gt(kind, 0);
        store_mission_timer_a_msec(now);
        agent_get_slot(released, striker, slot::RELEASED);
        agent_get_slot(ordered, striker, slot::ORDERED);
        store_sub(ordered, released, ordered);
        store_sub(released, now, released);
        agent_get_position(1, striker);
        agent_get_position(2, victim);
        get_distance_between_positions(far, 1, 2);
        agent_get_speed(3, striker);
        position_get_y(fast, 3);
        agent_get_speed(3, victim);
        position_get_y(slow, 3);
    ];
    let values = [
        kind, bone, item, damage, released, ordered, fast, slow, far, victim,
    ];
    out.extend(say(text, about::HIT, &values));
    out
}

/// Remembers when and where a missile started.
fn note_shot() -> Block {
    let (agent, now, value) = (local(0), local(1), local(2));
    let mut out = code![
        store_trigger_param(agent, 1);
        ge(agent, 0);
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        agent_set_slot(agent, slot::SHOT, now);
    ];
    let axes = [op::position_get_x, op::position_get_y, op::position_get_z];
    for (read, slot) in axes.into_iter().zip(slot::FROM) {
        out.push(operation(read, &[value, 1]));
        out.push(operation(op::agent_set_slot, &[agent, slot, value]));
    }
    out
}

/// Writes down how long a missile flew and how far.
fn note_impact(text: i64) -> Block {
    let (agent, now, value, kind, what) = (local(0), local(1), local(2), local(3), local(4));
    let far = local(5);
    let mut out = code![
        store_trigger_param(agent, 1);
        store_trigger_param(what, 2);
        ge(agent, 0);
        set_fixed_point_multiplier(100);
        agent_get_slot(kind, agent, slot::KIND);
        gt(kind, 0);
        copy_position(4, 1);
        init_position(5);
    ];
    let axes = [op::position_set_x, op::position_set_y, op::position_set_z];
    for (write, slot) in axes.into_iter().zip(slot::FROM) {
        out.push(operation(op::agent_get_slot, &[value, agent, slot]));
        out.push(operation(write, &[5, value]));
    }
    out.extend(code![
        get_distance_between_positions(far, 4, 5);
        store_mission_timer_a_msec(now);
        agent_get_slot(value, agent, slot::SHOT);
        store_sub(now, now, value);
    ]);
    out.extend(say(text, about::IMPACT, &[kind, what, now, far]));
    out
}

struct Pair {
    name: String,
    striker: Person,
    victim: Person,
    /// The victim stands this many centimeters to the right and ahead.
    ahead: [i64; 2],
    victim_turned: i64,
    way: i64,
    hold: i64,
}

const THRUST: i64 = 0;
const RIGHT: i64 = 1;
const OVER: i64 = 3;

impl Builder<'_> {
    /// Rows of people who strike others that never strike back.
    fn duels(&mut self, pairs: &[Pair]) -> Option<Block> {
        let (striker, victim) = (local(0), local(1));
        let mut out = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        for (index, pair) in pairs.iter().enumerate() {
            let index = index as i64;
            let gap = 900 + pair.ahead[1].max(110) - 110;
            let [x, y] = [4000 + index % 12 * 700, 4000 + index / 12 * gap];
            let troops = [self.troop(&pair.striker)?, self.troop(&pair.victim)?];
            let kind = self.kind(pair.name.clone());
            let [right, ahead] = pair.ahead;
            out.extend(self.enter(striker, troops[0], kind, 0, [x, y, 0]));
            let place = [x + right, y + ahead, pair.victim_turned];
            out.extend(self.enter(victim, troops[1], kind, 1, place));
            out.extend(code![
                agent_set_slot(striker, slot::PARTNER, victim);
                agent_set_slot(striker, slot::WAY, pair.way + 1);
                agent_set_slot(striker, slot::HOLD, pair.hold);
                agent_ai_set_aggressiveness(victim, 0);
            ]);
            if pair.name.starts_with("back") {
                let weapon = pair.victim.items[0];
                out.extend(code![agent_set_slot(victim, slot::ARMED, weapon);]);
            }
        }
        Some(out)
    }
}

/// Weapons that differ in one thing only.
struct Rack {
    base: i64,
    polearm: i64,
    polearm_both: i64,
    slow_polearm: i64,
    two_handed: i64,
    two_handed_both: i64,
    mighty: i64,
    fast: i64,
    slow: i64,
    piercing: i64,
    shield: i64,
    horse: i64,
    clothes: i64,
    mail: i64,
    tough_shield: i64,
    slow_shield: i64,
    fast_shield: i64,
    /// Weapons with one more property each, one of which breaks shields.
    axe_1: i64,
    axe_2: i64,
    /// Resistance and number of shields that lose hit points.
    worn_shields: Vec<(i64, i64)>,
}

/// The bone of the hand with the shield.
const LEFT_HAND: i64 = 13;

/// How far to the side the arrows go that look for the edge of a shield. Steps
/// of 4 from here never meet 0, which stands for nobody.
const WIDEST: i64 = 162;
/// The hit points of shields that are meant to break.
pub const WEARS_OUT: i64 = 2500;
const SWORD: &str = "itm_sword_medieval_a";

impl Rack {
    fn new(shop: &mut Shop, line: i64) -> Option<Self> {
        let mut blade = |kind: i64, more: i64, damage: i64, speed: i64| {
            shop.make(SWORD, |item| {
                item.flags = kind | PRIMARY | more;
                item.weight = 2.0;
                item.stats = [0; 11];
                item.stats[stat::SPEED] = speed;
                item.stats[stat::LENGTH] = 100;
                item.stats[stat::THRUST] = damage;
                item.stats[stat::SWING] = damage;
            })
        };
        let base = blade(ONE_HANDED, 0, 100, 100)?;
        let polearm = blade(POLEARM, 0, 100, 100)?;
        let polearm_both = blade(POLEARM, BOTH_HANDS, 100, 100)?;
        let slow_polearm = blade(POLEARM, 0, 100, 60)?;
        let two_handed = blade(TWO_HANDED, 0, 100, 100)?;
        let two_handed_both = blade(TWO_HANDED, BOTH_HANDS, 100, 100)?;
        let mighty = blade(ONE_HANDED, 0, 255, 100)?;
        let fast = blade(ONE_HANDED, 0, 100, 130)?;
        let slow = blade(ONE_HANDED, 0, 100, 70)?;
        let piercing = blade(ONE_HANDED, PENETRATES, 100, 100)?;
        let axe_1 = blade(ONE_HANDED, 1 << 25, 100, 100)?;
        let axe_2 = blade(ONE_HANDED, 1 << 26, 100, 100)?;
        let mut make_shield = |resistance, speed, lasts| {
            shop.make("itm_tab_shield_round_a", |item| {
                item.stats[stat::BODY] = resistance;
                item.stats[stat::HIT_POINTS] = if lasts { 5000 } else { WEARS_OUT };
                item.stats[stat::DIFFICULTY] = 0;
                item.stats[stat::SPEED] = speed;
                item.weight = 0.25;
                item.triggers = vec![Trigger {
                    interval: ON_SHIELD_HIT,
                    operations: note_shield_hit(line, lasts),
                }];
            })
        };
        let mut worn_shields = Vec::new();
        for resistance in [0, 10, 15, 20, 25, 40] {
            worn_shields.push((resistance, make_shield(resistance, 100, false)?));
        }
        let mut shield = |resistance, speed| make_shield(resistance, speed, true);
        let (light, tough) = (shield(0, 100)?, shield(40, 100)?);
        let (slow_shield, fast_shield) = (shield(0, 60)?, shield(0, 150)?);
        let mut wear = |armor: i64| {
            shop.make("itm_leather_jerkin", |item| {
                item.stats = [0; 11];
                item.stats[stat::HEAD] = armor;
                item.stats[stat::BODY] = armor;
                item.stats[stat::LEGS] = armor;
                item.weight = 0.0;
            })
        };
        let (clothes, mail) = (wear(0)?, wear(50)?);
        let horse = shop.make("itm_saddle_horse", |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::HIT_POINTS] = 200;
        })?;
        Some(Self {
            base,
            polearm,
            polearm_both,
            slow_polearm,
            two_handed,
            two_handed_both,
            mighty,
            fast,
            slow,
            piercing,
            shield: light,
            horse,
            clothes,
            mail,
            tough_shield: tough,
            slow_shield,
            fast_shield,
            axe_1,
            axe_2,
            worn_shields,
        })
    }
}

fn duels(rack: &Rack) -> Vec<Pair> {
    let naked = person(&[rack.clothes]);
    let mut out: Vec<Pair> = Vec::new();
    let mut add = |name: &str, striker: Person, victim: &Person, way: i64, hold: i64| {
        out.push(Pair {
            name: name.to_owned(),
            striker,
            victim: victim.clone(),
            ahead: [0, 110],
            victim_turned: 180,
            way,
            hold,
        });
    };
    let with = |weapon: i64| person(&[weapon, rack.clothes]);
    let base = || with(rack.base);
    for way in [OVER, RIGHT, 0] {
        add(&format!("base, way {way}"), base(), &naked, way, 700);
    }
    for power in [5, 10] {
        let who = base().skilled("skl_power_strike", power);
        add(&format!("power strike {power}"), who, &naked, OVER, 700);
    }
    for strength in [30, 60] {
        let name = format!("strength {strength}");
        add(&name, base().strong(strength), &naked, OVER, 700);
    }
    for points in [20, 200, 300, 450] {
        let name = format!("proficiency {points}");
        add(&name, base().trained(points), &naked, OVER, 700);
    }
    add("speed 130", with(rack.fast), &naked, OVER, 700);
    add("speed 70", with(rack.slow), &naked, OVER, 700);
    let shielded = |weapon| with(weapon).with(flag::SHIELD, rack.shield);
    let grips = [
        ("one-handed", rack.base),
        ("polearm", rack.polearm),
        ("polearm for both hands", rack.polearm_both),
        ("two-handed", rack.two_handed),
        ("two-handed for both hands", rack.two_handed_both),
    ];
    for (name, weapon) in grips {
        add(&format!("{name}, alone"), with(weapon), &naked, OVER, 700);
        if weapon != rack.polearm_both && weapon != rack.two_handed_both {
            let name = format!("{name}, shield");
            add(&name, shielded(weapon), &naked, OVER, 700);
        }
    }
    for hold in [0, 150, 300, 450, 600, 800, 1000, 1300, 1600, 2500] {
        add(&format!("hold {hold}"), base(), &naked, OVER, hold);
    }
    for (name, power, strength) in [("limit", 10, 60), ("below the limit", 0, 10)] {
        let who = with(rack.mighty).strong(strength).trained(450);
        let who = who.skilled("skl_power_strike", power);
        add(name, who, &naked, OVER, 700);
    }
    let mail = person(&[rack.mail]);
    add("armor 50", base(), &mail, OVER, 700);
    add("armor 50, piercing", with(rack.piercing), &mail, OVER, 700);
    // The victim shows its back, with a shield on it or without.
    let backs = backs(rack);
    for (name, way) in [("thrust", THRUST), ("slash", RIGHT), ("from above", OVER)] {
        for (back, victim) in &backs {
            add(&format!("{back}, {name}"), base(), victim, way, 700);
        }
    }
    for pair in out.iter_mut().rev().take(6) {
        pair.victim_turned = 0;
    }
    let mounted = |who: Person| who.with(flag::HORSE, rack.horse).skilled("skl_riding", 5);
    for ahead in [[130, 0], [110, 60], [150, 40]] {
        for (name, weapon) in grips {
            out.push(Pair {
                name: format!("{name}, mounted"),
                striker: mounted(with(weapon)),
                victim: mounted(naked.clone()),
                ahead,
                victim_turned: 0,
                way: RIGHT,
                hold: 700,
            });
        }
    }
    out
}

impl Builder<'_> {
    /// How much blows hurt and how long they take.
    fn blows(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let gather = self.duels(&duels(rack))?;
        self.missions.push(Mission {
            id: "blows",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 180,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// How long blows at nobody and the raising of shields take.
    fn swings(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut pairs = swings(rack);
        pairs.extend(quick_shots(&mut self.shop, rack)?);
        let gather = self.duels(&into_the_air(pairs))?;
        self.missions.push(Mission {
            id: "swings",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 60,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(Some(line))),
            ],
        });
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        let shields = [
            (0, 100, rack.shield),
            (5, 100, rack.shield),
            (10, 100, rack.shield),
            (0, 60, rack.slow_shield),
            (0, 150, rack.fast_shield),
            (10, 60, rack.slow_shield),
        ];
        for (index, (level, speed, shield)) in shields.into_iter().enumerate() {
            let who = person(&[rack.base, rack.clothes])
                .with(flag::SHIELD, shield)
                .skilled("skl_shield", level);
            let troop = self.troop(&who)?;
            let kind = self.kind(format!("raises a shield of speed {speed}, skill {level}"));
            let place = [4000 + index as i64 * 500, 4000, 0];
            gather.extend(self.enter(agent, troop, kind, 0, place));
        }
        self.missions.push(Mission {
            id: "guards",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 14,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_guards(line)),
            ],
        });
        let gather = self.duels(&shield_duels(rack))?;
        self.missions.push(Mission {
            id: "shields",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 60,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (0.0, ALWAYS, keep_guard(true)),
            ],
        });
        let gather = self.duels(&worn_out(rack))?;
        self.missions.push(Mission {
            id: "worn_shields",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 75,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, order_blows(None)),
                (0.0, ALWAYS, keep_guard(false)),
                (ON_HIT, ALWAYS, note_hit(line)),
            ],
        });
        Some(())
    }

    /// A row of people with random faces in front of a far camera, to count how
    /// many of them look the same.
    fn faces(&mut self, rack: &Rack) -> Option<()> {
        let troops = &self.shop.module.troops;
        let farmer = troops.iter().find(|t| t.id == "trp_farmer")?;
        let keys = farmer.face_keys;
        let troop = self.troop(&person(&[rack.clothes]))?;
        self.troops.last_mut()?.face_keys = keys;
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        for index in 0..14 {
            gather.extend(self.enter(agent, troop, 0, 0, [5000 + index * 45, 9000, 180]));
            gather.extend(code![
                str_store_agent_face_keys(1, agent);
                display_message(self.face);
            ]);
        }
        let mut watch = code![set_fixed_point_multiplier(100); mission_cam_set_mode(1);];
        // From far away nobody is seen from the side.
        watch.extend(at(1, [5292, 6000], 0));
        watch.extend(code![
            position_set_z_to_ground_level(1);
            position_move_z(1, 165);
            mission_cam_set_position(1);
            mission_cam_set_aperture(13);
        ]);
        self.missions.push(Mission {
            id: "faces",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 45,
            triggers: vec![(0.5, ONCE, gather), (1.0, ALWAYS, watch)],
        });
        Some(())
    }

    /// The same blows with each setting of the speed of combat.
    fn paces(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let naked = person(&[rack.clothes]);
        let speed = local(0);
        for setting in [0, 1, 2, 3, 4] {
            let pairs: Vec<Pair> = (0..6)
                .map(|_| Pair {
                    name: format!("combat speed {setting}"),
                    striker: person(&[rack.base, rack.clothes]),
                    victim: naked.clone(),
                    ahead: [0, 110],
                    victim_turned: 180,
                    way: OVER,
                    hold: 700,
                })
                .collect();
            let mut gather = code![options_set_combat_speed(setting);];
            gather.extend(self.duels(&into_the_air(pairs))?);
            gather.extend(code![options_get_combat_speed(speed);]);
            self.missions.push(Mission {
                id: ["pace_0", "pace_1", "pace_2", "pace_3", "pace_4"][setting as usize],
                flags: 0,
                visitors: Vec::new(),
                player: None,
                seconds: 25,
                triggers: vec![
                    (0.5, ONCE, gather),
                    (0.45, ALWAYS, hold_places()),
                    (0.0, ALWAYS, order_blows(Some(line))),
                    (ON_HIT, ALWAYS, note_hit(line)),
                ],
            });
        }
        Some(())
    }
}

/// Victims who show the back, with a shield on it and without.
fn backs(rack: &Rack) -> [(&'static str, Person); 2] {
    // Somebody without a weapon for one hand would not take the shield.
    let bare = person(&[rack.polearm_both, rack.base, rack.clothes]);
    let bare = bare.with(flag::POLEARM, rack.polearm_both);
    let shielded = bare.clone().with(flag::SHIELD, rack.tough_shield);
    [("back", bare), ("back with a shield of 40", shielded)]
}

/// Those whose blows are timed. The victims are too far away to be hit.
fn into_the_air(mut pairs: Vec<Pair>) -> Vec<Pair> {
    for pair in &mut pairs {
        pair.ahead = [0, 900];
        pair.hold = 0;
    }
    pairs
}

/// Archers who draw and shoot as soon as they can.
fn quick_shots(shop: &mut Shop, rack: &Rack) -> Option<Vec<Pair>> {
    let mut out = Vec::new();
    for (name, like, ammunition) in [
        ("bow", "itm_war_bow", Some("itm_arrows")),
        ("crossbow", "itm_crossbow", Some("itm_bolts")),
        ("javelin", "itm_javelin", None),
    ] {
        let weapon = shop.make(like, |item| {
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::SPEED] = 100;
        })?;
        let mut items = vec![weapon, rack.clothes];
        if let Some(like) = ammunition {
            items.insert(1, shop.make(like, |item| item.stats[stat::DIFFICULTY] = 0)?);
        }
        for points in [20, 100, 450] {
            let mut who = person(&items).trained(points);
            who.flags |= flag::RANGED;
            out.push(Pair {
                name: format!("in the air: {name}, proficiency {points}"),
                striker: who,
                victim: person(&[rack.clothes]),
                ahead: [0, 900],
                victim_turned: 180,
                way: THRUST,
                hold: 0,
            });
        }
    }
    Some(out)
}

/// Everything that is said to change the speed of a weapon.
fn swings(rack: &Rack) -> Vec<Pair> {
    let with = |weapon: i64| person(&[weapon, rack.clothes]);
    let mounted = |who: Person| who.with(flag::HORSE, rack.horse).skilled("skl_riding", 5);
    let mut out = Vec::new();
    let mut add = |name: String, striker: Person| {
        out.push(Pair {
            name: format!("in the air: {name}"),
            striker,
            victim: person(&[rack.clothes]),
            ahead: [0, 900],
            victim_turned: 180,
            way: RIGHT,
            hold: 0,
        });
    };
    for points in [20, 100, 200, 300, 450] {
        add(
            format!("proficiency {points}"),
            with(rack.base).trained(points),
        );
    }
    add("speed 70".to_owned(), with(rack.slow));
    add("speed 130".to_owned(), with(rack.fast));
    // Is the penalty for a shield subtracted or multiplied, and when?
    let shielded = |weapon: i64| with(weapon).with(flag::SHIELD, rack.shield);
    add("polearm of speed 60".to_owned(), with(rack.slow_polearm));
    add(
        "polearm of speed 60, shield".to_owned(),
        shielded(rack.slow_polearm),
    );
    let master = shielded(rack.polearm).trained(450);
    add("polearm, shield, proficiency 450".to_owned(), master);
    let grips = [
        ("one-handed", rack.base),
        ("polearm", rack.polearm),
        ("polearm for both hands", rack.polearm_both),
        ("two-handed", rack.two_handed),
        ("two-handed for both hands", rack.two_handed_both),
    ];
    for (name, weapon) in grips {
        add(format!("{name}, alone"), with(weapon));
        if weapon != rack.polearm_both && weapon != rack.two_handed_both {
            add(
                format!("{name}, shield"),
                with(weapon).with(flag::SHIELD, rack.shield),
            );
        }
        add(format!("{name}, mounted"), mounted(with(weapon)));
    }
    out
}

/// Blows at raised shields.
fn shield_duels(rack: &Rack) -> Vec<Pair> {
    let mut out = Vec::new();
    let mut add = |name: &str, weapon: i64, shield: i64, level: i64| {
        out.push(Pair {
            name: format!("at a shield: {name}"),
            striker: person(&[weapon, rack.clothes]),
            victim: person(&[rack.base, rack.clothes])
                .with(flag::SHIELD, shield)
                .skilled("skl_shield", level),
            ahead: [0, 110],
            victim_turned: 180,
            way: OVER,
            hold: 700,
        });
    };
    for level in [0, 5, 10] {
        let name = format!("resistance 0, skill {level}");
        add(&name, rack.base, rack.shield, level);
        let name = format!("resistance 40, skill {level}");
        add(&name, rack.base, rack.tough_shield, level);
    }
    for (weapon, bit) in [(rack.axe_1, 25), (rack.axe_2, 26)] {
        add(&format!("weapon with bit {bit}"), weapon, rack.shield, 0);
    }
    add(
        "weapon with bit 26, resistance 40",
        rack.axe_2,
        rack.tough_shield,
        0,
    );
    out
}

/// Blows at shields until they break.
fn worn_out(rack: &Rack) -> Vec<Pair> {
    let mut out = Vec::new();
    for &(resistance, shield) in &rack.worn_shields {
        for level in [0, 3, 6] {
            if resistance != 0 && resistance != 40 {
                continue;
            }
            out.push(Pair {
                name: format!("wears out: resistance {resistance}, skill {level}"),
                striker: person(&[rack.base, rack.clothes]),
                victim: person(&[rack.base, rack.clothes])
                    .with(flag::SHIELD, shield)
                    .skilled("skl_shield", level),
                ahead: [0, 110],
                victim_turned: 180,
                way: OVER,
                hold: 700,
            });
        }
    }
    out
}

/// Victims with a shield hold it up all the time.
fn keep_guard(refill: bool) -> Block {
    let (agent, way) = (local(0), local(1));
    let mut out = code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, slot::KIND, 1);
        agent_get_slot(way, agent, slot::WAY);
        eq(way, 0);
        agent_get_wielded_item(way, agent, 1);
        gt(way, 0);
        agent_set_defend_action(agent, 3, 500);
    ];
    if refill {
        out.extend(code![agent_refill_wielded_shield_hit_points(agent);]);
    }
    out.extend(code![try_end();]);
    out
}

/// Writes down a blow at a shield, and maybe spares the shield.
fn note_shield_hit(text: i64, spare: bool) -> Block {
    let (striker, damage, kind, aside) = (local(0), local(1), local(2), local(3));
    let mut out = code![
        store_trigger_param(striker, 2);
        store_trigger_param(damage, 3);
        agent_get_slot(kind, striker, slot::KIND);
        gt(kind, 0);
    ];
    if spare {
        out.extend(code![set_trigger_result(0);]);
    }
    out.extend(code![agent_get_slot(aside, striker, slot::ASIDE);]);
    out.extend(say(text, about::SHIELD_HIT, &[kind, damage, aside]));
    out
}

/// Orders shields up again and again and writes down how high the left hand is
/// in every frame. The state of the defense itself changes at once.
fn order_guards(text: i64) -> Block {
    let (agent, now, height, ground, since, kind) =
        (local(0), local(1), local(2), local(3), local(4), local(5));
    let mut out = code![
        store_mission_timer_a_msec(now);
        set_fixed_point_multiplier(1000);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(kind, agent, slot::KIND);
        gt(kind, 0);
        agent_get_slot(since, agent, slot::ORDERED);
        store_sub(since, now, since);
        try_begin();
        ge(since, 2000);
        agent_set_slot(agent, slot::ORDERED, now);
        assign(since, 0);
        try_end();
        try_begin();
        is_between(since, 0, 900);
        agent_set_defend_action(agent, 3, 100);
        try_end();
        is_between(since, 0, 600);
        agent_get_position(1, agent);
        position_get_z(ground, 1);
        agent_get_bone_position(2, agent, LEFT_HAND, 1);
        position_get_z(height, 2);
        val_sub(height, ground);
    ];
    out.extend(say(text, about::GUARD, &[kind, since, height, agent]));
    out.extend(code![try_end();]);
    out
}

/// A party on the map of the campaign.
struct Traveler {
    name: String,
    /// The troop of the first member.
    leader: i64,
    soldiers: i64,
    flags: i64,
    morale: Option<i64>,
    /// What the script about its speed says, 0 for nothing.
    answer: i64,
    way: [[f32; 2]; 2],
}

/// Whoever shoots, how far away the victim is, and how they shoot.
struct Shooter {
    name: String,
    who: Person,
    meters: i64,
    /// Somebody who is turned this way, instead of the usual victim.
    victim: Option<(Person, i64)>,
}

/// Writes down how fast everybody is.
fn watch_runners(text: i64) -> Block {
    let (agent, kind, now, y) = (local(0), local(1), local(2), local(3));
    let (fast, far) = (local(4), local(5));
    let mut out = code![
        set_fixed_point_multiplier(1000);
        store_mission_timer_b_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, slot::KIND, 1);
        agent_get_slot(kind, agent, slot::KIND);
    ];
    out.extend(keep_armed(agent));
    out.extend(code![
        agent_get_speed(3, agent);
        position_get_y(fast, 3);
        agent_get_position(2, agent);
        position_get_y(y, 2);
        store_sub(far, y, 25_000);
    ]);
    out.extend(say(text, about::RUN, &[kind, now, fast, far, agent]));
    out.extend(code![try_end();]);
    out
}

/// Sends an arrow from everybody who has a place for it, a little further to
/// the side each time.
fn look_for_edges(bow: [i64; 2]) -> Block {
    let (agent, aside, x, y) = (local(0), local(1), local(2), local(3));
    let mut out = code![
        set_fixed_point_multiplier(100);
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
        agent_get_slot(x, agent, slot::PLACE[0]);
        agent_get_slot(y, agent, slot::PLACE[1]);
    ]);
    out.extend(at(1, [x, y], 0));
    let [bow, arrows] = bow.map(|i| tagged(ITEM, i as usize));
    out.extend(code![
        position_move_z(1, 125);
        position_move_y(1, 100);
        position_move_x(1, aside);
        add_missile(agent, 1, 6000, bow, 0, arrows, 0);
        try_end();
    ]);
    out
}

/// Writes down what those wear who came in through the entries of a mission.
fn look_at_guests(text: i64, first: i64) -> Block {
    let (agent, entry) = (local(0), local(1));
    let slots: Vec<i64> = (0..6).map(|s| local(10 + s)).collect();
    let mut out = code![
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_entry_no(entry, agent);
        gt(entry, 0);
        val_add(entry, first);
    ];
    for (at, slot) in slots.iter().enumerate() {
        out.extend(code![agent_get_item_slot(*slot, agent, at as i64);]);
    }
    out.extend(say(text, about::EQUIPMENT, &[vec![entry], slots].concat()));
    out.extend(code![try_end();]);
    out
}

impl Builder<'_> {
    fn shooters(&mut self, rack: &Rack) -> Option<(Vec<Shooter>, [i64; 2])> {
        let line = self.line;
        let shop = &mut self.shop;
        let impact = Trigger {
            interval: ON_IMPACT,
            operations: note_impact(line),
        };
        let shot = Trigger {
            interval: ON_SHOT,
            operations: note_shot(),
        };
        let mut feed = |like: &str, sharp: bool| {
            shop.make(like, |item| {
                item.flags &= !THROUGH_SHIELDS;
                if sharp {
                    item.flags |= THROUGH_SHIELDS;
                }
                item.stats[stat::THRUST] = 0;
                item.stats[stat::DIFFICULTY] = 0;
                item.stats[stat::NUMBER] = 100;
                item.triggers = vec![impact.clone()];
            })
        };
        let arrows = feed("itm_arrows", false)?;
        let sharp = feed("itm_arrows", true)?;
        let bolts = feed("itm_bolts", false)?;
        let bullets = feed("itm_cartridges", false)?;
        let mut weapon = |like: &str, speed: i64, difficulty: i64, triggers: &[&Trigger]| {
            shop.make(like, |item| {
                // Pierces, so that people without armor take all of it.
                item.stats[stat::THRUST] = 256 + 60;
                item.stats[stat::SHOT_SPEED] = speed;
                item.stats[stat::DIFFICULTY] = difficulty;
                item.stats[stat::LEGS] = 100;
                item.stats[stat::SPEED] = 100;
                item.weight = 1.0;
                item.flags &= !0x800_0000 & !0x10_0000;
                item.triggers = triggers.iter().map(|t| (*t).clone()).collect();
            })
        };
        let bow = weapon("itm_war_bow", 60, 0, &[&shot])?;
        let slow_bow = weapon("itm_war_bow", 40, 0, &[&shot])?;
        let mut strong = Vec::new();
        for rating in [205, 220] {
            strong.push((rating, weapon("itm_war_bow", rating, 0, &[&shot])?));
        }
        let hard_bow = weapon("itm_war_bow", 60, 3, &[&shot])?;
        let crossbow = weapon("itm_crossbow", 60, 0, &[&shot])?;
        let pistol = weapon("itm_flintlock_pistol", 60, 0, &[&shot])?;
        let javelin = shop.make("itm_javelin", |item| {
            // Thrown weapons hold the missile and the hand in one record.
            item.stats[stat::THRUST] = 256 + 60;
            item.stats[stat::SHOT_SPEED] = 30;
            item.stats[stat::DIFFICULTY] = 0;
            item.stats[stat::LEGS] = 100;
            item.stats[stat::NUMBER] = 50;
            item.flags &= !0x2000_0000;
            item.weight = 1.0;
            item.triggers = vec![shot.clone(), impact.clone()];
        })?;
        let mut out = Vec::new();
        let mut add = |name: String, who: Person, meters: i64| {
            out.push(Shooter {
                name,
                who,
                meters,
                victim: None,
            });
        };
        let archer = |weapon: i64, feed: i64| {
            person(&[weapon, feed, rack.clothes])
                .with(flag::RANGED, feed)
                .trained(450)
        };
        for power in [0, 2, 4, 6, 10] {
            let who = archer(bow, arrows).skilled("skl_power_draw", power);
            add(format!("bow, power draw {power}"), who, 15);
        }
        for power in [5, 7, 10] {
            let who = archer(hard_bow, arrows).skilled("skl_power_draw", power);
            add(format!("bow that needs 3, power draw {power}"), who, 15);
        }
        for meters in [8, 60] {
            add(format!("bow, {meters} meters"), archer(bow, arrows), meters);
        }
        add("slow bow".to_owned(), archer(slow_bow, arrows), 15);
        for (rating, bow) in strong {
            add(
                format!("strong bow {rating}, 60 meters"),
                archer(bow, arrows),
                60,
            );
        }
        add(
            "bow, strength 60".to_owned(),
            archer(bow, arrows).strong(60),
            15,
        );
        for points in [20, 150] {
            let who = archer(bow, arrows).trained(points);
            add(format!("bow, proficiency {points}"), who, 15);
        }
        add("crossbow".to_owned(), archer(crossbow, bolts), 15);
        add(
            "crossbow, strength 60".to_owned(),
            archer(crossbow, bolts).strong(60),
            15,
        );
        for points in [20, 150] {
            let who = archer(crossbow, bolts).trained(points);
            add(format!("crossbow, proficiency {points}"), who, 15);
        }
        add("pistol".to_owned(), archer(pistol, bullets), 15);
        let thrower = || {
            person(&[javelin, rack.clothes])
                .with(flag::RANGED, javelin)
                .trained(450)
        };
        for power in [0, 5, 10] {
            let who = thrower().skilled("skl_power_throw", power);
            add(format!("javelin, power throw {power}"), who, 15);
        }
        add("javelin, strength 60".to_owned(), thrower().strong(60), 15);
        // Riders without this skill shoot with bows only, see iders.rs.
        for skill in [1, 5, 10] {
            let ride = |who: Person| {
                who.with(flag::HORSE, rack.horse)
                    .skilled("skl_riding", 5)
                    .skilled("skl_horse_archery", skill)
            };
            let name = |what: &str| format!("{what} on a horse, horse archery {skill}");
            add(name("bow"), ride(archer(bow, arrows)), 15);
            add(name("javelin"), ride(thrower()), 15);
            add(name("crossbow"), ride(archer(crossbow, bolts)), 15);
        }
        // Only the first arrow finds the shield still on the back, because
        // people take it into the hand when they are shot at.
        for (name, victim) in backs(rack) {
            for _ in 0..8 {
                out.push(Shooter {
                    name: format!("bow, at the {name}"),
                    who: archer(bow, arrows),
                    meters: 15,
                    victim: Some((victim.clone(), 0)),
                });
            }
        }
        let shields = rack.worn_shields.iter().filter(|(r, _)| *r < 40);
        let mut raised: Vec<_> = shields.map(|s| ("piercing arrows", sharp, *s)).collect();
        raised.push(("arrows", arrows, rack.worn_shields[0]));
        for (what, feed, (resistance, shield)) in raised {
            let victim = person(&[rack.base, rack.clothes]).with(flag::SHIELD, shield);
            out.push(Shooter {
                name: format!("{what} at a raised shield of {resistance}"),
                who: archer(bow, feed),
                meters: 15,
                victim: Some((victim, 180)),
            });
        }
        Some((out, [bow, arrows]))
    }

    fn shots(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let (shooters, bow) = self.shooters(rack)?;
        self.edges(rack, bow)?;
        let naked = self.troop(&person(&[rack.clothes]))?;
        let mut troops = Vec::new();
        for shooter in &shooters {
            troops.push(self.troop(&shooter.who)?);
        }
        for (id, rain) in [("shots", 0), ("shots_in_rain", 1)] {
            let (archer, victim) = (local(0), local(1));
            let mut gather = code![
                set_fixed_point_multiplier(100);
                team_set_relation(0, 1, -1);
            ];
            for (index, (shooter, troop)) in shooters.iter().zip(&troops).enumerate() {
                let mut name = shooter.name.clone();
                if rain == 1 {
                    name.push_str(", rain");
                }
                let kind = self.kind(name);
                let x = 2000 + index as i64 * 350;
                gather.extend(self.enter(archer, *troop, kind, 0, [x, 5000, 0]));
                let y = 5000 + shooter.meters * 100;
                let (target, turned) = match &shooter.victim {
                    Some((person, turned)) => (self.troop(person)?, *turned),
                    None => (naked, 180),
                };
                gather.extend(self.enter(victim, target, kind, 1, [x, y, turned]));
                if let Some((person, _)) = &shooter.victim {
                    let weapon = person.items[0];
                    gather.extend(code![agent_set_slot(victim, slot::ARMED, weapon);]);
                    let slots: Vec<i64> = (0..6).map(|s| local(10 + s)).collect();
                    for (at, slot) in slots.iter().enumerate() {
                        gather.extend(code![agent_get_item_slot(*slot, victim, at as i64);]);
                    }
                    let values = [vec![kind], slots].concat();
                    gather.extend(say(line, about::EQUIPMENT, &values));
                }
                gather.extend(code![
                    agent_set_slot(archer, slot::PARTNER, victim);
                    agent_ai_set_aggressiveness(victim, 0);
                ]);
            }
            // Missiles that no weapon sends.
            for (index, speed) in [60, 30].into_iter().enumerate() {
                let kind = self.kind(format!("a missile of {speed} from a script"));
                let x = 2000 + (shooters.len() + index) as i64 * 350;
                gather.extend(self.enter(archer, naked, kind, 0, [x, 5000, 0]));
                gather.extend(code![agent_set_slot(archer, slot::SPEED, speed);]);
            }
            self.missions.push(Mission {
                id,
                flags: 0,
                visitors: Vec::new(),
                player: None,
                seconds: 160 - rain * 60,
                triggers: vec![
                    (0.3, ALWAYS, code![set_rain(rain, 100);]),
                    (0.5, ONCE, gather),
                    (0.45, ALWAYS, hold_places()),
                    (0.0, ALWAYS, watch_shooters(line)),
                    (0.0, ALWAYS, keep_guard(true)),
                    (ON_HIT, ALWAYS, note_hit(line)),
                    (2.0, ALWAYS, launch(bow)),
                ],
            });
        }
        Some(())
    }
}

/// Sends a missile from whoever has a speed for it.
fn launch([bow, arrows]: [i64; 2]) -> Block {
    let (agent, speed, now, value) = (local(0), local(1), local(2), local(3));
    let mut out = code![
        set_fixed_point_multiplier(100);
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_get_slot(speed, agent, slot::SPEED);
        gt(speed, 0);
        val_mul(speed, 100);
        agent_get_position(1, agent);
        position_move_z(1, 150);
        position_move_y(1, 100);
        position_rotate_x(1, 4);
        agent_set_slot(agent, slot::SHOT, now);
    ];
    let axes = [op::position_get_x, op::position_get_y, op::position_get_z];
    for (read, slot) in axes.into_iter().zip(slot::FROM) {
        out.push(operation(read, &[value, 1]));
        out.push(operation(op::agent_set_slot, &[agent, slot, value]));
    }
    let [bow, arrows] = [bow, arrows].map(|i| tagged(ITEM, i as usize));
    out.extend(code![add_missile(agent, 1, speed, bow, 0, arrows, 0); try_end();]);
    out
}

/// Lets shooters look at their victims and times their actions.
fn watch_shooters(text: i64) -> Block {
    let (agent, partner, now, action, old) = (local(0), local(1), local(2), local(3), local(4));
    let (kind, since) = (local(5), local(6));
    let mut out = code![
        store_mission_timer_a_msec(now);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_get_slot(partner, agent, slot::PARTNER);
        gt(partner, 0);
        agent_set_look_target_agent(agent, partner);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_attack_action(action, agent);
        agent_get_slot(old, agent, slot::ACTION);
    ];
    out.push(not(operation(op::eq, &[action, old])));
    out.extend(code![
        agent_get_slot(since, agent, slot::SINCE);
        store_sub(since, now, since);
    ]);
    out.extend(say(text, about::ACTION, &[kind, old, action, since]));
    out.extend(code![
        agent_set_slot(agent, slot::ACTION, action);
        agent_set_slot(agent, slot::SINCE, now);
        try_begin();
        eq(action, 2);
        // The time since the bow was raised, for the hits that follow.
        store_sub(old, now, since);
        agent_set_slot(agent, slot::ORDERED, old);
        agent_set_slot(agent, slot::RELEASED, now);
        try_end();
        try_end();
    ]);
    out
}

impl Builder<'_> {
    /// How fast people run with what they are and carry.
    fn runs(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut coat = |weight: f32| {
            self.shop.make("itm_leather_jerkin", |item| {
                item.stats = [0; 11];
                item.weight = weight;
            })
        };
        let coats = [coat(20.0)?, coat(40.0)?, coat(60.0)?];
        let mut club = |weight: f32, length: i64| {
            self.shop.make(SWORD, |item| {
                item.flags = ONE_HANDED | PRIMARY;
                item.weight = weight;
                item.stats[stat::LENGTH] = length;
            })
        };
        let clubs = [club(10.0, 100)?, club(10.0, 200)?, club(20.0, 100)?];
        let bare = || person(&[rack.clothes]).agile(3);
        let armed = |club: i64| person(&[club, rack.clothes]).agile(3);
        let skill = "skl_athletics";
        let runners = [
            ("nothing", bare()),
            ("agility 15", bare().agile(15)),
            ("agility 30", bare().agile(30)),
            ("strength 60", bare().strong(60)),
            ("athletics 5", bare().skilled(skill, 5)),
            ("athletics 10", bare().skilled(skill, 10)),
            ("20 kg", person(&[coats[0]]).agile(3)),
            ("40 kg", person(&[coats[1]]).agile(3)),
            ("60 kg", person(&[coats[2]]).agile(3)),
            (
                "60 kg, athletics 10, agility 30",
                person(&[coats[2]]).agile(30).skilled(skill, 10),
            ),
            ("club of 10 kg, 1 m", armed(clubs[0])),
            ("club of 10 kg, 1 m, in the hand", armed(clubs[0])),
            ("club of 10 kg, 2 m, in the hand", armed(clubs[1])),
            ("club of 20 kg, 1 m, in the hand", armed(clubs[2])),
        ];
        let agent = local(0);
        let mut gather = code![set_fixed_point_multiplier(100);];
        let mut lane = 0;
        for (name, who) in &runners {
            let troop = self.troop(who)?;
            let kind = self.kind(format!("runs: {name}"));
            for _ in 0..1 {
                let x = 2000 + lane * 900;
                lane += 1;
                gather.extend(self.enter(agent, troop, kind, 0, [x, 2500, 0]));
                if name.ends_with("in the hand") {
                    gather.extend(code![agent_set_slot(agent, slot::ARMED, who.items[0]);]);
                }
            }
        }
        let x = local(3);
        let mut start = code![
            set_fixed_point_multiplier(100);
            reset_mission_timer_b();
            try_for_agents(agent);
            agent_is_human(agent);
            agent_slot_ge(agent, slot::KIND, 1);
            agent_get_slot(x, agent, slot::PLACE[0]);
        ];
        start.extend(at(1, [x, 23_000], 0));
        start.extend(code![
            agent_set_scripted_destination(agent, 1, 0);
            agent_set_speed_limit(agent, 100);
            try_end();
        ]);
        self.missions.push(Mission {
            id: "runs",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 16,
            triggers: vec![
                (0.5, ONCE, gather),
                (4.0, ONCE, start),
                (0.2, ALWAYS, watch_runners(line)),
            ],
        });
        Some(())
    }

    /// What soldiers take from what they own, and what faces they have.
    fn choices(&mut self, rack: &Rack) -> Option<()> {
        let mut gear = |like: &str, value: i64, flags: i64| {
            self.shop.make(like, |item| {
                item.value = value;
                item.stats[stat::DIFFICULTY] = 0;
                item.flags = item.flags & 0xff | PRIMARY | flags;
            })
        };
        let coats: Vec<i64> = [100, 200, 400, 800]
            .into_iter()
            .map(|v| gear("itm_leather_jerkin", v, 0xf00))
            .collect::<Option<_>>()?;
        let hats: Vec<i64> = [100, 400]
            .into_iter()
            .map(|v| gear("itm_leather_cap", v, 0))
            .collect::<Option<_>>()?;
        let swords: Vec<i64> = [100, 200, 400]
            .into_iter()
            .map(|v| gear(SWORD, v, 0))
            .collect::<Option<_>>()?;
        let axe = gear("itm_two_handed_axe", 300, BOTH_HANDS)?;
        let spears: Vec<i64> = [100, 300]
            .into_iter()
            .map(|v| gear("itm_spear", v, 0))
            .collect::<Option<_>>()?;
        let shields: Vec<i64> = [100, 300]
            .into_iter()
            .map(|v| gear("itm_tab_shield_round_a", v, 0))
            .collect::<Option<_>>()?;
        let bow = gear("itm_war_bow", 200, BOTH_HANDS)?;
        let arrows = gear("itm_arrows", 100, 0)?;
        let crossbow = gear("itm_crossbow", 500, BOTH_HANDS)?;
        let bolts = gear("itm_bolts", 100, 0)?;
        let javelins = gear("itm_javelin", 200, 0)?;
        let cheap_javelins = gear("itm_javelin", 150, 0)?;
        let dear_javelins = gear("itm_javelin", 250, 0)?;
        let pistol = gear("itm_flintlock_pistol", 50, 0)?;
        let bullets = gear("itm_cartridges", 100, 0)?;
        let more_arrows = gear("itm_arrows", 150, 0)?;
        let quivers = [bow, arrows, more_arrows];

        let owner = |flags: i64, items: &[&[i64]]| Person {
            flags,
            ..person(&items.concat())
        };
        let all_weapons: [&[i64]; 7] = [
            &swords,
            &spears,
            &shields,
            &[bow, arrows, arrows],
            &[javelins],
            &[axe],
            &coats[..1],
        ];
        let guns: [&[i64]; 5] = [
            &[bow, arrows],
            &[crossbow, bolts],
            &[pistol, bullets],
            &swords[..1],
            &coats[..1],
        ];
        use flag::{ARMOR, HERO, POLEARM, RANGED, SHIELD};
        let owners = [
            ("four coats, guaranteed", owner(ARMOR, &[&coats])),
            ("four coats", owner(0, &[&coats])),
            ("one coat", owner(0, &[&coats[..1]])),
            ("two hats", owner(ARMOR, &[&hats, &coats[..1]])),
            ("a hero with four coats", owner(HERO, &[&coats, &hats])),
            ("three swords", owner(ARMOR, &[&swords, &coats[..1]])),
            (
                "a sword and two shields",
                owner(ARMOR, &[&swords[..1], &shields, &coats[..1]]),
            ),
            (
                "a sword and two shields, guaranteed",
                owner(ARMOR | SHIELD, &[&swords[..1], &shields, &coats[..1]]),
            ),
            (
                "an axe for both hands and a shield, guaranteed",
                owner(ARMOR | SHIELD, &[&[axe], &shields[..1], &coats[..1]]),
            ),
            ("a spear only", owner(ARMOR, &[&spears[..1], &coats[..1]])),
            (
                "a sword and two spears",
                owner(ARMOR, &[&swords[..1], &spears, &coats[..1]]),
            ),
            (
                "a sword and two spears, guaranteed",
                owner(ARMOR | POLEARM, &[&swords[..1], &spears, &coats[..1]]),
            ),
            (
                "a sword and a bow",
                owner(ARMOR, &[&swords[..1], &[bow, arrows], &coats[..1]]),
            ),
            (
                "a sword and a bow, guaranteed",
                owner(ARMOR | RANGED, &[&swords[..1], &[bow, arrows], &coats[..1]]),
            ),
            ("bow, crossbow, pistol, sword", owner(ARMOR, &guns)),
            (
                "bow, crossbow, pistol, sword, guaranteed",
                owner(ARMOR | RANGED, &guns),
            ),
            (
                "a bow and cheap javelins, guaranteed",
                owner(
                    ARMOR | RANGED,
                    &[&[bow, arrows, cheap_javelins], &coats[..1]],
                ),
            ),
            (
                "a bow and dear javelins, guaranteed",
                owner(
                    ARMOR | RANGED,
                    &[&[bow, arrows, dear_javelins], &coats[..1]],
                ),
            ),
            (
                "a bow and javelins of one price, guaranteed",
                owner(ARMOR | RANGED, &[&[bow, arrows, javelins], &coats[..1]]),
            ),
            (
                "javelins and a bow of one price, guaranteed",
                owner(ARMOR | RANGED, &[&[javelins, bow, arrows], &coats[..1]]),
            ),
            (
                "a bow and two quivers, guaranteed",
                owner(ARMOR | RANGED, &[&quivers, &swords[..1], &coats[..1]]),
            ),
            (
                "a hero with a bow, two quivers and a sword",
                owner(HERO, &[&quivers, &swords[..1], &coats[..1]]),
            ),
            (
                "a hero with swords and javelins",
                owner(HERO, &[&swords, &[javelins], &coats[..1]]),
            ),
            ("everything", owner(ARMOR, &all_weapons)),
            (
                "everything, guaranteed",
                owner(ARMOR | RANGED | SHIELD | POLEARM, &all_weapons),
            ),
            ("a hero with everything", owner(ARMOR | HERO, &all_weapons)),
        ];
        let line = self.line;
        let (agent, round, limit) = (local(0), local(1), local(2));
        let mut spawn = code![set_fixed_point_multiplier(100);];
        for (index, (name, who)) in owners.iter().enumerate() {
            let troop = self.troop(who)?;
            let kind = self.kind(format!("owns: {name}"));
            spawn.extend(code![assign(limit, 2); try_for_range(round, 0, limit);]);
            let place = [3000 + index as i64 * 500, 3000];
            spawn.extend(at(1, place, 0));
            spawn.extend(code![
                set_spawn_position(1);
                spawn_agent(tagged(TROOP, troop as usize));
                assign(agent, reg(0));
            ]);
            let slots: Vec<i64> = (0..6).map(|s| local(10 + s)).collect();
            for (at, slot) in slots.iter().enumerate() {
                spawn.extend(code![agent_get_item_slot(*slot, agent, at as i64);]);
            }
            let mut values = vec![kind];
            values.extend(&slots);
            spawn.extend(say(line, about::EQUIPMENT, &values));
            spawn.extend(code![agent_fade_out(agent); try_end();]);
        }
        // Faces between the two ends of every key.
        let troops = &self.shop.module.troops;
        let recruit = troops.iter().find(|t| t.id == "trp_swadian_recruit")?;
        let recruit = recruit.face_keys;
        let troop = self.troop(&person(&[rack.clothes]))?;
        let last = self.troops.last_mut()?;
        last.face_keys = recruit;
        let face = self.face;
        spawn.extend(at(1, [3000, 4000], 0));
        for _ in 0..2 {
            spawn.extend(code![
                set_spawn_position(1);
                spawn_agent(tagged(TROOP, troop as usize));
                assign(agent, reg(0));
                str_store_agent_face_keys(1, agent);
                display_message(face);
                agent_fade_out(agent);
            ]);
        }
        self.missions.push(Mission {
            id: "choices",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 90,
            triggers: vec![(0.25, ALWAYS, spawn)],
        });
        Some(())
    }

    /// People whom the mission tells what to leave at home, and people with a
    /// seed of their own.
    fn guests(&mut self) -> Option<()> {
        const CIVILIAN: i64 = 0x2000_0000;
        const CLOSED: i64 = 0x8000_0000;
        const NO_CLOSED_HELMETS: i64 = 0x200;
        const ONLY_CIVILIAN: i64 = 0x1000_0000;
        let mut gear = |like: &str, value: i64, flags: i64| {
            self.shop.make(like, |item| {
                item.value = value;
                item.stats[stat::DIFFICULTY] = 0;
                item.flags = item.flags & 0xff | PRIMARY | flags;
            })
        };
        let mut items = vec![
            gear("itm_leather_jerkin", 100, CIVILIAN)?,
            gear("itm_leather_jerkin", 400, 0)?,
            gear("itm_leather_cap", 100, 0)?,
            gear("itm_leather_cap", 400, CLOSED)?,
        ];
        let first = self.kinds.len() as i64;
        let mut visitors = Vec::new();
        for (who, flags) in [("a hero", flag::HERO), ("a soldier", 0)] {
            for (how, alter) in [
                ("free to choose", 0),
                ("without closed helmets", NO_CLOSED_HELMETS),
                ("in civilian clothes", ONLY_CIVILIAN),
            ] {
                let troop = self.troop(&Person {
                    flags,
                    ..person(&items)
                })?;
                self.kind(format!("guest: {who} {how}"));
                visitors.push(Visitor {
                    troop,
                    alter,
                    dna: None,
                });
            }
        }
        for value in [100, 200, 300, 400] {
            let mut gear = |like: &str| {
                self.shop.make(like, |item| {
                    item.value = value;
                    item.stats[stat::DIFFICULTY] = 0;
                    item.flags = item.flags & 0xff | PRIMARY;
                })
            };
            items.push(gear(SWORD)?);
            items.push(gear("itm_leather_jerkin")?);
            items.push(gear("itm_leather_cap")?);
        }
        let troop = self.troop(&Person {
            flags: 0,
            ..person(&items)
        })?;
        for dna in [100, 100, 100, 200, 200, 200, 300, 300, 300] {
            self.kind(format!("guest: a soldier with the seed {dna}"));
            visitors.push(Visitor {
                troop,
                alter: 0,
                dna: Some(dna),
            });
        }
        self.missions.push(Mission {
            id: "guests",
            flags: 0,
            visitors,
            player: None,
            seconds: 5,
            triggers: vec![(2.0, ONCE, look_at_guests(self.line, first))],
        });
        // The same soldiers without a seed, twice at the same places.
        for (id, time) in [("strangers", "first"), ("strangers_again", "second")] {
            let first = self.kinds.len() as i64;
            let mut visitors = Vec::new();
            for entry in 1..=12 {
                self.kind(format!("stranger at the entry {entry}, {time} time"));
                visitors.push(Visitor {
                    troop,
                    alter: 0,
                    dna: None,
                });
            }
            self.missions.push(Mission {
                id,
                flags: 0,
                visitors,
                player: None,
                seconds: 5,
                triggers: vec![(2.0, ONCE, look_at_guests(self.line, first))],
            });
        }
        Some(())
    }

    /// Arrows that a script sends straight at raised shields, each a little
    /// further to the side, to see how wide the shields are.
    fn edges(&mut self, rack: &Rack, bow: [i64; 2]) -> Option<()> {
        let (sender, victim) = (local(0), local(1));
        let naked = self.troop(&person(&[rack.clothes]))?;
        let mut gather = code![set_fixed_point_multiplier(100); team_set_relation(0, 1, -1);];
        for (index, level) in [0, 5, 10].into_iter().enumerate() {
            let who = person(&[rack.base, rack.clothes])
                .with(flag::SHIELD, rack.shield)
                .skilled("skl_shield", level);
            let troop = self.troop(&who)?;
            let kind = self.kind(format!("width of a shield, skill {level}"));
            let x = 5000 + index as i64 * 2000;
            gather.extend(self.enter(sender, naked, kind, 0, [x, 5000, 0]));
            gather.extend(self.enter(victim, troop, kind, 1, [x, 5900, 180]));
            gather.extend(code![
                agent_set_slot(sender, slot::ASIDE, -WIDEST);
                agent_ai_set_aggressiveness(victim, 0);
            ]);
        }
        self.missions.push(Mission {
            id: "edges",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 70,
            triggers: vec![
                (0.5, ONCE, gather),
                (0.45, ALWAYS, hold_places()),
                (0.0, ALWAYS, keep_guard(true)),
                (0.25, ALWAYS, look_for_edges(bow)),
            ],
        });
        Some(())
    }

    /// Triggers that tell when they run.
    fn clocks(&mut self) -> Vec<([f32; 3], Block)> {
        let mut out = Vec::new();
        for times in [
            [2.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [2.0, 0.0, 3.0],
            [3.0, 0.0, 2.0],
            [2.0, 1.0, 3.0],
            [2.0, 3.0, 0.0],
        ] {
            let [every, delay, rearm] = times;
            let name = format!("clock: every {every} s, delay {delay} s, rearm {rearm} s");
            let kind = self.kind(name);
            let now = local(0);
            let mut tell = code![store_mission_timer_a_msec(now);];
            tell.extend(say(self.line, about::TICK, &[kind, now]));
            out.push((times, tell));
        }
        self.missions.push(Mission {
            id: CLOCK,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 40,
            triggers: Vec::new(),
        });
        out
    }

    /// What a defeated enemy is worth.
    fn lessons(&mut self, rack: &Rack) -> Option<()> {
        let line = self.line;
        let mut victims = Vec::new();
        for level in [1, 5, 10, 20, 30, 45] {
            let troop = self.troop(&person(&[rack.clothes]).level(level))?;
            victims.push((level, troop));
        }
        let hero = Person {
            flags: flag::HERO | flag::ARMOR,
            ..person(&[rack.base, rack.clothes])
        };
        let hero = self.troop(&hero.level(1))?;
        for (id, flags) in [("lessons", 0), ("lessons_in_the_arena", 1)] {
            let (player, friend, victim, before, after) =
                (local(0), local(1), local(2), local(3), local(4));
            let mut lesson = code![
                set_fixed_point_multiplier(100);
                team_set_relation(0, 1, -1);
                get_player_agent_no(player);
                agent_set_team(player, 0);
            ];
            lesson.extend(at(1, [5000, 5000], 0));
            lesson.extend(code![
                set_spawn_position(1);
                spawn_agent(tagged(TROOP, hero as usize));
                assign(friend, reg(0));
                agent_set_team(friend, 0);
            ]);
            for (who, name, troop) in [(player, "the player", 0), (friend, "a hero", hero)] {
                let kind = self.kind(format!("{id}: {name}"));
                for &(level, enemy) in &victims {
                    lesson.extend(at(1, [5000 + level * 100, 6000], 0));
                    lesson.extend(code![
                        set_spawn_position(1);
                        spawn_agent(tagged(TROOP, enemy as usize));
                        assign(victim, reg(0));
                        agent_set_team(victim, 1);
                        troop_get_xp(before, tagged(TROOP, troop as usize));
                        agent_deliver_damage_to_agent(who, victim, 1000);
                        troop_get_xp(after, tagged(TROOP, troop as usize));
                        store_sub(after, after, before);
                    ]);
                    lesson.extend(say(line, about::EXPERIENCE, &[kind, level, after]));
                }
            }
            self.missions.push(Mission {
                id,
                flags,
                visitors: Vec::new(),
                player: None,
                seconds: 5,
                triggers: vec![(1.0, ONCE, lesson)],
            });
        }
        Some(())
    }

    /// Parties that differ in one thing. Every hour a trigger writes down where
    /// they are and puts them back to the start of their way.
    fn travel(&mut self) -> Option<Block> {
        let module = self.shop.module;
        let map = Map::new(module.map.as_ref());
        let plain = speeds::line(module, &map, 3, &[16.0, 12.0])?;
        let sea = speeds::line(module, &map, 0, &[40.0, 32.0, 24.0])?;
        let find = |id: &str| module.troops.iter().position(|t| t.id == id);
        let foot = find("trp_swadian_footman")? as i64;
        let goods = self.shop.make("itm_tools", |item| item.weight = 50.0)?;
        let iron = self.shop.make(SWORD, |item| item.weight = 50.0)?;
        let coat = self.shop.make("itm_leather_jerkin", |item| {
            item.stats = [0; 11];
            item.weight = 60.0;
        })?;
        let mut mount = |speed: i64| {
            self.shop.make("itm_saddle_horse", |item| {
                item.stats[stat::DIFFICULTY] = 0;
                item.stats[stat::SHOT_SPEED] = speed;
            })
        };
        let (horse, racer) = (mount(40)?, mount(60)?);
        // Agility, athletics and riding.
        let mut hero = |items: &[i64], flags: i64, [agility, athletics, riding]: [i64; 3]| {
            let who = Person {
                flags: flag::HERO | flags,
                ..person(items).agile(agility)
            };
            let who = who.skilled("skl_athletics", athletics);
            self.troop(&who.skilled("skl_riding", riding))
        };
        let party = |name: String, leader: i64, soldiers: i64| Traveler {
            name,
            leader,
            soldiers,
            flags: 0,
            morale: None,
            answer: 0,
            way: plain,
        };
        let mut parties = Vec::new();
        for (name, items) in [
            ("nothing", vec![]),
            ("100 kg of goods", vec![goods; 2]),
            ("300 kg of goods", vec![goods; 6]),
            ("100 kg of swords", vec![iron; 2]),
            ("1 horse", vec![horse]),
            ("2 horses", vec![horse; 2]),
            ("5 horses", vec![horse; 5]),
            (
                "5 horses, 300 kg",
                [vec![horse; 5], vec![goods; 6]].concat(),
            ),
        ] {
            for soldiers in [0, 10] {
                let who = hero(&items, 0, [10, 0, 0])?;
                parties.push(party(format!("{name}, {soldiers} soldiers"), who, soldiers));
            }
        }
        let mounted = flag::MOUNTED | flag::HORSE;
        for riding in [0, 1, 3, 6, 10] {
            let rider = hero(&[horse], mounted, [10, 0, riding])?;
            parties.push(party(format!("rider, skill {riding}"), rider, 0));
        }
        for (name, items, flags, skills) in [
            (
                "rider without a horse, skill 5",
                vec![],
                flag::MOUNTED,
                [10, 0, 5],
            ),
            (
                "rider with a coat of 60 kg, skill 5",
                vec![horse, coat],
                mounted,
                [10, 0, 5],
            ),
            (
                "rider on a fast horse, skill 5",
                vec![racer],
                mounted,
                [10, 0, 5],
            ),
            (
                "rider, skill 5, agility 30",
                vec![horse],
                mounted,
                [30, 0, 5],
            ),
            (
                "rider, skill 5, athletics 10",
                vec![horse],
                mounted,
                [10, 10, 5],
            ),
            ("on foot with a horse, skill 5", vec![horse], 0, [10, 0, 5]),
            ("on foot, agility 3", vec![], 0, [3, 0, 0]),
            ("on foot, agility 20", vec![], 0, [20, 0, 0]),
            ("on foot, agility 30", vec![], 0, [30, 0, 0]),
            ("on foot, athletics 3", vec![], 0, [10, 3, 0]),
            ("on foot, athletics 6", vec![], 0, [10, 6, 0]),
            ("on foot, athletics 10", vec![], 0, [10, 10, 0]),
            ("on foot, coat of 60 kg", vec![coat], 0, [10, 0, 0]),
        ] {
            parties.push(party(name.to_owned(), hero(&items, flags, skills)?, 0));
        }
        // Soldiers, to compare them with heroes of the same skills.
        for (athletics, riding, rides) in [
            (0, 0, false),
            (3, 0, false),
            (10, 0, false),
            (0, 0, true),
            (0, 3, true),
            (0, 10, true),
        ] {
            let owned = if rides { vec![horse] } else { Vec::new() };
            let mut who = person(&owned);
            who.flags = if rides { mounted } else { 0 };
            let who = who.skilled("skl_athletics", athletics);
            let troop = self.troop(&who.skilled("skl_riding", riding))?;
            let name = if rides {
                format!("mounted soldier, skill {riding}")
            } else {
                format!("soldier, athletics {athletics}")
            };
            parties.push(party(name, troop, 0));
        }
        for morale in [0, 50, 99] {
            parties.push(Traveler {
                morale: Some(morale),
                ..party(format!("morale {morale}"), foot, 10)
            });
        }
        for answer in [50, 150] {
            parties.push(Traveler {
                answer,
                ..party(format!("script says {answer}"), foot, 10)
            });
        }
        for units in [2, 10] {
            parties.push(Traveler {
                flags: units << 48,
                ..party(format!("{units} units of goods"), foot, 10)
            });
        }
        for (soldiers, answer) in [(1, 0), (100, 0), (10, 150)] {
            let name = format!("ship, {soldiers} soldiers, script says {answer}");
            parties.push(Traveler {
                flags: SHIP,
                answer,
                way: sea,
                ..party(name, foot, soldiers)
            });
        }
        let main = tagged(PARTY, 0);
        let neutral = module.factions.iter().position(|f| f.id == "fac_neutral")? as i64;
        let [party, hours, daytime, next, x, y, morale] = [0, 1, 2, 3, 4, 5, 6].map(local);
        let mut out = code![
            party_get_slot(next, main, NEXT);
            ge(next, ON_THE_MAP);
            set_fixed_point_multiplier(1000);
            store_current_hours(hours);
            store_time_of_day(daytime);
        ];
        for (index, party_data) in parties.into_iter().enumerate() {
            let Traveler {
                name,
                leader,
                soldiers,
                flags,
                morale: spirit,
                answer,
                way,
            } = party_data;
            let kind = self.kind(format!("travels: {name}"));
            let slot = FIRST_PARTY + index as i64;
            out.extend(code![
                party_get_slot(party, main, slot);
                try_begin();
                eq(party, 0);
                spawn_around_party(main, 0);
                assign(party, reg(0));
                party_set_slot(main, slot, party);
                party_clear(party);
                party_add_members(party, leader, 1);
                party_add_members(party, foot, soldiers);
                party_set_faction(party, neutral);
                party_set_ai_initiative(party, 0);
                party_set_slot(party, PACE, answer);
            ]);
            if flags != 0 {
                out.extend(code![party_set_flags(party, flags, 1);]);
            }
            let [from, to] = way.map(|p| p.map(|v| (v * 1000.0) as i64));
            out.extend(code![
                else_try();
                party_get_position(1, party);
                position_get_x(x, 1);
                position_get_y(y, 1);
                val_sub(x, from[0]);
                val_sub(y, from[1]);
                party_get_morale(morale, party);
            ]);
            let values = [kind, hours, daytime, x, y, morale];
            out.extend(say(self.line, about::PARTY, &values));
            out.extend(code![try_end();]);
            if let Some(spirit) = spirit {
                out.extend(code![party_set_morale(party, spirit);]);
            }
            for (register, [x, y]) in [(2, from), (3, to)] {
                out.extend(code![
                    init_position(register);
                    position_set_x(register, x);
                    position_set_y(register, y);
                ]);
            }
            out.extend(code![
                party_set_position(party, 2);
                party_set_ai_behavior(party, behavior::TRAVEL_TO_POINT);
                party_set_ai_target_position(party, 3);
            ]);
        }
        Some(out)
    }

    /// Spends points on proficiencies, one after another.
    fn practice(&mut self) -> Option<Block> {
        let line = self.line;
        let (points, now, round) = (local(0), local(1), local(2));
        let mut out = Block::new();
        for (master, proficiency) in [(0, 10), (0, 55), (3, 90), (5, 200), (10, 300), (10, 455)] {
            let who = Person {
                flags: flag::HERO,
                ..person(&[])
                    .trained(proficiency)
                    .skilled("skl_weapon_master", master)
            };
            let troop = self.troop(&who)?;
            let who = tagged(TROOP, troop as usize);
            for (number, step) in [(0, 1), (1, 5), (2, 25)] {
                out.extend(code![
                    assign(points, 0);
                    try_for_range(round, 0, 40);
                    troop_raise_proficiency(who, number, step);
                    val_add(points, step);
                    store_proficiency_level(now, who, number);
                ]);
                let values = [troop, master, proficiency, step, points, now];
                out.extend(say(line, about::PRACTICE, &values));
                out.extend(code![try_end();]);
            }
        }
        Some(out)
    }

    /// What all troops of the campaign have learned.
    fn census(&self) -> Block {
        let (troop, value) = (local(0), local(1));
        let count = (self.shop.module.troops.len() + self.troops.len()) as i64;
        let words: Vec<i64> = (0..6).map(|w| local(10 + w)).collect();
        let attributes: Vec<i64> = (0..4).map(|a| local(20 + a)).collect();
        let mut out = code![try_for_range(troop, 0, count);];
        for (index, attribute) in attributes.iter().enumerate() {
            out.extend(code![store_attribute_level(*attribute, troop, index as i64);]);
        }
        let mut packed = Vec::new();
        for (index, word) in words.iter().enumerate() {
            out.extend(code![assign(*word, 0);]);
            for skill in (index * 8..(index * 8 + 8).min(42)).rev() {
                out.extend(code![
                    store_skill_level(value, tagged(SKILL, skill), troop);
                    val_mul(*word, 16);
                    val_add(*word, value);
                ]);
            }
            packed.push(*word);
        }
        let mut values = vec![troop];
        values.extend(attributes);
        values.extend(packed);
        out.extend(say(self.line, about::TROOP, &values));
        out.extend(code![try_end();]);
        out
    }
}

/// The records that are added to the files of a module.
pub struct Additions {
    pub strings: Vec<Named>,
    pub items: String,
    pub item_count: usize,
    pub troops: String,
    pub troop_count: usize,
    pub scene: String,
    pub missions: String,
    pub mission_count: usize,
    pub props: String,
    pub prop_count: usize,
    /// One presentation, or nothing.
    pub presentation: String,
    pub menu: String,
    /// What the first page after the start has to do.
    pub enter: Block,
    /// What happens every hour on the map.
    pub trigger: Block,
    pub scripts: Vec<Script>,
    /// What the numbers of kinds in the log mean.
    pub kinds: Vec<String>,
}

fn write_troop(out: &mut String, troop: &Troop) {
    let word = |text: &str| text.replace(' ', "_");
    let _ = writeln!(
        out,
        "{} {} {} {} {} {} {} {} {} {}",
        troop.id,
        word(&troop.name),
        word(&troop.plural),
        troop.image,
        troop.flags,
        troop.scene,
        troop.reserved,
        troop.faction,
        troop.upgrades[0],
        troop.upgrades[1]
    );
    out.push_str("  ");
    for [item, modifier] in &troop.inventory {
        let _ = write!(out, "{item} {modifier} ");
    }
    let mut numbers = |start: &str, values: &[i64]| {
        let text: Vec<String> = values.iter().map(i64::to_string).collect();
        let _ = write!(out, "\n{start}{}", text.join(" "));
    };
    numbers("  ", &troop.attributes);
    numbers(" ", &troop.proficiencies);
    numbers("", &troop.skills);
    numbers("  ", &troop.face_keys);
    out.push_str(" \n\n");
}

/// Parties are as fast as a slot of theirs says.
fn pace_script() -> Script {
    Script {
        name: "game_get_party_speed_multiplier".to_owned(),
        operations: code![
            store_script_param_1(local(0));
            party_get_slot(local(1), local(0), PACE);
            try_begin();
            eq(local(1), 0);
            assign(local(1), 100);
            try_end();
            set_trigger_result(local(1));
        ],
    }
}

/// `strings` is how many the module already has. `None` if it lacks something
/// that Native has.
pub fn additions(module: &Module, strings: usize, about: About) -> Option<Additions> {
    let string = |n: usize| tagged(tag::QUICK_STRING, strings + n);
    let mut builder = Builder {
        shop: Shop {
            module,
            items: Vec::new(),
        },
        troops: Vec::new(),
        kinds: Vec::new(),
        missions: Vec::new(),
        props: Vec::new(),
        places: Vec::new(),
        presentation: String::new(),
        line: string(0),
        face: string(1),
    };
    let rack = Rack::new(&mut builder.shop, string(0))?;
    let mut clocks = Vec::new();
    let mut trigger = Block::new();
    let mut enter = Block::new();
    if about == About::Levels {
        builder.levels()?;
    } else if about == About::Player {
        builder.reaches(&rack)?;
        builder.ways(&rack)?;
        builder.players(&rack)?;
    } else if about == About::Riders {
        builder.riders(&rack)?;
    } else if about == About::Outfits {
        builder.outfits()?;
    } else if about == About::Events {
        [enter, trigger] = builder.events(&rack)?;
    } else if about == About::Looks {
        builder.looks(&rack)?;
    } else if about == About::Rest {
        builder.rest(&rack)?;
    } else if about == About::Hands {
        builder.hands(&rack)?;
        builder.keys(&rack)?;
    } else {
        builder.faces(&rack)?;
        builder.guests()?;
        clocks = builder.clocks();
        builder.lessons(&rack)?;
        builder.swings(&rack)?;
        builder.runs(&rack)?;
        builder.blows(&rack)?;
        builder.shots(&rack)?;
        builder.paces(&rack)?;
        // This one leaves thousands of agents behind, so it comes last.
        builder.choices(&rack)?;
        trigger = builder.travel()?;
        let practice = builder.practice()?;
        enter = builder.census();
        enter.extend(practice);
    }
    enter.push(operation(
        op::jump_to_menu,
        &[tagged(MENU_TAG, module.menus.len())],
    ));

    let scene = module.scenes.len();
    let none = Block::new();
    let mut missions = String::new();
    let next = local(0);
    let main = tagged(PARTY, 0);
    let mut start = code![
        party_get_slot(next, main, NEXT);
        val_add(next, 1);
        party_set_slot(main, NEXT, next);
        try_begin();
    ];
    if about == About::Events {
        start.splice(3..3, events::reset());
    }
    for (index, mission) in builder.missions.iter().enumerate() {
        let mut entries = String::new();
        let place = builder.places.iter().find(|(id, _)| *id == mission.id);
        let place = tagged(SCENE_TAG, place.map_or(scene, |(_, s)| *s));
        let mut invite = code![modify_visitors_at_site(place); reset_visitors();];
        for (entry, visitor) in (1..).zip(&mission.visitors) {
            let alter = visitor.alter;
            let _ = writeln!(entries, "{entry} {VISITORS} {alter} 16 1 0  ");
            let mut who = vec![entry, tagged(TROOP, visitor.troop as usize)];
            who.extend(visitor.dna);
            invite.push(operation(op::set_visitor, &who));
        }
        let _ = write!(
            missions,
            "mst_warhorn_{index}_{0} warhorn_{0} {1}  -1\nTest. \n\n{2} 0 0 0 16 1 0  \n{3}{4}\n",
            mission.id,
            mission.flags,
            mission.visitors.len() + 1,
            entries,
            mission.triggers.len() + 1 + if mission.id == CLOCK { clocks.len() } else { 0 }
        );
        if mission.id == CLOCK {
            for (times, block) in &clocks {
                write_trigger(&mut missions, *times, &none, block);
            }
        }
        for (interval, rearm, block) in &mission.triggers {
            write_trigger(&mut missions, [*interval, 0.0, *rearm], &none, block);
        }
        // The first check of a trigger with a long interval comes at a random
        // moment, so the clock has to be asked.
        let end = code![
            store_mission_timer_a_msec(next);
            ge(next, mission.seconds * 1000);
            options_set_combat_speed(2);
            finish_mission(0);
        ];
        write_trigger(&mut missions, [1.0, 0.0, 0.0], &none, &end);
        missions.push('\n');
        start.extend(code![
            eq(next, index as i64 + 1);
        ]);
        start.extend(invite);
        let player = mission.player.unwrap_or(0);
        start.extend(code![
            set_player_troop(tagged(TROOP, player as usize));
            set_jump_mission(tagged(MISSION_TAG, module.missions.len() + index));
            jump_to_scene(place);
            change_screen_mission();
            else_try();
        ]);
    }
    start.extend(code![
        display_message(string(2));
        party_set_slot(main, NEXT, ON_THE_MAP);
        rest_for_hours(72, 5, 0);
        change_screen_map();
        try_end();
    ]);
    let mut menu = String::from("menu_warhorn 0 Test_{reg40}. none ");
    write_block(&mut menu, &start);
    menu.push_str(" 2\n mno_warhorn_next  0  Next.  ");
    let again = code![jump_to_menu(tagged(MENU_TAG, module.menus.len()));];
    write_block(&mut menu, &again);
    menu.push_str("  .  mno_warhorn_map  0  To_the_map.  ");
    write_block(&mut menu, &code![change_screen_return();]);
    menu.push_str("  . \n");

    let named = |id: &str, text: String| Named {
        id: format!("qstr_warhorn_{id}"),
        text,
    };
    let fields: String = (FIELDS..FIELDS + MOST_FIELDS)
        .map(|r| format!("_{{reg{r}}}"))
        .collect();
    let mut items = String::new();
    for item in &builder.shop.items {
        write_item(&mut items, item);
    }
    let mut troops = String::new();
    for troop in &builder.troops {
        write_troop(&mut troops, troop);
    }
    let mut props = String::new();
    for prop in &builder.props {
        events::write_prop(&mut props, prop);
    }
    let mut scripts = vec![pace_script()];
    if about == About::Events {
        scripts.push(events::sight_script());
    }
    Some(Additions {
        strings: vec![
            named("line", format!("{MARK}{fields}")),
            named("face", format!("{FACE_MARK}_{{s1}}")),
            named("done", format!("{MARK}_done")),
        ],
        items,
        item_count: builder.shop.items.len(),
        troops,
        troop_count: builder.troops.len(),
        scene: format!(
            "scn_warhorn_flat warhorn_flat {SCENE_FLAGS} none none \
             0.000000 0.000000 250.000000 250.000000 -100.000000 {TERRAIN} \n  0 \n  0 \n 0 \n"
        ),
        missions,
        mission_count: builder.missions.len(),
        props,
        prop_count: builder.props.len(),
        presentation: builder.presentation,
        menu,
        enter,
        trigger,
        scripts,
        kinds: builder.kinds,
    })
}

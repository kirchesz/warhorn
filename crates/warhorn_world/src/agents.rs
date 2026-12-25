//! Who takes part in a mission, on whose side, and what they are told to do.
//! Scripts read and change this; whoever runs the mission carries it out.

use std::collections::{BTreeMap, VecDeque};
use std::hash::{Hash, Hasher};

use warhorn_script::{Call, Entry, Fault, OK, Outcome, Position, done, op, partial};

use crate::{MAIN_PARTY, NOBODY, World, answer, record, record_mut};

/// Troops of a team are ordered about in this many groups.
pub const DIVISIONS: usize = 9;
/// Stands for all groups in orders.
const EVERYONE: i64 = 9;
pub const TEAMS: usize = 8;
/// The size of a side at full strength, as reinforcement scripts count it.
/// The number is the one with which Native starts a battle.
const FULL_SIDE: i64 = 12;
/// Enemies within so many meters are near, and so many of them are counted.
/// Estimates: scripts take the first one for the nearest enemy of all, and
/// raise shields against shooters from it.
const NEARBY: f32 = 100.0;
const MOST_NEAR: usize = 16;
/// No mission remembers more pairs of agents than this.
const MOST_GRUDGES: usize = 4096;
/// Kinds of items that are worn, in the order of their slots.
const HEAD_ARMOR: i64 = 12;
const HAND_ARMOR: i64 = 15;

/// What a group was told about horses, as `team_get_riding_order` answers it:
/// the modules call these "Free", "Mount" and "Dismount".
pub mod riding {
    pub const FREE: i64 = 0;
    pub const MOUNT: i64 = 1;
    pub const DISMOUNT: i64 = 2;
}

/// What orders ask for.
pub mod order {
    pub const HOLD: i64 = 0;
    pub const FOLLOW: i64 = 1;
    pub const CHARGE: i64 = 2;
    pub const MOUNT: i64 = 3;
    pub const DISMOUNT: i64 = 4;
    pub const ADVANCE: i64 = 5;
    pub const FALL_BACK: i64 = 6;
    pub const STAND_CLOSER: i64 = 7;
    pub const SPREAD_OUT: i64 = 8;
    pub const USE_BLUNT: i64 = 9;
    pub const USE_ANY: i64 = 10;
    pub const STAND_GROUND: i64 = 11;
    pub const HOLD_FIRE: i64 = 12;
    pub const FIRE_AT_WILL: i64 = 13;
    pub const RETREAT: i64 = 14;
}

/// The kinds of soldiers, which are also the usual groups.
pub mod class {
    pub const INFANTRY: i64 = 0;
    pub const ARCHERS: i64 = 1;
    pub const CAVALRY: i64 = 2;

    const MOUNTED: i64 = 0x400;
    const GUARANTEE_HORSE: i64 = 0x100_0000;
    const GUARANTEE_RANGED: i64 = 0x400_0000;

    /// What someone with these flags of a troop is without a horse. The
    /// weapons do not matter: Nord warriors with javelins are infantry.
    /// Measured, see `docs/measurements/classes-1.174.log`.
    pub fn on_foot(flags: i64) -> i64 {
        if flags & GUARANTEE_RANGED != 0 {
            ARCHERS
        } else {
            INFANTRY
        }
    }

    /// The class of a troop, and the group in which its soldiers get orders.
    /// Measured with soldiers; that heroes follow the same rule is an estimate.
    pub fn of_troop(flags: i64) -> i64 {
        const RIDER: i64 = MOUNTED | GUARANTEE_HORSE;
        if flags & RIDER == RIDER {
            CAVALRY
        } else {
            on_foot(flags)
        }
    }
}

/// Weapon slots of an agent, and all of them.
pub const ARMS: usize = 4;
pub const SLOTS: usize = 8;

/// What the arms do, in the numbers of the scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Motion {
    /// 0 nothing, 1 holds a blow back, 2 strikes, 3 has hit something, 4 was
    /// stopped, 5 reloads.
    pub attack: i64,
    /// 0 nothing, 1 has just stopped a blow, 2 holds the guard up.
    pub defend: i64,
    /// 0 a thrust, or down; 1 right, 2 left, 3 up; -1 neither blow nor guard.
    pub direction: i64,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            attack: 0,
            defend: 0,
            direction: NOBODY,
        }
    }
}

/// What a script makes the arms do. Directions are those of [`Motion`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Demand {
    /// Lowers the weapon or the shield.
    Cancel,
    Guard {
        direction: i64,
        seconds: f32,
    },
    Strike {
        direction: i64,
        /// Holds it back until something else is asked for.
        holds: bool,
    },
}

/// Someone in the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Agent {
    pub troop: i64,
    pub position: Position,
    pub alive: bool,
    pub human: bool,
    /// The horse of a rider, or the rider of a horse.
    pub partner: Option<i64>,
    /// Out of the fight, but not dead.
    pub wounded: bool,
    /// Left the battle.
    pub routed: bool,
    /// Runs for the edge of the scene.
    pub fleeing: bool,
    /// A script wants it out of the scene.
    pub vanishes: bool,
    /// When it left the fight, in seconds of the mission.
    pub removed: Option<f32>,
    pub team: i64,
    pub party: i64,
    pub entry: i64,
    pub class: i64,
    pub division: i64,
    pub hit_points: i64,
    pub full_hit_points: i64,
    /// Where it looks.
    pub look: Position,
    pub kills: i64,
    /// Where a script sent it, and whether it may fight on the way.
    pub destination: Option<(Position, bool)>,
    /// Kilometers per hour.
    pub speed_limit: Option<i64>,
    pub always_attacks: bool,
    /// The items in the right and the left hand.
    pub wielded: [i64; 2],
    /// What it carries and wears, by slot: four for weapons, shields and
    /// ammunition, then head, body, legs and hands.
    pub slots: [i64; SLOTS],
    /// A script has changed the slots, and the fighter does not know yet.
    pub rearmed: bool,
    /// A weapon that a script puts into its hand; -1 puts all away.
    pub draws: Option<i64>,
    pub ammunition: i64,
    /// Set by scripts, until it has been done.
    pub refill: bool,
    /// How much is left of which ammunition or thrown weapon, as a script
    /// wants it, until it has been done.
    pub loads: Vec<(i64, i64)>,
    /// An animation that a script asks for.
    pub animation: Option<i64>,
    /// The number of the action that the body shows.
    pub plays: i64,
    /// Meters per second to the right, ahead and up.
    pub speed: [f32; 3],
    /// What the arms do, see [`Motion`].
    pub motion: Motion,
    /// A guard or a blow that a script asks for.
    pub demand: Option<Demand>,
    /// Percent of the usual speed, on foot and of the horse.
    pub quickness: i64,
    pub horse_quickness: i64,
    /// What the script `agent_ai_get_simple_behavior` answers.
    pub behavior: i64,
    /// The scene prop that moves with it, with how far to the right and how
    /// high it is.
    pub carries: Option<(i64, f64, f64)>,
    /// Hit points that a script has set, and whether as points and not in
    /// percent: kept until there is a body that knows how many it can have.
    pub asked_health: Option<(i64, bool)>,
    /// The same for how many it can have.
    pub asked_full: Option<(i64, bool)>,
    /// What it plays whenever it stands.
    pub stand_animation: Option<i64>,
    /// Percent of an animation that a script wants passed, until it has
    /// been done.
    pub animation_progress: Option<i64>,
    /// A place that it turns to while it stands.
    pub look_at: Option<[f32; 3]>,
    /// Nothing moves it but scripts, and it does not fall.
    pub stays: bool,
    /// It is knocked down where others would die.
    pub immortal: bool,
    /// Percent of the usual damage that it does.
    pub damage_percent: i64,
    /// Its shield is to be whole again.
    pub refill_shield: bool,
    /// Whether a script has called it to arms, or told it to calm down,
    /// until it has been done.
    pub alarm: Option<bool>,
    /// Its blow has just been parried.
    pub parried: bool,
    /// Whether it may kick.
    pub kick_allowed: bool,
    /// Whom it is after, or nobody.
    pub behavior_target: i64,
}

impl Agent {
    pub fn new(troop: i64, position: Position, human: bool) -> Self {
        Self {
            troop,
            position,
            alive: true,
            human,
            partner: None,
            wounded: false,
            routed: false,
            fleeing: false,
            vanishes: false,
            removed: None,
            team: 0,
            party: NOBODY,
            entry: 0,
            class: class::INFANTRY,
            division: class::INFANTRY,
            hit_points: 100,
            full_hit_points: 100,
            look: position,
            kills: 0,
            destination: None,
            speed_limit: None,
            always_attacks: false,
            wielded: [NOBODY; 2],
            slots: [NOBODY; SLOTS],
            rearmed: false,
            draws: None,
            ammunition: 0,
            refill: false,
            loads: Vec::new(),
            animation: None,
            plays: NOBODY,
            speed: [0.0; 3],
            motion: Motion::default(),
            demand: None,
            quickness: 100,
            horse_quickness: 100,
            behavior: 0,
            carries: None,
            asked_health: None,
            asked_full: None,
            stand_animation: None,
            animation_progress: None,
            look_at: None,
            stays: false,
            immortal: false,
            damage_percent: 100,
            refill_shield: false,
            alarm: None,
            parried: false,
            kick_allowed: true,
            behavior_target: NOBODY,
        }
    }

    /// Puts a weapon into a free slot, or armor on. Returns whether there was
    /// room.
    fn equip(&mut self, item: i64, kind: i64, slot: Option<usize>) -> bool {
        let place = match kind {
            HEAD_ARMOR..=HAND_ARMOR => Some(ARMS + (kind - HEAD_ARMOR) as usize),
            _ => (0..ARMS).find(|i| self.slots[*i] < 0 && slot.is_none_or(|s| s == *i)),
        };
        if let Some(place) = place {
            self.slots[place] = item;
            self.rearmed = true;
        }
        place.is_some()
    }

    fn unequip(&mut self, item: i64, slot: Option<usize>) {
        let found = (0..SLOTS).find(|i| self.slots[*i] == item && slot.is_none_or(|s| s == *i));
        let Some(found) = found else { return };
        self.slots[found] = NOBODY;
        self.rearmed = true;
        if self.wielded[0] == item {
            // It is empty until something else is drawn.
            self.draws = Some(NOBODY);
        }
        for hand in &mut self.wielded {
            if *hand == item {
                *hand = NOBODY;
            }
        }
    }

    /// Whether it still stands on the field.
    pub fn is_present(&self) -> bool {
        self.alive && !self.routed
    }
}

impl Hash for Agent {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.troop, self.position, self.alive, self.partner).hash(state);
        (self.wounded, self.routed, self.team, self.hit_points).hash(state);
    }
}

/// What a group of a team is told to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Orders {
    pub movement: i64,
    pub place: Option<Position>,
    /// 0 is the usual distance between neighbors, less is closer.
    pub spacing: i64,
    pub hold_fire: bool,
    pub blunt: bool,
    /// What it was told about horses, see [`riding`].
    pub riding: i64,
    /// Counts changes, so that a repeated order is noticed.
    pub number: u32,
}

impl Default for Orders {
    fn default() -> Self {
        Self {
            movement: order::CHARGE,
            place: None,
            spacing: 0,
            hold_fire: false,
            blunt: false,
            riding: riding::FREE,
            number: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Team {
    pub orders: [Orders; DIVISIONS],
    pub leader: Option<i64>,
    /// How many of it were there at the start.
    pub strength: i64,
    /// Troops that wait for their turn, with their parties.
    pub reserves: VecDeque<(i64, i64)>,
}

/// A blow that a script deals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blow {
    pub victim: i64,
    pub attacker: i64,
    /// `None` means whatever the weapon does.
    pub damage: Option<i64>,
    /// The item that the script names, or -1.
    pub item: i64,
}

/// Someone whom a script calls into the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    /// The spawn record of the mission template.
    pub record: i64,
    pub troop: i64,
    pub count: i64,
    pub team: Option<i64>,
}

/// What scripts can change about the battle itself.
#[derive(Debug, Clone, Default)]
pub struct Field {
    pub teams: [Team; TEAMS],
    /// Relations between teams that scripts have set.
    relations: BTreeMap<(i64, i64), i64>,
    /// Teams are enemies only if a script says so.
    pub peaceful: bool,
    /// Everyone who fights from the start has appeared.
    pub mustered: bool,
    /// Nobody may be spoken to.
    pub silent: bool,
    pub arrivals: Vec<Arrival>,
    /// Where scripts spawn things next.
    pub spawn_at: Position,
    /// Who of those that scripts have spawned has no body yet.
    pub newcomers: Vec<crate::spawns::Newcomer>,
    /// How two agents stand to each other, whatever their teams say: below
    /// zero they are enemies, above zero friends. By the lower number first.
    pub grudges: BTreeMap<(i64, i64), i64>,
    /// Scene props that have appeared and are not shown yet.
    pub new_props: Vec<usize>,
    /// Scene props that want a picture on them, with the tableau and its
    /// parameter.
    pub painted: Vec<(usize, i64, i64)>,
    /// Things that have been taken from the ground and whose pictures have not
    /// gone yet, and numbers that are free for new things.
    pub gone: Vec<usize>,
    pub free: Vec<usize>,
    pub seconds: f32,
    /// When the timers a, b and c were started.
    timers: [f32; 3],
    pub entries: BTreeMap<i64, Position>,
    /// The corners of the scene.
    pub corners: [Position; 2],
    /// Spawn records that get more troops, and how many, in units of
    /// `FULL_SIDE`.
    pub reinforcements: Vec<(i64, i64)>,
    pub blows: Vec<Blow>,
    pub result: i64,
    /// Seconds until the mission ends.
    pub finish: Option<f32>,
    /// Scene props that stand in for others.
    pub replacements: BTreeMap<i64, i64>,
    pub hour: Option<i64>,
    /// A question that waits for an answer.
    pub question: Option<String>,
    /// Seconds since the player fell.
    pub fallen: Option<f32>,
    pub camera: crate::camera::Camera,
    /// Scripts have switched off the words about what is before the player.
    pub no_details: bool,
    /// Only remembered to answer faster.
    neighbors: Neighbors,
}

/// Where everyone is, from west to east, and the last answer.
#[derive(Debug, Clone, Default)]
struct Neighbors {
    /// The moment that this is about, and how many agents there were.
    moment: Option<(f32, usize)>,
    places: Vec<(f32, i64)>,
    asked: Option<i64>,
    near: Vec<i64>,
    /// Of the teams whose leader nobody has named.
    leaders: BTreeMap<i64, Option<i64>>,
}

impl Neighbors {
    /// Forgets everything that is about an earlier moment.
    fn renew(&mut self, world: &World) {
        let moment = Some((world.stage.field.seconds, world.stage.agents.len()));
        if self.moment != moment {
            *self = Self {
                moment,
                ..Self::default()
            };
        }
    }
}

impl Field {
    pub fn are_enemies(&self, a: i64, b: i64) -> bool {
        let pair = (a.min(b), a.max(b));
        a != b && self.relations.get(&pair).map_or(!self.peaceful, |r| *r < 0)
    }

    pub fn relate(&mut self, a: i64, b: i64, relation: i64) {
        self.relations.insert((a.min(b), a.max(b)), relation);
    }

    pub fn timer(&self, index: usize) -> f32 {
        self.seconds - self.timers[index]
    }

    /// Turns the units of reinforcement scripts into heads.
    pub fn heads(&self, team: i64, units: i64) -> i64 {
        let strength = usize::try_from(team)
            .ok()
            .and_then(|t| self.teams.get(t))
            .map_or(0, |t| t.strength);
        (strength * units + FULL_SIDE / 2) / FULL_SIDE
    }

    /// Gives an order to one group or to all of them.
    pub fn order(&mut self, team: i64, division: i64, what: i64) {
        let Some(team) = usize::try_from(team)
            .ok()
            .and_then(|t| self.teams.get_mut(t))
        else {
            return;
        };
        for (index, orders) in team.orders.iter_mut().enumerate() {
            if division != EVERYONE && division != index as i64 {
                continue;
            }
            orders.number += 1;
            match what {
                order::STAND_CLOSER => orders.spacing = (orders.spacing - 1).max(-2),
                order::SPREAD_OUT => orders.spacing = (orders.spacing + 1).min(3),
                order::USE_BLUNT => orders.blunt = true,
                order::USE_ANY => orders.blunt = false,
                order::HOLD_FIRE => orders.hold_fire = true,
                order::FIRE_AT_WILL => orders.hold_fire = false,
                order::MOUNT => orders.riding = riding::MOUNT,
                order::DISMOUNT => orders.riding = riding::DISMOUNT,
                movement => {
                    orders.movement = movement;
                    orders.place = None;
                }
            }
        }
    }

    pub fn place(&mut self, team: i64, division: i64, place: Position) {
        let Some(team) = usize::try_from(team)
            .ok()
            .and_then(|t| self.teams.get_mut(t))
        else {
            return;
        };
        for (index, orders) in team.orders.iter_mut().enumerate() {
            if division == EVERYONE || division == index as i64 {
                orders.place = Some(place);
                orders.number += 1;
            }
        }
    }

    pub fn orders(&self, team: i64, division: i64) -> Option<&Orders> {
        let team = self.teams.get(usize::try_from(team).ok()?)?;
        team.orders.get(usize::try_from(division).ok()?)
    }
}

/// Whether two agents fight each other.
pub fn are_enemies(w: &World, a: &Agent, b: &Agent) -> bool {
    w.stage.field.are_enemies(a.team, b.team)
}

impl World {
    fn agent(&self, id: i64) -> Result<&Agent, Fault> {
        record(&self.stage.agents, id, "agent")
    }

    fn agent_mut(&mut self, id: i64) -> Result<&mut Agent, Fault> {
        record_mut(&mut self.stage.agents, id, "agent")
    }

    fn player_team(&self) -> i64 {
        let player = self.stage.player.and_then(|p| self.agent(p).ok());
        player.map_or(0, |p| p.team)
    }

    /// People who can still fight.
    pub fn fighters(&self) -> impl Iterator<Item = (i64, &Agent)> {
        (0..)
            .zip(&self.stage.agents)
            .filter(|(_, a)| a.human && a.is_present())
    }

    /// The same as [`Self::team_leader`], which asks everyone, but only once
    /// in a moment.
    fn leader_now(&mut self, team: i64) -> Option<i64> {
        let mut known = std::mem::take(&mut self.stage.field.neighbors);
        known.renew(self);
        let stands = |id: i64| self.agent(id).is_ok_and(Agent::is_present);
        let leader = match known.leaders.get(&team) {
            Some(Some(leader)) if stands(*leader) => Some(*leader),
            Some(None) => None,
            _ => {
                let leader = self.team_leader(team);
                known.leaders.insert(team, leader);
                leader
            }
        };
        self.stage.field.neighbors = known;
        leader
    }

    pub fn team_leader(&self, team: i64) -> Option<i64> {
        let named = self
            .stage
            .field
            .teams
            .get(usize::try_from(team).ok()?)?
            .leader;
        named.or_else(|| {
            let level = |a: &Agent| self.troop(a.troop).map_or(0, |t| t.level);
            (self.fighters().filter(|(_, a)| a.team == team))
                .max_by_key(|(id, a)| (level(a), -id))
                .map(|(id, _)| id)
        })
    }

    /// The enemies near an agent, the nearest first.
    fn enemies_near(&mut self, id: i64) -> Result<&[i64], Fault> {
        let mut known = std::mem::take(&mut self.stage.field.neighbors);
        known.renew(self);
        if known.places.is_empty() {
            known.places = (self.fighters())
                .map(|(id, agent)| (agent.position.origin[0], id))
                .collect();
            known.places.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        if known.asked != Some(id) {
            let near = self.nearest(id, &known.places);
            known.asked = near.is_ok().then_some(id);
            known.near = near.unwrap_or_default();
        }
        self.stage.field.neighbors = known;
        self.agent(id)?;
        Ok(&self.stage.field.neighbors.near)
    }

    /// Goes east and west from an agent until nobody nearer can come.
    fn nearest(&self, id: i64, places: &[(f32, i64)]) -> Result<Vec<i64>, Fault> {
        let me = self.agent(id)?;
        let x = me.position.origin[0];
        let middle = places.partition_point(|(place, _)| *place < x);
        let (west, east) = places.split_at(middle);
        let (mut west, mut east) = (west.iter().rev().peekable(), east.iter().peekable());
        let mut near: Vec<(f32, i64)> = Vec::with_capacity(MOST_NEAR + 1);
        loop {
            let aside = |place: Option<&&(f32, i64)>| place.map_or(f32::MAX, |p| (p.0 - x).abs());
            let (w, e) = (aside(west.peek()), aside(east.peek()));
            let farthest = match near.last() {
                Some((distance, _)) if near.len() == MOST_NEAR => *distance,
                _ => NEARBY,
            };
            if w.min(e) >= farthest {
                break;
            }
            let next = if w < e { west.next() } else { east.next() };
            let Some((_, other)) = next else { break };
            let agent = self.agent(*other)?;
            let distance = me.position.distance(&agent.position);
            if distance < farthest && are_enemies(self, me, agent) {
                let at = near.partition_point(|n| (n.0, n.1) < (distance, *other));
                near.insert(at, (distance, *other));
                near.truncate(MOST_NEAR);
            }
        }
        Ok(near.into_iter().map(|(_, id)| id).collect())
    }

    /// The middle of a group.
    fn middle(&self, team: i64, division: i64) -> Option<Position> {
        let mut sum = [0.0; 3];
        let mut count = 0.0;
        for (_, agent) in self.fighters() {
            if agent.team == team && (division == EVERYONE || agent.division == division) {
                (0..3).for_each(|i| sum[i] += agent.position.origin[i]);
                count += 1.0;
            }
        }
        (count > 0.0).then(|| Position {
            origin: sum.map(|s| s / count),
            ..Position::default()
        })
    }
}

/// The weapon slot that an operation names, counted from 1.
fn weapon_slot(c: &Call) -> Result<Option<usize>, Fault> {
    let slot = usize::try_from(c.int_or(2, 0)?).ok();
    Ok(slot.and_then(|s| s.checked_sub(1)).filter(|s| *s < ARMS))
}

fn about(w: &World, c: &mut Call, get: impl FnOnce(&Agent) -> i64) -> Outcome {
    let value = c.int(1).and_then(|id| Ok(get(w.agent(id)?)));
    answer(c, value)
}

fn check(w: &World, c: &Call, test: impl FnOnce(&Agent) -> bool) -> Outcome {
    Ok(test(w.agent(c.int(0)?)?))
}

fn change(w: &mut World, c: &Call, change: impl FnOnce(&mut Agent)) -> Outcome {
    change(w.agent_mut(c.int(0)?)?);
    OK
}

fn count(w: &World, c: &mut Call, test: impl Fn(&Agent) -> bool) -> Outcome {
    let found = w.fighters().filter(|(_, a)| test(a)).count();
    answer(c, Ok(found as i64))
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    agents(opcode)
        .or_else(|| commands(opcode))
        .or_else(|| teams(opcode))
        .or_else(|| mission(opcode))
}

/// Questions about agents.
fn agents(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::get_player_agent_no => done(|w, c| {
            let player = w.stage.player.unwrap_or(NOBODY);
            answer(c, Ok(player))
        }),
        op::agent_get_position => done(|w, c| {
            let position = w.agent(c.int(1)?)?.position;
            c.set_position(0, position)?;
            OK
        }),
        op::agent_get_look_position => done(|w, c| {
            let position = w.agent(c.int(1)?)?.look;
            c.set_position(0, position)?;
            OK
        }),
        op::agent_get_troop_id => done(|w, c| about(w, c, |a| a.troop)),
        op::agent_get_party_id => done(|w, c| about(w, c, |a| a.party)),
        op::agent_get_entry_no => done(|w, c| about(w, c, |a| a.entry)),
        op::agent_get_team => done(|w, c| about(w, c, |a| a.team)),
        op::agent_get_class => done(|w, c| about(w, c, |a| a.class)),
        op::agent_get_division => done(|w, c| about(w, c, |a| a.division)),
        op::agent_get_kill_count => partial(|w, c| about(w, c, |a| a.kills)),
        op::agent_get_ammo => partial(|w, c| about(w, c, |a| a.ammunition)),
        op::agent_get_simple_behavior => partial(|w, c| about(w, c, |a| a.behavior)),
        // The numbers of the states are not known.
        op::agent_get_combat_state => partial(|w, c| about(w, c, |_| 0)),
        op::agent_get_item_slot => done(|w, c| {
            let slot = usize::try_from(c.int(2)?).ok();
            let slot = slot.filter(|s| *s < SLOTS).ok_or("there is no such slot")?;
            about(w, c, |a| a.slots[slot])
        }),
        // People have none, only horses.
        op::agent_get_item_id => {
            done(|w, c| about(w, c, |a| if a.human { NOBODY } else { a.troop }))
        }
        op::agent_get_speed => done(|w, c| {
            let speed = Position {
                origin: w.agent(c.int(1)?)?.speed,
                ..Position::default()
            };
            c.set_position(0, speed)?;
            OK
        }),
        // Whether a blow was parried or met a shield is not told apart.
        op::agent_get_attack_action => partial(|w, c| about(w, c, |a| a.motion.attack)),
        op::agent_get_defend_action => partial(|w, c| about(w, c, |a| a.motion.defend)),
        op::agent_get_action_dir => done(|w, c| about(w, c, |a| a.motion.direction)),
        // The steps of the legs have no number here.
        op::agent_get_animation => partial(|w, c| about(w, c, |a| a.animation.unwrap_or(a.plays))),
        // How far the original looks is not known.
        op::agent_ai_get_num_cached_enemies => partial(|w, c| {
            let near = w.enemies_near(c.int(1)?)?.len();
            answer(c, Ok(near as i64))
        }),
        op::agent_ai_get_cached_enemy => partial(|w, c| {
            let near = w.enemies_near(c.int(1)?)?;
            let index = usize::try_from(c.int(2)?).ok();
            let enemy = index.and_then(|i| near.get(i)).copied();
            answer(c, Ok(enemy.unwrap_or(NOBODY)))
        }),
        // Not confirmed: that it means going where a script says.
        op::agent_is_in_special_mode => partial(|w, c| check(w, c, |a| a.destination.is_some())),
        op::agent_get_group | op::agent_get_player_id => done(|w, c| about(w, c, |_| NOBODY)),
        op::agent_get_wielded_item => done(|w, c| {
            let hand = usize::from(c.int(2)? != 0);
            about(w, c, |a| a.wielded[hand])
        }),
        op::agent_get_time_elapsed_since_removed => done(|w, c| {
            let now = w.stage.field.seconds;
            about(w, c, |a| a.removed.map_or(0, |then| (now - then) as i64))
        }),
        op::agent_get_horse => {
            done(|w, c| about(w, c, |a| a.partner.filter(|_| a.human).unwrap_or(NOBODY)))
        }
        op::agent_get_rider => {
            done(|w, c| about(w, c, |a| a.partner.filter(|_| !a.human).unwrap_or(NOBODY)))
        }
        op::store_agent_hit_points => done(|w, c| {
            let absolute = c.int_or(2, 0)? != 0;
            about(w, c, |a| {
                if absolute {
                    a.hit_points
                } else {
                    a.hit_points * 100 / a.full_hit_points.max(1)
                }
            })
        }),
        op::agent_is_alive => done(|w, c| check(w, c, |a| a.alive)),
        op::agent_is_wounded => done(|w, c| check(w, c, |a| a.wounded)),
        op::agent_is_routed => done(|w, c| check(w, c, |a| a.routed)),
        op::agent_is_human => done(|w, c| check(w, c, |a| a.human)),
        op::agent_is_active => done(|w, c| Ok(w.agent(c.int(0)?).is_ok())),
        op::agent_is_defender => done(|w, c| check(w, c, |a| a.team % 2 == 0)),
        op::agent_is_non_player => done(|w, c| {
            let id = c.int(0)?;
            Ok(w.agent(id).is_ok() && w.stage.player != Some(id))
        }),
        op::agent_is_ally => done(|w, c| {
            let team = w.player_team();
            let other = w.agent(c.int(0)?)?.team;
            Ok(!w.stage.field.are_enemies(team, other))
        }),
        // A second argument that is not zero asks for the wounded. The
        // counts go on for the whole campaign: modules compare them with what
        // they saw before.
        op::get_player_agent_kill_count => done(|w, c| {
            let wounded = c.int_or(1, 0)? != 0;
            answer(c, Ok(w.tally[usize::from(wounded)]))
        }),
        op::get_player_agent_own_troop_kill_count => done(|w, c| {
            let wounded = c.int_or(1, 0)? != 0;
            answer(c, Ok(w.tally[2 + usize::from(wounded)]))
        }),
        _ => return None,
    })
}

/// What scripts make agents do.
fn commands(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::agent_set_position => partial(|w, c| {
            let position = c.position(1)?;
            change(w, c, |a| a.position = position)
        }),
        op::agent_set_hit_points => done(|w, c| {
            let (points, absolute) = (c.int(1)?, c.int_or(2, 0)? != 0);
            change(w, c, |a| {
                a.asked_health = Some((points, absolute));
                let points = if absolute {
                    points
                } else {
                    points * a.full_hit_points / 100
                };
                a.hit_points = points.clamp(0, a.full_hit_points);
            })
        }),
        // The item is told to the scripts of the hit, but does not count
        // for the damage.
        op::agent_deliver_damage_to_agent => partial(|w, c| {
            let (attacker, victim) = (c.int(0)?, c.int(1)?);
            let damage = Some(c.int_or(2, 0)?).filter(|d| *d > 0);
            let item = c.int_or(3, -1)?;
            w.agent(victim)?;
            w.stage.field.blows.push(Blow {
                victim,
                attacker,
                damage,
                item,
            });
            OK
        }),
        op::agent_set_team => done(|w, c| {
            let team = c.int(1)?;
            change(w, c, |a| a.team = team)
        }),
        op::agent_set_division => done(|w, c| {
            let division = c.int(1)?;
            change(w, c, |a| a.division = division)
        }),
        op::agent_set_speed_limit => done(|w, c| {
            let limit = c.int(1)?;
            change(w, c, |a| a.speed_limit = Some(limit).filter(|l| *l > 0))
        }),
        op::agent_ai_set_always_attack_in_melee => done(|w, c| {
            let always = c.int(1)? != 0;
            change(w, c, |a| a.always_attacks = always)
        }),
        op::agent_set_scripted_destination => done(|w, c| {
            let place = c.position(1)?;
            change(w, c, |a| a.destination = Some((place, true)))
        }),
        op::agent_set_scripted_destination_no_attack => done(|w, c| {
            let place = c.position(1)?;
            change(w, c, |a| a.destination = Some((place, false)))
        }),
        op::agent_get_scripted_destination => done(|w, c| {
            let agent = w.agent(c.int(1)?)?;
            let place = agent.destination.map_or(agent.position, |d| d.0);
            c.set_position(0, place)?;
            OK
        }),
        op::agent_fade_out | op::remove_agent => done(|w, c| change(w, c, |a| a.vanishes = true)),
        op::agent_set_wielded_item => done(|w, c| {
            let item = c.int(1)?;
            change(w, c, |a| a.draws = Some(item))
        }),
        op::agent_has_item_equipped => done(|w, c| {
            let item = c.int(1)?;
            let agent = w.agent(c.int(0)?)?;
            let horse = agent.partner.and_then(|p| w.agent(p).ok());
            Ok(agent.slots.contains(&item) || horse.is_some_and(|h| h.troop == item))
        }),
        // Armor that is changed is not seen.
        op::agent_equip_item => partial(|w, c| {
            let (item, slot) = (c.int(1)?, weapon_slot(c)?);
            let kind = w.item(item)?.flags & 0xff;
            change(w, c, |a| {
                a.equip(item, kind, slot);
            })
        }),
        op::agent_unequip_item => done(|w, c| {
            let (item, slot) = (c.int(1)?, weapon_slot(c)?);
            change(w, c, |a| a.unequip(item, slot))
        }),
        op::agent_set_defend_action => done(|w, c| {
            let (direction, time) = (c.int(1)?, c.int_or(2, 0)?);
            let seconds = time as f32 / 1000.0;
            change(w, c, |a| {
                a.demand = Some(match direction {
                    0..=3 => Demand::Guard { direction, seconds },
                    _ => Demand::Cancel,
                });
            })
        }),
        op::agent_set_attack_action => done(|w, c| {
            let (direction, holds) = (c.int(1)?, c.int_or(2, 0)? != 0);
            change(w, c, |a| {
                a.demand = Some(match direction {
                    0..=3 => Demand::Strike { direction, holds },
                    _ => Demand::Cancel,
                });
            })
        }),
        op::agent_set_speed_modifier => done(|w, c| {
            let percent = c.int(1)?.max(0);
            change(w, c, |a| a.quickness = percent)
        }),
        op::agent_set_horse_speed_factor => done(|w, c| {
            let percent = c.int(1)?.max(0);
            change(w, c, |a| a.horse_quickness = percent)
        }),
        // How boldly someone fights does not differ yet, and heads do not
        // follow others.
        op::agent_ai_set_aggressiveness | op::agent_set_look_target_agent => {
            partial(|w, c| change(w, c, |_| {}))
        }
        op::agent_clear_scripted_mode => done(|w, c| change(w, c, |a| a.destination = None)),
        // Fighters think again soon enough by themselves.
        op::agent_force_rethink => partial(|w, c| change(w, c, |_| {})),
        op::agent_start_running_away => done(|w, c| change(w, c, |a| a.fleeing = true)),
        op::agent_stop_running_away => done(|w, c| change(w, c, |a| a.fleeing = false)),
        op::agent_refill_ammo => done(|w, c| change(w, c, |a| a.refill = true)),
        op::agent_get_attached_scene_prop => done(|w, c| {
            let prop = record(&w.stage.agents, c.int(1)?, "agent in the scene")?.carries;
            c.set(0, prop.map_or(NOBODY, |p| p.0))?;
            OK
        }),
        op::agent_set_attached_scene_prop => done(|w, c| {
            let prop = c.int(1)?;
            change(w, c, |a| {
                a.carries = (prop >= 0).then_some((prop, 0.0, 0.0))
            })
        }),
        // Offsets in the fixed point of the script.
        op::agent_set_attached_scene_prop_x => partial(|w, c| {
            let by = c.fixed(1)?;
            change(w, c, |a| {
                if let Some(carried) = &mut a.carries {
                    carried.1 = by;
                }
            })
        }),
        op::agent_set_attached_scene_prop_z => partial(|w, c| {
            let by = c.fixed(1)?;
            change(w, c, |a| {
                if let Some(carried) = &mut a.carries {
                    carried.2 = by;
                }
            })
        }),
        op::agent_refill_wielded_shield_hit_points => {
            done(|w, c| change(w, c, |a| a.refill_shield = true))
        }
        op::agent_set_no_death_knock_down_only => done(|w, c| {
            let value = c.int(1)? != 0;
            change(w, c, |a| a.immortal = value)
        }),
        op::agent_set_stand_animation => done(|w, c| {
            let animation = c.int(1)?;
            change(w, c, |a| a.stand_animation = Some(animation))
        }),
        op::agent_set_animation_progress => done(|w, c| {
            let percent = c.int(1)?.clamp(0, 100);
            change(w, c, |a| a.animation_progress = Some(percent))
        }),
        // It turns as a whole, not only its head and eyes.
        op::agent_set_look_target_position => partial(|w, c| {
            let place = c.position(1)?.origin;
            change(w, c, |a| a.look_at = Some(place))
        }),
        op::agent_set_no_dynamics => partial(|w, c| {
            let value = c.int(1)? != 0;
            change(w, c, |a| a.stays = value)
        }),
        // There is no kicking yet, and only the multiplayer asks about groups.
        op::agent_set_kick_allowed => done(|w, c| {
            let allowed = c.int(1)? != 0;
            change(w, c, |a| a.kick_allowed = allowed)
        }),
        op::agent_set_group => partial(|w, c| change(w, c, |_| {})),
        // Nobody reacts to the player by itself yet, or cheers.
        op::agent_ai_set_interact_with_player => partial(|w, c| change(w, c, |_| {})),
        op::set_cheer_at_no_enemy => partial(|_, c| {
            c.int(0)?;
            OK
        }),
        // Which of the two is meant, the one who parried or the one whose
        // blow was, is not known.
        op::agent_is_in_parried_animation => partial(|w, c| check(w, c, |a| a.parried)),
        op::agent_clear_relations_with_agents => done(|w, c| {
            let agent = c.int(0)?;
            (w.stage.field.grudges).retain(|pair, _| pair.0 != agent && pair.1 != agent);
            OK
        }),
        op::agent_add_relation_with_agent => done(|w, c| {
            let (a, b, relation) = (c.int(0)?, c.int(1)?, c.int(2)?);
            w.agent(a)?;
            w.agent(b)?;
            let grudges = &mut w.stage.field.grudges;
            if grudges.len() < MOST_GRUDGES {
                grudges.insert((a.min(b), a.max(b)), relation);
            }
            OK
        }),
        // It draws its first weapon, or puts it away.
        op::agent_set_is_alarmed => partial(|w, c| {
            let value = c.int(1)? != 0;
            change(w, c, |a| a.alarm = Some(value))
        }),
        op::agent_ai_get_behavior_target => partial(|w, c| about(w, c, |a| a.behavior_target)),
        op::agent_set_max_hit_points => done(|w, c| {
            let (points, absolute) = (c.int(1)?, c.int_or(2, 0)? != 0);
            change(w, c, |a| a.asked_full = Some((points, absolute)))
        }),
        op::agent_set_damage_modifier => done(|w, c| {
            let percent = c.int(1)?.max(0);
            change(w, c, |a| a.damage_percent = percent)
        }),
        op::agent_set_ammo => done(|w, c| {
            let (item, left) = (c.int(1)?, c.int(2)?);
            change(w, c, |a| {
                a.loads.retain(|load| load.0 != item);
                a.loads.push((item, left));
            })
        }),
        op::agent_set_animation => partial(|w, c| {
            let animation = c.int(1)?;
            change(w, c, |a| a.animation = Some(animation))
        }),
        _ => return None,
    })
}

fn teams(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::teams_are_enemies => done(|w, c| Ok(w.stage.field.are_enemies(c.int(0)?, c.int(1)?))),
        op::team_set_relation => done(|w, c| {
            let (a, b, relation) = (c.int(0)?, c.int(1)?, c.int(2)?);
            w.stage.field.relate(a, b, relation);
            OK
        }),
        op::team_give_order => done(|w, c| {
            let (team, division, what) = (c.int(0)?, c.int(1)?, c.int(2)?);
            w.stage.field.order(team, division, what);
            OK
        }),
        op::team_set_order_position => done(|w, c| {
            let (team, division, place) = (c.int(0)?, c.int(1)?, c.position(2)?);
            w.stage.field.place(team, division, place);
            OK
        }),
        op::team_get_order_position => done(|w, c| {
            let (team, division) = (c.int(1)?, c.int(2)?);
            let ordered = w.stage.field.orders(team, division).and_then(|o| o.place);
            let place = ordered.or_else(|| w.middle(team, division));
            c.set_position(0, place.unwrap_or_default())?;
            OK
        }),
        op::team_get_movement_order => done(|w, c| {
            let orders = w.stage.field.orders(c.int(1)?, c.int(2)?);
            let movement = orders.map_or(order::CHARGE, |o| o.movement);
            answer(c, Ok(movement))
        }),
        op::team_get_hold_fire_order => done(|w, c| {
            let orders = w.stage.field.orders(c.int(1)?, c.int(2)?);
            let holds = orders.is_some_and(|o| o.hold_fire);
            answer(c, Ok(i64::from(holds)))
        }),
        op::team_get_weapon_usage_order => done(|w, c| {
            let orders = w.stage.field.orders(c.int(1)?, c.int(2)?);
            let blunt = orders.is_some_and(|o| o.blunt);
            answer(c, Ok(i64::from(blunt)))
        }),
        op::team_get_riding_order => done(|w, c| {
            let orders = w.stage.field.orders(c.int(1)?, c.int(2)?);
            answer(c, Ok(orders.map_or(riding::FREE, |o| o.riding)))
        }),
        op::team_get_leader => partial(|w, c| {
            let leader = w.leader_now(c.int(1)?).unwrap_or(NOBODY);
            answer(c, Ok(leader))
        }),
        op::team_set_leader => done(|w, c| {
            let (team, leader) = (c.int(0)?, c.int(1)?);
            record_mut(&mut w.stage.field.teams, team, "team")?.leader =
                Some(leader).filter(|l| *l >= 0);
            w.stage.field.neighbors = Neighbors::default();
            OK
        }),
        op::store_normalized_team_count => partial(|w, c| {
            let team = c.int(1)?;
            let here = w.fighters().filter(|(_, a)| a.team == team).count() as i64;
            let strength = record(&w.stage.field.teams, team, "team")?.strength;
            answer(c, Ok(here * FULL_SIDE / strength.max(1)))
        }),
        op::num_active_teams_le => done(|w, c| {
            let mut teams: Vec<i64> = w.fighters().map(|(_, a)| a.team).collect();
            teams.sort_unstable();
            teams.dedup();
            Ok(teams.len() as i64 <= c.int(0)?)
        }),
        op::store_remaining_team_no => done(|w, c| {
            let mut teams = w.fighters().map(|(_, a)| a.team);
            let first = teams.next().unwrap_or(NOBODY);
            let only = teams.all(|t| t == first);
            drop(teams);
            answer(c, Ok(if only { first } else { NOBODY }))
        }),
        op::store_enemy_count => done(|w, c| {
            let team = w.player_team();
            count(w, c, |a| w.stage.field.are_enemies(team, a.team))
        }),
        op::store_friend_count => done(|w, c| {
            let team = w.player_team();
            count(w, c, |a| !w.stage.field.are_enemies(team, a.team))
        }),
        op::store_ally_count => done(|w, c| {
            let team = w.player_team();
            count(w, c, |a| {
                a.party != MAIN_PARTY && !w.stage.field.are_enemies(team, a.team)
            })
        }),
        op::store_defender_count => done(|w, c| count(w, c, |a| a.team % 2 == 0)),
        op::store_attacker_count => done(|w, c| count(w, c, |a| a.team % 2 == 1)),
        op::str_store_agent_name => done(|w, c| {
            let troop = w.agent(c.int(1)?)?.troop;
            let name = w.troop(troop)?.name.clone();
            c.set_text(0, name)?;
            OK
        }),
        op::str_store_class_name => partial(|_, c| {
            let name = match c.int(1)? {
                class::INFANTRY => "Infantry",
                class::ARCHERS => "Archers",
                class::CAVALRY => "Cavalry",
                _ => "Others",
            };
            c.set_text(0, name.to_owned())?;
            OK
        }),
        _ => return None,
    })
}

fn timer(w: &World, c: &mut Call, index: usize, per_second: f32) -> Outcome {
    let time = w.stage.field.timer(index) * per_second;
    answer(c, Ok(time as i64))
}

fn restart(w: &mut World, index: usize) -> Outcome {
    w.stage.field.timers[index] = w.stage.field.seconds;
    OK
}

fn mission(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::store_mission_timer_a => done(|w, c| timer(w, c, 0, 1.0)),
        op::store_mission_timer_b => done(|w, c| timer(w, c, 1, 1.0)),
        op::store_mission_timer_c => done(|w, c| timer(w, c, 2, 1.0)),
        op::store_mission_timer_a_msec => done(|w, c| timer(w, c, 0, 1000.0)),
        op::store_mission_timer_b_msec => done(|w, c| timer(w, c, 1, 1000.0)),
        op::store_mission_timer_c_msec => done(|w, c| timer(w, c, 2, 1000.0)),
        op::reset_mission_timer_a => done(|w, _| restart(w, 0)),
        op::reset_mission_timer_b => done(|w, _| restart(w, 1)),
        op::reset_mission_timer_c => done(|w, _| restart(w, 2)),
        op::mission_tpl_are_all_agents_spawned => {
            done(|w, _| Ok(w.stage.field.mustered && w.stage.field.arrivals.is_empty()))
        }
        op::entry_point_get_position => done(|w, c| {
            let entry = c.int(1)?;
            let place = w.stage.field.entries.get(&entry).copied();
            c.set_position(0, place.unwrap_or_default())?;
            OK
        }),
        op::entry_point_set_position => done(|w, c| {
            let (entry, place) = (c.int(0)?, c.position(1)?);
            w.stage.field.entries.insert(entry, place);
            OK
        }),
        op::get_scene_boundaries => done(|w, c| {
            let [low, high] = w.stage.field.corners;
            c.set_position(0, low)?;
            c.set_position(1, high)?;
            OK
        }),
        op::position_set_z_to_ground_level => done(|w, c| {
            let mut place = c.position(0)?;
            let [x, y, _] = place.origin;
            if let Some(height) = w.stage.height(x, y) {
                place.origin[2] = height;
            }
            c.set_position(0, place)?;
            OK
        }),
        op::add_visitors_to_current_scene => done(|w, c| {
            let team = c.int_or(3, NOBODY)?;
            let arrival = Arrival {
                record: c.int(0)?,
                troop: c.int(1)?,
                count: c.int_or(2, 1)?,
                team: Some(team).filter(|t| *t >= 0),
            };
            w.troop(arrival.troop)?;
            w.stage.field.arrivals.push(arrival);
            OK
        }),
        op::mission_enable_talk => done(|w, _| {
            w.stage.field.silent = false;
            OK
        }),
        op::mission_disable_talk => done(|w, _| {
            w.stage.field.silent = true;
            OK
        }),
        // The groups that listen to orders are chosen with keys.
        // The orders of the keys go to the group that the player's team listens
        // with. The third argument adds a group to the chosen ones; of several
        // only the first is kept. -1 chooses nothing, so scripts that pick a
        // group, order it and drop it leave the keys as they were.
        op::team_set_order_listener => partial(|w, c| {
            let (team, group, add) = (c.int(0)?, c.int(1)?, c.int_or(2, 0)? != 0);
            if team == w.player_team() && !(add && w.ui.order_listener.is_some()) {
                w.ui.order_listener = (group >= 0).then_some(group);
            }
            OK
        }),
        op::class_is_listening_order => partial(|_, _| OK),
        op::add_reinforcements_to_entry => partial(|w, c| {
            let request = (c.int(0)?, c.int(1)?);
            w.stage.field.reinforcements.push(request);
            OK
        }),
        op::store_current_scene => done(|w, c| {
            let scene = w.stage.scene.unwrap_or(NOBODY);
            answer(c, Ok(scene))
        }),
        op::scene_set_day_time => done(|w, c| {
            w.stage.field.hour = Some(c.int(0)?);
            OK
        }),
        op::replace_scene_props => done(|w, c| {
            let (old, new) = (c.int(0)?, c.int(1)?);
            w.stage.field.replacements.insert(old, new);
            OK
        }),
        op::set_mission_result => done(|w, c| {
            w.stage.field.result = c.int(0)?;
            OK
        }),
        op::finish_mission => done(|w, c| {
            w.stage.field.finish = Some(c.int_or(0, 0)?.max(0) as f32);
            OK
        }),
        op::question_box => partial(|w, c| {
            let text = c.module_text(w, 0)?;
            w.stage.field.question = Some(text);
            OK
        }),
        // Not confirmed: what the number means. Here it is not used.
        op::all_enemies_defeated => partial(|w, _| {
            let team = w.player_team();
            Ok(!w
                .fighters()
                .any(|(_, a)| w.stage.field.are_enemies(team, a.team)))
        }),
        // With a number, only after so many seconds.
        op::main_hero_fallen => partial(|w, c| {
            let wait = c.int_or(0, 0)? as f32;
            Ok(w.stage.field.fallen.is_some_and(|f| f >= wait))
        }),
        // There are no other players.
        op::player_is_active => done(|_, _| Ok(false)),
        _ => return None,
    })
}

//! Time on the campaign map: parties travel, look for prey, run away, meet and
//! fight. The engine of the original does this without any script, so the
//! numbers and rules of who attacks whom are estimates.

use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use warhorn_script::{Call, Entry, Machine, OK, Outcome, Random, done, op, partial};

use crate::parties::Party;
use crate::paths::{Point, distance, toward};
use crate::screens::{self, Next};
use crate::speed::read_books;
use crate::{MAIN_PARTY, NOBODY, PLAYER, World, battles};

/// Hours in one step. A power of two, so that hours add up exactly.
pub const HOURS_PER_STEP: f64 = 0.125;
pub const STEPS_PER_HOUR: u64 = 8;
/// A party looks around every so many steps.
const STEPS_PER_LOOK: u64 = 4;

/// Parties this near to each other meet.
const CONTACT: f32 = 0.6;
/// How near to the party it escorts a party stays.
const ESCORT: f32 = 1.5;
/// How far a party plans its way when it runs from another one.
const ESCAPE: f32 = 6.0;
/// The size of a square of the grid that finds neighbors.
const CELL: f32 = 8.0;
/// Hours for which a party leaves the player alone after they parted.
const TRUCE: u64 = 2;
/// Percent of the wounded who recover in an hour.
const RECOVERY: i64 = 2;

/// What `party_set_ai_behavior` sets.
pub mod behavior {
    pub const HOLD: i64 = 0;
    pub const TRAVEL_TO_PARTY: i64 = 1;
    pub const PATROL_LOCATION: i64 = 2;
    pub const PATROL_PARTY: i64 = 3;
    pub const ATTACK_PARTY: i64 = 4;
    pub const AVOID_PARTY: i64 = 5;
    pub const TRAVEL_TO_POINT: i64 = 6;
    pub const TRAVEL_TO_SHIP: i64 = 9;
    pub const ESCORT_PARTY: i64 = 10;
    pub const DRIVEN_BY_PARTY: i64 = 11;
}
use behavior::*;

/// Flags of parties.
pub mod flag {
    pub const DISABLED: i64 = 0x100;
    /// Towns, bridges and other things that do not move.
    pub const STATIC: i64 = 0x400;
    pub const LABEL_MEDIUM: i64 = 0x1000;
    pub const LABEL_LARGE: i64 = 0x2000;
    pub const ALWAYS_VISIBLE: i64 = 0x4000;
    /// Sticks to its orders and does not react to other parties.
    pub const DEFAULT_BEHAVIOR: i64 = 0x1_0000;
    pub const AUTO_REMOVE_IN_TOWN: i64 = 0x2_0000;
    pub const NO_LABEL: i64 = 0x8_0000;
    pub const HIDDEN: i64 = 0x80_0000;
    pub const SPARES_CIVILIANS: i64 = 0x200_0000;
    pub const CIVILIAN: i64 = 0x400_0000;
}

/// Where a party is going and what keeps it from doing so.
#[derive(Debug, Clone)]
pub struct Course {
    /// The town, village or other place that it is in.
    pub town: i64,
    /// The party it fights.
    pub opponent: i64,
    /// Attached only for a battle.
    pub joined: bool,
    /// What it does right now, and to whom. It differs from its orders while
    /// it chases or runs.
    pub now: [i64; 2],
    /// The step until which it leaves others alone, and the player.
    pub peace: u64,
    pub truce: u64,
    /// Kept for an hour, because they take time to compute.
    pub speed: f32,
    pub sight: f32,
    /// The places on the way, the next one last.
    pub way: Vec<Point>,
}

impl Default for Course {
    fn default() -> Self {
        Self {
            town: NOBODY,
            opponent: NOBODY,
            joined: false,
            now: [HOLD, NOBODY],
            peace: 0,
            truce: 0,
            speed: 0.0,
            sight: 0.0,
            way: Vec::new(),
        }
    }
}

impl Hash for Course {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let Self {
            town,
            opponent,
            joined,
            now,
            peace,
            truce,
            speed,
            sight,
            way,
        } = self;
        (town, opponent, joined, now, peace, truce).hash(state);
        [speed, sight].map(|v| v.to_bits()).hash(state);
        for place in way {
            place.map(f32::to_bits).hash(state);
        }
        way.len().hash(state);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rest {
    pub until: u64,
    /// How much faster than usual time passes.
    pub speed: i64,
    /// Whether others may attack meanwhile.
    pub attackable: bool,
    /// Whether the player may break it off.
    pub interactive: bool,
}

/// The player has met a party.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Encounter {
    pub party: i64,
    /// The party it fights, or -1.
    pub second: i64,
    pub is_attacker: bool,
}

#[derive(Debug, Clone, Default, Hash)]
pub struct Travel {
    /// Steps since the campaign began.
    pub steps: u64,
    pub rest: Option<Rest>,
    pub encounter: Option<Encounter>,
    /// A party that the player is about to meet, and whether it attacks.
    pub(crate) meeting: Option<(i64, bool)>,
    pub battles: Vec<battles::Battle>,
    /// Parties that the player sees.
    pub seen: BTreeSet<i64>,
}

/// Where the player wants to go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Stop,
    Place(Point),
    Party(i64),
    /// To stay with a party without meeting it.
    Follow(i64),
}

/// Which parties are where.
type Grid = HashMap<[i32; 2], Vec<i64>>;

fn cell(place: Point) -> [i32; 2] {
    place.map(|v| (v / CELL).floor() as i32)
}

impl Party {
    pub fn place(&self) -> Point {
        let [x, y, _] = self.position.origin;
        [x, y]
    }

    pub fn has(&self, flags: i64) -> bool {
        self.flags & flags != 0
    }

    /// Whether it is on its own on the open map.
    fn is_out(&self) -> bool {
        !self.has(flag::DISABLED) && self.attached_to == NOBODY && self.course.town == NOBODY
    }
}

/// Lets one step of time pass. Returns the screen that should open.
pub fn step(machine: &mut Machine<World>) -> Next {
    machine.host.travel.steps += 1;
    machine.pass(HOURS_PER_STEP);
    let now = machine.host.travel.steps;
    if (machine.host.travel.rest).is_some_and(|rest| rest.until <= now) {
        machine.host.travel.rest = None;
    }
    if now.is_multiple_of(STEPS_PER_HOUR) {
        read_books(machine);
        machine.host.recover(&mut machine.state.random);
    }
    travel(machine);
    battles::fight(machine);
    look_around(machine);
    if let Some((party, is_attacker)) = machine.host.travel.meeting.take() {
        meet(machine, party, is_attacker);
    }
    screens::next(machine)
}

/// The player meets a party: the module says what happens.
pub fn meet(machine: &mut Machine<World>, party: i64, is_attacker: bool) {
    let world = &mut machine.host;
    let Ok(found) = world.party(party) else {
        return;
    };
    let second = found.course.opponent;
    world.travel.encounter = Some(Encounter {
        party,
        second,
        is_attacker,
    });
    world.travel.rest = None;
    (world.realm.mission.enemy, world.realm.mission.is_battle) = (0, false);
    world.order(Order::Stop);
    battles::call(machine, "game_event_party_encounter", &[party, second]);
}

/// The party that the player has met lets them go.
pub(crate) fn part(world: &mut World) {
    let Some(encounter) = world.travel.encounter.take() else {
        return;
    };
    let until = world.travel.steps + TRUCE * STEPS_PER_HOUR;
    for id in [encounter.party, encounter.second] {
        let Ok(party) = world.party_mut(id) else {
            continue;
        };
        party.course.truce = party.course.truce.max(until);
        // Those who have lost everyone are gone, and their friends too.
        let group: Vec<i64> = std::iter::once(id).chain(world.attached(id)).collect();
        for id in group {
            let is_gone = (world.party(id))
                .is_ok_and(|p| p.members.is_empty() && !p.has(flag::STATIC) && id != MAIN_PARTY);
            if is_gone {
                world.destroy(id, true);
            }
        }
    }
}

/// Closes whatever wants to open and goes back to the map.
pub fn leave(world: &mut World) {
    world.ui = crate::Ui::default();
    world.realm.menu = None;
    world.realm.mission.requested = false;
    part(world);
}

/// Tells the module which parties the player has just seen or lost.
fn look_around(machine: &mut Machine<World>) {
    let world = &mut machine.host;
    let Some(main) = world.main_party() else {
        return;
    };
    let (place, sight) = (main.place(), world.sight(main));
    let near: Vec<i64> = (1..world.parties.len() as i64)
        .filter(|&id| {
            world.party(id).is_ok_and(|p| {
                !p.has(flag::DISABLED | flag::HIDDEN)
                    && p.attached_to == NOBODY
                    && distance(place, p.place()) <= sight * world.haze(p.place())
            })
        })
        .collect();
    let seen: BTreeSet<i64> = (near.into_iter())
        .filter(|&id| sees(machine, MAIN_PARTY, id))
        .collect();
    let world = &mut machine.host;
    let before = std::mem::replace(&mut world.travel.seen, seen.clone());
    for &id in seen.difference(&before) {
        battles::call(machine, "game_event_detect_party", &[id]);
    }
    for &id in before.difference(&seen) {
        if machine.host.party(id).is_ok() {
            battles::call(machine, "game_event_undetect_party", &[id]);
        }
    }
}

/// Whether the module lets one party see another that is near enough. Only
/// Diplomacy has a script for it. When the original asks it is not known.
fn sees(machine: &mut Machine<World>, observer: i64, other: i64) -> bool {
    let answer = battles::call(machine, "game_check_party_sees_party", &[observer, other]);
    answer != Some(0)
}

/// Everyone moves for one step.
fn travel(machine: &mut Machine<World>) {
    let world = &mut machine.host;
    let now = world.travel.steps;
    let strengths = world.strengths();
    let mut grid = Grid::new();
    for (id, party) in world.parties.iter().enumerate() {
        if let Some(party) = party.as_ref().filter(|p| p.is_out()) {
            grid.entry(cell(party.place())).or_default().push(id as i64);
        }
    }
    for id in 0..world.parties.len() as i64 {
        let world = &mut machine.host;
        let Ok(party) = world.party(id) else { continue };
        if party.has(flag::DISABLED | flag::STATIC) {
            continue;
        }
        if party.attached_to != NOBODY {
            world.follow_host(id);
            continue;
        }
        let look = now + id as u64;
        if party.course.speed == 0.0 || look.is_multiple_of(STEPS_PER_HOUR) {
            let (speed, sight) = (world.speed(party), world.sight(party));
            // Percent, from the script of Diplomacy.
            let name = "game_get_party_speed_multiplier";
            let percent = battles::call(machine, name, &[id]);
            if let Ok(party) = machine.host.party_mut(id) {
                let speed = percent.map_or(speed, |p| speed * p.max(0) as f32 / 100.0);
                (party.course.speed, party.course.sight) = (speed, sight);
            }
        }
        if look.is_multiple_of(STEPS_PER_LOOK) && id != MAIN_PARTY {
            let random = &mut machine.state.random;
            let (orders, found) = machine.host.react(id, &strengths, &grid, random);
            // The nearest of those that the party may see.
            let found = found.into_iter().find(|(_, [_, o])| sees(machine, id, *o));
            let next = found.map_or(orders, |(_, action)| action);
            if let Ok(party) = machine.host.party_mut(id)
                && party.course.now != next
            {
                party.course.now = next;
                party.course.way.clear();
            }
        }
        machine.host.act(id, &mut machine.state.random);
    }
}

impl World {
    /// Whether the player can see a party on the map.
    pub fn is_seen(&self, id: i64) -> bool {
        self.party(id).is_ok_and(|p| {
            !p.has(flag::DISABLED | flag::HIDDEN)
                && p.attached_to == NOBODY
                && (id == MAIN_PARTY
                    || p.has(flag::ALWAYS_VISIBLE)
                    || self.travel.seen.contains(&id))
        })
    }

    /// What the player wants to do on the map. Captives have no choice, nor
    /// those who wait for a script.
    pub fn order(&mut self, order: Order) {
        if order != Order::Stop && self.travel.rest.is_some_and(|r| !r.interactive) {
            return;
        }
        let place = self.main_party().map(Party::place);
        let Ok(main) = self.party_mut(MAIN_PARTY) else {
            return;
        };
        main.course.way.clear();
        let (behavior, object) = match order {
            Order::Stop => (HOLD, NOBODY),
            Order::Place([x, y]) => {
                main.ai.target = warhorn_script::Position::at(x, y);
                (TRAVEL_TO_POINT, NOBODY)
            }
            Order::Party(id) => (TRAVEL_TO_PARTY, id),
            Order::Follow(id) => (ESCORT_PARTY, id),
        };
        (main.ai.behavior, main.ai.object) = (behavior, object);
        main.course.now = [behavior, object];
        if order != Order::Stop {
            // Who leaves a town is not in it any more.
            main.course.town = NOBODY;
            self.travel.rest = None;
        } else if let Some([x, y]) = place {
            main.ai.target = warhorn_script::Position::at(x, y);
        }
    }

    /// Puts a party on land near another one.
    pub fn put_near(&mut self, id: i64, other: i64, distance: f32) -> Result<(), String> {
        let place = self.party(other).map_err(|f| f.0)?.place();
        // The same place every time, whatever the campaign does with its
        // random numbers.
        let place = self.map.land(place, distance, &mut Random::new(1));
        let position = self.place(place);
        self.party_mut(id).map_err(|f| f.0)?.position = position;
        self.order(Order::Stop);
        Ok(())
    }

    /// Whether time stands still until the player does something.
    pub fn is_idle(&self) -> bool {
        self.travel.rest.is_none() && self.main_party().is_none_or(|p| p.ai.behavior == HOLD)
    }

    pub(crate) fn hates(&self, faction: i64, other: i64) -> bool {
        let relations = usize::try_from(faction)
            .ok()
            .and_then(|f| self.realm.relations.get(f));
        faction != other
            && relations
                .zip(usize::try_from(other).ok())
                .and_then(|(r, o)| r.get(o))
                .is_some_and(|&r| r < 0)
    }

    /// A party that is attached to another one is where that one is.
    fn follow_host(&mut self, id: i64) {
        let host = self.party(id).and_then(|p| self.party(p.attached_to));
        let position = host.map(|h| h.position);
        let Ok(party) = self.party_mut(id) else {
            return;
        };
        match position {
            Ok(position) => party.position = position,
            Err(_) => party.attached_to = NOBODY,
        }
        party.course.way.clear();
        party.course.town = NOBODY;
    }

    /// What a party does now: its orders, unless someone near changes its mind.
    /// Returns the orders and what those around it make it want instead, the
    /// nearest first.
    fn react(
        &self,
        id: i64,
        strengths: &[f32],
        grid: &Grid,
        random: &mut Random,
    ) -> ([i64; 2], Vec<(f32, [i64; 2])>) {
        let Ok(party) = self.party(id) else {
            return ([HOLD, NOBODY], Vec::new());
        };
        let orders = [party.ai.behavior, party.ai.object];
        let now = self.travel.steps;
        if party.has(flag::DEFAULT_BEHAVIOR)
            || !party.is_out()
            || party.course.opponent != NOBODY
            || party.course.peace > now
            || random.range(0, 100) >= party.ai.initiative
        {
            return (orders, Vec::new());
        }
        let place = party.place();
        let sight = party.course.sight * self.haze(place);
        let own = strengths[id as usize];
        // Bold parties attack without much of an advantage, brave ones stay.
        let wanted = 1.0 + (8 - party.ai.aggressiveness).max(0) as f32 * 0.1;
        let feared = 0.8 + (8 - party.ai.courage) as f32 * 0.1;
        let [x, y] = cell(place);
        let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| [x + dx, y + dy]));
        let near = around.filter_map(|c| grid.get(&c)).flatten().copied();
        let mut found: Vec<(f32, [i64; 2])> = Vec::new();
        for other_id in near.filter(|&o| o != id) {
            let Ok(other) = self.party(other_id) else {
                continue;
            };
            let far = distance(place, other.place());
            if far > sight
                || other.has(flag::STATIC)
                || !self.hates(party.faction, other.faction)
                || other_id == MAIN_PARTY && !self.is_player_fair_game(party)
            {
                continue;
            }
            // Someone who already fights has less strength to spare.
            let busy = usize::try_from(other.course.opponent).ok();
            let busy = busy.and_then(|o| strengths.get(o)).copied().unwrap_or(0.0);
            let ratio = own / (strengths[other_id as usize] - busy).max(0.5);
            let is_threat = other.ai.aggressiveness > 0 || other_id == MAIN_PARTY;
            let spared = party.has(flag::SPARES_CIVILIANS) && other.has(flag::CIVILIAN);
            if ratio < feared && is_threat && other.course.opponent == NOBODY {
                found.push((far, [AVOID_PARTY, other_id]));
            } else if ratio >= wanted && party.ai.aggressiveness > 0 && !spared {
                found.push((far, [ATTACK_PARTY, other_id]));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        (orders, found)
    }

    fn is_player_fair_game(&self, party: &Party) -> bool {
        party.course.truce <= self.travel.steps
            && self.travel.encounter.is_none()
            && self.travel.rest.is_none_or(|rest| rest.attackable)
    }

    fn act(&mut self, id: i64, random: &mut Random) {
        let Ok(party) = self.party(id) else { return };
        if party.course.opponent != NOBODY {
            return;
        }
        let place = party.place();
        let [behavior, object] = party.course.now;
        let target = self.party(object).ok().filter(|t| !t.has(flag::DISABLED));
        match behavior {
            TRAVEL_TO_PARTY | ATTACK_PARTY => {
                let Some(target) = target else { return };
                // Whoever is attached is found where its host is.
                let goal = target.place();
                if party.course.town == object && distance(place, goal) <= CONTACT {
                    return;
                }
                if self.go(id, goal, CONTACT) {
                    self.arrive(id, object, behavior == ATTACK_PARTY);
                }
            }
            TRAVEL_TO_POINT | TRAVEL_TO_SHIP => {
                let [x, y, _] = party.ai.target.origin;
                if self.go(id, [x, y], 0.0) && id == MAIN_PARTY {
                    self.order(Order::Stop);
                }
            }
            PATROL_LOCATION | PATROL_PARTY => {
                let center = if behavior == PATROL_LOCATION {
                    let [x, y, _] = party.ai.target.origin;
                    [x, y]
                } else {
                    let Some(target) = target else { return };
                    target.place()
                };
                let goal = match party.course.way.first() {
                    Some(&goal) => goal,
                    None => {
                        let radius = party.ai.patrol_radius.max(1) as f32;
                        self.map.land(center, radius, random)
                    }
                };
                self.go(id, goal, 0.0);
            }
            ESCORT_PARTY => {
                let Some(goal) = target.map(Party::place) else {
                    return;
                };
                self.go(id, goal, ESCORT);
            }
            AVOID_PARTY | DRIVEN_BY_PARTY => {
                let Some(danger) = target.map(Party::place) else {
                    return;
                };
                let reach = if behavior == AVOID_PARTY {
                    party.course.sight * 1.5
                } else {
                    ESCORT * 2.0
                };
                if distance(place, danger) < reach {
                    let goal = match party.course.way.first() {
                        Some(&goal) => goal,
                        None => self.escape(place, danger),
                    };
                    self.go(id, goal, 0.0);
                }
            }
            _ => {}
        }
    }

    /// The place that is farthest from the danger and can be walked to.
    fn escape(&self, from: Point, danger: Point) -> Point {
        let away = (from[1] - danger[1]).atan2(from[0] - danger[0]);
        let places = (-6..=6).map(|i| {
            let (sin, cos) = (away + i as f32 * 0.4).sin_cos();
            [from[0] + cos * ESCAPE, from[1] + sin * ESCAPE]
        });
        places
            .filter(|&p| self.rules.is_inside(p) && self.map.is_clear(from, p))
            .max_by(|a, b| distance(*a, danger).total_cmp(&distance(*b, danger)))
            .unwrap_or(from)
    }

    /// Walks toward a goal for one step. Returns whether it is near enough.
    fn go(&mut self, id: i64, goal: Point, near: f32) -> bool {
        let Ok(party) = self.party(id) else {
            return false;
        };
        let mut place = party.place();
        let far = distance(place, goal);
        if far <= near {
            self.stop(id);
            return true;
        }
        let mut left = self.pace(party) * HOURS_PER_STEP as f32;
        // A goal that moves needs a new way now and then, more often when it
        // is near.
        let moved = party.course.way.first().map(|&g| distance(g, goal));
        let mut way = if moved.is_some_and(|moved| moved <= far * 0.15) {
            party.course.way.clone()
        } else {
            let mut way = self.map.way(place, goal);
            way.reverse();
            way
        };
        if way.len() == 1 && moved.is_some_and(|m| m > 0.0) && self.map.is_clear(place, goal) {
            way[0] = goal;
        }
        while let Some(&next) = way.last() {
            let gap = distance(place, next);
            if gap > left {
                place = toward(place, next, left / gap);
                break;
            }
            left -= gap;
            place = next;
            way.pop();
        }
        let ended = way.is_empty();
        let position = self.place(place);
        if let Ok(party) = self.party_mut(id) {
            party.position = position;
            party.course.town = NOBODY;
            party.course.way = way;
        }
        // The end of the way is as near as one can get.
        let arrived = ended || distance(place, goal) <= near;
        if arrived {
            self.stop(id);
        }
        arrived
    }

    fn stop(&mut self, id: i64) {
        if let Ok(party) = self.party_mut(id) {
            party.course.way.clear();
        }
    }

    /// A party has reached the one it was going to.
    fn arrive(&mut self, id: i64, target: i64, attacks: bool) {
        let (Ok(party), Ok(other)) = (self.party(id), self.party(target)) else {
            return;
        };
        if distance(party.place(), other.place()) > CONTACT {
            // There is no way there.
            return;
        }
        let is_place = other.has(flag::STATIC);
        let position = other.position;
        if id == MAIN_PARTY {
            self.travel.meeting = Some((target, false));
        } else if target == MAIN_PARTY {
            let fair = self.is_player_fair_game(party);
            if fair && (attacks || party.ai.object == MAIN_PARTY) && self.travel.meeting.is_none() {
                self.travel.meeting = Some((id, attacks));
            }
            return;
        } else if attacks {
            if self.hates(party.faction, other.faction) {
                self.engage(id, target);
            }
            return;
        }
        if !is_place {
            return;
        }
        if self
            .party(id)
            .is_ok_and(|p| p.has(flag::AUTO_REMOVE_IN_TOWN))
        {
            self.dismiss(id);
        } else if let Ok(party) = self.party_mut(id) {
            party.course.town = target;
            party.position = position;
        }
    }

    /// The wounded get better, in every party.
    fn recover(&mut self, random: &mut Random) {
        for troop in &mut self.troops {
            troop.health = (troop.health + 1).min(crate::troops::FULL_HEALTH);
        }
        let (troops, [player, hero]) = (&self.troops, self.rules.wounded);
        for party in self.parties.iter_mut().flatten() {
            for stack in party.members.iter_mut().filter(|s| s.wounded > 0) {
                let troop = troops.get(stack.troop as usize);
                if troop.is_some_and(|t| t.is_hero()) {
                    let least = if stack.troop == PLAYER { player } else { hero };
                    if troop.is_some_and(|t| t.hit_points()[0] >= least) {
                        stack.wounded = 0;
                    }
                } else {
                    let healed = (stack.wounded * RECOVERY + random.range(0, 100)) / 100;
                    stack.wounded -= healed;
                }
            }
        }
    }
}

fn rest(w: &mut World, c: &mut Call, interactive: bool) -> Outcome {
    let hours = c.int(0)?.max(0) as u64;
    let (speed, attackable) = (c.int_or(1, 5)?, c.int_or(2, 0)? != 0);
    w.travel.rest = (hours > 0).then_some(Rest {
        until: w.travel.steps + hours * STEPS_PER_HOUR,
        speed,
        attackable,
        interactive,
    });
    OK
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        // Native reads books and trains peasants while the map is not free, so
        // resting counts too.
        op::map_free => done(|w, _| Ok(w.travel.encounter.is_none() && w.travel.rest.is_none())),
        op::rest_for_hours => done(|w, c| rest(w, c, false)),
        op::rest_for_hours_interactive => done(|w, c| rest(w, c, true)),
        op::start_encounter => done(|w, c| {
            let id = c.int(0)?;
            w.party(id)?;
            w.travel.meeting = Some((id, false));
            OK
        }),
        op::leave_encounter => done(|w, _| {
            part(w);
            OK
        }),
        op::encountered_party_is_attacker => {
            done(|w, _| Ok(w.travel.encounter.is_some_and(|e| e.is_attacker)))
        }
        op::store_encountered_party => done(|w, c| {
            c.set(0, w.travel.encounter.map_or(NOBODY, |e| e.party))?;
            OK
        }),
        op::store_encountered_party2 => done(|w, c| {
            c.set(0, w.travel.encounter.map_or(NOBODY, |e| e.second))?;
            OK
        }),
        op::set_encountered_party => done(|w, c| {
            let party = c.int(0)?;
            if let Some(encounter) = &mut w.travel.encounter {
                encounter.party = party;
            }
            OK
        }),
        op::party_ignore_player => done(|w, c| {
            let until = w.travel.steps + c.int(1)?.max(0) as u64 * STEPS_PER_HOUR;
            w.party_mut(c.int(0)?)?.course.truce = until;
            OK
        }),
        op::party_set_ignore_with_player_party => done(|w, c| {
            let ignores = c.int(1)? != 0;
            w.party_mut(c.int(0)?)?.course.truce = if ignores { u64::MAX } else { 0 };
            OK
        }),
        op::party_get_skill_level => done(|w, c| {
            let skill = c.int(2)?.max(0) as usize;
            let level = w.party(c.int(1)?).map(|p| w.party_skill(p, skill));
            crate::answer(c, level)
        }),
        // The camera of the map always follows the party of the player.
        op::set_camera_follow_party => partial(|_, _| OK),
        // Not confirmed: which places count. Here: those a party has gone to.
        op::party_get_cur_town => done(|w, c| {
            let town = w.party(c.int(1)?).map(Party::town);
            crate::answer(c, town)
        }),
        op::party_is_in_town => done(|w, c| Ok(w.party(c.int(0)?)?.town() == c.int(1)?)),
        op::party_is_in_any_town => done(|w, c| Ok(w.party(c.int(0)?)?.town() != NOBODY)),
        op::get_party_ai_current_behavior => done(|w, c| {
            let now = w.party(c.int(1)?).map(|p| p.course.now[0]);
            crate::answer(c, now)
        }),
        op::get_party_ai_current_object => done(|w, c| {
            let now = w.party(c.int(1)?).map(|p| p.course.now[1]);
            crate::answer(c, now)
        }),
        _ => return None,
    })
}

impl Party {
    /// The place that it is in or attached to.
    fn town(&self) -> i64 {
        if self.attached_to != NOBODY && !self.course.joined {
            self.attached_to
        } else {
            self.course.town
        }
    }
}

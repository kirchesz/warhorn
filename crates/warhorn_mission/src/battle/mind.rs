//! How a fighter decides what to do. Everything here is our own; it only aims
//! to look like the original.

use bevy::math::{Quat, Vec3};
use warhorn_script::Random;
use warhorn_world::agents::{order, riding};

use super::gear::Weapon;
use super::moves::{Style, Way};
use super::riders::Turn;
use super::rules::RUN;
use super::saddle::{FIGHTS_FIRST, MOUNT_REACH, SEEKS, Saddle};
use super::shots::elevation;
use super::{Act, Aiming, Battle, Fighter, Scenery, Wish};
use crate::walker::angle_between;

/// Seconds between looking around.
const THINKING: f32 = 0.25;
/// Seconds after which a blow that has not begun is given up.
const LATE: f32 = 0.2;
/// Meters per second of a horse that goes somewhere without haste.
const TROT: f32 = 6.3;
const WALK: f32 = 1.4;
/// How near an enemy has to come before those who hold a place fight.
const HOLDING: f32 = 7.0;
const STANDING: f32 = 3.0;
/// Seconds that archers wait for friends to go out of the way.
const IMPATIENT: f32 = 1.0;
/// Seconds for which a bow stays drawn when no enemy is in sight.
const DRAWN: f32 = 4.0;
/// Missiles are for enemies that are at least this far away.
const POINT_BLANK: f32 = 5.0;
/// Those with javelins that are spears too take the spear if the enemy is this
/// near when they choose first, and change to it when the enemy comes this
/// near afterwards. Measured: the spear within 3 m, throwing from 6.9 m on,
/// with nothing in between, and the change at about 2 m.
const SPEAR_AT_ONCE: f32 = 3.0;
const SPEAR_WHEN: f32 = 2.0;
/// Shorter ways need no route.
const NEAR: f32 = 6.0;
/// Heights at which things stand in the way of someone who walks.
const KNEES: f32 = 0.6;
const CHEST: f32 = 1.2;
/// Seconds of trying to get out of a place.
const LOST: f32 = 10.0;
/// Steps and slopes that a straight way can have.
const LEVEL: f32 = 1.2;
/// Riders turn back when they are this far past the enemy.
const PASSED: f32 = 22.0;
/// How far from the way of the horse a rider passes an enemy.
const BESIDE: f32 = 1.1;
/// Horse archers keep this far away.
const CIRCLE: f32 = 25.0;

/// A blow that is being prepared.
#[derive(Debug, Clone, Copy)]
struct Plan {
    way: Way,
    /// Seconds to hold it back at least.
    hold: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Mind {
    /// Seconds until it looks around again.
    clock: f32,
    pub target: Option<usize>,
    /// Whether the target can be seen.
    sees: bool,
    /// Whether the missile may go now.
    looses: bool,
    /// Seconds for which friends have been in the way of it, and to which side
    /// of them the shooter goes.
    hindered: f32,
    aside: f32,
    /// Whether a blow could reach it, with nothing in between.
    exposed: bool,
    /// Whether nothing low, such as a fence, is before it.
    open: bool,
    plan: Option<Plan>,
    /// Seconds before the next blow.
    pause: f32,
    /// The enemy whose blow it has noticed, and what it does about it.
    threat: Option<(usize, Option<Way>)>,
    strafe: f32,
    /// Where it came to a halt, and for how long.
    stuck: f32,
    detour: Option<(Vec3, f32)>,
    /// Where it last got to, and the seconds it has not come farther.
    anchor: Vec3,
    lost: f32,
    path: Vec<Vec3>,
    goal: Vec3,
    /// Seconds until the way is looked up again.
    lookup: f32,
    /// Seconds of riding on after an attack.
    past: f32,
    past_heading: f32,
    /// How far a rider turns aside from what is ahead, in radians.
    veer: f32,
    /// The free horse that it goes to, to get on it.
    mount: Option<usize>,
    /// Seconds a shot has been aimed.
    aimed: f32,
    /// Whether it has chosen a weapon for an enemy before.
    chose: bool,
    /// Luck of its own, so that it does not matter who thinks first.
    random: Random,
}

fn heading(way: Vec3) -> f32 {
    (-way.x).atan2(-way.z)
}

fn flat(v: Vec3) -> Vec3 {
    v.with_y(0.0)
}

impl Fighter {
    /// From 0 to 1: how well they fence.
    fn skill(&self) -> f32 {
        let proficiency = self.talent.proficiency(self.weapon()) / 250.0;
        let level = self.talent.level / 40.0;
        (0.6 * proficiency + 0.4 * level).clamp(0.0, 1.0)
    }

    /// How far a blow reaches from the middle of the body.
    pub(super) fn range(&self) -> f32 {
        let arm = match self.style() {
            Style::Fist => 0.55,
            Style::One | Style::Lance => 0.75,
            _ => 0.6,
        };
        arm + self.weapon().reach
    }

    /// Whether they shoot with a weapon from where they are. On a horse,
    /// soldiers of the original use everything from 2 levels of horse archery
    /// on, only bows without any, and nothing with one level. (That those
    /// without any also shoot half as often is left out: why is not known.)
    fn can_shoot_here(&self, weapon: &Weapon) -> bool {
        !self.is_rider()
            || match self.talent.horse_archery {
                level if level < 1.0 => weapon.shooting == Style::Bow,
                level => level >= 2.0,
            }
    }

    /// Whether a script has just chosen the weapon in the hand, and it is of
    /// use.
    fn keeps_weapon(&self) -> bool {
        let empty = self.held.is_some_and(|h| !self.has_ammunition(h));
        self.chosen > 0.0 && !(empty && self.weapon().shot.is_some())
    }

    /// The weapon for an enemy at a distance, and whether in the form for
    /// fighting hand to hand. `first` says that they have not chosen before.
    fn best_weapon(&self, distance: f32, first: bool) -> Option<(usize, bool)> {
        let weapons = &self.gear.weapons;
        let mounted = self.is_rider();
        let ranged = (0..weapons.len()).find(|&i| {
            let shooting = weapons[i].form(false);
            shooting.is_some_and(|weapon| {
                let rideable = !mounted || weapon.on_horseback;
                rideable && self.can_shoot_here(weapon) && self.has_ammunition(i)
            })
        });
        // Whoever has a weapon in the hand does not change it at once.
        let nearness = match self.weapon() {
            weapon if weapon.shot.is_none() => POINT_BLANK * 2.0,
            // Something thrown that is a spear too.
            weapon if weapon.other.is_some() && first => SPEAR_AT_ONCE,
            weapon if weapon.other.is_some() => SPEAR_WHEN,
            _ => POINT_BLANK,
        };
        if let Some(ranged) = ranged.filter(|_| distance > nearness) {
            return Some((ranged, false));
        }
        // Something thrown counts in its other form while there is one of it.
        let melee = |i: usize| {
            let form = weapons[i].form(true)?;
            let gone = weapons[i].form(false).is_some() && !self.has_ammunition(i);
            (!gone).then_some(form)
        };
        let value = |i: usize| {
            let Some(weapon) = melee(i) else { return 0.0 };
            let harm = (weapon.thrust.iter().chain(&weapon.swing))
                .map(|h| h.amount)
                .fold(0.0, f32::max);
            let lance = weapon.couches && weapon.swing.is_none_or(|s| s.amount < 20.0);
            match (mounted, lance) {
                (true, true) => 100.0,
                (true, false) if !weapon.on_horseback => 0.0,
                (false, true) => harm * 0.3,
                _ => harm * weapon.speed,
            }
        };
        (0..weapons.len())
            .filter(|&i| melee(i).is_some())
            .max_by(|a, b| value(*a).total_cmp(&value(*b)))
            // Fists are better than an empty bow.
            .or((self.weapon().is_melee()).then_some(self.held).flatten())
            .map(|i| (i, true))
    }
}

impl Mind {
    /// The corners of the way it takes, the next one first.
    pub fn path(&self) -> &[Vec3] {
        &self.path
    }

    /// What it has in mind, for people.
    pub fn describe(&self) -> String {
        let mut out = match self.target {
            None => vec!["looks for an enemy".to_owned()],
            Some(target) => {
                let mut out = vec![format!("after #{target}")];
                for (is, word) in [
                    (self.sees, "sees it"),
                    (self.exposed, "can hit it"),
                    (self.open, "way open"),
                ] {
                    out.extend(is.then(|| word.to_owned()));
                }
                out
            }
        };
        if let Some(plan) = &self.plan {
            out.push(format!("will strike {:?} in {:.1} s", plan.way, plan.hold));
        }
        if let Some((enemy, answer)) = self.threat {
            out.push(format!("threatened by #{enemy}, answers {answer:?}"));
        }
        if self.pause > 0.0 {
            out.push(format!("pauses for {:.1} s", self.pause));
        }
        if self.aimed > 0.0 {
            out.push(format!("has aimed for {:.1} s", self.aimed));
        }
        if !self.path.is_empty() {
            out.push(format!("{} corners to go", self.path.len()));
        }
        if self.veer != 0.0 {
            let side = if self.veer > 0.0 { "left" } else { "right" };
            out.push(format!("keeps to the {side} of something"));
        }
        if self.detour.is_some() {
            out.push("goes around something".to_owned());
        }
        if self.lost > 1.0 {
            out.push(format!("has not moved on for {:.0} s", self.lost));
        }
        out.join(", ")
    }

    /// What keeps someone with a bow or something like it from shooting.
    pub(super) fn aiming(&self, battle: &Battle, me: &Fighter) -> Aiming {
        let shoots = |i: &usize| me.gear.weapons[*i].shot.is_some();
        let ranged = (0..me.gear.weapons.len()).filter(shoots);
        let enemy = self.target.map(|t| &battle.fighters[t]);
        let far = enemy.is_some_and(|e| e.feet.distance(me.feet) > shot_range(me));
        if !ranged.clone().any(|i| me.has_ammunition(i)) {
            Aiming::Empty
        } else if me.weapon().shot.is_none() {
            Aiming::Melee
        } else if battle.holds_fire(me) {
            Aiming::HoldsFire
        } else if enemy.is_none() {
            Aiming::NoEnemy
        } else if !self.sees {
            Aiming::Hidden
        } else if far {
            Aiming::Far
        } else if self.hindered > 0.0 {
            Aiming::Hindered
        } else {
            Aiming::Free
        }
    }

    /// Gets its luck. Not everyone looks around in the same moment.
    pub(super) fn wake(&mut self, seed: u64) {
        self.random = Random::new(seed);
        self.clock = THINKING * self.random.unit();
    }

    pub(super) fn think(
        &mut self,
        battle: &Battle,
        index: usize,
        seconds: f32,
        scenery: &impl Scenery,
    ) -> Wish {
        let mut random = std::mem::take(&mut self.random);
        self.looses = false;
        let mut wish = self.decide(battle, index, seconds, scenery, &mut random);
        self.random = random;
        let me = &battle.fighters[index];
        let drawn = matches!(me.act, Act::Ready(_)) && me.weapon().shot.is_some();
        if drawn && wish.attack.is_none() && !self.looses {
            // Whoever has lost sight of the enemy waits a little and then
            // lowers the bow. To hold it back no longer would let the arrow
            // go, wherever it points.
            let waits = me.time < DRAWN && !me.fleeing && self.target.is_some();
            if waits && wish.weapon.is_none() {
                wish.attack = Some(Way::Over);
            } else {
                wish.guard = Some(Way::Over);
            }
        }
        wish
    }

    fn decide(
        &mut self,
        battle: &Battle,
        index: usize,
        seconds: f32,
        scenery: &impl Scenery,
        random: &mut Random,
    ) -> Wish {
        let me = &battle.fighters[index];
        self.clock -= seconds;
        self.lookup -= seconds;
        self.pause -= seconds;
        self.past -= seconds;
        let mut wish = Wish {
            yaw: me.wish.yaw,
            heading: me.wish.heading,
            ..Wish::default()
        };
        let looks = self.clock <= 0.0;
        if looks {
            self.clock = THINKING * (0.8 + 0.4 * random.unit());
            self.look(battle, index, scenery, random);
            self.strafe = (self.strafe + (random.unit() - 0.5)).clamp(-1.0, 1.0);
        }
        if me.fleeing {
            self.flee(battle, me, scenery, &mut wish, seconds);
            return wish;
        }
        if self.heed_riding_order(battle, index, looks, seconds, scenery, &mut wish) {
            return wish;
        }
        let target = self.target.filter(|t| battle.fighters[*t].is_up());
        let Some(target) = target else {
            self.target = None;
            self.plan = None;
            if let Some((place, yaw)) = me.errand.map(|(p, _)| (p, me.yaw)).or(me.post) {
                self.go(me, place, 0.6, scenery, &mut wish, seconds);
                if flat(place - me.feet).length() < 1.0 {
                    (wish.yaw, wish.heading) = (yaw, yaw);
                }
            }
            return wish;
        };
        let enemy = &battle.fighters[target];
        let distance = flat(enemy.feet - me.feet).length();
        if let Some((best, melee)) = me.best_weapon(distance, !self.chose)
            && !me.keeps_weapon()
            && matches!(me.act, Act::Free | Act::Reload)
        {
            self.chose = true;
            if Some(best) != me.held {
                wish.weapon = Some(best);
            } else if me.weapon().is_melee() != melee && me.weapon().other.is_some() {
                wish.switch = true;
            }
        }

        // Where it should be, unless the enemy matters more.
        let order = battle.order(me);
        let (place, reach) = match (me.errand, order) {
            (Some((place, fights)), _) => (Some(place), if fights { 4.0 } else { 0.0 }),
            (None, order::CHARGE) => (None, f32::MAX),
            (None, order::STAND_GROUND) => (me.post.map(|p| p.0), STANDING),
            (None, order::RETREAT | order::FALL_BACK) => (me.post.map(|p| p.0), 0.0),
            _ => (me.post.map(|p| p.0), HOLDING),
        };
        let engaged = place.is_none() || distance < reach || me.always_attacks && distance < 3.0;

        let shoots = me.weapon().shot.is_some();
        if shoots && !battle.holds_fire(me) && me.can_shoot_here(me.weapon()) {
            self.shoot(battle, index, enemy, seconds, random, &mut wish);
        } else if shoots {
            wish.yaw = heading(enemy.feet - me.feet);
        }
        if me.is_rider() {
            match place.filter(|_| !engaged) {
                Some(place) => self.ride_to(me, place, scenery, &mut wish, seconds),
                None if self.sees || distance < 2.5 => {
                    self.ride(battle, me, enemy, &mut wish, random);
                }
                None => {
                    self.go(me, enemy.feet, 1.0, scenery, &mut wish, seconds);
                    wish.ride = 6.0;
                }
            }
            if !shoots {
                self.ride_by(battle, index, enemy, &mut wish, random);
            }
            if looks {
                self.veer = self.look_ahead(me, distance, &wish, scenery);
            }
            wish.heading += self.veer;
            if self.veer.abs() > 0.8 {
                // Slows down for a sharp bend.
                wish.ride = wish.ride.min(6.0);
            }
            self.unstick(battle, me, &mut wish, random, seconds);
            return wish;
        }

        if !shoots {
            self.fence(battle, index, enemy, distance, random, seconds, &mut wish);
        }
        if let Some(place) = place.filter(|_| !engaged) {
            let yaw = wish.yaw;
            self.go(me, place, 0.6, scenery, &mut wish, seconds);
            let there = flat(place - me.feet).length() < 1.2;
            if there && (shoots || distance < 15.0) {
                wish.yaw = if shoots {
                    yaw
                } else {
                    heading(enemy.feet - me.feet)
                };
            } else if there && let Some((_, yaw)) = me.post {
                wish.yaw = yaw;
            } else if shoots && self.sees && distance < shot_range(me) {
                // Shoots first, and goes on when nobody is in sight.
                (wish.yaw, wish.velocity) = (yaw, Vec3::ZERO);
            }
        } else if shoots {
            self.keep_shooting(battle, me, enemy, distance, scenery, &mut wish, seconds);
        } else {
            self.close_in(me, enemy, distance, scenery, &mut wish, seconds);
        }
        self.unstick(battle, me, &mut wish, random, seconds);
        wish
    }

    /// Finds the enemy that is worth the most trouble.
    fn look(&mut self, battle: &Battle, index: usize, scenery: &impl Scenery, random: &mut Random) {
        let me = &battle.fighters[index];
        let last = self.target;
        let crowd = |enemy: usize| {
            // A few friends against one enemy are enough.
            let at = battle.fighters[enemy].feet;
            (battle.near(at, 3.0))
                .filter(|(i, f)| *i != index && f.target == Some(enemy))
                .filter(|(_, f)| f.team == me.team && f.feet.distance_squared(at) < 9.0)
                .count()
        };
        let cost = |i: usize, f: &Fighter| {
            let way = f.feet - me.feet;
            let mut cost = flat(way).length() + way.y.abs() * 3.0;
            if self.target == Some(i) {
                cost *= 0.8;
            }
            if me.is_rider() {
                // Turning takes time.
                cost += (heading(way) - me.wish.heading).sin().abs() * 6.0;
            }
            cost
        };
        let fights = |i: usize, f: &Fighter| !f.is_horse() && battle.foes(index, i);
        // Looks farther and farther until there are some to choose from, whom
        // nobody farther away could beat.
        let mut radius = 12.0;
        let mut found: Vec<(usize, f32)>;
        loop {
            found = (battle.near(me.feet, radius))
                .filter(|(i, f)| fights(*i, f))
                .map(|(i, f)| (i, cost(i, f)))
                .collect();
            let sure = found.iter().filter(|(_, cost)| *cost <= radius).count();
            if sure >= 4 || radius >= battle.grid.width() {
                break;
            }
            radius *= 2.0;
        }
        if let Some(before) = self.target.filter(|t| found.iter().all(|(i, _)| i != t)) {
            let enemy = &battle.fighters[before];
            if enemy.is_up() && fights(before, enemy) {
                found.push((before, cost(before, enemy)));
            }
        }
        let few = found.len().min(4);
        if few < found.len() {
            found.select_nth_unstable_by(few, |a, b| a.1.total_cmp(&b.1));
        }
        found.truncate(few.max(1));
        self.target = found
            .into_iter()
            .map(|(i, cost)| (i, cost + 1.2 * crowd(i) as f32))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        let sees = |e: &Fighter| scenery.obstacle(me.eyes(), e.chest()).is_none();
        self.sees = self.target.is_some_and(|t| sees(&battle.fighters[t]));
        let danger = |t: usize| battle.fighters[t].feet.distance(me.feet) < POINT_BLANK * 2.0;
        if me.weapon().shot.is_some() && !self.sees && !self.target.is_some_and(danger) {
            // The nearest is behind a wall, but others may be in sight: the
            // one from before, or somebody else.
            /// How many others are looked at each time.
            const OTHERS: usize = 8;
            let range = shot_range(me) * 0.9;
            let all = battle.fighters.len() as i64;
            let others = (0..OTHERS).map(|_| random.range(0, all) as usize);
            let found = (last.into_iter().chain(others)).find(|&i| {
                let f = &battle.fighters[i];
                f.is_up() && fights(i, f) && f.feet.distance(me.feet) < range && sees(f)
            });
            if let Some(found) = found {
                (self.target, self.sees) = (Some(found), true);
            }
        }
        let enemy = self.target.map(|t| &battle.fighters[t]);
        let near = enemy.filter(|e| me.feet.distance_squared(e.feet) < NEAR * NEAR);
        let clear = |a, b| scenery.obstacle(a, b).is_none();
        self.exposed = near.is_none_or(|e| clear(me.chest(), e.chest()));
        let up = Vec3::Y * KNEES;
        self.open = near.is_none_or(|e| clear(me.feet + up, e.feet + up));
    }

    /// Goes somewhere, around what is in the way.
    fn go(
        &mut self,
        me: &Fighter,
        place: Vec3,
        near: f32,
        scenery: &impl Scenery,
        wish: &mut Wish,
        seconds: f32,
    ) {
        let next = self.next_corner(me, place, scenery);
        let way = flat(next - me.feet);
        let rest = flat(place - me.feet).length();
        if rest < near && (place.y - me.feet.y).abs() < LEVEL {
            self.stuck = 0.0;
            return;
        }
        let run = RUN * if rest < 1.0 { 0.5 } else { 1.0 };
        let way = way.normalize_or_zero();
        (wish.velocity, wish.yaw) = (way * run, heading(way));
        (wish.heading, wish.ride) = (heading(way), TROT * run / RUN);
        let _ = seconds;
    }

    fn next_corner(&mut self, me: &Fighter, place: Vec3, scenery: &impl Scenery) -> Vec3 {
        if self.lookup <= 0.0 || self.goal.distance_squared(place) > 9.0 {
            let way = place - me.feet;
            let near = flat(way).length() < NEAR && way.y.abs() < LEVEL;
            let easy = near
                && [KNEES, CHEST].into_iter().all(|height| {
                    let up = Vec3::Y * height;
                    scenery.obstacle(me.feet + up, place + up).is_none()
                });
            // Those who are near look more often.
            let pause = if near { 0.4 } else { 1.5 };
            self.lookup = pause + (me.feet.x + me.feet.z).sin().abs();
            self.goal = place;
            self.path.clear();
            if !easy {
                self.path = scenery.route(me.feet, place).unwrap_or_default();
                // The first corner is taken last.
                self.path.reverse();
            }
        }
        // Horses take wide turns.
        let near = if me.is_rider() { 1.8 } else { 0.45 };
        while let Some(corner) = self.path.last() {
            let way = *corner - me.feet;
            if flat(way).length() < near && way.y.abs() < 1.6 {
                self.path.pop();
            } else {
                return *corner;
            }
        }
        place
    }

    /// Walks around things that no map shows.
    fn unstick(
        &mut self,
        battle: &Battle,
        me: &Fighter,
        wish: &mut Wish,
        random: &mut Random,
        seconds: f32,
    ) {
        self.count_lost(me, wish, seconds);
        if let Some((way, left)) = &mut self.detour {
            *left -= seconds;
            let way = *way;
            if *left <= 0.0 {
                self.detour = None;
            }
            wish.velocity = way * RUN;
            if let Some(horse) = me.partner.map(|h| &battle.fighters[h]) {
                // A horse has to step back before it can turn, and then goes
                // on, so that it does not end where it was.
                let turned = angle_between(horse.yaw, heading(way)).abs() < 0.5;
                wish.heading = heading(way);
                wish.ride = if turned { 5.0 } else { -2.5 };
            }
            return;
        }
        // A horse is heavy: it takes seconds until it gallops, longer uphill,
        // and it slows down to turn. Only one that stands has met something.
        let (wants, least) = if me.is_rider() {
            let wants = wish.ride.abs();
            (wants, 0.5)
        } else {
            let wants = wish.velocity.length() * me.pace(&battle.rules);
            (wants, wants * 0.25)
        };
        let slow = flat(me.velocity).length() < least;
        self.stuck = if wants > 1.5 && slow {
            self.stuck + seconds
        } else {
            (self.stuck - seconds).max(0.0)
        };
        if self.stuck > 0.8 {
            self.stuck = 0.0;
            self.lookup = 0.0;
            let forward = if me.is_rider() {
                Quat::from_rotation_y(wish.heading) * Vec3::NEG_Z
            } else {
                wish.velocity.normalize_or(me.forward())
            };
            let side = if random.unit() < 0.5 { 1.0 } else { -1.0 };
            let turn = side * (1.0 + 1.2 * random.unit());
            let way = Quat::from_rotation_y(turn) * forward;
            let longer = if me.is_rider() { 0.6 } else { 0.0 };
            self.detour = Some((way, 0.4 + 0.6 * random.unit() + longer));
        }
    }

    /// Scenes have holes from which no way leads out, and passages that are
    /// narrower than their maps say. Whoever has tried for long goes to the
    /// next corner of the way at once.
    fn count_lost(&mut self, me: &Fighter, wish: &mut Wish, seconds: f32) {
        if self.anchor.distance_squared(me.feet) > 4.0 {
            (self.anchor, self.lost) = (me.feet, 0.0);
        }
        // Those in a crowd may just wait for their turn.
        let patience = if me.push.length() > 0.2 { 0.3 } else { 1.0 };
        if wish.velocity.length() > 1.5 || wish.ride.abs() > 1.5 {
            self.lost += seconds * patience;
        }
        if self.lost > LOST {
            self.lost = 0.0;
            let far = |corner: &&Vec3| corner.distance_squared(me.feet) > 2.25;
            let near = self.goal.distance_squared(me.feet) < NEAR * NEAR;
            wish.rescue = (self.path.iter().rev().find(far).copied()).or(near.then_some(self.goal));
        }
    }

    fn flee(
        &mut self,
        battle: &Battle,
        me: &Fighter,
        scenery: &impl Scenery,
        wish: &mut Wish,
        seconds: f32,
    ) {
        // Downhill to the nearest edge: look which way it comes closer.
        let step = 10.0;
        let ways = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
        let away = (ways.into_iter())
            .min_by(|a, b| {
                let edge = |way: &Vec3| scenery.edge(me.feet + *way * step);
                edge(a).total_cmp(&edge(b))
            })
            .unwrap_or(Vec3::X);
        let place = match me.post {
            Some((place, _)) => place,
            None => me.feet + away * 30.0,
        };
        self.go(me, place, 0.5, scenery, wish, seconds);
        wish.ride = 20.0;
        self.unstick(
            battle,
            me,
            wish,
            &mut Random::new(me.feet.x.to_bits().into()),
            seconds,
        );
    }

    /// Comes within reach of an enemy and stays there.
    fn close_in(
        &mut self,
        me: &Fighter,
        enemy: &Fighter,
        distance: f32,
        scenery: &impl Scenery,
        wish: &mut Wish,
        seconds: f32,
    ) {
        let best = me.range() * 0.8;
        let near = distance < best + 1.5 && (enemy.feet.y - me.feet.y).abs() < 1.6;
        let blocked = !self.exposed || !self.open && distance > me.range();
        if !near || !self.sees || blocked {
            let guard = wish.guard;
            let pitch = wish.pitch;
            self.go(me, enemy.feet, 0.4, scenery, wish, seconds);
            (wish.guard, wish.pitch) = (guard, pitch);
            return;
        }
        let way = flat(enemy.feet - me.feet).normalize_or(me.forward());
        let side = way.cross(Vec3::Y) * self.strafe;
        let along: f32 = if distance > best {
            1.0
        } else if distance < best * 0.6 {
            -0.45
        } else {
            0.0
        };
        let speed = if along == 0.0 {
            WALK * 0.8
        } else {
            RUN * along.abs()
        };
        let way = (way * along + side * 0.5).normalize_or_zero();
        wish.velocity = way * speed;
    }

    /// Blows and guards of someone on foot.
    #[allow(clippy::too_many_arguments)]
    fn fence(
        &mut self,
        battle: &Battle,
        index: usize,
        enemy: &Fighter,
        distance: f32,
        random: &mut Random,
        seconds: f32,
        wish: &mut Wish,
    ) {
        let me = &battle.fighters[index];
        let way = enemy.chest() - me.chest();
        wish.yaw = heading(way);
        wish.pitch = way.y.atan2(flat(way).length().max(0.5)).clamp(-0.9, 0.9);

        let skill = me.skill() * battle.favors.skill;
        self.watch(battle, index, skill, random);
        if let Some((_, Some(guard))) = self.threat
            && !matches!(me.act, Act::Release { .. })
        {
            wish.guard = Some(guard);
            self.plan = None;
            return;
        }

        let reach = me.range() + 0.2;
        // Both come closer until the weapon lands.
        let closing = (me.velocity - enemy.velocity).dot(flat(way).normalize_or_zero());
        let later = distance - closing.max(0.0) * 0.3;
        match &mut self.plan {
            Some(plan) => {
                plan.hold -= seconds;
                if plan.hold > 0.0 || later > reach {
                    wish.attack = Some(plan.way);
                }
                if matches!(me.act, Act::Release { .. }) {
                    self.plan = None;
                    let slack = 1.1 - 0.9 * skill;
                    self.pause = 0.1 + slack * random.unit();
                }
                // The blow was stopped before it could begin.
                let is_over = self.plan.as_ref().is_some_and(|p| p.hold < -LATE);
                if is_over && !matches!(me.act, Act::Ready(_) | Act::Release { .. }) {
                    self.plan = None;
                }
                if distance > reach + 4.0 {
                    self.plan = None;
                    // Lowers the weapon.
                    wish.guard = matches!(me.act, Act::Ready(_)).then_some(Way::Over);
                }
            }
            None if self.pause <= 0.0 && distance < reach + 1.6 => {
                let ways: Vec<Way> = me.ways().collect();
                if !ways.is_empty() {
                    let way = ways[random.range(0, ways.len() as i64) as usize];
                    let hold = 0.1 + 0.6 * random.unit() * random.unit();
                    self.plan = Some(Plan { way, hold });
                    wish.attack = Some(way);
                }
            }
            None => {}
        }
    }

    /// Notices blows that are about to come.
    fn watch(&mut self, battle: &Battle, index: usize, skill: f32, random: &mut Random) {
        let me = &battle.fighters[index];
        let threatens = |f: &Fighter| {
            let way = match f.act {
                Act::Ready(way) | Act::Release { way, spent: false } => way,
                _ => return None,
            };
            let near = flat(f.feet - me.feet).length() < f.range() + 0.9;
            let toward = f.aside(me.feet).abs() < 0.7;
            (f.weapon().is_melee() && near && toward).then_some(way)
        };
        if let Some((enemy, _)) = self.threat {
            let f = &battle.fighters[enemy];
            if f.is_up() && threatens(f).is_some() {
                return;
            }
            self.threat = None;
        }
        let found = (battle.near(me.feet, battle.longest + 0.9))
            .filter(|(i, f)| !f.is_horse() && battle.foes(index, *i))
            .filter_map(|(i, f)| Some((i, threatens(f)?)))
            .min_by_key(|(i, _)| *i);
        let Some((enemy, way)) = found else { return };
        let boldness = if me.always_attacks { 0.5 } else { 1.0 };
        let shield = me.has_shield();
        let alert = boldness
            * if shield {
                0.45 + 0.45 * skill
            } else {
                0.3 + 0.6 * skill
            };
        let guard = (random.unit() < alert).then(|| {
            let right = random.unit() < 0.5 + 0.5 * skill;
            if right {
                way.answer()
            } else {
                Way::ALL[random.range(0, 4) as usize]
            }
        });
        self.threat = Some((enemy, guard));
    }

    /// Draws, aims and lets go.
    fn shoot(
        &mut self,
        battle: &Battle,
        index: usize,
        enemy: &Fighter,
        seconds: f32,
        random: &mut Random,
        wish: &mut Wish,
    ) {
        let me = &battle.fighters[index];
        let Some(speed) = battle.missile_speed(index) else {
            return;
        };
        let from = me.muzzle();
        let at = enemy.chest();
        let flight = from.distance(at) / speed;
        let at = at + flat(enemy.velocity) * flight;
        let way = at - from;
        let distance = flat(way).length();
        wish.yaw = heading(way);
        wish.pitch = elevation(distance, way.y, speed, battle.rules.friction);
        if !self.sees || distance > shot_range(me) || distance < 1.0 {
            self.aimed = 0.0;
            return;
        }
        match me.act {
            Act::Free => {
                wish.attack = Some(Way::Over);
                self.aimed = 0.3 + 0.7 * random.unit();
            }
            Act::Ready(_) => {
                let full = battle.moves.blow(me.style(), Way::Over, me.is_rider());
                let drawn = me.time >= full.ready / battle.quickness(index) + self.aimed;
                // Friends in the way are spared.
                let risky = drawn && battle.endangers(me, from, at, wish.pitch, speed);
                if !risky {
                    self.hindered = 0.0;
                } else if self.hindered == 0.0 {
                    self.aside = if random.unit() < 0.5 { 1.0 } else { -1.0 };
                }
                if risky {
                    self.hindered += seconds;
                }
                self.looses = drawn && !risky;
                if !self.looses {
                    wish.attack = Some(Way::Over);
                }
            }
            // A throw leaves the hand after the swing of the arm, and the aim
            // follows the enemy until then, but never onto a friend.
            Act::Release { spent: false, .. }
                if me.weapon().shot.is_some_and(|s| s.thrown)
                    && battle.endangers(me, from, at, wish.pitch, speed) =>
            {
                (wish.yaw, wish.pitch) = (me.yaw, me.pitch);
            }
            _ => {}
        }
    }

    /// Stands where the enemy can be seen.
    #[allow(clippy::too_many_arguments)]
    fn keep_shooting(
        &mut self,
        _: &Battle,
        me: &Fighter,
        enemy: &Fighter,
        distance: f32,
        scenery: &impl Scenery,
        wish: &mut Wish,
        seconds: f32,
    ) {
        if self.sees && distance < shot_range(me) * 0.9 {
            if self.hindered > IMPATIENT && distance > POINT_BLANK * 2.0 {
                // Goes past those who are in the way, until the shot is free.
                let turn = Quat::from_rotation_y(0.9 * self.aside);
                wish.velocity = turn * flat(enemy.feet - me.feet).normalize_or_zero() * RUN;
            }
            return;
        }
        let (yaw, pitch) = (wish.yaw, wish.pitch);
        self.go(me, enemy.feet, 1.0, scenery, wish, seconds);
        if self.sees && distance < shot_range(me) {
            (wish.yaw, wish.pitch) = (yaw, pitch);
        }
    }

    fn ride_to(
        &mut self,
        me: &Fighter,
        place: Vec3,
        scenery: &impl Scenery,
        wish: &mut Wish,
        seconds: f32,
    ) {
        let (yaw, shoots) = (wish.yaw, me.weapon().shot.is_some());
        let rest = flat(place - me.feet).length();
        self.go(me, place, 2.5, scenery, wish, seconds);
        wish.ride = if rest < 2.5 {
            0.0
        } else {
            (rest * 0.6).clamp(1.5, 8.0)
        };
        if shoots {
            wish.yaw = yaw;
        }
    }

    /// Finds the smallest turn that leads past what is ahead.
    fn look_ahead(&self, me: &Fighter, distance: f32, wish: &Wish, scenery: &impl Scenery) -> f32 {
        let speed = flat(me.velocity).length();
        let far = (speed * 1.3).clamp(4.0, 14.0);
        // What is behind the enemy does not matter yet.
        let far = if self.past > 0.0 {
            far
        } else {
            far.min(distance)
        };
        if wish.ride < 1.0 || far < 1.0 {
            return 0.0;
        }
        let free = |turn: f32| {
            let way = Quat::from_rotation_y(wish.heading + turn) * Vec3::NEG_Z;
            scenery.gallops(me.feet, way * far)
        };
        // Stays on the side that it has chosen.
        let side = if self.veer < 0.0 { -1.0 } else { 1.0 };
        let turns = [0.0, 0.35, 0.7, 1.05, 1.4, 1.9, 2.5];
        (turns.into_iter())
            .flat_map(|turn| [turn * side, -turn * side])
            .find(|turn| free(*turn))
            .unwrap_or(0.0)
    }

    /// Where the horse goes when its rider attacks.
    fn ride(
        &mut self,
        battle: &Battle,
        me: &Fighter,
        enemy: &Fighter,
        wish: &mut Wish,
        random: &mut Random,
    ) {
        let way = flat(enemy.feet - me.feet);
        let distance = way.length();
        let horse = me.partner.map(|h| &battle.fighters[h]);
        let faces = horse.map_or(me.yaw, |h| h.yaw);
        wish.ride = 20.0;
        if me.weapon().shot.is_some() {
            // Around the enemy, nearer or farther as needed, with the enemy on
            // the left: riders can shoot much farther that way than to the
            // right. That computer players of the original ride so is not
            // known.
            let off = ((distance - CIRCLE) / CIRCLE).clamp(-1.0, 1.0);
            wish.heading = heading(way) - (1.5 - off * 1.3);
            wish.ride = 7.0;
            return;
        }
        if self.past > 0.0 {
            wish.heading = self.past_heading;
            return;
        }
        let ahead = angle_between(faces, heading(way));
        if distance < 3.0 && ahead.abs() > 0.9 {
            // Rides on before it turns around.
            self.past_heading = faces + (random.unit() - 0.5) * 0.8;
            // Those whom a crowd has slowed down gain speed again, instead of
            // turning around where they are.
            let speed = flat(me.velocity).length().max(5.0);
            self.past = PASSED / speed * (0.7 + 0.6 * random.unit());
        }
        // Leads the target, and passes with it on the right side. The lead
        // fades for one who comes this way. Two who both lead each other pull
        // one another round, and the last digits of their headings decide who
        // gets the better of it, so that one end of the field won every time.
        let speed = flat(me.velocity).length().max(4.0);
        let toward = -flat(enemy.velocity).dot(way.normalize_or_zero());
        let lead = (distance / speed).min(1.5) * (1.0 - (toward / speed).clamp(0.0, 1.0));
        let meets = enemy.feet + flat(enemy.velocity) * lead;
        let way = flat(meets - me.feet);
        let couched = me.is_couched() || me.weapon().couches;
        let beside = if couched { 0.3 } else { BESIDE };
        let right = way.normalize_or_zero().cross(Vec3::Y);
        let aim = way - right * beside;
        wish.heading = heading(aim);
        if ahead.abs() > 1.2 && distance < 12.0 {
            // A tight turn needs less speed.
            wish.ride = 5.0;
        }
    }

    /// Blows from the saddle.
    fn ride_by(
        &mut self,
        battle: &Battle,
        index: usize,
        enemy: &Fighter,
        wish: &mut Wish,
        random: &mut Random,
    ) {
        let me = &battle.fighters[index];
        let way = enemy.chest() - me.chest();
        let distance = flat(way).length();
        let faces = (me.partner).map_or(me.yaw, |h| battle.fighters[h].yaw);
        // They look where the enemy is, also behind them; the arm stays
        // within its limits.
        let turned = angle_between(faces, heading(way));
        wish.yaw = if distance < 15.0 {
            faces + turned
        } else {
            faces
        };
        wish.pitch = way.y.atan2(distance.max(0.8)).clamp(-0.8, 0.5);
        if me.is_couched() {
            // They keep the lance near where the horse goes, well within what
            // the arm could turn it; how computer riders of the original aim
            // it is not known.
            wish.yaw = faces + turned.clamp(-0.25, 0.25);
            if distance > 3.0 || turned.abs() < 0.4 {
                return;
            }
        }
        // Whether a blow gets to the enemy. How much beyond its limit the
        // sweep of a weapon still reaches someone, here half a meter, is an
        // estimate.
        let slack = 0.5_f32.atan2(distance);
        let within =
            |blow: Way| angle_between(Turn::blow(blow).weapon(turned), turned).abs() <= slack;
        let Some(first) = me.ways().find(|w| within(*w)) else {
            // Nothing gets there: a raised weapon goes down again.
            self.plan = None;
            wish.guard = matches!(me.act, Act::Ready(_)).then_some(Way::Over);
            return;
        };
        let closing = (me.velocity - enemy.velocity).dot(flat(way).normalize_or_zero());
        let release = battle.moves.blow(me.style(), first, true).release;
        let time = release / battle.quickness(index);
        let reach = me.range() + 0.3;
        let later = distance - closing.max(0.0) * time * 0.45;
        match self.plan {
            Some(plan) if !within(plan.way) && matches!(me.act, Act::Ready(_)) => {
                self.plan = None;
                wish.guard = Some(Way::Over);
            }
            Some(plan) => {
                if later > reach {
                    wish.attack = Some(plan.way);
                }
                if matches!(me.act, Act::Release { .. }) {
                    self.plan = None;
                    self.pause = 0.2 + 0.5 * random.unit();
                }
                if distance > 20.0 {
                    self.plan = None;
                }
            }
            None if self.pause <= 0.0 && distance < 4.0 + closing.max(0.0) * 1.2 => {
                // Swings to the side on which the enemy is.
                let side = if turned > 0.0 { Way::Left } else { Way::Right };
                let way = (me.ways())
                    .find(|w| *w == side && within(*w))
                    .unwrap_or(first);
                self.plan = Some(Plan { way, hold: 0.0 });
                wish.attack = Some(way);
            }
            None => {}
        }
    }
}

/// How far a fighter shoots.
fn shot_range(me: &Fighter) -> f32 {
    let speed = me.weapon().shot.map_or(0.0, |s| s.rating);
    let skill = me.talent.proficiency(me.weapon()) / 250.0;
    (speed * (1.0 + 0.5 * skill)).clamp(12.0, 110.0)
}

impl Mind {
    /// What the riding order makes someone do. Computer fighters leave horses
    /// alone if they were told nothing; whether those of the original look for
    /// a new one by themselves is not known. `looks` says that it is time to
    /// look around again.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn heed_riding_order(
        &mut self,
        battle: &Battle,
        index: usize,
        looks: bool,
        seconds: f32,
        scenery: &impl Scenery,
        wish: &mut Wish,
    ) -> bool {
        let me = &battle.fighters[index];
        if matches!(me.act, Act::Mounting(_) | Act::Dismounting) {
            return true;
        }
        match battle.riding(me) {
            riding::DISMOUNT if me.is_rider() => {
                // Stops the horse first.
                (wish.ride, self.plan) = (0.0, None);
                if battle.can_dismount(index) {
                    wish.saddle = Some(Saddle::Off);
                }
                true
            }
            riding::MOUNT if !me.is_rider() => {
                let near = |t: usize| (battle.fighters[t].feet - me.feet).length();
                if self.target.is_some_and(|t| near(t) < FIGHTS_FIRST) {
                    return false;
                }
                if looks || self.mount.is_some_and(|h| !battle.can_ride(index, h)) {
                    self.mount = (battle.grid.near(me.feet, SEEKS))
                        .filter(|h| battle.fighters[*h].is_horse() && battle.can_ride(index, *h))
                        .map(|h| (h, near(h)))
                        .filter(|(_, far)| *far < SEEKS)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(h, _)| h);
                }
                let Some(horse) = self.mount else {
                    return false;
                };
                let place = battle.fighters[horse].feet;
                if near(horse) <= MOUNT_REACH {
                    wish.saddle = Some(Saddle::On(horse));
                    wish.yaw = battle.fighters[horse].yaw;
                } else {
                    self.go(me, place, 1.0, scenery, wish, seconds);
                }
                true
            }
            _ => false,
        }
    }
}

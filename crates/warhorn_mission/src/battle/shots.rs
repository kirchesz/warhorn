//! Arrows, bolts and everything else that flies.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use bevy::math::{Quat, Vec3};

use super::blows::{BULK, Blow};
use super::rules::{Aid, Harm, LIMIT};
use super::{Act, Aiming, Battle, Event, Fighter, Scenery};

const GRAVITY: f32 = 9.8;
/// Seconds that a missile flies at most.
const FLIGHT: f32 = 10.0;
/// Missiles from farther aside than this pass a shield.
const SHIELD_ANGLE: f32 = 1.2;
/// The chance that a lowered shield of one meter stops a missile.
const LOWERED: f32 = 0.6;
/// Radians by which an arrow of someone unskilled goes astray, and those of
/// the best.
const ASTRAY: [f32; 2] = [0.022, 0.003];
/// Proficiency of the best.
const BEST: f32 = 350.0;
/// Shooting while running or riding makes it worse by this much per meter per
/// second.
const UNSTEADY: f32 = 0.35;

#[derive(Debug, Clone, PartialEq)]
pub struct Missile {
    pub id: u32,
    pub shooter: usize,
    /// The item that flies.
    pub item: i64,
    /// The item that let it go: the bow of an arrow.
    weapon: i64,
    pub place: Vec3,
    pub velocity: Vec3,
    /// Its speed at the start.
    speed: f32,
    harm: Harm,
    /// What the strength of the shooter adds, however fast it is.
    strength: f32,
    /// Whether it may go through shields.
    pierces: bool,
    seconds: f32,
    /// Set when it has hit something: whom, if it was someone.
    pub stopped: Option<Option<usize>>,
}

impl Missile {
    pub fn is_new(&self) -> bool {
        self.seconds == 0.0
    }
}

/// How high to aim (radians) to hit something at a distance and a height.
pub fn elevation(distance: f32, height: f32, speed: f32, friction: f32) -> f32 {
    // The air slows it down; count with the average speed.
    let speed = speed * (-friction * distance / 2.0).exp();
    let (vv, g) = (speed * speed, GRAVITY);
    let root = vv * vv - g * (g * distance * distance + 2.0 * height * vv);
    if root <= 0.0 {
        return std::f32::consts::FRAC_PI_4;
    }
    ((vv - root.sqrt()) / (g * distance.max(0.1))).atan()
}

impl Fighter {
    /// Where a missile leaves the hand.
    pub fn muzzle(&self) -> Vec3 {
        self.eyes() - Vec3::Y * 0.1 + self.forward() * 0.4
    }

    /// Radians by which the next shot may miss.
    pub fn spread(&self) -> f32 {
        self.astray(1.0)
    }

    /// Radians by which a shot may miss.
    fn astray(&self, drawn: f32) -> f32 {
        let weapon = self.weapon();
        let skill = (self.talent.proficiency(weapon) / BEST).min(1.0);
        let calm = ASTRAY[0] + (ASTRAY[1] - ASTRAY[0]) * skill;
        let rider = if self.is_rider() {
            1.0 - 0.08 * self.talent.horse_archery
        } else {
            1.0
        };
        let moving = 1.0 + UNSTEADY * self.velocity.length() * rider.max(0.2);
        calm * moving * (1.0 + (1.0 - drawn))
    }

    fn shields(&self, from: Vec3, luck: f32) -> bool {
        if !self.has_shield() || self.aside(from).abs() > SHIELD_ANGLE {
            return false;
        }
        match self.act {
            Act::Guard(_) | Act::Parry(_) => true,
            Act::Release { .. } | Act::Ready(_) | Act::Fallen { .. } => false,
            _ => {
                let size = self.gear.shield.as_ref().map_or(0.0, |s| s.size);
                luck < size * LOWERED
            }
        }
    }
}

impl Battle {
    /// What helps or hinders someone who shoots with the weapon in the hand.
    fn aid(&self, index: usize) -> Option<Aid> {
        let fighter = &self.fighters[index];
        let shot = fighter.weapon().shot.as_ref()?;
        let mounted = fighter.is_rider();
        Some((self.rules).aid(shot, &fighter.talent, mounted, self.rain))
    }

    /// Meters per second of the missiles of the weapon in the hand.
    pub fn missile_speed(&self, index: usize) -> Option<f32> {
        let shot = self.fighters[index].weapon().shot.as_ref()?;
        Some(self.rules.missile_speed(shot, self.aid(index)?))
    }

    /// The harm of a missile as it leaves the weapon in the hand, and what
    /// strength adds to it.
    pub fn missile_harm(&self, index: usize) -> Option<(Harm, f32)> {
        let fighter = &self.fighters[index];
        let (weapon, talent) = (fighter.weapon(), &fighter.talent);
        let feed = fighter.gear.ammunition[fighter.held?].as_ref()?;
        let shot = weapon.shot?;
        let mut harm = shot.harm;
        harm.amount = (harm.amount + feed.harm) * self.aid(index)?.harm;
        // A crossbow does not care who shoots it.
        if shot.reloads {
            return Some((harm, 0.0));
        }
        harm.amount *= self.rules.skilled(talent.proficiency(weapon));
        Some((harm, talent.strength * self.rules.tuning.strength_point))
    }

    /// Lets a missile go. `drawn` is how far the bow was drawn.
    pub(super) fn shoot(&mut self, index: usize, drawn: f32) {
        let fighter = &self.fighters[index];
        let (Some(shot), Some(held)) = (fighter.weapon().shot, fighter.held) else {
            return;
        };
        let (Some((harm, strength)), Some(speed)) =
            (self.missile_harm(index), self.missile_speed(index))
        else {
            return;
        };
        let Some(feed) = fighter.gear.ammunition[held].as_ref() else {
            return;
        };
        let (item, pierces) = (feed.item, feed.pierces);
        let weapon = fighter.weapon().item;
        let astray = fighter.astray(drawn);
        let place = fighter.muzzle();
        let (yaw, pitch) = (self.within_reach(fighter, fighter.yaw), fighter.pitch);
        let (off, around) = (astray * self.random.unit().sqrt(), self.random.unit() * TAU);
        let turn = Quat::from_rotation_y(yaw + off * around.cos())
            * Quat::from_rotation_x(pitch + off * around.sin());
        // That a bow which was not drawn all the way shoots slower, and does
        // less harm for it, is an estimate.
        let starts = speed * (0.5 + 0.5 * drawn);
        self.shots += 1;
        self.volleys
            .entry(self.fighters[index].team)
            .or_default()
            .shot += 1;
        self.missiles.push(Missile {
            id: self.shots,
            shooter: index,
            item,
            weapon,
            place,
            velocity: turn * Vec3::NEG_Z * starts,
            speed,
            harm,
            strength,
            pierces,
            seconds: 0.0,
            stopped: None,
        });
        self.events.push(Event::Shot(index));
        let fighter = &mut self.fighters[index];
        fighter.loaded = !shot.reloads;
        if let Some(feed) = &mut fighter.gear.ammunition[held] {
            feed.left -= 1;
        }
    }

    /// What those of a team are about who have something to shoot with.
    pub fn archers(&self, team: i64) -> BTreeMap<Aiming, usize> {
        let mut out = BTreeMap::new();
        let shoots = |f: &&Fighter| f.gear.weapons.iter().any(|w| w.shot.is_some());
        let own = (self.fighters.iter()).filter(|f| f.team == team && f.is_up() && !f.is_horse());
        for fighter in own.filter(shoots) {
            if let Some(mind) = &fighter.mind {
                *out.entry(mind.aiming(self, fighter)).or_default() += 1;
            }
        }
        out
    }

    /// Whether a friend is where a missile would fly. The farther away, the
    /// more room it needs, as it may go astray.
    pub(super) fn endangers(
        &self,
        me: &Fighter,
        from: Vec3,
        at: Vec3,
        pitch: f32,
        speed: f32,
    ) -> bool {
        /// Meters between looks along the way.
        const STEP: f32 = 4.0;
        const RUN: f32 = 5.0;
        /// Half of the width of a man, and of a rider.
        const WIDTH: [f32; 2] = [0.4, 0.7];
        let way = (at - from).with_y(0.0);
        let distance = way.length();
        // Where it will fly, which for a rider may be aside of the enemy.
        let yaw = self.within_reach(me, (-way.x).atan2(-way.z));
        let line = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
        let speed = speed * (-self.rules.friction * distance / 2.0).exp();
        let fall = GRAVITY / (2.0 * (speed * pitch.cos()).powi(2));
        let astray = me.spread() * 0.7;
        let steps = (distance / STEP).ceil() as usize;
        (0..steps).any(|step| {
            let middle = (step as f32 + 0.5) * STEP;
            // Some room for those who run into the way.
            let room = WIDTH[1] + astray * middle + RUN * middle / speed;
            self.near(from + line * middle, STEP / 2.0 + room)
                .filter(|(i, f)| !std::ptr::eq(*f, me) && Some(*i) != me.partner)
                .filter(|(_, f)| !self.are_enemies(f.team, me.team))
                .any(|(_, f)| {
                    // Where they will be when the missile comes by.
                    let later = (f.feet - from).dot(line).max(0.0) / speed;
                    let to = f.feet + f.velocity * later - from;
                    let along = to.dot(line);
                    // Those far behind the enemy are safe. The nearest may be
                    // beside the hand that shoots.
                    if !(-0.2..distance + 2.0).contains(&along) {
                        return false;
                    }
                    let mounted = f.is_rider() || f.is_horse();
                    let room = astray * along;
                    let aside = (to.with_y(0.0) - line * along).length();
                    let height = along * pitch.tan() - fall * along * along - to.y;
                    let tall = f.eyes().y - f.feet.y + 0.2;
                    aside < WIDTH[usize::from(mounted)] + room
                        && (-room..tall + room).contains(&height)
                })
        })
    }

    pub(super) fn fly(&mut self, seconds: f32, scenery: &impl Scenery) {
        // Those that hit something in the last step have been shown by now.
        self.missiles.retain(|m| m.stopped.is_none());
        let mut missiles = std::mem::take(&mut self.missiles);
        for missile in &mut missiles {
            self.advance(missile, seconds, scenery);
        }
        self.missiles = missiles;
    }

    /// A missile has come to rest, or to someone.
    fn arrived(&mut self, missile: &Missile, victim: Option<usize>, stopped: bool) {
        self.events.push(Event::Arrived {
            shooter: missile.shooter,
            item: missile.item,
            victim,
            stopped,
            place: missile.place,
        });
    }

    fn advance(&mut self, missile: &mut Missile, seconds: f32, scenery: &impl Scenery) {
        missile.seconds += seconds;
        let speed = missile.velocity.length();
        missile.velocity -= missile.velocity * (self.rules.friction * speed * seconds).min(1.0);
        missile.velocity.y -= GRAVITY * seconds;
        let from = missile.place;
        let to = from + missile.velocity * seconds;
        let length = from.distance(to);
        let wall = scenery.obstacle(from, to).map(|d| d / length.max(1e-6));
        let horse = self.fighters[missile.shooter].partner;
        let hit = (self.near((from + to) / 2.0, length / 2.0 + BULK))
            .filter(|(i, _)| *i != missile.shooter && Some(*i) != horse)
            .filter_map(|(i, f)| {
                let (part, along) = f.touched([from, to], 0.02)?;
                Some((i, part, along))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let nearer = |along: f32| wall.is_none_or(|w| along < w);
        if let Some((victim, part, along)) = hit.filter(|h| nearer(h.2)) {
            missile.place = from.lerp(to, along);
            missile.stopped = Some(Some(victim));
            let (team, other) = (
                self.fighters[missile.shooter].team,
                self.fighters[victim].team,
            );
            let hits = self.are_enemies(team, other);
            let volleys = self.volleys.entry(team).or_default();
            if hits {
                volleys.enemies += 1;
            } else {
                volleys.friends += 1;
            }
            let mut harm = missile.harm;
            harm.amount *= self.rules.slowed(missile.velocity.length(), missile.speed);
            harm.amount = (harm.amount + missile.strength).min(LIMIT);
            let behind = from - missile.velocity;
            let luck = self.random.unit();
            if self.fighters[victim].shields(behind, luck) {
                let shield = self.fighters[victim].gear.shield.as_ref();
                let resistance = shield.map_or(0.0, |s| s.resistance);
                let [offset, factor] = self.rules.penetration;
                self.batter(victim, harm.amount, missile.shooter, Some(missile.item));
                self.events.push(Event::Blocked {
                    attacker: missile.shooter,
                    victim,
                    shield: true,
                });
                if !missile.pierces || harm.amount <= offset + factor * resistance {
                    self.arrived(missile, Some(victim), true);
                    return;
                }
                harm.amount *= self.rules.tuning.behind_shield;
            }
            self.arrived(missile, Some(victim), false);
            let blow = Blow {
                attacker: missile.shooter,
                victim,
                part,
                harm,
                from: behind,
                place: missile.place,
                missile: true,
                flew: missile.item,
                knocks_down: false,
                by: missile.shooter,
                weapon: missile.weapon,
                bone: None,
            };
            self.wound(blow, scenery);
        } else if let Some(wall) = wall {
            missile.place = from.lerp(to, wall);
            missile.stopped = Some(None);
            self.arrived(missile, None, false);
            if scenery.has_targets()
                && let Some(prop) = scenery.target(from, to)
            {
                let harm = missile.harm.amount
                    * self.rules.slowed(missile.velocity.length(), missile.speed);
                let damage = (harm + missile.strength).min(LIMIT);
                self.events.push(Event::PropHit {
                    attacker: missile.shooter,
                    prop,
                    damage: damage * self.against_buildings(missile.shooter),
                    place: missile.place,
                    missile: true,
                });
            }
            self.events.push(Event::Landed {
                shooter: missile.shooter,
                item: missile.item,
                place: missile.place,
            });
        } else {
            missile.place = to;
            if missile.seconds > FLIGHT {
                missile.stopped = Some(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aiming_allows_for_the_fall() {
        for (distance, height) in [(20.0, 0.0), (60.0, 0.0), (40.0, 8.0)] {
            let (speed, friction) = (55.0, 0.002);
            let angle = elevation(distance, height, speed, friction);
            let mut velocity = Vec3::new(angle.cos(), angle.sin(), 0.0) * speed;
            let mut place = Vec3::ZERO;
            while place.x < distance {
                velocity -= velocity * friction * velocity.length() * 0.001;
                velocity.y -= GRAVITY * 0.001;
                place += velocity * 0.001;
            }
            assert!((place.y - height).abs() < 0.35, "{distance}: {}", place.y);
        }
    }
}

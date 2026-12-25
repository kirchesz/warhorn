//! Getting on a free horse and off it, during a battle as anywhere else.

use bevy::math::{Quat, Vec3};

use super::{Act, Battle, Event, Fighter};
use warhorn_world::agents::riding;

/// Seconds from the order to mount until someone sits: that long the original
/// took until it ran the triggers of −55.
pub const MOUNTING: f32 = 1.8;
/// Seconds to get off a horse. The original took 1.4 to 1.8.
pub const DISMOUNTING: f32 = 1.6;
/// How near the middle of a horse one stands to get on it. An estimate.
pub const MOUNT_REACH: f32 = 1.6;
/// Meters per second below which a horse stands still enough to get on or off.
/// An estimate.
pub const STANDS: f32 = 1.5;
/// How far computer fighters who were told to mount look for a horse, and how
/// near an enemy makes them fight first. Estimates.
pub(super) const SEEKS: f32 = 40.0;
pub(super) const FIGHTS_FIRST: f32 = 3.0;

/// What someone wants to do about horses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saddle {
    /// Get on this one.
    On(usize),
    /// Get off the own one.
    Off,
}

impl Battle {
    /// Whether someone on foot could get on a horse if it stood next to them:
    /// it has no rider, nobody else is getting on it, and they ride well enough
    /// for it.
    pub fn can_ride(&self, index: usize, horse: usize) -> bool {
        let (Some(rider), Some(animal)) = (self.fighters.get(index), self.fighters.get(horse))
        else {
            return false;
        };
        let taken = animal.taken.is_some_and(|by| {
            by != index
                && self.fighters[by].is_up()
                && self.fighters[by].act == Act::Mounting(horse)
        });
        rider.is_up()
            && !rider.is_horse()
            && !rider.is_rider()
            && animal.is_up()
            && animal.partner.is_none()
            && animal.act != Act::Rear
            && !taken
            && (animal.steed.as_ref()).is_some_and(|s| rider.talent.riding >= s.difficulty)
    }

    /// The horse that someone could get on now: the nearest one within reach
    /// that stands still.
    pub fn horse_in_reach(&self, index: usize) -> Option<usize> {
        let me = self.fighters.get(index)?;
        let horses = (self.fighters.iter().enumerate())
            .filter(|(_, f)| f.is_horse() && f.velocity.length() < STANDS)
            .map(|(i, f)| (i, (f.feet - me.feet).with_y(0.0).length()))
            .filter(|(i, far)| *far <= MOUNT_REACH && self.can_ride(index, *i));
        horses.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    /// Whether someone could get off their horse now.
    pub fn can_dismount(&self, index: usize) -> bool {
        let Some(me) = self.fighters.get(index).filter(|f| f.is_up()) else {
            return false;
        };
        let horse = me.partner.filter(|_| me.is_rider());
        horse.is_some_and(|h| self.fighters[h].velocity.length() < STANDS)
    }

    /// What the group of someone was told about horses.
    pub(super) fn riding(&self, fighter: &Fighter) -> i64 {
        let team = self.orders.get(fighter.team as usize);
        let orders = team.and_then(|t| t.get(fighter.division as usize));
        orders.map_or(riding::FREE, |o| o.riding)
    }

    /// Does what someone wants about horses, once.
    pub(super) fn take_to_the_saddle(&mut self, index: usize) {
        if let Some(wanted) = self.fighters[index].wish.saddle.take() {
            self.saddle(index, wanted);
        }
    }

    /// Begins to get on or off a horse, if someone can now. Returns whether
    /// they do.
    pub fn saddle(&mut self, index: usize, wanted: Saddle) -> bool {
        let fighter = &self.fighters[index];
        if !fighter.is_up() || !matches!(fighter.act, Act::Free | Act::Guard(_) | Act::Reload) {
            return false;
        }
        match wanted {
            Saddle::On(horse) => {
                let near = |f: &Fighter| {
                    let far = (f.feet - self.fighters[index].feet).with_y(0.0).length();
                    far <= MOUNT_REACH && f.velocity.length() < STANDS
                };
                if !self.can_ride(index, horse) || !near(&self.fighters[horse]) {
                    return false;
                }
                self.fighters[horse].taken = Some(index);
                self.fighters[index].start(Act::Mounting(horse));
            }
            Saddle::Off => {
                if !self.can_dismount(index) {
                    return false;
                }
                self.fighters[index].start(Act::Dismounting);
            }
        }
        true
    }

    /// Puts someone on a horse.
    pub(super) fn mount(&mut self, index: usize, horse: usize) {
        let rider = &mut self.fighters[index];
        rider.partner = Some(horse);
        rider.start(Act::Free);
        let team = rider.team;
        let animal = &mut self.fighters[horse];
        (animal.partner, animal.team, animal.taken) = (Some(index), team, None);
        animal.lost_rider = false;
        let (feet, velocity, yaw) = (animal.feet, animal.velocity, animal.yaw);
        let rider = &mut self.fighters[index];
        (rider.feet, rider.velocity, rider.yaw) = (feet, velocity, yaw);
        self.events.push(Event::Mounted {
            rider: index,
            horse,
        });
    }

    /// Takes someone off their horse, to its left side.
    pub(super) fn dismount(&mut self, index: usize) {
        /// How far from the middle of the horse they land.
        const ASIDE: f32 = 0.9;
        let rider = &mut self.fighters[index];
        rider.start(Act::Free);
        let Some(horse) = rider.partner.take() else {
            return;
        };
        let animal = &mut self.fighters[horse];
        (animal.partner, animal.lost_rider) = (None, false);
        let left = Quat::from_rotation_y(animal.yaw) * Vec3::NEG_X;
        let feet = animal.feet + left * ASIDE;
        let rider = &mut self.fighters[index];
        (rider.feet, rider.velocity) = (feet, Vec3::ZERO);
        self.events.push(Event::Dismounted {
            rider: index,
            horse,
        });
    }
}

//! How far riders turn from their horses, see "How far riders turn" in
//! `docs/specs/animations.md`. Where someone on horseback looks and where their
//! weapon points are two things.

use super::{Act, Battle, Fighter, Way};
use crate::walker::angle_between;

/// Degrees to the left and to the right of the horse.
const THRUST: [f32; 2] = [138.0, 86.0];
/// Swings, blows from above and every block, with a weapon or a shield.
const SWING: [f32; 2] = [115.0, 115.0];
const COUCHED: [f32; 2] = [43.0, 37.0];
/// The part of the turn that the chest makes with blows, blocks and lances.
/// With shots it makes all of it.
const CHEST: f32 = 2.0 / 3.0;

/// How a rider turns for what they do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// Radians to the left and to the right of the horse.
    pub arc: [f32; 2],
    /// The share of the turn that the chest makes.
    pub chest: f32,
    /// The share that the arms add to it: the rest with thrusts, swings from
    /// the sides and lances, and nothing with blows from above and with
    /// blocks, so that there the weapon turns only as far as the chest.
    pub arms: f32,
}

impl Turn {
    fn melee(degrees: [f32; 2], arms: bool) -> Self {
        Self {
            arc: degrees.map(f32::to_radians),
            chest: CHEST,
            arms: if arms { 1.0 - CHEST } else { 0.0 },
        }
    }

    fn shot(arc: [f32; 2]) -> Self {
        Self {
            arc,
            chest: 1.0,
            arms: 0.0,
        }
    }

    /// How far from the horse the weapon points of one who looks `turned`
    /// from it.
    pub fn weapon(&self, turned: f32) -> f32 {
        self.limit(turned) * (self.chest + self.arms)
    }

    /// Whether a rider turns this far without being held back. `turned` is
    /// from the horse, to the left.
    pub fn reaches(&self, turned: f32) -> bool {
        let [left, right] = self.arc;
        (-right..=left).contains(&turned)
    }

    /// `turned`, or the limit that is nearer to it.
    pub fn limit(&self, turned: f32) -> f32 {
        let [left, right] = self.arc;
        if self.reaches(turned) {
            turned
        } else if angle_between(left, turned).abs() < angle_between(-right, turned).abs() {
            left
        } else {
            -right
        }
    }

    pub fn blow(way: Way) -> Self {
        match way {
            Way::Thrust => Self::melee(THRUST, true),
            Way::Over => Self::melee(SWING, false),
            Way::Left | Way::Right => Self::melee(SWING, true),
        }
    }

    pub fn block() -> Self {
        Self::melee(SWING, false)
    }

    pub fn couched() -> Self {
        Self::melee(COUCHED, true)
    }
}

impl Fighter {
    /// How a rider turns for what they do now. None for those on foot, and for
    /// a rider who only looks around: in the original the chest of such a one
    /// did not follow.
    pub fn turn(&self) -> Option<Turn> {
        if !self.is_rider() {
            return None;
        }
        let way = match self.act {
            Act::Guard(_) | Act::Parry(_) => return Some(Turn::block()),
            Act::Ready(way) | Act::Release { way, .. } | Act::Stopped { way, .. } => way,
            Act::Free if self.is_couched() => return Some(Turn::couched()),
            _ => return None,
        };
        if self.weapon().shot.is_some() {
            return self.weapon().mounted_arc().map(Turn::shot);
        }
        Some(Turn::blow(way))
    }
}

impl Battle {
    /// Where the horse of a rider faces.
    pub fn horse_yaw(&self, rider: &Fighter) -> Option<f32> {
        let horse = rider.partner.filter(|_| rider.is_rider())?;
        Some(self.fighters[horse].yaw)
    }

    /// Where a weapon or a shield points if its owner looks towards `yaw`. A
    /// rider cannot turn farther from the horse than the limit: nothing is
    /// refused, it stays at the limit that is nearer.
    fn limited(&self, fighter: &Fighter, turn: Turn, yaw: f32) -> f32 {
        let Some(faces) = self.horse_yaw(fighter) else {
            return yaw;
        };
        faces + turn.weapon(angle_between(faces, yaw))
    }

    /// Where the weapon of someone points with what they do now.
    pub fn facing(&self, fighter: &Fighter) -> f32 {
        match fighter.turn() {
            Some(turn) => self.limited(fighter, turn, fighter.yaw),
            None => fighter.yaw,
        }
    }

    /// The direction that a missile takes if its shooter looks towards `yaw`.
    pub fn within_reach(&self, shooter: &Fighter, yaw: f32) -> f32 {
        let Some(arc) = shooter.weapon().mounted_arc() else {
            return yaw;
        };
        self.limited(shooter, Turn::shot(arc), yaw)
    }
}

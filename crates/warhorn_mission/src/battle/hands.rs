//! What leaves the hands and comes into them, the second form of a weapon, and
//! kicks. Where a number was measured in the original, its constant says so
//! (`docs/specs/combat.md`, sections 3 and 7.1); the others are estimates.

use bevy::math::Vec3;

use super::gear::{Gear, Shield};
use super::moves::Style;
use super::rules::{DamageKind, Harm, Part};
use super::{Act, Battle, Fighter, Scenery, blows::Blow};
use crate::walker::angle_between;

/// Seconds after the start of a kick at which it reaches, and until which it
/// still meets someone who comes near. Measured: 0.35, and once 0.45.
pub const KICK_LANDS: f32 = 0.35;
pub(super) const KICK_LINGERS: f32 = 0.45;
/// Seconds of a kick where the module has no `kick_right_leg`; that of Native
/// takes 0.7, as measured.
pub(super) const KICK: f32 = 0.7;
/// Meters between the places of kicker and victim up to which a kick reaches.
/// Measured: 1 m, none at 1.04.
pub const KICK_REACH: f32 = 1.0;
/// Degrees to the left and to the right of where the kicker looks. Measured: it
/// met 15 to the left and 30 to the right, not 30 to the left and not 45 or
/// more to either side. Where it ends in between is not known.
const KICK_LEFT: f32 = 15.0;
const KICK_RIGHT: f32 = 30.0;
/// Before armor, measured: this much and this part of the strength. Nothing
/// else counts. That it is blunt is an estimate, of the three kinds the one
/// that leaves about as much behind armor as was measured.
const KICK_HARM: f32 = 3.0;
const KICK_STRENGTH: f32 = 1.0 / 3.0;
/// Seconds for which whoever is met reels (measured), and those of the first of
/// them in which they are pushed away, at so many meters per second. Measured:
/// 1.5 to 2 m in 0.7 s.
pub const REELS: f32 = 0.85;
pub(super) const SHOVED: f32 = 0.7;
const PUSH: f32 = 2.5;
/// A guard that is asked for before this part of a blow has passed breaks it
/// off. Measured: between 0.25 and 0.3 s of a blow of 0.6 s; that it is half of
/// the blow at other speeds too is a hypothesis.
pub const BREAKS_OFF: f32 = 0.5;
/// Seconds by which the guard of an unbalanced weapon comes late. Measured.
pub const UNBALANCED_GUARD: f32 = 0.067;

/// Something that has left a hand: the item and what is left of it, arrows or
/// hit points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dropped {
    pub item: i64,
    pub left: Option<i64>,
}

fn dropped(shield: Shield) -> Dropped {
    Dropped {
        item: shield.item,
        left: Some(shield.hit_points.ceil() as i64),
    }
}

impl Fighter {
    /// Whether the weapon in the hand is one that can be let go.
    pub fn holds_weapon(&self) -> bool {
        self.held.is_some_and(|h| h < self.gear.weapons.len())
    }

    /// Whether the hand holds javelins, in either form. They could not be
    /// dropped in the original.
    pub fn holds_javelins(&self) -> bool {
        let thrown = self.holds_weapon().then(|| self.weapon().form(false));
        thrown
            .flatten()
            .is_some_and(|w| w.shooting == Style::Javelin && w.shot.is_some_and(|shot| shot.thrown))
    }

    /// Lets the weapon in the hand fall, and with a bow or a crossbow its
    /// arrows. Nothing is drawn in its place.
    pub fn drop_weapon(&mut self) -> Vec<Dropped> {
        let Some(held) = self.held else {
            return Vec::new();
        };
        let Some((weapon, feeds)) = self.gear.remove(held) else {
            return Vec::new();
        };
        let flies = weapon.form(false).and_then(|w| w.shot);
        let thrown = flies.is_some_and(|s| s.thrown);
        let mut out = Vec::new();
        if thrown {
            // Of thrown weapons what is left goes, as one thing.
            let left = feeds.iter().map(|f| f.left).sum::<i64>();
            if left > 0 {
                out.push(Dropped {
                    item: weapon.base_item(),
                    left: Some(left),
                });
            }
        } else {
            out.push(Dropped {
                item: weapon.base_item(),
                left: None,
            });
            out.extend(feeds.iter().filter(|f| f.left > 0).map(|f| Dropped {
                item: f.item,
                left: Some(f.left),
            }));
        }
        self.empty_hand();
        if self.is_up() {
            self.start(Act::Free);
        }
        out
    }

    /// What was in the hand is gone; a shield stays on the arm.
    pub(super) fn empty_hand(&mut self) {
        (self.held, self.bare, self.loaded) = (None, true, true);
    }

    /// Lets the shield on the arm fall. Another one that is carried takes its
    /// place.
    pub fn drop_shield(&mut self) -> Option<Dropped> {
        let shield = self.gear.remove_shield()?;
        if self.is_up() && matches!(self.act, Act::Guard(_) | Act::Parry(_)) {
            self.start(Act::Free);
        }
        Some(dropped(shield))
    }

    /// What the dead and the stunned let go of: what they have in their hands,
    /// with a bow its arrows. A shield on the back stays there, and so do
    /// other weapons and shields.
    pub fn disarm(&mut self) -> Vec<Dropped> {
        let shield = self.shield_on_arm().then(|| self.gear.take_off_shield());
        let mut out = self.drop_weapon();
        out.extend(shield.flatten().map(dropped));
        out
    }

    /// Takes over something that has been taken from the ground. A weapon is in
    /// the hand at once.
    pub fn take(&mut self, gear: Gear, left: Option<i64>) {
        let weapon = !gear.weapons.is_empty();
        let first = self.gear.weapons.len();
        self.gear.absorb(gear, left);
        if weapon {
            self.loaded = true;
            self.held = Some(first);
            self.start(Act::Free);
        }
    }

    /// Turns a weapon into its other form. Without a javelin left there is
    /// nothing to hold. Returns whether it did.
    pub fn switch_form(&mut self, weapon: usize) -> bool {
        let empty = !self.has_ammunition(weapon);
        let Some(current) = self.gear.weapons.get_mut(weapon) else {
            return false;
        };
        let to_melee = current.shot.is_some_and(|s| s.thrown);
        if current.other.is_none() || to_melee && empty {
            return false;
        }
        let Some(mut other) = current.other.take() else {
            return false;
        };
        std::mem::swap(current, &mut other);
        current.other = Some(other);
        self.loaded = true;
        true
    }

    /// Takes the other form of the weapon in the hand, which is drawn like
    /// another weapon. Returns whether they do.
    pub fn turn_weapon(&mut self) -> bool {
        let free = matches!(self.act, Act::Free | Act::Guard(_) | Act::Reload);
        let Some(held) = self.held.filter(|_| free && self.is_up()) else {
            return false;
        };
        let turned = self.switch_form(held);
        if turned {
            self.start(Act::Draw(held));
        }
        turned
    }

    /// Kicks if they may now. Returns whether they do.
    pub fn start_kick(&mut self) -> bool {
        let kicks = self.is_up() && self.can_kick();
        if kicks {
            self.start(Act::Kick { landed: false });
        }
        kicks
    }

    /// Whether they may kick now.
    pub(super) fn can_kick(&self) -> bool {
        let free = matches!(self.act, Act::Free | Act::Guard(_) | Act::Parry(_));
        self.kick_allowed && free && !self.is_horse() && !self.is_rider() && !self.airborne
    }
}

impl Battle {
    /// A kick reaches everyone who stands before the kicker, through every
    /// guard. Returns whether it met anyone. Whether the original's meets
    /// friends and horses is not known.
    pub(super) fn kick(&mut self, index: usize, scenery: &impl Scenery) -> bool {
        /// What rounding may add to a distance and to an angle.
        const SLACK: [f32; 2] = [0.005, 0.5];
        let kicker = &self.fighters[index];
        let (feet, yaw, forward) = (kicker.feet, kicker.yaw, kicker.forward());
        let amount = KICK_HARM + kicker.talent.strength * KICK_STRENGTH;
        let victims: Vec<usize> = (self.near(feet, KICK_REACH + 0.5))
            .filter(|(i, f)| *i != index && !f.is_rider())
            .filter(|(_, f)| {
                let way = (f.feet - feet).with_y(0.0);
                // Positive to the left.
                let aside = angle_between(yaw, (-way.x).atan2(-way.z)).to_degrees();
                let sides = -KICK_RIGHT - SLACK[1]..=KICK_LEFT + SLACK[1];
                way.length() <= KICK_REACH + SLACK[0]
                    && sides.contains(&aside)
                    && (f.feet.y - feet.y).abs() < 1.0
            })
            .map(|(i, _)| i)
            .collect();
        let mut met = false;
        for victim in victims {
            // Nobody kicks through a wall.
            let (from, to) = (self.fighters[index].chest(), self.fighters[victim].chest());
            if scenery.obstacle(from, to).is_some() {
                continue;
            }
            met = true;
            let other = &self.fighters[victim];
            let horse = other.is_horse();
            let part = if horse { Part::Legs } else { Part::Body };
            let blow = Blow {
                attacker: index,
                victim,
                part,
                harm: Harm {
                    amount,
                    kind: DamageKind::Blunt,
                    penetrates: false,
                },
                from: feet,
                place: other.part(part),
                missile: false,
                flew: -1,
                knocks_down: false,
                by: index,
                weapon: -1,
                // People are hit at the hips.
                bone: (!horse).then_some(0),
            };
            self.wound(blow, scenery);
            let other = &mut self.fighters[victim];
            if !other.is_up() {
                continue;
            }
            if other.is_horse() {
                other.jolt = Some(Vec3::ZERO);
            } else if !matches!(other.act, Act::Fallen { .. }) {
                // Also without damage, and whatever they were about to do.
                let away = (other.feet - feet).with_y(0.0).normalize_or(forward) * PUSH;
                other.start(Act::Reels);
                (other.shoved, other.jolt) = (away, Some(away));
            }
        }
        met
    }
}

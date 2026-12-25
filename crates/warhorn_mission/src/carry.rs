//! Where people carry the arms that are not in their hands. The items say
//! which way; where each way is was found in the original, see "Where
//! sheathed items sit" in `docs/specs/items.md`. Four ways were not tried
//! there: the pistol, the quiver that stands upright at the right, the buckler
//! and the revolver.

use std::f32::consts::PI;

use bevy::math::{Mat4, Vec3};
use warhorn_formats::text::Item;

/// The way to carry an item is in these bits of its capabilities.
const SHIFT: u32 = 28;
const MASK: i64 = 0x7f;

const ABDOMEN: &str = "abdomen";
const THORAX: &str = "thorax";
const THIGH: &str = "thigh.R";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Turn {
    X(f32),
    Y(f32),
    Z(f32),
}

const fn degrees(degrees: f32) -> f32 {
    degrees * PI / 180.0
}

/// A row of the table: the bone, the way from it in its axes, the turns, each
/// round the axis of the item as it lies by then, and how far the item then
/// moves along itself: so many times its length, and so many meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hook {
    pub bone: &'static str,
    offset: [f32; 3],
    /// Those that a row does not need turn by nothing.
    turns: [Turn; 4],
    shift: [f32; 2],
}

fn hang(bone: &'static str, offset: [f32; 3], turns: &[Turn]) -> Hook {
    let mut all = [Turn::X(0.0); 4];
    all[..turns.len()].copy_from_slice(turns);
    Hook {
        bone,
        offset,
        turns: all,
        shift: [0.0, 0.0],
    }
}

/// Where an item hangs. Some are not seen until they are in use.
pub(crate) fn hook(item: &Item) -> Option<Hook> {
    way((item.capabilities >> SHIFT) & MASK)
}

fn way(number: i64) -> Option<Hook> {
    use Turn::{X, Y, Z};
    /// The two shields and the two daggers have theirs close together.
    const HILT_UP: &[Turn] = &[Y(degrees(82.8)), Z(1.0), Y(3.34)];
    const ON_THE_BACK: &[Turn] = &[Z(degrees(32.4)), Y(PI)];
    let shifted = |hook: Hook, length: f32, meters: f32| Hook {
        shift: [length, meters],
        ..hook
    };
    let spear = hang(THORAX, [-0.19, 0.29, -0.17], &[Z(degrees(32.4))]);
    Some(match number {
        // Swords at the left hip. 0x21 and 0x22 are the katana and the
        // wakizashi.
        0x01 => hang(
            ABDOMEN,
            [0.24, 0.10, 0.10],
            &[Y(degrees(88.2)), Z(-2.2), X(0.12), Y(-0.2)],
        ),
        // Axes and maces.
        0x02 => shifted(hang(ABDOMEN, [0.21, 0.12, 0.14], HILT_UP), -1.0, 0.3),
        0x0c => shifted(hang(ABDOMEN, [0.21, 0.12, 0.14], HILT_UP), -1.0, 0.1),
        // Daggers before the belly, left and right, and the pistol.
        0x03 => hang(
            ABDOMEN,
            [0.04, 0.25, 0.15],
            &[Y(degrees(9.0)), Z(-2.5), Y(-0.05)],
        ),
        0x04 => hang(
            ABDOMEN,
            [-0.04, 0.25, 0.15],
            &[Y(degrees(-189.0)), Z(-2.5), Y(0.05)],
        ),
        0x0a => hang(
            ABDOMEN,
            [-0.07, 0.25, 0.15],
            &[Y(degrees(9.0)), Z(-1.5), Y(-0.05)],
        ),
        // Quivers and the bags of bolts.
        0x05 => hang(
            ABDOMEN,
            [-0.21, 0.15, 0.0],
            &[Y(degrees(82.8)), Z(-2.5), Y(-0.2)],
        ),
        0x06 => hang(
            ABDOMEN,
            [-0.05, 0.03, -0.19],
            &[Y(degrees(9.0)), Z(1.1), Y(PI)],
        ),
        0x07 => hang(
            ABDOMEN,
            [-0.23, 0.05, 0.0],
            &[Y(degrees(82.8)), Z(0.5), Y(-0.05), X(0.2)],
        ),
        0x08 => hang(THORAX, [-0.05, 0.02, -0.17], &[Z(degrees(21.6))]),
        // The revolver and the bow in its case.
        0x09 => hang(
            THIGH,
            [-0.10, 0.0, 0.05],
            &[Y(degrees(-90.0)), Z(degrees(54.0)), Y(-0.1)],
        ),
        0x0b => hang(
            ABDOMEN,
            [0.25, 0.03, -0.10],
            &[Y(degrees(-252.0)), X(-0.25), Z(degrees(-48.6))],
        ),
        // On the back.
        0x10 => shifted(hang(THORAX, [-0.19, 0.29, -0.17], ON_THE_BACK), -1.0, 0.3),
        0x11 => hang(THORAX, [-0.19, 0.29, -0.17], &[Z(degrees(-147.6))]),
        0x12 => hang(
            THORAX,
            [-0.19, 0.04, -0.18],
            &[Y(degrees(189.0)), Z(degrees(63.0))],
        ),
        0x13 => hang(
            THORAX,
            [-0.22, -0.06, -0.20],
            &[Y(degrees(-179.82)), Z(degrees(63.0))],
        ),
        0x14 => hang(ABDOMEN, [0.18, -0.10, -0.10], &[Y(degrees(126.0))]),
        0x15 => shifted(
            hang(
                THORAX,
                [0.19, 0.34, -0.155],
                &[Z(degrees(-32.4)), Y(degrees(81.0)), Z(0.1)],
            ),
            -1.0,
            -0.5,
        ),
        0x16 => hang(
            THORAX,
            [-0.05, 0.0, -0.19],
            &[Z(degrees(-32.4)), Y(degrees(-90.0))],
        ),
        0x17 => shifted(spear, 0.0, -0.67),
        0x18 => hang(
            THORAX,
            [-0.06, 0.18, -0.20],
            &[Y(degrees(-189.0)), Z(degrees(90.0))],
        ),
        0x21 => hang(
            ABDOMEN,
            [0.23, 0.15, 0.23],
            &[Y(degrees(-82.8)), Z(1.5), Y(-0.2)],
        ),
        0x22 => hang(
            ABDOMEN,
            [0.05, 0.19, 0.24],
            &[Y(degrees(-126.0)), Z(1.8), Y(-0.2)],
        ),
        _ => return None,
    })
}

impl Hook {
    /// From the axes of the mesh to those of the bone, for an item as long as
    /// this many meters.
    pub fn place(&self, length: f32) -> Mat4 {
        let mut place = Mat4::from_translation(Vec3::from(self.offset));
        for turn in &self.turns {
            place *= match *turn {
                Turn::X(angle) => Mat4::from_rotation_x(angle),
                Turn::Y(angle) => Mat4::from_rotation_y(angle),
                Turn::Z(angle) => Mat4::from_rotation_z(angle),
            };
        }
        let [times, meters] = self.shift;
        place * Mat4::from_translation(Vec3::Y * (times * length + meters))
    }
}

/// How long an item is in meters, as the table counts it.
pub(crate) fn length(item: &Item) -> f32 {
    item.stats[7] as f32 * 0.01
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_go_round_the_axes_as_they_lie_then() {
        let hook = Hook {
            bone: ABDOMEN,
            offset: [1.0, 0.0, 0.0],
            turns: [
                Turn::Z(PI / 2.0),
                Turn::X(PI / 2.0),
                Turn::Y(0.0),
                Turn::Y(0.0),
            ],
            shift: [-1.0, 0.25],
        };
        // The long axis first points to the left of the bone's y, then up, and
        // the item moves back along it.
        let place = hook.place(1.25);
        let along = place.transform_vector3(Vec3::Y);
        assert!(along.distance(Vec3::Z) < 1e-5, "{along}");
        let at = place.transform_point3(Vec3::ZERO);
        assert!(at.distance(Vec3::new(1.0, 0.0, -1.0)) < 1e-5, "{at}");
    }

    #[test]
    fn every_way_of_the_table_has_a_place() {
        let ways = (0..=0x7f).filter(|&n| way(n).is_some()).count();
        assert_eq!(ways, 23);
    }
}

//! The questions that only the original game can answer for sure.

use warhorn_formats::text::Block;
use warhorn_script::op;

use super::{NEGATED, THIS_OR_NEXT, operation};

/// The number and string register that hold the answer of a case.
pub const ANSWER: i64 = 50;

pub struct Case {
    pub name: &'static str,
    pub operations: Block,
    /// The answer of the original, where it needs no module. One is ours: a
    /// variable that was never set holds whatever the last script left there.
    #[cfg_attr(not(test), expect(dead_code))]
    pub known: Option<&'static str>,
}

pub fn reg(n: i64) -> i64 {
    1 << 56 | n
}

/// A local variable.
fn var(n: i64) -> i64 {
    17 << 56 | n
}

fn troop(n: i64) -> i64 {
    5 << 56 | n
}

type Written<'a> = &'a [(u32, &'a [i64])];

/// A case whose answer the module does not change.
fn known(name: &'static str, answer: &'static str, operations: Written) -> Case {
    Case {
        known: Some(answer),
        ..asked(name, operations)
    }
}

fn asked(name: &'static str, operations: Written) -> Case {
    Case {
        name,
        operations: (operations.iter())
            .map(|&(code, arguments)| operation(code, arguments))
            .collect(),
        known: None,
    }
}

/// Cases that might stop the original come last.
pub fn cases() -> Vec<Case> {
    let a = reg(ANSWER);
    let (x, y) = (var(0), var(1));
    let not_eq = op::eq | NEGATED;
    vec![
        known("-7 / 2", "[-3] []", &[(op::store_div, &[a, -7, 2])]),
        known("-7 mod 2", "[-1] []", &[(op::store_mod, &[a, -7, 2])]),
        known("7 mod -4", "[-999] []", &[(op::store_mod, &[a, 7, -4])]),
        known(
            "val_mod of -7 by 3",
            "[-1] []",
            &[(op::assign, &[a, -7]), (op::val_mod, &[a, 3])],
        ),
        known(
            "2^40 * 2^10",
            "[0] []",
            &[(op::store_mul, &[a, 1 << 40, 1 << 10])],
        ),
        known(
            "2^62 * 2 overflows",
            "[0] []",
            &[
                (op::store_mul, &[a, 1 << 31, 1 << 31]),
                (op::val_mul, &[a, 2]),
            ],
        ),
        known(
            "the number behind troop 12",
            "[12] []",
            &[(op::assign, &[a, troop(12)])],
        ),
        known(
            "troop 12 equals 12",
            "[1] []",
            &[(op::eq, &[troop(12), 12]), (op::assign, &[a, 1])],
        ),
        known(
            "12 clamped to 0..10",
            "[9] []",
            &[(op::assign, &[a, 12]), (op::val_clamp, &[a, 0, 10])],
        ),
        known(
            "5 clamped to 10..3",
            "[10] []",
            &[(op::assign, &[a, 5]), (op::val_clamp, &[a, 10, 3])],
        ),
        known(
            "-8 shifted right by 1",
            "[-4] []",
            &[(op::assign, &[a, -8]), (op::val_rshift, &[a, 1])],
        ),
        known(
            "variable after a loop over 0..5",
            "[4] []",
            &[
                (op::try_for_range, &[x, 0, 5]),
                (op::try_end, &[]),
                (op::assign, &[a, x]),
            ],
        ),
        known(
            "variable after a loop over 5..5",
            "[5] []",
            &[
                (op::assign, &[x, 77]),
                (op::try_for_range, &[x, 5, 5]),
                (op::try_end, &[]),
                (op::assign, &[a, x]),
            ],
        ),
        known(
            "variable after a backwards loop over 2..5",
            "[2] []",
            &[
                (op::try_for_range_backwards, &[x, 2, 5]),
                (op::try_end, &[]),
                (op::assign, &[a, x]),
            ],
        ),
        known(
            "values of a backwards loop over 2..5",
            "[432] []",
            &[
                (op::assign, &[a, 0]),
                (op::try_for_range_backwards, &[x, 2, 5]),
                (op::val_mul, &[a, 10]),
                (op::val_add, &[a, x]),
                (op::try_end, &[]),
            ],
        ),
        known(
            "values of a loop that sets its variable to 0",
            "[123] []",
            &[
                (op::assign, &[a, 0]),
                (op::assign, &[y, 4]),
                (op::try_for_range, &[x, 1, y]),
                (op::val_mul, &[a, 10]),
                (op::val_add, &[a, x]),
                (op::assign, &[x, 0]),
                // Leaves the loop if it would never end.
                (op::gt, &[a, 100_000]),
                (op::assign, &[y, 0]),
                (op::try_end, &[]),
            ],
        ),
        known(
            "passes of a loop whose upper limit drops to 0",
            "[1] []",
            &[
                (op::assign, &[a, 0]),
                (op::assign, &[y, 10]),
                (op::try_for_range, &[x, 0, y]),
                (op::val_add, &[a, 1]),
                (op::assign, &[y, 0]),
                (op::try_end, &[]),
            ],
        ),
        known(
            "passes of a backwards loop whose lower limit rises",
            "[1] []",
            &[
                (op::assign, &[a, 0]),
                (op::assign, &[y, 0]),
                (op::try_for_range_backwards, &[x, y, 10]),
                (op::val_add, &[a, 1]),
                (op::assign, &[y, 100]),
                (op::try_end, &[]),
            ],
        ),
        known(
            "a failed condition and an else in a loop",
            "[1122] []",
            &[
                (op::assign, &[a, 0]),
                (op::try_for_range, &[x, 0, 4]),
                (op::val_mul, &[a, 10]),
                (op::ge, &[x, 2]),
                (op::val_add, &[a, 2]),
                (op::else_try, &[]),
                (op::val_add, &[a, 1]),
                (op::try_end, &[]),
            ],
        ),
        known(
            "a failed condition ends the script",
            "[1] []",
            &[
                (op::assign, &[a, 1]),
                (op::eq, &[1, 2]),
                (op::assign, &[a, 2]),
            ],
        ),
        known(
            "a local variable that was never set",
            "[0] []",
            &[(op::assign, &[a, x])],
        ),
        known(
            "a script parameter that was not given",
            "[-999] []",
            &[(op::store_script_param, &[a, 3])],
        ),
        known(
            "this or next: false, true, false",
            "[1] []",
            &[
                (op::eq | THIS_OR_NEXT, &[1, 2]),
                (op::eq | THIS_OR_NEXT, &[1, 1]),
                (op::eq, &[1, 3]),
                (op::assign, &[a, 1]),
            ],
        ),
        known(
            "this or next: true, then a false one after the chain",
            "[-999] []",
            &[
                (op::eq | THIS_OR_NEXT, &[1, 1]),
                (op::eq, &[1, 3]),
                (not_eq, &[1, 1]),
                (op::assign, &[a, 1]),
            ],
        ),
        known(
            "a random number from 5..5",
            "[5] []",
            &[(op::store_random_in_range, &[a, 5, 5])],
        ),
        known(
            "square root of 2.00",
            "[141] []",
            &[
                (op::set_fixed_point_multiplier, &[100]),
                (op::store_sqrt, &[a, 200]),
            ],
        ),
        known(
            "sine of 30 degrees, in thousandths",
            "[500] []",
            &[
                (op::set_fixed_point_multiplier, &[1000]),
                (op::store_sin, &[a, 30_000]),
            ],
        ),
        known(
            "1.50 to the power of 2.00",
            "[225] []",
            &[
                (op::set_fixed_point_multiplier, &[100]),
                (op::store_pow, &[a, 150, 200]),
            ],
        ),
        known(
            "x = 1.59 read in tenths",
            "[16] []",
            &[
                (op::set_fixed_point_multiplier, &[100]),
                (op::init_position, &[50]),
                (op::position_set_x, &[50, 159]),
                (op::set_fixed_point_multiplier, &[10]),
                (op::position_get_x, &[a, 50]),
            ],
        ),
        known(
            "x = -1.59 read in tenths",
            "[-16] []",
            &[
                (op::set_fixed_point_multiplier, &[100]),
                (op::init_position, &[50]),
                (op::position_set_x, &[50, -159]),
                (op::set_fixed_point_multiplier, &[10]),
                (op::position_get_x, &[a, 50]),
            ],
        ),
        known(
            "distance of 3 m and 4 m, with a multiplier of 10",
            "[500] []",
            &[
                (op::set_fixed_point_multiplier, &[10]),
                (op::init_position, &[50]),
                (op::init_position, &[51]),
                (op::position_set_x, &[50, 30]),
                (op::position_set_y, &[51, 40]),
                (op::get_distance_between_positions, &[a, 50, 51]),
            ],
        ),
        known(
            "turned by 270 degrees, read back",
            "[270] []",
            &[
                (op::set_fixed_point_multiplier, &[1]),
                (op::init_position, &[50]),
                (op::position_rotate_z, &[50, 270]),
                (op::position_get_rotation_around_z, &[a, 50]),
            ],
        ),
        known(
            "height after rotate_x by 90 and one meter ahead",
            "[100] []",
            &[
                (op::set_fixed_point_multiplier, &[100]),
                (op::init_position, &[50]),
                (op::position_rotate_x, &[50, 90]),
                (op::position_move_y, &[50, 100]),
                (op::position_get_z, &[a, 50]),
            ],
        ),
        known(
            "height after rotate_y by 90 and one meter sideways",
            "[-100] []",
            &[
                (op::set_fixed_point_multiplier, &[100]),
                (op::init_position, &[50]),
                (op::position_rotate_y, &[50, 90]),
                (op::position_move_x, &[50, 100]),
                (op::position_get_z, &[a, 50]),
            ],
        ),
        known(
            "times that shuffling 60..63 moved register 63",
            "[0] []",
            &[
                (op::assign, &[a, 0]),
                (op::try_for_range, &[x, 0, 40]),
                (op::assign, &[reg(60), 0]),
                (op::assign, &[reg(61), 1]),
                (op::assign, &[reg(62), 2]),
                (op::assign, &[reg(63), 3]),
                (op::shuffle_range, &[60, 63]),
                (not_eq, &[reg(63), 3]),
                (op::val_add, &[a, 1]),
                (op::try_end, &[]),
            ],
        ),
        known(
            "a slot that was never set",
            "[0] []",
            &[(op::team_get_slot, &[a, 1, 999])],
        ),
        asked(
            "experience for level 33",
            &[(op::get_level_boundary, &[a, 33])],
        ),
        asked(
            "experience for level 51",
            &[(op::get_level_boundary, &[a, 51])],
        ),
        asked(
            "experience for level 60",
            &[(op::get_level_boundary, &[a, 60])],
        ),
        asked(
            "inventory slots of the player",
            &[(op::troop_get_inventory_capacity, &[a, troop(0)])],
        ),
        asked("hours at the start", &[(op::store_current_hours, &[a])]),
        asked("time of day at the start", &[(op::store_time_of_day, &[a])]),
        asked(
            "name of the player",
            &[(op::str_store_troop_name, &[ANSWER, troop(0)])],
        ),
        asked("a slot of troop -1", &[(op::troop_get_slot, &[a, -1, 1])]),
        asked(
            "whether troop -1 has no 5 in a slot",
            &[
                (op::troop_slot_eq | NEGATED, &[-1, 1, 5]),
                (op::assign, &[a, 1]),
            ],
        ),
        known("7 / 0", "[40000000] []", &[(op::store_div, &[a, 7, 0])]),
        known("7 mod 0", "[-999] []", &[(op::store_mod, &[a, 7, 0])]),
        known(
            "val_div of 7 by 0",
            "[40000000] []",
            &[(op::assign, &[a, 7]), (op::val_div, &[a, 0])],
        ),
    ]
}

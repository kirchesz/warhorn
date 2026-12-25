//! Operations on numbers, strings, positions and slots.
//!
//! The answers in the edge cases are those of the original, version 1.174; see
//! `docs/measurements`.

use crate::names::op;
use crate::state::Kind;
use crate::{Call, Entry, Fault, Host, OK, Outcome, Position, done, partial};

/// Slot operations come in groups that list the kinds of records in the same
/// order.
const SLOT_GROUPS: [u32; 4] = [
    op::troop_set_slot,
    op::troop_get_slot,
    op::troop_slot_eq,
    op::troop_slot_ge,
];

pub(crate) fn find<H: Host>(opcode: u32) -> Option<Entry<H>> {
    numbers(opcode)
        .or_else(|| strings(opcode))
        .or_else(|| positions(opcode))
        .or_else(|| slots(opcode))
}

fn change(c: &mut Call, change: impl FnOnce(i64, i64) -> i64) -> Outcome {
    c.set(0, change(c.int(0)?, c.int(1)?))?;
    OK
}

fn store(c: &mut Call, combine: impl FnOnce(i64, i64) -> i64) -> Outcome {
    c.set(0, combine(c.int(1)?, c.int(2)?))?;
    OK
}

/// What the original answers to a division by zero.
const NO_QUOTIENT: i64 = 40_000_000;

fn by_zero() -> Fault {
    "division by zero".into()
}

/// Stores a quotient. Divides like C: towards zero.
fn divide(c: &mut Call, a: i64, b: i64) -> Outcome {
    let quotient = if b == 0 {
        NO_QUOTIENT
    } else {
        a.wrapping_div(b)
    };
    c.set(0, quotient)?;
    if b == 0 { Err(by_zero()) } else { OK }
}

/// Stores a remainder. If the divisor is not positive, the variable stays as it
/// was.
fn remain(c: &mut Call, a: i64, b: i64) -> Outcome {
    match b {
        0 => return Err(by_zero()),
        1.. => c.set(0, a.wrapping_rem(b))?,
        _ => {}
    }
    OK
}

/// Products have 32 bits.
fn multiply(a: i64, b: i64) -> i64 {
    i64::from(a.wrapping_mul(b) as i32)
}

/// Stores a parameter of the script. One that was not given is an error, and
/// the variable stays as it was.
fn script_parameter(c: &mut Call, index: usize) -> Outcome {
    let value = c.parameter(index);
    let missing = || Fault(format!("the script got no parameter {}", index + 1));
    c.set(0, value.ok_or_else(missing)?)?;
    OK
}

/// Stores a function of a fraction, as a fraction. The precision matters: the
/// sine of 30 degrees is exactly one half.
fn function(c: &mut Call, f: impl FnOnce(f32) -> f32) -> Outcome {
    let value = f(c.fixed(1)? as f32) * c.state.multiplier as f32;
    c.set(0, value as i64)?;
    OK
}

fn numbers<H: Host>(opcode: u32) -> Option<Entry<H>> {
    Some(match opcode {
        // A number that is left out counts as 0. This was not measured: it is
        // concluded from Diplomacy 4.litdum, whose armies could never use
        // formations if its `ge` with one argument failed.
        op::ge => done(|_, c| Ok(c.int(0)? >= c.int_or(1, 0)?)),
        op::eq => done(|_, c| Ok(c.int(0)? == c.int_or(1, 0)?)),
        op::gt => done(|_, c| Ok(c.int(0)? > c.int_or(1, 0)?)),
        op::is_between => done(|_, c| Ok((c.int(1)?..c.int(2)?).contains(&c.int(0)?))),
        op::store_script_param_1 => done(|_, c| script_parameter(c, 0)),
        op::store_script_param_2 => done(|_, c| script_parameter(c, 1)),
        op::store_script_param => done(|_, c| {
            let index = usize::try_from(c.int(1)? - 1).unwrap_or(usize::MAX);
            script_parameter(c, index)
        }),
        op::store_trigger_param_1 => done(|_, c| trigger_parameter(c, 1)),
        op::store_trigger_param_2 => done(|_, c| trigger_parameter(c, 2)),
        op::store_trigger_param_3 => done(|_, c| trigger_parameter(c, 3)),
        op::store_trigger_param => done(|_, c| {
            let number = c.int(1)?;
            trigger_parameter(c, number)
        }),
        op::set_trigger_result => done(|_, c| {
            c.state.result = Some(c.int(0)?);
            OK
        }),
        op::assign => done(|_, c| {
            c.set(0, c.int(1)?)?;
            OK
        }),
        op::val_add => done(|_, c| change(c, i64::wrapping_add)),
        op::val_sub => done(|_, c| change(c, i64::wrapping_sub)),
        op::val_mul => done(|_, c| change(c, multiply)),
        op::val_div => done(|_, c| divide(c, c.int(0)?, c.int(1)?)),
        op::val_mod => done(|_, c| remain(c, c.int(0)?, c.int(1)?)),
        op::val_min => done(|_, c| change(c, i64::min)),
        op::val_max => done(|_, c| change(c, i64::max)),
        op::val_clamp => done(|_, c| {
            // The upper limit itself is not allowed.
            let (low, high) = (c.int(1)?, c.int(2)?);
            c.set(0, c.int(0)?.min(high.wrapping_sub(1)).max(low))?;
            OK
        }),
        op::val_abs => done(|_, c| {
            c.set(0, c.int(0)?.wrapping_abs())?;
            OK
        }),
        op::val_or => done(|_, c| change(c, |a, b| a | b)),
        op::val_and => done(|_, c| change(c, |a, b| a & b)),
        op::val_lshift => done(|_, c| change(c, |a, b| a.wrapping_shl(b as u32))),
        op::val_rshift => done(|_, c| change(c, |a, b| a.wrapping_shr(b as u32))),
        op::store_or => done(|_, c| store(c, |a, b| a | b)),
        op::store_and => done(|_, c| store(c, |a, b| a & b)),
        op::store_add => done(|_, c| store(c, i64::wrapping_add)),
        op::store_sub => done(|_, c| store(c, i64::wrapping_sub)),
        op::store_mul => done(|_, c| store(c, multiply)),
        op::store_div => done(|_, c| divide(c, c.int(1)?, c.int(2)?)),
        op::store_mod => done(|_, c| remain(c, c.int(1)?, c.int(2)?)),
        op::set_fixed_point_multiplier => done(|_, c| {
            let value = c.int(0)?;
            if value == 0 {
                return Err("the fixed point multiplier cannot be zero".into());
            }
            c.state.multiplier = value;
            OK
        }),
        op::convert_to_fixed_point => done(|_, c| {
            c.set(0, c.int(0)?.wrapping_mul(c.state.multiplier))?;
            OK
        }),
        op::convert_from_fixed_point => done(|_, c| {
            c.set(0, c.int(0)?.wrapping_div(c.state.multiplier))?;
            OK
        }),
        op::store_sqrt => done(|_, c| function(c, |v| v.max(0.0).sqrt())),
        op::store_pow => done(|_, c| {
            let power = c.fixed(2)? as f32;
            function(c, |v| v.powf(power))
        }),
        op::store_sin => done(|_, c| function(c, |v| v.to_radians().sin())),
        op::store_cos => done(|_, c| function(c, |v| v.to_radians().cos())),
        op::store_tan => done(|_, c| function(c, |v| v.to_radians().tan())),
        op::store_asin => done(|_, c| function(c, |v| v.asin().to_degrees())),
        op::store_acos => done(|_, c| function(c, |v| v.acos().to_degrees())),
        op::store_atan => done(|_, c| function(c, |v| v.atan().to_degrees())),
        op::store_atan2 => done(|_, c| {
            let x = c.fixed(2)? as f32;
            function(c, |y| y.atan2(x).to_degrees())
        }),
        op::store_random => done(|_, c| {
            let value = c.state.random.range(0, c.int(1)?);
            c.set(0, value)?;
            OK
        }),
        op::store_random_in_range => done(|_, c| {
            let value = c.state.random.range(c.int(1)?, c.int(2)?);
            c.set(0, value)?;
            OK
        }),
        // Not confirmed: whether the last register takes part.
        op::shuffle_range => partial(|_, c| {
            let (first, last) = (c.register(0)?, c.register(1)?);
            for at in (first + 1..last).rev() {
                let other = c.state.random.range(first as i64, at as i64 + 1);
                c.state.registers.swap(at, other as usize);
            }
            OK
        }),
        _ => return None,
    })
}

fn trigger_parameter(c: &mut Call, number: i64) -> Outcome {
    let index = usize::try_from(number - 1).unwrap_or(usize::MAX);
    let value = c.state.trigger.get(index).copied().unwrap_or(0);
    c.set(0, value)?;
    OK
}

fn strings<H: Host>(opcode: u32) -> Option<Entry<H>> {
    Some(match opcode {
        op::str_is_empty => done(|_, c| Ok(c.state.strings[c.register(0)?].is_empty())),
        op::str_clear => done(|_, c| {
            c.set_text(0, String::new())?;
            OK
        }),
        op::str_store_string => done(|host, c| {
            // A plain number is a register: the menu of a town copies its name
            // that way. A variable holds a string of the module.
            let text = if c.is_plain(1) {
                c.text(host, 1)?
            } else {
                c.module_text(host, 1)?
            };
            c.set_text(0, text)?;
            OK
        }),
        op::str_store_string_reg => done(|_, c| {
            let text = c.state.strings[c.register(1)?].clone();
            c.set_text(0, text)?;
            OK
        }),
        op::set_result_string => done(|host, c| {
            c.state.result_text = Some(c.text(host, 0)?);
            OK
        }),
        _ => return None,
    })
}

/// Changes the position in a register.
fn edit(c: &mut Call, change: impl FnOnce(&mut Position)) -> Outcome {
    let mut position = c.position(0)?;
    change(&mut position);
    c.set_position(0, position)?;
    OK
}

/// Distances are given in centimeters, whatever the multiplier is.
fn shift(c: &mut Call, axis: usize) -> Outcome {
    let distance = c.int(1)? as f32 / 100.0;
    edit(c, |p| p.shift(axis, distance))
}

fn coordinate(c: &mut Call, axis: usize) -> Outcome {
    let value = c.position(1)?.origin[axis];
    // Coordinates are rounded, not cut off.
    c.set(0, (value * c.state.multiplier as f32).round() as i64)?;
    OK
}

fn set_coordinate(c: &mut Call, axis: usize) -> Outcome {
    let value = c.fixed(1)? as f32;
    edit(c, |p| p.origin[axis] = value)
}

fn scale(c: &mut Call, axis: usize) -> Outcome {
    let value = c.position(1)?.scale[axis];
    c.set_fixed(0, f64::from(value))?;
    OK
}

fn set_scale(c: &mut Call, axis: usize) -> Outcome {
    let value = c.fixed(1)? as f32;
    edit(c, |p| p.scale[axis] = value)
}

fn angle(c: &mut Call, axis: usize) -> Outcome {
    let mut value = c.position(1)?.angle(axis);
    // Measured only around z: a turn by 270 degrees reads 270.
    if axis == 2 {
        value = value.rem_euclid(360.0);
    }
    // In whole degrees, whatever the multiplier is, as turning takes them.
    // Measured around z, with multipliers of 1 and of 100. Around x and y it
    // is taken from the scripts of both modules, which turn a position by
    // what they read here while the multiplier is 100 or 1000.
    c.set(0, value.round() as i64)?;
    OK
}

/// Stores a distance measured in units of `1 / per_meter` meters.
fn distance(c: &mut Call, per_meter: f32, squared: bool) -> Outcome {
    let distance = c.position(1)?.distance(&c.position(2)?) * per_meter;
    let value = if squared {
        distance * distance
    } else {
        distance
    };
    c.set(0, value as i64)?;
    OK
}

fn positions<H: Host>(opcode: u32) -> Option<Entry<H>> {
    Some(match opcode {
        op::copy_position => done(|_, c| {
            c.set_position(0, c.position(1)?)?;
            OK
        }),
        op::init_position => done(|_, c| {
            c.set_position(0, Position::default())?;
            OK
        }),
        op::position_copy_rotation => done(|_, c| {
            let axes = c.position(1)?.axes;
            edit(c, |p| p.axes = axes)
        }),
        op::position_copy_origin => done(|_, c| {
            let origin = c.position(1)?.origin;
            edit(c, |p| p.origin = origin)
        }),
        op::position_move_x => done(|_, c| shift(c, 0)),
        op::position_move_y => done(|_, c| shift(c, 1)),
        op::position_move_z => done(|_, c| shift(c, 2)),
        op::position_rotate_x => done(|_, c| {
            let degrees = c.int(1)? as f32;
            edit(c, |p| p.rotate(0, degrees))
        }),
        op::position_rotate_y => done(|_, c| {
            let degrees = c.int(1)? as f32;
            edit(c, |p| p.rotate(1, degrees))
        }),
        op::position_rotate_z => done(|_, c| {
            let (degrees, upright) = (c.int(1)? as f32, c.int_or(2, 0)? != 0);
            edit(c, |p| turn(p, degrees, upright))
        }),
        op::position_rotate_x_floating => done(|_, c| {
            let degrees = c.fixed(1)? as f32;
            edit(c, |p| p.rotate(0, degrees))
        }),
        op::position_rotate_y_floating => done(|_, c| {
            let degrees = c.fixed(1)? as f32;
            edit(c, |p| p.rotate(1, degrees))
        }),
        op::position_rotate_z_floating => done(|_, c| {
            let (degrees, upright) = (c.fixed(1)? as f32, c.int_or(2, 0)? != 0);
            edit(c, |p| turn(p, degrees, upright))
        }),
        op::position_get_x => done(|_, c| coordinate(c, 0)),
        op::position_get_y => done(|_, c| coordinate(c, 1)),
        op::position_get_z => done(|_, c| coordinate(c, 2)),
        op::position_set_x => done(|_, c| set_coordinate(c, 0)),
        op::position_set_y => done(|_, c| set_coordinate(c, 1)),
        op::position_set_z => done(|_, c| set_coordinate(c, 2)),
        op::position_get_scale_x => done(|_, c| scale(c, 0)),
        op::position_get_scale_y => done(|_, c| scale(c, 1)),
        op::position_get_scale_z => done(|_, c| scale(c, 2)),
        op::position_set_scale_x => done(|_, c| set_scale(c, 0)),
        op::position_set_scale_y => done(|_, c| set_scale(c, 1)),
        op::position_set_scale_z => done(|_, c| set_scale(c, 2)),
        // Not confirmed: the signs, and whether angles around x and y go below
        // zero.
        op::position_get_rotation_around_x => partial(|_, c| angle(c, 0)),
        op::position_get_rotation_around_y => partial(|_, c| angle(c, 1)),
        op::position_get_rotation_around_z => partial(|_, c| angle(c, 2)),
        // How far the second one is turned from the first. Not confirmed: which
        // side counts as less than zero.
        op::get_angle_between_positions => partial(|_, c| {
            let turn = c.position(2)?.angle(2) - c.position(1)?.angle(2);
            let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
            c.set(0, (turn * c.state.multiplier as f32).round() as i64)?;
            OK
        }),
        op::get_distance_between_positions => done(|_, c| distance(c, 100.0, false)),
        op::get_distance_between_positions_in_meters => done(|_, c| distance(c, 1.0, false)),
        op::get_sq_distance_between_positions => done(|_, c| distance(c, 100.0, true)),
        op::get_sq_distance_between_positions_in_meters => done(|_, c| distance(c, 1.0, true)),
        op::position_is_behind_position => {
            done(|_, c| Ok(c.position(1)?.to_local(c.position(0)?).origin[1] < 0.0))
        }
        op::position_transform_position_to_parent => done(|_, c| {
            c.set_position(0, c.position(1)?.to_parent(c.position(2)?))?;
            OK
        }),
        op::position_transform_position_to_local => done(|_, c| {
            c.set_position(0, c.position(1)?.to_local(c.position(2)?))?;
            OK
        }),
        op::position_normalize_origin => done(|_, c| {
            let mut position = c.position(1)?;
            let length = position.distance(&Position::default());
            if length > 0.0 {
                position.origin = position.origin.map(|v| v / length);
            }
            c.set_position(1, position)?;
            c.set_fixed(0, f64::from(length))?;
            OK
        }),
        _ => return None,
    })
}

fn turn(position: &mut Position, degrees: f32, upright: bool) {
    if upright {
        position.rotate_upright(degrees);
    } else {
        position.rotate(2, degrees);
    }
}

macro_rules! for_each_kind {
    ($index:expr, $run:ident) => {
        match $index {
            0 => done(|h, c| $run(h, c, Kind::ALL[0])),
            1 => done(|h, c| $run(h, c, Kind::ALL[1])),
            2 => done(|h, c| $run(h, c, Kind::ALL[2])),
            3 => done(|h, c| $run(h, c, Kind::ALL[3])),
            4 => done(|h, c| $run(h, c, Kind::ALL[4])),
            5 => done(|h, c| $run(h, c, Kind::ALL[5])),
            6 => done(|h, c| $run(h, c, Kind::ALL[6])),
            7 => done(|h, c| $run(h, c, Kind::ALL[7])),
            8 => done(|h, c| $run(h, c, Kind::ALL[8])),
            9 => done(|h, c| $run(h, c, Kind::ALL[9])),
            _ => done(|h, c| $run(h, c, Kind::ALL[10])),
        }
    };
}

fn slots<H: Host>(opcode: u32) -> Option<Entry<H>> {
    let kinds = Kind::ALL.len() as u32;
    let group = (SLOT_GROUPS.iter()).position(|&g| (g..g + kinds).contains(&opcode))?;
    let index = opcode - SLOT_GROUPS[group];
    Some(match group {
        0 => for_each_kind!(index, set_slot),
        1 => for_each_kind!(index, get_slot),
        2 => for_each_kind!(index, slot_eq),
        _ => for_each_kind!(index, slot_ge),
    })
}

/// The record that an argument names.
fn record(host: &impl Host, c: &Call, index: usize, kind: Kind) -> Result<i64, Fault> {
    let id = c.int(index)?;
    if host.exists(kind, id) {
        Ok(id)
    } else {
        Err(Fault(format!("there is no {kind:?} {id}")))
    }
}

fn slot(host: &impl Host, c: &Call, first: usize, kind: Kind) -> Result<i64, Fault> {
    let id = record(host, c, first, kind)?;
    // Native leaves the slot out in several places and then uses the value as
    // that of slot 0.
    Ok(c.state.slots.get(kind, id, c.int_or(first + 1, 0)?))
}

fn set_slot<H: Host>(host: &mut H, c: &mut Call, kind: Kind) -> Outcome {
    let id = record(host, c, 0, kind)?;
    let (slot, value) = (c.int(1)?, c.int(2)?);
    c.state.slots.set(kind, id, slot, value);
    OK
}

fn get_slot<H: Host>(host: &mut H, c: &mut Call, kind: Kind) -> Outcome {
    let value = slot(host, c, 1, kind);
    c.set(0, *value.as_ref().unwrap_or(&0))?;
    value.map(|_| true)
}

fn slot_eq<H: Host>(host: &mut H, c: &mut Call, kind: Kind) -> Outcome {
    Ok(slot(host, c, 0, kind)? == c.int(2)?)
}

fn slot_ge<H: Host>(host: &mut H, c: &mut Call, kind: Kind) -> Outcome {
    Ok(slot(host, c, 0, kind)? >= c.int(2)?)
}

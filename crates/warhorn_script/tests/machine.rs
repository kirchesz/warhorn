//! Runs small scripts that show how the machine behaves.

use std::sync::Arc;

use warhorn_formats::text::{Block, FullTrigger, Operation, Script, Trigger};
use warhorn_script::{Machine, Nothing, Patience, Program, Schedule, Status, op, status};

const NOT: u32 = 0x8000_0000;
const OR: u32 = 0x4000_0000;

const fn reg(n: i64) -> i64 {
    (1 << 56) | n
}

const fn local(n: i64) -> i64 {
    (17 << 56) | n
}

const fn global(n: i64) -> i64 {
    (2 << 56) | n
}

const fn script(n: i64) -> i64 {
    (13 << 56) | n
}

fn block(operations: &[(u32, &[i64])]) -> Block {
    let operation = |&(code, arguments): &(u32, &[i64])| Operation {
        opcode: code & !(NOT | OR),
        negated: code & NOT != 0,
        this_or_next: code & OR != 0,
        arguments: arguments.to_vec(),
    };
    operations.iter().map(operation).collect()
}

fn machine(scripts: &[&[(u32, &[i64])]]) -> Machine<Nothing> {
    let scripts: Vec<Script> = (scripts.iter().enumerate())
        .map(|(i, operations)| Script {
            name: format!("script_{i}"),
            operations: block(operations),
        })
        .collect();
    let program = Program::new(&scripts, vec!["{reg1} men".into()], Vec::new(), 4);
    Machine::new(Arc::new(program), Nothing, 1)
}

/// Runs a script and returns the first registers.
fn run(operations: &[(u32, &[i64])]) -> [i64; 4] {
    let mut machine = machine(&[operations]);
    machine.call(0, &[]);
    assert!(machine.report.unknown.is_empty());
    std::array::from_fn(|i| machine.state.registers[i])
}

#[test]
fn takes_the_first_branch_whose_conditions_hold() {
    let choose = |value| {
        run(&[
            (op::assign, &[reg(0), value]),
            (op::try_begin, &[]),
            (op::eq, &[reg(0), 1]),
            (op::assign, &[reg(1), 10]),
            (op::else_try, &[]),
            (op::try_begin, &[]),
            (op::eq, &[reg(0), 9]),
            (op::try_end, &[]),
            (op::eq, &[reg(0), 2]),
            (op::assign, &[reg(1), 20]),
            (op::else_try, &[]),
            (op::assign, &[reg(1), 30]),
            (op::try_end, &[]),
            (op::val_add, &[reg(1), 1]),
        ])[1]
    };
    assert_eq!([choose(1), choose(2), choose(3)], [11, 21, 31]);
}

#[test]
fn a_loop_goes_on_after_a_failed_condition() {
    let r = run(&[
        (op::try_for_range, &[local(0), 0, 5]),
        (op::val_add, &[reg(0), 1]),
        (op::gt, &[local(0), 2]),
        (op::val_add, &[reg(1), local(0)]),
        (op::else_try, &[]),
        (op::val_add, &[reg(2), 1]),
        (op::try_end, &[]),
        (op::assign, &[reg(3), local(0)]),
    ]);
    // The variable keeps the value of the last pass.
    assert_eq!(r, [5, 3 + 4, 3, 4]);
}

#[test]
fn a_loop_ends_when_its_limit_changes() {
    let r = run(&[
        (op::assign, &[local(1), 100]),
        (op::try_for_range, &[local(0), 0, local(1)]),
        (op::val_add, &[reg(0), 1]),
        (op::eq, &[local(0), 6]),
        (op::assign, &[local(1), 0]),
        (op::try_end, &[]),
        (op::try_for_range_backwards, &[local(0), 2, 5]),
        (op::val_mul, &[reg(1), 10]),
        (op::val_add, &[reg(1), local(0)]),
        (op::try_end, &[]),
        (op::try_for_range, &[local(0), 5, 5]),
        (op::val_add, &[reg(2), 1]),
        (op::try_end, &[]),
    ]);
    assert_eq!(r, [7, 432, 0, 0]);
}

/// Diplomacy has a script that sets the variable to zero inside the loop; it
/// would never end otherwise.
#[test]
fn a_loop_does_not_care_what_happens_to_its_variable() {
    let r = run(&[
        (op::try_for_range, &[local(0), 0, 4]),
        (op::val_add, &[reg(0), local(0)]),
        (op::assign, &[local(0), 0]),
        (op::try_end, &[]),
    ]);
    assert_eq!(r[0], 1 + 2 + 3);
}

#[test]
fn this_or_next_needs_one_success() {
    let check = |value| {
        run(&[
            (op::assign, &[reg(0), value]),
            (op::eq | OR, &[reg(0), 1]),
            (op::eq | OR | NOT, &[reg(0), reg(0)]),
            (op::eq, &[reg(0), 3]),
            (op::eq | NOT, &[reg(0), 100]),
            (op::assign, &[reg(1), 1]),
        ])[1]
    };
    assert_eq!([check(1), check(2), check(3)], [1, 0, 1]);
}

#[test]
fn a_failed_condition_ends_a_script_and_fails_the_call() {
    let mut machine = machine(&[
        &[
            (op::try_begin, &[]),
            (op::call_script, &[script(1), 5]),
            (op::assign, &[reg(0), 1]),
            (op::else_try, &[]),
            (op::assign, &[reg(0), 2]),
            (op::try_end, &[]),
        ],
        &[
            (op::store_script_param_1, &[local(0)]),
            (op::store_script_param, &[reg(3), 7]),
            (op::assign, &[reg(1), local(0)]),
            (op::gt, &[local(0), 8]),
            (op::assign, &[reg(2), 1]),
        ],
    ]);
    assert!(machine.call(0, &[]));
    assert_eq!(machine.state.registers[..4], [2, 5, 0, 0]);
    assert!(!machine.call(1, &[1]));
    assert!(machine.call(1, &[9]));
}

#[test]
fn numbers_have_64_bits_but_products_only_32() {
    let r = run(&[
        (op::store_div, &[reg(0), -7, 2]),
        (op::store_mod, &[reg(1), -7, 2]),
        (op::store_mul, &[reg(2), 1 << 40, 1 << 10]),
        (op::assign, &[reg(3), 1 << 50]),
    ]);
    assert_eq!(r, [-3, -1, 0, 1 << 50]);
}

#[test]
fn faults_and_unknown_operations_are_reported() {
    let mut machine = machine(&[&[
        (op::assign, &[reg(0), 5]),
        (op::val_div, &[reg(0), 0]),
        (op::store_div, &[reg(1), 5, 0]),
        (op::troop_set_slot, &[-1, 0, 1]),
        (op::display_message, &[1]),
        (op::display_message, &[1]),
        (op::assign, &[reg(2), 1]),
        (op::map_free, &[]),
        (op::assign, &[reg(3), 1]),
    ]]);
    assert!(!machine.call(0, &[]));
    assert_eq!(machine.state.registers[..4], [40_000_000, 40_000_000, 1, 0]);
    let report = &machine.report;
    assert_eq!(report.faults.len(), 3);
    assert_eq!(report.unknown[&op::display_message].calls, 2);
    assert_eq!(report.unknown[&op::display_message].scripts["script_0"], 2);
    assert_eq!(status::<Nothing>(op::display_message), Status::Missing);
    assert_eq!(status::<Nothing>(op::try_for_range), Status::Done);
}

#[test]
fn endless_recursion_stops() {
    let mut machine = machine(&[&[(op::call_script, &[script(0)])]]);
    assert!(!machine.call(0, &[]));
    assert_eq!(machine.report.faults.len(), 1);
}

#[test]
fn text_is_filled_in_when_it_is_stored() {
    let mut machine = machine(&[&[
        (op::assign, &[reg(1), 3]),
        (op::str_store_string, &[7, 3 << 56]),
        (op::assign, &[reg(1), 4]),
        (op::set_result_string, &[7]),
        (op::set_trigger_result, &[reg(1)]),
    ]]);
    machine.call(0, &[]);
    assert_eq!(machine.state.result_text.as_deref(), Some("3 men"));
    assert_eq!(machine.state.result, Some(4));
}

#[test]
fn fractions_use_the_multiplier() {
    let r = run(&[
        (op::init_position, &[1]),
        (op::position_move_y, &[1, 250]),
        (op::position_get_y, &[reg(0), 1]),
        (op::set_fixed_point_multiplier, &[100]),
        (op::position_get_y, &[reg(1), 1]),
        (op::store_sqrt, &[reg(2), 200]),
        (op::init_position, &[2]),
        (op::get_distance_between_positions, &[reg(3), 1, 2]),
    ]);
    assert_eq!(r, [3, 250, 141, 250]);
}

#[test]
fn an_angle_between_positions_is_the_shorter_way() {
    let r = run(&[
        (op::init_position, &[1]),
        (op::init_position, &[2]),
        (op::position_rotate_z, &[1, 170]),
        (op::position_rotate_z, &[2, -150]),
        (op::get_angle_between_positions, &[reg(0), 1, 2]),
        (op::get_angle_between_positions, &[reg(1), 2, 1]),
        (op::set_fixed_point_multiplier, &[100]),
        (op::get_angle_between_positions, &[reg(2), 1, 2]),
        (op::get_angle_between_positions, &[reg(3), 1, 1]),
    ]);
    assert_eq!(r, [40, -40, 4000, 0]);
}

#[test]
fn a_comparison_with_one_number_compares_with_zero() {
    let r = run(&[
        (op::try_begin, &[]),
        (op::ge, &[0]),
        (op::assign, &[reg(0), 1]),
        (op::try_end, &[]),
        (op::try_begin, &[]),
        (op::ge, &[-1]),
        (op::assign, &[reg(1), 1]),
        (op::try_end, &[]),
    ]);
    assert_eq!(r[..2], [1, 0]);
}

#[test]
fn a_rotation_is_read_in_degrees_whatever_the_multiplier_is() {
    let r = run(&[
        (op::init_position, &[1]),
        (op::position_rotate_z, &[1, 270]),
        (op::set_fixed_point_multiplier, &[1000]),
        (op::position_get_rotation_around_z, &[reg(0), 1]),
        (op::position_rotate_x, &[1, -51]),
        (op::position_get_rotation_around_x, &[reg(1), 1]),
    ]);
    assert_eq!(r[..2], [270, -51]);
}

/// Long triggers go on later, and nothing in between disturbs them.
#[test]
fn a_long_trigger_goes_on_the_next_time() {
    // Adds up 0 to 99 in a register that another trigger uses, too.
    let sum = |into: i64| {
        let (into, by) = ([global(into), reg(0)], [script(0), local(0)]);
        block(&[
            (op::assign, &[reg(0), 0]),
            (op::try_for_range, &[local(0), 0, 100]),
            (op::call_script, &by),
            (op::try_end, &[]),
            (op::assign, &into),
        ])
    };
    let once = |conditions: Block, consequences: Block| FullTrigger {
        check_interval: 1.0,
        delay_interval: 0.0,
        rearm_interval: 100_000_000.0,
        conditions,
        consequences,
    };
    let passes = |patience: Patience| {
        let mut machine = machine(&[&[
            (op::store_script_param_1, &[local(0)]),
            (op::val_add, &[reg(0), local(0)]),
        ]]);
        let disturbs = block(&[(op::assign, &[reg(0), 7_000_000])]);
        let counts = block(&[(op::val_add, &[global(2), 1])]);
        let triggers = [
            once(sum(0), counts),
            once(Vec::new(), sum(1)),
            FullTrigger {
                rearm_interval: 0.0,
                check_interval: 0.0,
                ..once(Vec::new(), disturbs)
            },
        ];
        let mut schedule = Schedule::new(&triggers, "test");
        schedule.pass_within(&mut machine, 1.0, patience);
        let mut count = 1;
        while schedule.slow() > 0 {
            schedule.pass_within(&mut machine, 0.25, patience);
            count += 1;
        }
        assert!(machine.report.faults.is_empty(), "{:?}", machine.report);
        assert_eq!(machine.state.globals[..3], [4950, 4950, 1]);
        count
    };
    assert_eq!(passes(Patience::ENDLESS), 1);
    let count = passes(Patience {
        first: 50,
        then: 30,
    });
    assert!((10..80).contains(&count), "{count}");
}

/// The experiments with triggers in `formulas-1.174.log`: the same six in the
/// engine, at 60 steps a second.
#[test]
fn triggers_come_as_often_as_in_the_original() {
    let log = include_bytes!("../../../docs/measurements/formulas-1.174.log");
    let log = String::from_utf8_lossy(log);
    // Interval, delay and rearm, by the number of the experiment.
    let experiments: [(i64, [f32; 3]); 6] = [
        (16, [2.0, 0.0, 0.0]),
        (17, [5.0, 0.0, 0.0]),
        (18, [2.0, 0.0, 3.0]),
        (19, [3.0, 0.0, 2.0]),
        (20, [2.0, 1.0, 3.0]),
        (21, [2.0, 3.0, 0.0]),
    ];
    let triggers: Vec<FullTrigger> = (experiments.iter().enumerate())
        .map(|(n, (_, [interval, delay, rearm]))| FullTrigger {
            check_interval: *interval,
            delay_interval: *delay,
            rearm_interval: *rearm,
            conditions: Vec::new(),
            consequences: block(&[(op::val_add, &[reg(n as i64), 1])]),
        })
        .collect();
    let mut machine = machine(&[]);
    let mut schedule = Schedule::new(&triggers, "test");
    schedule.scatter(&mut machine.state.random);
    let mut times = [const { Vec::new() }; 6];
    for step in 1..=60 * 40 {
        schedule.pass(&mut machine, 1.0 / 60.0);
        for (n, times) in times.iter_mut().enumerate() {
            if machine.state.registers[n] > times.len() as i64 {
                times.push(f64::from(step) / 60.0);
            }
        }
    }
    let period = |times: &[f64]| {
        let last = times.last().copied().unwrap_or(0.0);
        (last - times[0]) / (times.len() - 1) as f64
    };
    for ((experiment, [interval, delay, _]), times) in experiments.into_iter().zip(times) {
        let start = format!("WHFORM 14 {experiment} ");
        let original: Vec<f64> = (log.lines())
            .filter_map(|line| line.trim().strip_prefix(&start))
            .map(|time| time.parse::<f64>().unwrap() / 1000.0)
            .collect();
        let (seen, ours) = (period(&original), period(&times));
        assert!(
            (seen - ours).abs() < 0.05,
            "{experiment}: every {seen} s in the original, {ours} s here"
        );
        // The first check falls into the first interval.
        let latest = f64::from(interval + delay) + 0.05;
        assert!(times[0] <= latest && original[0] <= latest, "{experiment}");
    }
}

#[test]
fn the_triggers_of_every_frame_wait_for_the_mission_to_start() {
    let every_frame = FullTrigger {
        check_interval: 0.0,
        delay_interval: 0.0,
        rearm_interval: 0.0,
        conditions: Vec::new(),
        consequences: block(&[(op::val_add, &[reg(0), 1])]),
    };
    let mut machine = machine(&[]);
    let mut schedule = Schedule::new(&[every_frame], "test");
    schedule.scatter(&mut machine.state.random);
    for _ in 0..11 {
        schedule.pass(&mut machine, 1.0 / 60.0);
    }
    assert_eq!(machine.state.registers[0], 0);
    for _ in 0..9 {
        schedule.pass(&mut machine, 1.0 / 60.0);
    }
    assert!((7..=9).contains(&machine.state.registers[0]));
}

#[test]
fn an_event_sleeps_until_it_is_rearmed() {
    let count = |n, rearm| FullTrigger {
        check_interval: -26.0,
        delay_interval: 9.0,
        rearm_interval: rearm,
        conditions: Vec::new(),
        consequences: block(&[(op::val_add, &[reg(n), 1])]),
    };
    let triggers = [count(0, 0.0), count(1, 5.0), count(2, 100_000_000.0)];
    let mut machine = machine(&[]);
    let mut schedule = Schedule::new(&triggers, "test");
    for _ in 0..12 {
        schedule.event(&mut machine, -26.0, &[]);
        schedule.pass(&mut machine, 1.0);
    }
    // At 0, 5 and 10 seconds for the one that rests five.
    assert_eq!(machine.state.registers[..3], [12, 3, 1]);
}

#[test]
fn triggers_run_on_time_and_rearm() {
    let count = |n| block(&[(op::val_add, &[reg(n), 1])]);
    let full = |register, rearm| FullTrigger {
        check_interval: 1.0,
        delay_interval: 2.0,
        rearm_interval: rearm,
        conditions: block(&[(op::ge, &[reg(0), 2])]),
        consequences: count(register),
    };
    let simple = |interval, n| Trigger {
        interval,
        operations: count(n),
    };
    let program = Program::new(&[], Vec::new(), Vec::new(), 0).with_triggers(
        &[simple(3.0, 0), simple(-5.0, 3)],
        &[full(1, 0.0), full(2, 100_000_000.0)],
    );
    let mut machine = Machine::new(Arc::new(program), Nothing, 1);
    for _ in 0..12 {
        machine.pass(1.0);
    }
    machine.event(-5.0, &[]);
    // The conditions hold from hour 6 on: runs at hours 8 and 11.
    assert_eq!(machine.state.registers[..4], [4, 2, 1, 1]);
}

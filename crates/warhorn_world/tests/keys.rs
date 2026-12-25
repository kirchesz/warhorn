//! Keys as scripts ask about them, with a module made here.

use std::sync::Arc;

use warhorn_data::Module;
use warhorn_formats::text::{FullTrigger, Operation, Presentation, Script, Trigger};
use warhorn_script::{Machine, Position, Schedule, op};
use warhorn_world::agents::Agent;
use warhorn_world::{World, campaign, overlays};

const fn reg(n: i64) -> i64 {
    (1 << 56) | n
}

fn block(operations: &[(u32, &[i64])]) -> Vec<Operation> {
    let operation = |&(opcode, arguments): &(u32, &[i64])| Operation {
        opcode,
        negated: false,
        this_or_next: false,
        arguments: arguments.to_vec(),
    };
    operations.iter().map(operation).collect()
}

/// A world with the scripts and, as its presentations, one that counts in the
/// second register the frames in which it sees Backspace pressed.
fn world(scripts: &[&[(u32, &[i64])]]) -> Machine<World> {
    let script = |operations: &&[(u32, &[i64])]| Script {
        name: "test".into(),
        operations: block(operations),
    };
    let presentation = |flags, operations: &[(u32, &[i64])]| Presentation {
        id: "prsnt_test".into(),
        flags,
        mesh: String::new(),
        triggers: vec![Trigger {
            interval: -61.0,
            operations: block(operations),
        }],
    };
    let counts: &[(u32, &[i64])] = &[(op::key_clicked, &[14]), (op::val_add, &[reg(1), 1])];
    let module = Module {
        scripts: scripts.iter().map(script).collect(),
        presentations: vec![
            presentation(0, counts),
            presentation(1, counts),
            presentation(0, &[(op::store_trigger_param_1, &[reg(2)])]),
        ],
        ..Module::default()
    };
    campaign(Arc::new(module), 1)
}

/// A frame in which these are pressed. Whether they stay down.
fn frame(machine: &mut Machine<World>, pressed: &[i64], stay: bool) {
    let ui = &mut machine.host.ui;
    ui.begin_frame();
    for &key in pressed {
        ui.keys.press(key);
        if !stay {
            ui.keys.release(key);
        }
    }
}

#[test]
fn the_four_operations_answer_for_keys_buttons_and_the_wheel() {
    let mut machine = world(&[
        &[(op::key_is_down, &[17])],
        &[(op::key_clicked, &[17])],
        &[(op::game_key_is_down, &[0])],
        &[(op::game_key_clicked, &[0])],
        &[(op::game_key_is_down, &[6])],
        &[(op::game_key_clicked, &[14])],
        &[(op::key_is_down, &[225])],
    ]);
    let answers = |machine: &mut Machine<World>| -> Vec<bool> {
        (0..7).map(|script| machine.call(script, &[])).collect()
    };
    assert_eq!(answers(&mut machine), [false; 7]);
    frame(&mut machine, &[17, 224, 225], true);
    assert_eq!(
        answers(&mut machine),
        [true, true, true, true, true, false, true]
    );
    frame(&mut machine, &[238], false);
    assert_eq!(
        answers(&mut machine),
        [true, false, true, false, true, true, true]
    );
    machine.host.ui.keys.release(17);
    assert!(!machine.call(0, &[]) && !machine.call(2, &[]));
    assert!(machine.report.unknown.is_empty(), "{:?}", machine.report);
}

#[test]
fn every_trigger_sees_each_press_once() {
    let mut machine = world(&[]);
    // Every step, ten times a second and once a second, and one whose
    // consequences come later and ask again.
    let trigger = |interval, delay, n| FullTrigger {
        check_interval: interval,
        delay_interval: delay,
        rearm_interval: 0.0,
        conditions: block(&[(op::key_clicked, &[14])]),
        consequences: block(&[
            (op::val_add, &[reg(n), 1]),
            (op::try_begin, &[]),
            (op::key_clicked, &[14]),
            (op::val_add, &[reg(n + 10), 1]),
            (op::try_end, &[]),
        ]),
    };
    let triggers = [
        trigger(0.0, 0.0, 0),
        trigger(0.1, 0.0, 1),
        trigger(1.0, 0.0, 2),
        trigger(0.0, 0.5, 3),
    ];
    let mut schedule = Schedule::new(&triggers, "test");
    for n in 0..600 {
        let pressed: &[i64] = match n {
            // The second of these comes in a frame without a step.
            3 | 201 | 450 => &[14],
            _ => &[],
        };
        frame(&mut machine, pressed, false);
        // Fast frames have no step of the mission, slow ones several.
        let steps = match n {
            201 => 0,
            202 => 3,
            _ => 1,
        };
        for _ in 0..steps {
            schedule.pass(&mut machine, 1.0 / 60.0);
        }
    }
    let registers = &machine.state.registers;
    assert_eq!(registers[..4], [3; 4]);
    assert_eq!(registers[10..14], [3; 4]);
}

#[test]
fn omitted_keys_are_heeded_again_once_let_go() {
    let mut machine = world(&[
        &[(op::omit_key_once, &[17]), (op::omit_key_once, &[238])],
        &[(op::clear_omitted_keys, &[])],
    ]);
    frame(&mut machine, &[17], true);
    assert!(machine.host.heeds(17));
    // Said again and again, as presentations do, while the key is held.
    for _ in 0..3 {
        assert!(machine.call(0, &[]));
        frame(&mut machine, &[], true);
        assert!(!machine.host.heeds(17) && !machine.host.heeds(238));
        assert!(machine.host.ui.keys.is_down(17), "scripts still see it");
    }
    machine.host.ui.keys.release(17);
    frame(&mut machine, &[], false);
    assert!(machine.host.heeds(17));
    // The wheel waits for its next notch.
    assert!(!machine.host.heeds(238));
    frame(&mut machine, &[238], false);
    assert!(!machine.host.heeds(238));
    frame(&mut machine, &[], false);
    assert!(machine.host.heeds(238));
    assert!(machine.call(0, &[]) && !machine.host.heeds(17));
    assert!(machine.call(1, &[]) && machine.host.heeds(17));
}

#[test]
fn the_keys_that_scripts_ask_about_are_theirs_while_they_hold_the_camera() {
    let mut machine = world(&[
        &[(op::key_is_down, &[17]), (op::key_is_down, &[224])],
        &[(op::mission_cam_set_mode, &[1])],
    ]);
    frame(&mut machine, &[17, 224], true);
    machine.call(0, &[]);
    assert!(machine.host.heeds(17), "the camera is the usual one");
    assert!(machine.call(1, &[]));
    assert!(!machine.host.heeds(17));
    assert!(machine.host.heeds(31), "nobody asks about it");
    assert!(machine.host.heeds(224), "the mouse still strikes");
}

#[test]
fn a_presentation_sees_the_presses_since_it_ran_last() {
    let mut machine = world(&[]);
    frame(&mut machine, &[14], false);
    overlays::start(&mut machine, 0).unwrap();
    overlays::frame(&mut machine, 2);
    assert_eq!(
        machine.state.registers[1], 0,
        "the press that was before it"
    );
    // Two frames go by before it runs again.
    frame(&mut machine, &[14], false);
    frame(&mut machine, &[], false);
    overlays::frame(&mut machine, 4);
    overlays::frame(&mut machine, 2);
    assert_eq!(machine.state.registers[1], 1);
}

#[test]
fn a_presentation_is_told_the_milliseconds_since_it_started() {
    let mut machine = world(&[]);
    overlays::start(&mut machine, 2).unwrap();
    overlays::frame(&mut machine, 2);
    overlays::frame(&mut machine, 27);
    assert_eq!(machine.state.registers[2], 290);
}

#[test]
fn what_the_key_for_orders_brings_up_is_seen_over_a_battle() {
    let mut machine = world(&[&[
        (op::game_key_clicked, &[22]),
        (op::start_presentation, &[0]),
    ]]);
    frame(&mut machine, &[14], false);
    assert!(machine.call(0, &[]));
    assert!(
        !overlays::runs_over_the_scene(&machine.host, 0),
        "no one is in a scene"
    );
    let agent = Agent::new(0, Position::default(), true);
    machine.host.stage.agents.push(agent);
    assert!(machine.call(0, &[]));
    assert!(overlays::runs_over_the_scene(&machine.host, 0));
    overlays::over_the_scene(&mut machine, 1);
    let shown = machine.host.ui.presentation.as_ref().unwrap();
    assert!(shown.over_scene);
}

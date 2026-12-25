//! Walkers among simple shapes, without a window.

use std::f32::consts::{FRAC_PI_2, PI};
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use warhorn_formats::brf::{Body, BodyPart, ManifoldFace};
use warhorn_mission::solid::{self, Surface};
use warhorn_mission::walker::{Build, Footing, Intent, Walker, WalkerPlugin};

const TICK: f64 = 1.0 / 60.0;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, WalkerPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            TICK,
        )));
    app.finish();
    app.cleanup();
    app
}

/// A face given by its corners in Warband axes: x right, y forward, z up.
fn face(corners: &[[f32; 3]]) -> BodyPart {
    BodyPart::Face {
        positions: corners.to_vec(),
        flags: 0,
    }
}

fn floor(size: f32) -> BodyPart {
    face(&[
        [-size, -size, 0.0],
        [size, -size, 0.0],
        [size, size, 0.0],
        [-size, size, 0.0],
    ])
}

/// A box from one corner to the other.
fn block([x, y, z]: [f32; 3], [i, j, k]: [f32; 3]) -> BodyPart {
    let positions = vec![
        [x, y, z],
        [i, y, z],
        [i, j, z],
        [x, j, z],
        [x, y, k],
        [i, y, k],
        [i, j, k],
        [x, j, k],
    ];
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    BodyPart::Manifold {
        positions,
        faces: (faces.iter())
            .map(|f| ManifoldFace {
                header: [-1, 0],
                indices: f.to_vec(),
            })
            .collect(),
    }
}

fn solid(app: &mut App, parts: Vec<BodyPart>, surface: Surface) {
    let body = Body {
        name: "test".into(),
        parts,
    };
    let place = Transform::default();
    solid::place(
        &mut app.world_mut().commands(),
        &body,
        place,
        surface,
        false,
    );
    app.world_mut().flush();
}

fn walker(app: &mut App, build: Build, feet: Vec3) -> Entity {
    // The colliders must have reached the physics engine.
    (0..3).for_each(|_| app.update());
    app.world_mut().spawn(Walker::new(build, feet, 0.0)).id()
}

/// Walks north for some seconds at some speed.
fn north(app: &mut App, entity: Entity, speed: f32, seconds: f64) -> Walker {
    go(app, entity, Vec3::NEG_Z * speed, seconds)
}

fn go(app: &mut App, entity: Entity, velocity: Vec3, seconds: f64) -> Walker {
    app.world_mut().get_mut::<Intent>(entity).unwrap().velocity = velocity;
    for _ in 0..(seconds / TICK).round() as usize {
        app.update();
    }
    app.world().get::<Walker>(entity).unwrap().clone()
}

#[test]
fn falls_and_lands() {
    let mut app = app();
    solid(&mut app, vec![floor(20.0)], Surface::Plain);
    let human = walker(&mut app, Build::HUMAN, Vec3::Y * 5.0);
    let state = north(&mut app, human, 0.0, 0.5);
    assert_eq!(state.footing, Footing::Air);
    let state = north(&mut app, human, 0.0, 1.0);
    assert_eq!(state.footing, Footing::Ground);
    assert!(state.feet.y.abs() < 0.02, "{state:?}");
}

#[test]
fn walls_stop_even_the_fast() {
    for (build, speed) in [
        (Build::HUMAN, 4.0),
        (Build::HUMAN, 40.0),
        (Build::HORSE, 14.0),
    ] {
        let mut app = app();
        let wall = face(&[
            [-9.0, 5.0, 0.0],
            [9.0, 5.0, 0.0],
            [9.0, 5.0, 4.0],
            [-9.0, 5.0, 4.0],
        ]);
        solid(&mut app, vec![floor(20.0), wall], Surface::Plain);
        let reach = build.radius + build.length;
        let entity = walker(&mut app, build, Vec3::Y * 0.1);
        let state = north(&mut app, entity, speed, 5.0);
        assert!(state.feet.z > -5.0 + reach - 0.05, "{speed}: {state:?}");
        assert!(state.feet.z < -5.0 + reach + 0.1, "{speed}: {state:?}");
        // It slides along the wall.
        let state = go(&mut app, entity, Vec3::new(3.0, 0.0, -3.0), 1.0);
        assert!(state.feet.x > 1.0 && state.feet.z > -5.0, "{state:?}");
    }
}

#[test]
fn takes_steps_but_not_ledges() {
    let mut app = app();
    let stairs = (0..10).map(|i| {
        let i = i as f32;
        block(
            [-2.0, 3.0 + i * 0.3, 0.0],
            [2.0, 3.3 + i * 0.3, 0.2 * (i + 1.0)],
        )
    });
    let top = block([-2.0, 6.0, 0.0], [2.0, 9.0, 2.0]);
    let ledge = block([4.0, 3.0, 0.0], [8.0, 9.0, 0.7]);
    let parts = std::iter::once(floor(20.0))
        .chain(stairs)
        .chain([top, ledge]);
    solid(&mut app, parts.collect(), Surface::Plain);
    let human = walker(&mut app, Build::HUMAN, Vec3::Y * 0.1);
    let state = north(&mut app, human, 3.0, 2.6);
    assert!((state.feet.y - 2.0).abs() < 0.02, "{state:?}");
    // And down again on the same way.
    let state = go(&mut app, human, Vec3::Z * 3.0, 2.6);
    assert!(state.feet.y.abs() < 0.02 && state.grounded(), "{state:?}");

    app.world_mut()
        .get_mut::<Walker>(human)
        .unwrap()
        .teleport(Vec3::new(6.0, 0.1, 0.0), 0.0);
    let state = north(&mut app, human, 3.0, 3.0);
    assert!(state.feet.y < 0.1 && state.feet.z > -3.0, "{state:?}");
    // A jump gets over it.
    app.world_mut().get_mut::<Intent>(human).unwrap().jump = true;
    let state = north(&mut app, human, 3.0, 1.5);
    assert!(
        (state.feet.y - 0.7).abs() < 0.02 && state.feet.z < -3.0,
        "{state:?}"
    );
}

/// A slope that rises to the north from 3 m on, up to `height`.
fn slope(degrees: f32, height: f32) -> Vec<BodyPart> {
    let length = height / degrees.to_radians().tan();
    let y = 3.0 + length;
    vec![
        floor(20.0),
        face(&[
            [-2.0, 3.0, 0.0],
            [2.0, 3.0, 0.0],
            [2.0, y, height],
            [-2.0, y, height],
        ]),
    ]
}

#[test]
fn steep_slopes_are_walls() {
    for (degrees, climbs) in [
        (20.0, true),
        (40.0, true),
        (59.0, true),
        (63.0, false),
        (75.0, false),
    ] {
        let mut app = app();
        solid(&mut app, slope(degrees, 3.0), Surface::Plain);
        let human = walker(&mut app, Build::HUMAN, Vec3::Y * 0.1);
        let highest = (0..40)
            .map(|_| north(&mut app, human, 4.0, 0.1).feet.y)
            .fold(0.0, f32::max);
        assert_eq!(highest > 2.5, climbs, "{degrees}: {highest}");
        assert!(climbs || highest < 0.6, "{degrees}: {highest}");
    }
}

#[test]
fn ladders_go_up_and_down() {
    for degrees in [50.0, 65.0, 75.0, 85.0] {
        let mut app = app();
        let length = 4.0 / f32::to_radians(degrees).tan();
        solid(&mut app, slope(degrees, 4.0), Surface::Ladder);
        let roof = block([-2.0, 3.0 + length, 0.0], [2.0, 9.0, 4.0]);
        solid(&mut app, vec![roof], Surface::Plain);
        let human = walker(&mut app, Build::HUMAN, Vec3::Y * 0.1);
        let mut state = north(&mut app, human, 4.0, 0.1);
        for _ in 0..60 {
            if state.feet.y < 3.99 {
                state = north(&mut app, human, 4.0, 0.1);
            }
        }
        assert!((state.feet.y - 4.0).abs() < 0.05, "{degrees}: {state:?}");
        let state = go(&mut app, human, Vec3::Z * 4.0, 6.0);
        assert!(
            state.feet.y.abs() < 0.05 && state.grounded(),
            "{degrees}: {state:?}"
        );
    }
}

#[test]
fn stays_on_a_ladder_without_moving() {
    let mut app = app();
    solid(&mut app, slope(75.0, 6.0), Surface::Ladder);
    let human = walker(&mut app, Build::HUMAN, Vec3::Y * 0.1);
    let state = north(&mut app, human, 4.0, 2.5);
    assert!(state.feet.y > 0.8, "{state:?}");
    let height = state.feet.y;
    let state = north(&mut app, human, 0.0, 2.0);
    assert!((state.feet.y - height).abs() < 0.05, "{height} {state:?}");
}

#[test]
fn low_ceilings_stop_a_rider_but_not_a_horse() {
    for (rider, passes) in [(false, true), (true, false)] {
        let mut app = app();
        let beam = block([-4.0, 5.0, 2.0], [4.0, 6.0, 3.0]);
        solid(&mut app, vec![floor(20.0), beam], Surface::Plain);
        let horse = walker(&mut app, Build::HORSE, Vec3::Y * 0.1);
        app.world_mut().get_mut::<Walker>(horse).unwrap().rider = rider;
        let state = north(&mut app, horse, 8.0, 2.0);
        assert_eq!(state.feet.z < -6.5, passes, "{state:?}");
    }
}

#[test]
fn faces_where_it_wants_and_knows_its_own_velocity() {
    let mut app = app();
    solid(&mut app, vec![floor(20.0)], Surface::Plain);
    let human = walker(&mut app, Build::HUMAN, Vec3::Y * 0.1);
    app.world_mut().get_mut::<Intent>(human).unwrap().yaw = FRAC_PI_2;
    // Facing west and going north is a step to the right.
    let state = north(&mut app, human, 2.0, 1.0);
    let local = state.local_velocity();
    assert!((local - Vec2::new(2.0, 0.0)).length() < 0.05, "{local}");
    app.world_mut().get_mut::<Intent>(human).unwrap().yaw = PI;
    let local = north(&mut app, human, 2.0, 1.0).local_velocity();
    assert!((local - Vec2::new(0.0, -2.0)).length() < 0.05, "{local}");
}

//! Chooses the animations of walkers by how they move. The animations play at
//! the pace of the ground, so that feet do not slide.

use std::f32::consts::FRAC_PI_4;

use bevy::prelude::*;
use warhorn_render::rig::Animator;
use warhorn_render::{Library, costs};

use crate::Catalog;
use crate::agent::clips;
use crate::outfit::counterpart;
use crate::walker::{Footing, Walker, WalkersShown, angle_between};

/// Steps of a human, from forward around to the right: the action and the
/// meters per second at which its feet stand still on the ground.
pub const RUN: [(&str, f32); 8] = [
    ("run_forward", 4.2),
    ("run_forward_right", 4.2),
    ("run_right", 4.2),
    ("run_backward_right", 2.7),
    ("run_backward", 2.0),
    ("run_backward_left", 2.7),
    ("run_left", 4.2),
    ("run_forward_left", 4.2),
];
pub const WALK: [(&str, f32); 8] = [
    ("walk_forward", 1.3),
    ("walk_forward_right", 1.3),
    ("walk_right", 1.3),
    ("walk_backward_right", 1.3),
    ("walk_backward", 1.3),
    ("walk_backward_left", 1.3),
    ("walk_left", 1.3),
    ("walk_forward_left", 1.3),
];
/// The paces of a horse.
pub const HORSE: [(&str, f32); 4] = [
    ("horse_pace_1", 1.6),
    ("horse_pace_2", 3.5),
    ("horse_pace_3", 6.2),
    ("horse_pace_4", 10.5),
];
pub const HORSE_BACKWARD: (&str, f32) = ("horse_walk_backward", 1.0);

/// Slower than this is standing.
const STILL: f32 = 0.2;
/// Turning in place faster than this moves the legs of a horse.
const TURNING: f32 = 0.5;
/// Seconds without ground before it counts as a fall. Shorter ones happen on
/// every flight of stairs.
const FALLING: f32 = 0.2;
/// The jump begins with a crouch, but the walker is in the air at once.
const TAKE_OFF: f32 = 0.35;

/// The eighth of the circle a velocity (right, forward) points to.
fn eighth(velocity: Vec2) -> usize {
    let turns = velocity.x.atan2(velocity.y) / FRAC_PI_4;
    (turns.round() as i32).rem_euclid(8) as usize
}

/// The speed at which a human goes in a direction (right, forward).
pub fn pace(direction: Vec2, runs: bool) -> f32 {
    let steps = if runs { &RUN } else { &WALK };
    steps[eighth(direction)].1
}

/// The action for a velocity (right, forward) and how fast to play it.
fn human(velocity: Vec2) -> (&'static str, f32) {
    let speed = velocity.length();
    if speed < STILL {
        return ("stand_man", 1.0);
    }
    let eighth = eighth(velocity);
    let (run, walk) = (RUN[eighth], WALK[eighth]);
    let (action, pace) = if speed > (run.1 + walk.1) / 2.0 {
        run
    } else {
        walk
    };
    (action, speed / pace)
}

fn horse(forward: f32, turning: f32) -> (&'static str, f32) {
    if forward < -STILL {
        return (HORSE_BACKWARD.0, -forward / HORSE_BACKWARD.1);
    }
    if forward < STILL {
        return match turning {
            t if t > TURNING => ("horse_turn_left", 1.0),
            t if t < -TURNING => ("horse_turn_right", 1.0),
            _ => ("horse_stand", 1.0),
        };
    }
    // The pace whose own speed is the nearest, as a ratio.
    let distance = |pace: f32| (forward / pace).ln().abs();
    let (action, pace) = (HORSE.into_iter())
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .unwrap_or(HORSE[0]);
    (action, forward / pace)
}

/// How the arms are held while walking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    #[default]
    Empty,
    OneHanded,
    TwoHanded,
    Staff,
}

impl Stance {
    /// The names of an action in this stance, the best first.
    fn names(self, action: &str) -> Vec<String> {
        let endings: &[&str] = match self {
            _ if action == "stand_man" => match self {
                Self::Empty => &[],
                Self::OneHanded => return vec!["stand_single".into()],
                Self::TwoHanded => return vec!["stand_greatsword".into()],
                Self::Staff => return vec!["stand_staff".into()],
            },
            Self::Empty => &[],
            Self::OneHanded => &["onehanded"],
            Self::TwoHanded => &["greatsword", "twohanded"],
            Self::Staff => &["staff", "polearm"],
        };
        (endings.iter())
            .map(|ending| format!("{action}_{ending}"))
            .chain([action.to_owned()])
            .collect()
    }
}

/// Shows how a walker moves.
#[derive(Component)]
pub struct Figure {
    /// The entity with the [`Animator`].
    animator: Entity,
    is_horse: bool,
    action: &'static str,
    pub stance: Stance,
    /// What is played now.
    shown: (&'static str, Stance),
    rate: f32,
    yaw: f32,
    /// Seconds without ground.
    falling: f32,
}

/// Sits on this horse and goes where it goes.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rides(pub Entity);

impl Figure {
    pub fn human(animator: Entity) -> Self {
        Self {
            animator,
            is_horse: false,
            action: "",
            stance: Stance::Empty,
            shown: ("", Stance::Empty),
            rate: 1.0,
            yaw: 0.0,
            falling: 0.0,
        }
    }

    pub fn horse(animator: Entity) -> Self {
        Self {
            is_horse: true,
            ..Self::human(animator)
        }
    }

    pub fn action(&self) -> &'static str {
        self.action
    }

    fn choose(&mut self, walker: &Walker, finished: bool, seconds: f32) -> (&'static str, f32) {
        let turning = angle_between(self.yaw, walker.yaw) / seconds.max(1e-3);
        self.yaw = walker.yaw;
        let (jump, fall, land) = if self.is_horse {
            ("horse_jump", "horse_jump", "horse_jump_end")
        } else {
            ("jump", "jump_loop", "jump_end")
        };
        if walker.footing == Footing::Air {
            self.falling += seconds;
            let jumps = walker.velocity.y > 1.0;
            return match self.action {
                now if now == jump && !(finished && fall != jump) => (jump, 1.0),
                now if now == fall => (fall, 1.0),
                _ if jumps => (jump, 1.0),
                _ if self.falling > FALLING => (fall, 1.0),
                now => (now, self.rate),
            };
        }
        self.falling = 0.0;
        let velocity = walker.local_velocity();
        let (action, rate) = match walker.footing {
            // There is no animation for ladders, so the steps go on.
            Footing::Ladder(_) if walker.velocity.length() > STILL => {
                (WALK[0].0, walker.velocity.length() / WALK[0].1)
            }
            _ if self.is_horse => horse(velocity.y, turning),
            _ => human(velocity),
        };
        let landing = [jump, fall].contains(&self.action) || (self.action == land && !finished);
        if landing && velocity.length() < STILL {
            return (land, 1.0);
        }
        (action, rate.clamp(0.4, 1.8))
    }
}

/// Starts an action if it is not the current one.
fn show(
    catalog: &Catalog,
    library: &Library,
    animator: &mut Animator,
    figure: &mut Figure,
    (action, rate): (&'static str, f32),
) {
    figure.action = action;
    animator.speed = rate;
    if figure.shown == (action, figure.stance) {
        return;
    }
    figure.shown = (action, figure.stance);
    let found = (figure.stance.names(action).iter())
        .filter_map(|name| {
            clips(&catalog.module, library, name)
                .ok()?
                .into_iter()
                .next()
        })
        .find(|clip| animator.fits(clip));
    // Another module may lack an action; the pose stays as it is.
    let Some(clip) = found else { return };
    if action == "jump" {
        animator.play_from(clip, TAKE_OFF);
    } else {
        animator.stride(clip);
    }
}

fn animate(
    time: Res<Time>,
    catalog: Option<Res<Catalog>>,
    library: Option<Res<Library>>,
    mut figures: Query<(&Walker, &mut Figure), Without<Rides>>,
    mut riders: Query<(&Rides, &mut Figure)>,
    mut animators: Query<&mut Animator>,
) {
    let (Some(catalog), Some(library)) = (catalog, library) else {
        return;
    };
    let _whole = costs::span("update/steps");
    for (walker, mut figure) in &mut figures {
        let Ok(mut animator) = animators.get_mut(figure.animator) else {
            continue;
        };
        let finished = animator.finished().is_some();
        let step = figure.choose(walker, finished, time.delta_secs());
        figure.rate = step.1;
        show(&catalog, &library, &mut animator, &mut figure, step);
    }
    for (Rides(horse), mut figure) in &mut riders {
        let Ok((_, horse)) = figures.get(*horse) else {
            continue;
        };
        let step = (counterpart(horse.action), horse.rate);
        if let Ok(mut animator) = animators.get_mut(figure.animator) {
            show(&catalog, &library, &mut animator, &mut figure, step);
        }
    }
}

/// Riders stand where their horses stand; the animation lifts them.
fn follow(
    mut riders: Query<(&Rides, &mut Walker, &mut Transform)>,
    horses: Query<(&Walker, &Transform), Without<Rides>>,
) {
    for (Rides(horse), mut walker, mut transform) in &mut riders {
        if let Ok((horse, place)) = horses.get(*horse) {
            *transform = *place;
            walker.teleport(horse.feet, horse.yaw);
        }
    }
}

/// Runs after riders and animations have caught up with the walkers.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FiguresShown;

pub struct GaitPlugin;

impl Plugin for GaitPlugin {
    fn build(&self, app: &mut App) {
        let systems = (follow, animate).chain().after(WalkersShown);
        app.add_systems(Update, systems.in_set(FiguresShown));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walker::Build;

    #[test]
    fn steps_follow_the_velocity() {
        assert_eq!(human(Vec2::ZERO).0, "stand_man");
        assert_eq!(human(Vec2::new(0.0, 4.2)), ("run_forward", 1.0));
        assert_eq!(human(Vec2::new(0.0, 1.3)), ("walk_forward", 1.0));
        assert_eq!(human(Vec2::new(0.0, -2.0)), ("run_backward", 1.0));
        assert_eq!(human(Vec2::new(3.0, 3.0)).0, "run_forward_right");
        assert_eq!(human(Vec2::new(-1.3, 0.0)).0, "walk_left");
        assert_eq!(horse(9.0, 0.0).0, "horse_pace_4");
        assert_eq!(horse(-1.0, 0.0), ("horse_walk_backward", 1.0));
        assert_eq!(horse(0.0, 1.0).0, "horse_turn_left");
    }

    #[test]
    fn stances_change_the_steps() {
        let names = |stance: Stance, action| stance.names(action).join(" ");
        assert_eq!(names(Stance::Empty, "run_left"), "run_left");
        assert_eq!(names(Stance::OneHanded, "stand_man"), "stand_single");
        assert_eq!(
            names(Stance::TwoHanded, "run_left"),
            "run_left_greatsword run_left_twohanded run_left"
        );
    }

    #[test]
    fn a_jump_goes_up_falls_and_lands() {
        let mut walker = Walker::new(Build::HUMAN, Vec3::ZERO, 0.0);
        let mut figure = Figure::human(Entity::PLACEHOLDER);
        let mut now = |footing, velocity: Vec3, finished, seconds| {
            (walker.footing, walker.velocity) = (footing, velocity);
            let (action, rate) = figure.choose(&walker, finished, seconds);
            (figure.action, figure.rate) = (action, rate);
            action
        };
        let forward = Vec3::NEG_Z * 4.0;
        assert_eq!(now(Footing::Ground, forward, false, 0.1), "run_forward");
        // Stairs are no fall.
        assert_eq!(now(Footing::Air, forward, false, 0.1), "run_forward");
        assert_eq!(now(Footing::Air, forward, false, 0.2), "jump_loop");
        assert_eq!(now(Footing::Ground, Vec3::ZERO, false, 0.1), "jump_end");
        assert_eq!(now(Footing::Ground, Vec3::ZERO, true, 0.1), "stand_man");
        assert_eq!(now(Footing::Air, Vec3::Y * 4.0, false, 0.1), "jump");
        assert_eq!(now(Footing::Air, Vec3::NEG_Y, false, 0.1), "jump");
        assert_eq!(now(Footing::Air, Vec3::NEG_Y, true, 0.1), "jump_loop");
        assert_eq!(now(Footing::Ground, forward, false, 0.1), "run_forward");
    }
}

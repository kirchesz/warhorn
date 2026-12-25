//! The camera of a scene, which the scripts of a mission can take over, and
//! the color that they lay over the picture. Both end with the scene: the next
//! one begins with the usual camera.
//!
//! None of these operations is described in the specification. What they do
//! follows from their names and from how the modules use them; whatever does
//! not follow from that is an estimate and said so here.

use warhorn_script::{Entry, OK, Position, done, op, partial};

use crate::World;

/// A camera that is on its way to another place.
#[derive(Debug, Clone, Copy)]
struct Flight {
    from: Position,
    to: Position,
    /// In seconds of the mission.
    since: f32,
    seconds: f32,
    /// Starts and ends slowly.
    eases: bool,
}

#[derive(Debug, Clone, Copy)]
struct Fade {
    from: [f32; 4],
    since: f32,
    seconds: f32,
}

#[derive(Debug, Clone)]
pub struct Camera {
    /// The scripts place it: `mission_cam_set_mode` with 1.
    manual: bool,
    /// The player looks through the eyes of their fighter. Whoever shows the
    /// scene says so.
    pub first_person: bool,
    /// The tangents of half the angle of view, across and up. Whoever shows
    /// the scene says them.
    pub view: [f32; 2],
    place: Position,
    flight: Option<Flight>,
    /// Over the picture: red, green, blue and how much it covers, from 0 to 1.
    color: [f32; 4],
    fade: Option<Fade>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            manual: false,
            first_person: false,
            view: [0.74, 0.41],
            place: Position::default(),
            flight: None,
            color: [0.0; 4],
            fade: None,
        }
    }
}

/// How far something that began at `since` and takes `seconds` has come.
fn part(since: f32, seconds: f32, now: f32) -> f32 {
    if seconds > 0.0 {
        ((now - since) / seconds).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

impl Camera {
    pub fn is_manual(&self) -> bool {
        self.manual
    }

    /// Where the camera is at a time of the mission.
    pub fn place(&self, now: f32) -> Position {
        let Some(flight) = self.flight else {
            return self.place;
        };
        let mut gone = part(flight.since, flight.seconds, now);
        if flight.eases {
            gone = gone * gone * (3.0 - 2.0 * gone);
        }
        flight.from.mix(&flight.to, gone)
    }

    /// Whoever shows the scene says where the usual camera is.
    pub fn follows(&mut self, place: Position) {
        if !self.manual {
            (self.place, self.flight) = (place, None);
        }
    }

    /// The color over the picture.
    pub fn color(&self, now: f32) -> [f32; 4] {
        let Some(fade) = self.fade else {
            return self.color;
        };
        let gone = part(fade.since, fade.seconds, now);
        std::array::from_fn(|i| fade.from[i] + (self.color[i] - fade.from[i]) * gone)
    }

    pub fn take(&mut self, manual: bool, now: f32) {
        (self.place, self.flight) = (self.place(now), None);
        self.manual = manual;
    }

    pub fn put(&mut self, place: Position) {
        (self.place, self.flight) = (place, None);
    }

    pub fn fly(&mut self, to: Position, now: f32, seconds: f32, eases: bool) {
        let from = self.place(now);
        self.place = to;
        self.flight = Some(Flight {
            from,
            to,
            since: now,
            seconds,
            eases,
        });
    }

    fn paint(&mut self, color: i64, now: f32, seconds: f32) {
        // Alpha, red, green and blue, a byte each.
        let byte = |at: i64| ((color >> at) & 0xff) as f32 / 255.0;
        let from = self.color(now);
        self.color = [byte(16), byte(8), byte(0), byte(24)];
        self.fade = (seconds > 0.0).then_some(Fade {
            from,
            since: now,
            seconds,
        });
    }

    /// Where a point of the scene is seen, as overlays count: x from 0 to 1,
    /// y from 0 to 0.75 upwards. `None` behind the camera.
    pub fn project(&self, point: Position, now: f32) -> Option<[f32; 2]> {
        let [right, forward, up] = self.place(now).to_local(point).origin;
        (forward > 0.05).then(|| {
            let [across, high] = self.view;
            [
                0.5 + 0.5 * right / forward / across,
                0.375 + 0.375 * up / forward / high,
            ]
        })
    }
}

/// Moves the camera to the place of the first argument, in the time of the one
/// at `time` in milliseconds. The argument after that was 0 or 1: it is taken
/// to be 0 for a start and an end that are slow. That is an estimate.
fn animate(w: &mut World, c: &mut warhorn_script::Call, time: usize) -> warhorn_script::Outcome {
    let place = c.position(0)?;
    let seconds = c.int(time)? as f32 / 1000.0;
    let eases = c.int_or(time + 1, 0)? == 0;
    let now = w.stage.field.seconds;
    w.stage.field.camera.fly(place, now, seconds, eases);
    OK
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        // The other arguments were 0 wherever the modules give them; they may
        // be the time of a change.
        op::mission_cam_set_mode => partial(|w, c| {
            let manual = c.int(0)? != 0;
            let now = w.stage.field.seconds;
            w.stage.field.camera.take(manual, now);
            OK
        }),
        op::mission_cam_get_position => done(|w, c| {
            let now = w.stage.field.seconds;
            let place = w.stage.field.camera.place(now);
            c.set_position(0, place)?;
            OK
        }),
        op::mission_cam_set_position => done(|w, c| {
            let place = c.position(0)?;
            w.stage.field.camera.put(place);
            OK
        }),
        op::mission_cam_animate_to_position => partial(|w, c| animate(w, c, 1)),
        // The aperture, the second argument, changes nothing here.
        op::mission_cam_animate_to_position_and_aperture => partial(|w, c| animate(w, c, 2)),
        op::mission_cam_set_screen_color => done(|w, c| {
            let color = c.int(0)?;
            let now = w.stage.field.seconds;
            w.stage.field.camera.paint(color, now, 0.0);
            OK
        }),
        op::mission_cam_animate_to_screen_color => done(|w, c| {
            let (color, time) = (c.int(0)?, c.int(1)?);
            let now = w.stage.field.seconds;
            w.stage.field.camera.paint(color, now, time as f32 / 1000.0);
            OK
        }),
        // For the scene that runs. That the bars go as well is not known.
        op::show_object_details_overlay => done(|w, c| {
            w.stage.field.no_details = c.int(0)? == 0;
            OK
        }),
        op::is_camera_in_first_person => done(|w, _| Ok(w.stage.field.camera.first_person)),
        // Points behind the camera are put far outside the screen.
        op::position_get_screen_projection => partial(|w, c| {
            let point = c.position(1)?;
            let now = w.stage.field.seconds;
            let seen = w.stage.field.camera.project(point, now);
            let [x, y] = seen.unwrap_or([-10.0, -10.0]);
            let place = Position {
                origin: [x, y, 0.0],
                ..Position::default()
            };
            c.set_position(0, place)?;
            OK
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Position {
        Position::at(x, y)
    }

    #[test]
    fn a_camera_flies_and_the_usual_one_comes_back() {
        let mut camera = Camera::default();
        camera.follows(at(1.0, 2.0));
        assert_eq!(camera.place(0.0).origin, [1.0, 2.0, 0.0]);
        camera.take(true, 0.0);
        // What the usual camera does is not asked about now.
        camera.follows(at(9.0, 9.0));
        assert_eq!(camera.place(0.0).origin, [1.0, 2.0, 0.0]);
        camera.fly(at(5.0, 2.0), 10.0, 4.0, false);
        assert_eq!(camera.place(10.0).origin, [1.0, 2.0, 0.0]);
        assert_eq!(camera.place(11.0).origin, [2.0, 2.0, 0.0]);
        assert_eq!(camera.place(20.0).origin, [5.0, 2.0, 0.0]);
        // Slow at both ends.
        camera.fly(at(9.0, 2.0), 20.0, 4.0, true);
        assert!(camera.place(21.0).origin[0] < 6.0);
        assert_eq!(camera.place(22.0).origin, [7.0, 2.0, 0.0]);
        camera.take(false, 30.0);
        camera.follows(at(0.0, 1.0));
        assert!(!camera.is_manual());
        assert_eq!(camera.place(30.0).origin, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn the_color_over_the_picture_fades() {
        let mut camera = Camera::default();
        camera.paint(0xff00_0000, 0.0, 0.0);
        assert_eq!(camera.color(0.0), [0.0, 0.0, 0.0, 1.0]);
        camera.paint(0x00ff_ffff, 1.0, 2.0);
        assert_eq!(camera.color(2.0), [0.5, 0.5, 0.5, 0.5]);
        assert_eq!(camera.color(9.0), [1.0, 1.0, 1.0, 0.0]);
    }

    #[test]
    fn points_are_found_on_the_screen() {
        let mut camera = Camera {
            view: [1.0, 0.75],
            ..Camera::default()
        };
        camera.put(Position::default());
        assert_eq!(camera.project(at(0.0, 10.0), 0.0), Some([0.5, 0.375]));
        let mut right = at(10.0, 10.0);
        right.origin[2] = 7.5;
        assert_eq!(camera.project(right, 0.0), Some([1.0, 0.75]));
        assert_eq!(camera.project(at(0.0, -10.0), 0.0), None);
    }
}

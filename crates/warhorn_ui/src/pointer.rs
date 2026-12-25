//! The mouse on a presentation that goes on over a scene: what it is on, what it
//! presses and drags, told to the triggers of the presentation.

use warhorn_script::Machine;
use warhorn_world::World;
use warhorn_world::overlays::{self, Kind};

use crate::{Action, Canvas};

/// What the buttons of the mouse did since the last time.
#[derive(Debug, Clone, Copy, Default)]
pub struct Buttons {
    /// Which were pressed: the left, the right and the middle one, as
    /// presentations count them.
    pub pressed: [bool; 3],
    /// Whether the left one is still down.
    pub held: bool,
}

/// What the mouse was doing on the presentation.
#[derive(Debug, Default)]
pub struct Pointer {
    hovered: Option<usize>,
    /// The slider whose handle is held.
    sliding: Option<usize>,
}

impl Pointer {
    /// The overlay that the mouse is on.
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// The overlay that the mouse means at a point of the canvas: whatever can
    /// be pressed there, or else what is drawn there. Words never come before
    /// what is under them. An estimate.
    pub fn over(machine: &Machine<World>, canvas: &Canvas, point: [f32; 2]) -> Option<usize> {
        if let Some(Action::Overlay(id, _)) = canvas.at(point).map(|area| area.action) {
            return Some(id);
        }
        let shown = machine.host.ui.presentation.as_ref()?;
        let words = |id: usize| {
            (shown.overlays.get(id)).is_some_and(|o| matches!(o.kind, Kind::Text | Kind::TextBox))
        };
        let [x, y] = point;
        let found = canvas.hovers.iter().rev().find(|(id, min, max)| {
            !words(*id) && (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&y)
        });
        found.map(|(id, ..)| *id)
    }

    /// Tells the presentation what the mouse at `point` does on `canvas`, which
    /// shows it. Returns whether the presentation was told anything.
    pub fn act(
        &mut self,
        machine: &mut Machine<World>,
        canvas: &Canvas,
        point: Option<[f32; 2]>,
        buttons: Buttons,
    ) -> bool {
        let mut told = false;
        // Scripts ask where the mouse is while they are told what it did.
        if let Some(point) = point {
            machine.host.ui.mouse = point;
        }
        let over = point.and_then(|p| Self::over(machine, canvas, p));
        if over != self.hovered {
            if let Some(left) = std::mem::replace(&mut self.hovered, over) {
                overlays::point_at(machine, left, true);
                told = true;
            }
            if let Some(entered) = over {
                overlays::point_at(machine, entered, false);
                told = true;
            }
        }
        for (number, pressed) in (0..).zip(buttons.pressed) {
            if pressed && let Some(overlay) = over {
                overlays::press_on(machine, overlay, number);
                told = true;
            }
        }
        let [clicked, ..] = buttons.pressed;
        if !buttons.held && !clicked {
            self.sliding = None;
        }
        let Some(point) = point else {
            return told;
        };
        if clicked {
            let grabbed = canvas.rails.iter().rev().find(|r| r.contains(point));
            self.sliding = grabbed.map(|rail| rail.overlay);
        }
        if let Some(slider) = self.sliding {
            let rail = canvas.rails.iter().find(|r| r.overlay == slider);
            let shown = machine.host.ui.presentation.as_ref();
            let now = shown.and_then(|p| p.overlays.get(slider)).map(|o| o.value);
            if let Some(value) = rail.map(|rail| rail.value(point[0]))
                && now != Some(value)
            {
                overlays::change(machine, slider, value);
                told = true;
            }
        } else if clicked
            && let Some(Action::Overlay(id, value)) = canvas.at(point).map(|area| area.action)
        {
            overlays::change(machine, id, value);
            told = true;
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use warhorn_data::Module;
    use warhorn_formats::text::{Named, Operation, Presentation, Trigger};
    use warhorn_script::op;

    use super::*;
    use crate::{Area, Rail};

    const REGISTER: i64 = 1 << 56;

    fn step(opcode: u32, arguments: &[i64]) -> Operation {
        Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        }
    }

    /// An image button, a slider and a list. Its triggers note what they are
    /// told: the overlay and the value in registers 10 and 11 with the number of
    /// changes in 12, and pointing and pressing in 13 to 16.
    fn machine() -> Machine<World> {
        let on = |interval, operations| Trigger {
            interval,
            operations,
        };
        let record = Presentation {
            id: "prsnt_probe".to_owned(),
            flags: 0,
            mesh: "none".to_owned(),
            triggers: vec![
                on(
                    -60.0,
                    vec![
                        step(op::presentation_set_duration, &[100]),
                        step(op::create_image_button_overlay, &[REGISTER, 0, 0]),
                        step(op::create_slider_overlay, &[REGISTER | 1, 0, 10]),
                        step(op::create_listbox_overlay, &[REGISTER | 2, 0, 0]),
                    ],
                ),
                on(
                    -62.0,
                    vec![
                        step(op::store_trigger_param_1, &[REGISTER | 10]),
                        step(op::store_trigger_param_2, &[REGISTER | 11]),
                        step(op::val_add, &[REGISTER | 12, 1]),
                        step(op::overlay_set_val, &[REGISTER | 10, REGISTER | 11]),
                        step(op::set_fixed_point_multiplier, &[1000]),
                        step(op::mouse_get_position, &[1]),
                        step(op::position_get_x, &[REGISTER | 17, 1]),
                    ],
                ),
                on(
                    -63.0,
                    vec![
                        step(op::store_trigger_param_1, &[REGISTER | 13]),
                        step(op::store_trigger_param_2, &[REGISTER | 14]),
                    ],
                ),
                on(
                    -64.0,
                    vec![
                        step(op::store_trigger_param_1, &[REGISTER | 15]),
                        step(op::store_trigger_param_2, &[REGISTER | 16]),
                    ],
                ),
            ],
        };
        let module = Module {
            presentations: vec![record],
            strings: vec![Named {
                id: "str_none".to_owned(),
                text: String::new(),
            }],
            ..Module::default()
        };
        let mut machine = warhorn_world::campaign(Arc::new(module), 1);
        overlays::start(&mut machine, 0).unwrap();
        machine
    }

    /// The button on the left, the slider in the middle, the list on the right.
    fn canvas() -> Canvas {
        let mut canvas = Canvas::default();
        for (id, left) in [(0, 0.1), (1, 0.4), (2, 0.7)] {
            (canvas.hovers).push((id, [left, 0.1], [left + 0.2, 0.2]));
        }
        for (id, value, left) in [(0, 0, 0.1), (2, 3, 0.7)] {
            canvas.areas.push(Area {
                min: [left, 0.1],
                max: [left + 0.2, 0.2],
                action: Action::Overlay(id, value),
            });
        }
        canvas.rails.push(Rail {
            overlay: 1,
            from: 0.4,
            length: 0.2,
            min: [0.39, 0.1],
            max: [0.61, 0.2],
            bounds: [0, 10],
        });
        canvas
    }

    fn noted(machine: &Machine<World>, at: usize) -> i64 {
        machine.state.registers[at]
    }

    #[test]
    fn a_press_is_told_with_where_the_mouse_is() {
        let (mut machine, canvas, mut pointer) = (machine(), canvas(), Pointer::default());
        let press = Buttons {
            pressed: [true, false, false],
            held: true,
        };
        assert!(pointer.act(&mut machine, &canvas, Some([0.75, 0.15]), press));
        assert_eq!([10, 11, 12].map(|at| noted(&machine, at)), [2, 3, 1]);
        // Over it now, and pressed with the left button.
        assert_eq!([13, 14, 15, 16].map(|at| noted(&machine, at)), [2, 0, 2, 0]);
        assert_eq!(noted(&machine, 17), 750);
        assert_eq!(pointer.hovered(), Some(2));
        // Holding it still is no new press.
        let held = Buttons {
            held: true,
            ..Buttons::default()
        };
        assert!(!pointer.act(&mut machine, &canvas, Some([0.75, 0.15]), held));
        // Leaving is told.
        assert!(pointer.act(&mut machine, &canvas, Some([0.95, 0.5]), Buttons::default()));
        assert_eq!([13, 14].map(|at| noted(&machine, at)), [2, 1]);
        assert_eq!(noted(&machine, 12), 1);
        assert!(machine.report.faults.is_empty(), "{:?}", machine.report);
    }

    #[test]
    fn a_slider_is_dragged() {
        let (mut machine, canvas, mut pointer) = (machine(), canvas(), Pointer::default());
        let press = Buttons {
            pressed: [true, false, false],
            held: true,
        };
        let held = Buttons {
            held: true,
            ..Buttons::default()
        };
        pointer.act(&mut machine, &canvas, Some([0.44, 0.15]), press);
        assert_eq!([10, 11, 12].map(|at| noted(&machine, at)), [1, 2, 1]);
        // It goes on beyond the ends and away from the bar while it is held.
        pointer.act(&mut machine, &canvas, Some([0.9, 0.6]), held);
        assert_eq!([11, 12].map(|at| noted(&machine, at)), [10, 2]);
        pointer.act(&mut machine, &canvas, Some([0.95, 0.6]), held);
        assert_eq!(noted(&machine, 12), 2);
        // Let go, it stays.
        pointer.act(&mut machine, &canvas, Some([0.4, 0.15]), Buttons::default());
        assert_eq!([11, 12].map(|at| noted(&machine, at)), [10, 2]);
    }
}

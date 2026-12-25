//! Who has the mouse in a scene: the fight, or a presentation that goes on over
//! it and that the player answers with the mouse.

use bevy::input::mouse::MouseButton;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use warhorn_mission::fight::Fight;
use warhorn_mission::props::Campaign;
use warhorn_render::Library;
use warhorn_ui::{Buttons, Canvas, Hud, Pointer, Style, to_screen};

use crate::console::Console;

/// Frames after the mouse has been given back in which its movement does not
/// turn the view: what gathered while it was free is not meant.
const SETTLING: u8 = 2;

const BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

#[derive(Resource, Default)]
pub struct SceneMouse {
    /// A presentation has it.
    taken: bool,
    /// It has just been given back, and a button is still down.
    released: bool,
    settling: u8,
    /// The cursor was caught before it was taken.
    caught: bool,
    pointer: Pointer,
    /// Where it is, as the screens count, while it is taken.
    pub point: Option<[f32; 2]>,
    /// What the presentation looks like, while it has the mouse.
    pub canvas: Canvas,
}

impl SceneMouse {
    /// Whether a presentation has it.
    pub fn is_taken(&self) -> bool {
        self.taken
    }

    /// Whether the buttons and the wheel mean nothing to the fight.
    pub fn is_busy(&self) -> bool {
        self.taken || self.released
    }

    /// Whether the view stays where it is.
    pub fn holds_view(&self) -> bool {
        self.taken || self.settling > 0
    }

    /// The overlay that the mouse is on.
    pub fn hovered(&self) -> Option<usize> {
        self.pointer.hovered().filter(|_| self.taken)
    }
}

/// The presentation of the scene as the HUD shows it, with nothing else.
fn sheet(campaign: &Campaign, point: Option<[f32; 2]>) -> Hud {
    Hud {
        presentation: campaign.0.host.ui.presentation.clone(),
        pointer: point,
        ..Hud::default()
    }
}

/// Gives the mouse to a presentation that wants it, tells it what the mouse
/// does, and gives it back.
#[allow(clippy::too_many_arguments)]
pub fn answer(
    fight: Option<Res<Fight>>,
    campaign: Option<ResMut<Campaign>>,
    buttons: Res<ButtonInput<MouseButton>>,
    console: Option<Res<Console>>,
    style: Option<Res<Style>>,
    library: Option<Res<Library>>,
    mut window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut mouse: ResMut<SceneMouse>,
) {
    mouse.settling = mouse.settling.saturating_sub(1);
    if mouse.released && !buttons.any_pressed(BUTTONS) {
        mouse.released = false;
    }
    let wants = campaign.as_ref().is_some_and(|c| {
        let shown = c.0.host.ui.presentation.as_ref();
        shown.is_some_and(|p| p.over_scene && p.takes_mouse && !p.is_over())
    });
    let wants = wants && fight.as_ref().is_some_and(|f| !f.paused);
    let (window, cursor) = &mut *window;
    if wants != mouse.taken {
        // Screens that cover the scene have the cursor as they like it.
        let covered = fight.is_none_or(|f| f.paused);
        mouse.taken = wants;
        mouse.pointer = Pointer::default();
        mouse.canvas = Canvas::default();
        if wants {
            mouse.caught = cursor.grab_mode != CursorGrabMode::None;
        } else {
            mouse.point = None;
            (mouse.released, mouse.settling) = (buttons.any_pressed(BUTTONS), SETTLING);
            if mouse.caught && !covered {
                (cursor.grab_mode, cursor.visible) = (CursorGrabMode::Locked, false);
            }
        }
    }
    if !mouse.taken {
        return;
    }
    if cursor.grab_mode != CursorGrabMode::None || !cursor.visible {
        (cursor.grab_mode, cursor.visible) = (CursorGrabMode::None, true);
    }
    let (Some(mut campaign), Some(style), Some(library)) = (campaign, style, library) else {
        return;
    };
    if console.is_some_and(|c| c.is_open()) {
        return;
    }
    let point = window.cursor_position().map(|p| to_screen(window, p));
    mouse.point = point;
    let canvas = style.canvas(&sheet(&campaign, point), &library);
    let done = Buttons {
        pressed: BUTTONS.map(|b| buttons.just_pressed(b)),
        held: buttons.pressed(MouseButton::Left),
    };
    // Scripts may be told nothing, and then the campaign has not changed.
    let machine = &mut campaign.bypass_change_detection().0;
    if mouse.pointer.act(machine, &canvas, point, done) {
        campaign.set_changed();
    }
    mouse.canvas = canvas;
}

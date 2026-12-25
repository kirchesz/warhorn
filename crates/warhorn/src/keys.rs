//! Tells the scripts which keys and buttons are held and were pressed, by the
//! numbers that they use. Nothing is held while the console is open, while a
//! name is typed, while the window is not in front, and what was held when
//! another screen or scene came up has to be pressed anew.

use std::collections::BTreeSet;
use std::mem::{Discriminant, discriminant};

use bevy::input::InputSystems;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_mission::fight::Fight;
use warhorn_mission::props::Campaign;
use warhorn_ui::{Screen, WindowUi};
use warhorn_world::keys::{LEFT_BUTTON, RIGHT_BUTTON, WHEEL_DOWN, WHEEL_UP};
use warhorn_world::screens::Ui;

use crate::console::Console;
use crate::hand::Hand;
use crate::play::Play;

/// The keys of the keyboard and their numbers for scripts, which are the scan
/// codes.
const CODES: &[(KeyCode, i64)] = &[
    (KeyCode::Escape, 1),
    (KeyCode::Digit1, 2),
    (KeyCode::Digit2, 3),
    (KeyCode::Digit3, 4),
    (KeyCode::Digit4, 5),
    (KeyCode::Digit5, 6),
    (KeyCode::Digit6, 7),
    (KeyCode::Digit7, 8),
    (KeyCode::Digit8, 9),
    (KeyCode::Digit9, 10),
    (KeyCode::Digit0, 11),
    (KeyCode::Minus, 12),
    (KeyCode::Equal, 13),
    (KeyCode::Backspace, 14),
    (KeyCode::Tab, 15),
    (KeyCode::KeyQ, 16),
    (KeyCode::KeyW, 17),
    (KeyCode::KeyE, 18),
    (KeyCode::KeyR, 19),
    (KeyCode::KeyT, 20),
    (KeyCode::KeyY, 21),
    (KeyCode::KeyU, 22),
    (KeyCode::KeyI, 23),
    (KeyCode::KeyO, 24),
    (KeyCode::KeyP, 25),
    (KeyCode::BracketLeft, 26),
    (KeyCode::BracketRight, 27),
    (KeyCode::Enter, 28),
    (KeyCode::ControlLeft, 29),
    (KeyCode::KeyA, 30),
    (KeyCode::KeyS, 31),
    (KeyCode::KeyD, 32),
    (KeyCode::KeyF, 33),
    (KeyCode::KeyG, 34),
    (KeyCode::KeyH, 35),
    (KeyCode::KeyJ, 36),
    (KeyCode::KeyK, 37),
    (KeyCode::KeyL, 38),
    (KeyCode::Semicolon, 39),
    (KeyCode::Quote, 40),
    (KeyCode::Backquote, 41),
    (KeyCode::ShiftLeft, 42),
    (KeyCode::Backslash, 43),
    (KeyCode::KeyZ, 44),
    (KeyCode::KeyX, 45),
    (KeyCode::KeyC, 46),
    (KeyCode::KeyV, 47),
    (KeyCode::KeyB, 48),
    (KeyCode::KeyN, 49),
    (KeyCode::KeyM, 50),
    (KeyCode::Comma, 51),
    (KeyCode::Period, 52),
    (KeyCode::Slash, 53),
    (KeyCode::ShiftRight, 54),
    (KeyCode::NumpadMultiply, 55),
    (KeyCode::AltLeft, 56),
    (KeyCode::Space, 57),
    (KeyCode::CapsLock, 58),
    (KeyCode::F1, 59),
    (KeyCode::F2, 60),
    (KeyCode::F3, 61),
    (KeyCode::F4, 62),
    (KeyCode::F5, 63),
    (KeyCode::F6, 64),
    (KeyCode::F7, 65),
    (KeyCode::F8, 66),
    (KeyCode::F9, 67),
    (KeyCode::F10, 68),
    (KeyCode::NumLock, 69),
    (KeyCode::ScrollLock, 70),
    (KeyCode::Numpad7, 71),
    (KeyCode::Numpad8, 72),
    (KeyCode::Numpad9, 73),
    (KeyCode::NumpadSubtract, 74),
    (KeyCode::Numpad4, 75),
    (KeyCode::Numpad5, 76),
    (KeyCode::Numpad6, 77),
    (KeyCode::NumpadAdd, 78),
    (KeyCode::Numpad1, 79),
    (KeyCode::Numpad2, 80),
    (KeyCode::Numpad3, 81),
    (KeyCode::Numpad0, 82),
    (KeyCode::NumpadDecimal, 83),
    (KeyCode::F11, 87),
    (KeyCode::F12, 88),
    (KeyCode::NumpadEnter, 156),
    (KeyCode::ControlRight, 157),
    (KeyCode::NumpadDivide, 181),
    (KeyCode::AltRight, 184),
    (KeyCode::Home, 199),
    (KeyCode::ArrowUp, 200),
    (KeyCode::PageUp, 201),
    (KeyCode::ArrowLeft, 203),
    (KeyCode::ArrowRight, 205),
    (KeyCode::End, 207),
    (KeyCode::ArrowDown, 208),
    (KeyCode::PageDown, 209),
    (KeyCode::Insert, 210),
    (KeyCode::Delete, 211),
    (KeyCode::SuperLeft, 219),
    (KeyCode::SuperRight, 220),
    (KeyCode::ContextMenu, 221),
];

/// The number of a key for scripts, or -1.
pub fn code(key: KeyCode) -> i64 {
    let found = CODES.iter().find(|(k, _)| *k == key);
    found.map_or(-1, |(_, code)| *code)
}

/// The key of a number, if it is one of the keyboard.
pub fn key(number: i64) -> Option<KeyCode> {
    let found = CODES.iter().find(|(_, code)| *code == number);
    found.map(|(key, _)| *key)
}

fn button(button: MouseButton) -> i64 {
    match button {
        MouseButton::Left => LEFT_BUTTON,
        MouseButton::Right => RIGHT_BUTTON,
        MouseButton::Middle => 226,
        MouseButton::Back => 227,
        MouseButton::Forward => 228,
        MouseButton::Other(other) => 229 + i64::from(other.min(2)),
    }
}

/// Systems that look at the keys that the game heeds come after this.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Listening;

/// Everything that shows the screens or a scene of the game needs this, once.
pub struct KeysPlugin;

impl Plugin for KeysPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, listen.in_set(Listening).after(InputSystems));
    }
}

pub fn hear(app: &mut App) {
    if !app.is_plugin_added::<KeysPlugin>() {
        app.add_plugins(KeysPlugin);
    }
}

/// What the player looks at. When it is another, keys have to be pressed anew.
type Looked = Option<(Discriminant<Screen>, Option<i64>)>;

/// What the keyboard and the mouse have done since the last frame.
#[derive(Default)]
struct Input {
    held: BTreeSet<i64>,
    /// What went down just now.
    struck: Vec<i64>,
    /// How the wheel turned: up is positive.
    turns: f32,
}

#[derive(Default)]
struct Ears {
    looked: Looked,
    /// What is held that was held before something else came up.
    stale: BTreeSet<i64>,
}

impl Ears {
    /// Tells the scripts what was done. `deaf`: nothing of it is meant for the
    /// game. `moved`: another screen or scene has come up.
    fn hear(&mut self, ui: &mut Ui, input: &Input, deaf: bool, moved: bool) {
        ui.begin_frame();
        if moved || deaf {
            ui.keys.clear();
            self.stale.clone_from(&input.held);
        }
        if deaf {
            return;
        }
        let Input {
            held,
            struck,
            turns,
        } = input;
        self.stale
            .retain(|c| held.contains(c) && !struck.contains(c));
        let up: Vec<i64> = (ui.keys.down())
            .filter(|c| !held.contains(c) || self.stale.contains(c))
            .collect();
        up.into_iter().for_each(|c| ui.keys.release(c));
        for &c in struck {
            ui.keys.press(c);
            // Pressed and let go within the frame.
            if !held.contains(&c) {
                ui.keys.release(c);
            }
        }
        for &c in held.difference(&self.stale) {
            ui.keys.hold(c);
        }
        if *turns != 0.0 {
            let way = if *turns > 0.0 { WHEEL_UP } else { WHEEL_DOWN };
            ui.keys.press(way);
            ui.keys.release(way);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn listen(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Option<Res<AccumulatedMouseScroll>>,
    console: Option<Res<Console>>,
    hand: Option<Res<Hand>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    play: Option<Res<Play>>,
    fight: Option<Res<Fight>>,
    mut ui: Option<ResMut<WindowUi>>,
    mut campaign: Option<ResMut<Campaign>>,
    mut ears: Local<Ears>,
) {
    let session = ui.as_deref().map(|ui| &ui.session);
    let looked = session.map(|s| {
        let shown = s.machine.host.ui.presentation.as_ref();
        let shown = shown.filter(|p| !p.over_scene).map(|p| p.id);
        (discriminant(&s.screen), shown)
    });
    let typing = session.is_some_and(|s| s.is_naming());
    // A hand moves the keys of a window that need not be in front.
    let away = hand.is_none() && window.is_some_and(|w| !w.focused);
    let deaf = console.is_some_and(|c| c.is_open()) || typing || away;
    let moved = looked != ears.looked || fight.is_some_and(|f| f.is_added());
    ears.looked = looked;

    // The campaign is in the scene or in the session.
    let lent = play.is_some_and(|p| p.is_lent());
    let machine = match (ui.as_mut(), campaign.as_mut()) {
        (Some(ui), _) if !lent => &mut ui.bypass_change_detection().session.machine,
        (_, Some(campaign)) => &mut campaign.bypass_change_detection().0,
        _ => return,
    };
    let input = Input {
        held: (keys.get_pressed().map(|k| code(*k)))
            .chain(mouse.get_pressed().map(|b| button(*b)))
            .filter(|c| *c >= 0)
            .collect(),
        struck: (keys.get_just_pressed().map(|k| code(*k)))
            .chain(mouse.get_just_pressed().map(|b| button(*b)))
            .filter(|c| *c >= 0)
            .collect(),
        turns: scroll.map_or(0.0, |s| s.delta.y),
    };
    ears.hear(&mut machine.host.ui, &input, deaf, moved);
}
#[cfg(test)]
mod tests {
    use super::*;

    fn input(held: &[i64], struck: &[i64]) -> Input {
        Input {
            held: held.iter().copied().collect(),
            struck: struck.to_vec(),
            turns: 0.0,
        }
    }

    fn down(ui: &Ui) -> Vec<i64> {
        ui.keys.down().collect()
    }

    #[test]
    fn every_key_has_its_own_number() {
        let numbers: BTreeSet<i64> = CODES.iter().map(|(_, code)| *code).collect();
        assert_eq!(numbers.len(), CODES.len());
        let keys: std::collections::HashSet<KeyCode> = CODES.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys.len(), CODES.len());
        assert_eq!(code(KeyCode::KeyW), 17);
        assert_eq!(code(KeyCode::F13), -1);
        assert_eq!(key(207), Some(KeyCode::End));
    }

    #[test]
    fn keys_count_as_up_while_they_are_not_for_the_game() {
        let (mut ears, mut ui) = (Ears::default(), Ui::default());
        ears.hear(&mut ui, &input(&[17], &[17]), false, false);
        assert!(ui.keys.is_down(17) && ui.keys.is_clicked(17));
        // The console opens, and a letter is typed into it.
        ears.hear(&mut ui, &input(&[17, 31], &[31]), true, false);
        assert!(down(&ui).is_empty() && !ui.keys.is_clicked(31));
        // It closes while both are still held: nothing comes back.
        ears.hear(&mut ui, &input(&[17, 31], &[]), false, false);
        assert!(down(&ui).is_empty());
        // One is let go and pressed again.
        ears.hear(&mut ui, &input(&[31], &[]), false, false);
        ears.hear(&mut ui, &input(&[31, 17], &[17]), false, false);
        assert_eq!(down(&ui), [17]);
        assert!(ui.keys.is_clicked(17));
    }

    #[test]
    fn keys_have_to_be_pressed_anew_on_another_screen() {
        let (mut ears, mut ui) = (Ears::default(), Ui::default());
        ears.hear(&mut ui, &input(&[57], &[57]), false, false);
        ears.hear(&mut ui, &input(&[57], &[]), false, true);
        assert!(down(&ui).is_empty() && !ui.keys.is_clicked(57));
        ears.hear(&mut ui, &input(&[57], &[]), false, false);
        assert!(down(&ui).is_empty());
        // Let go and pressed again within one frame.
        ears.hear(&mut ui, &input(&[57], &[57]), false, false);
        assert_eq!(down(&ui), [57]);
    }

    #[test]
    fn the_wheel_and_a_tap_are_presses_that_are_not_held() {
        let (mut ears, mut ui) = (Ears::default(), Ui::default());
        let turned = Input {
            turns: -1.0,
            ..input(&[], &[224])
        };
        ears.hear(&mut ui, &turned, false, false);
        assert!(ui.keys.is_clicked(WHEEL_DOWN) && ui.keys.is_clicked(224));
        assert!(down(&ui).is_empty() && !ui.keys.is_clicked(WHEEL_UP));
    }

    #[test]
    fn a_window_that_is_not_in_front_hears_nothing() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(Campaign::new(Default::default(), false))
            .add_systems(Update, listen);
        let window = Window {
            focused: true,
            ..default()
        };
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyW);
        app.update();
        let held = |app: &App| down(&app.world().resource::<Campaign>().0.host.ui);
        assert_eq!(held(&app), [17]);
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        app.update();
        assert!(held(&app).is_empty());
    }
}

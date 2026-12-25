//! `--hand`: moves the mouse and presses keys by a script, to try the windows
//! without a player. The mouse of the computer stays where it is.

use std::path::PathBuf;
use std::str::FromStr;

use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKeyCode, keyboard_input_system};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel, mouse_button_input_system};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::PrimaryWindow;
use bevy::winit::WinitSettings;

/// Seconds before the first step, for the textures.
const SETTLING: f32 = 2.0;
/// Seconds between two steps.
const PACE: f32 = 0.12;
/// Seconds after a picture is asked for and after the last step.
const EXPOSURE: f32 = 0.5;

const KEYS: &[(&str, KeyCode)] = &[
    ("Escape", KeyCode::Escape),
    ("Tab", KeyCode::Tab),
    ("Space", KeyCode::Space),
    ("Control", KeyCode::ControlLeft),
    ("W", KeyCode::KeyW),
    ("A", KeyCode::KeyA),
    ("S", KeyCode::KeyS),
    ("D", KeyCode::KeyD),
    ("F", KeyCode::KeyF),
    ("I", KeyCode::KeyI),
    ("P", KeyCode::KeyP),
    ("C", KeyCode::KeyC),
    ("N", KeyCode::KeyN),
    ("R", KeyCode::KeyR),
    ("Plus", KeyCode::Equal),
    ("Minus", KeyCode::Minus),
    ("0", KeyCode::Digit0),
    ("F1", KeyCode::F1),
    ("F2", KeyCode::F2),
    ("F3", KeyCode::F3),
    ("Backspace", KeyCode::Backspace),
    ("Console", KeyCode::Backquote),
    ("Enter", KeyCode::Enter),
    ("Up", KeyCode::ArrowUp),
    ("Down", KeyCode::ArrowDown),
    ("Left", KeyCode::ArrowLeft),
    ("Right", KeyCode::ArrowRight),
    ("Shift", KeyCode::ShiftLeft),
    ("End", KeyCode::End),
    ("B", KeyCode::KeyB),
    ("H", KeyCode::KeyH),
    ("M", KeyCode::KeyM),
    ("1", KeyCode::Digit1),
    ("2", KeyCode::Digit2),
];

/// A key by its name, or by the number that scripts use for it: `#207`.
fn by_name(text: &str) -> Option<KeyCode> {
    if let Some(number) = text.strip_prefix('#') {
        return crate::keys::key(number.parse().ok()?);
    }
    let found = KEYS.iter().find(|(name, _)| *name == text);
    found.map(|(_, key)| *key)
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// Parts of the window from its upper left corner.
    At(Vec2),
    Down,
    Up,
    /// The right button goes down and up.
    RightDown,
    RightUp,
    Press(KeyCode),
    Release(KeyCode),
    Wheel(f32),
    Letter(char),
    Wait(f32),
    Shot(PathBuf),
}

/// What the hand does, one step after another.
#[derive(Debug, Clone, PartialEq)]
pub struct Script(Vec<Step>);

impl FromStr for Script {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut steps = Vec::new();
        for word in text.split_whitespace() {
            let wrong = || format!("{word:?} is not a step");
            let number = |text: &str| text.parse::<f32>().map_err(|_| wrong());
            let (name, rest) = word.split_once('=').unwrap_or((word, ""));
            let key = || by_name(rest).ok_or_else(wrong);
            match name {
                "at" => {
                    let (x, y) = rest.split_once(',').ok_or_else(wrong)?;
                    steps.push(Step::At(Vec2::new(number(x)?, number(y)?)));
                }
                "click" => steps.extend([Step::Down, Step::Up]),
                "down" => steps.push(Step::Down),
                "up" => steps.push(Step::Up),
                "rclick" => steps.extend([Step::RightDown, Step::RightUp]),
                "rdown" => steps.push(Step::RightDown),
                "rup" => steps.push(Step::RightUp),
                "key" => steps.extend([Step::Press(key()?), Step::Release(key()?)]),
                "hold" => steps.push(Step::Press(key()?)),
                "free" => steps.push(Step::Release(key()?)),
                "wheel" => steps.push(Step::Wheel(number(rest)?)),
                // The steps are divided by spaces.
                "type" => {
                    let letters = rest.chars().map(|c| if c == '+' { ' ' } else { c });
                    steps.extend(letters.map(Step::Letter));
                }
                "wait" => steps.push(Step::Wait(number(rest)?)),
                "shot" if !rest.is_empty() => steps.push(Step::Shot(rest.into())),
                _ => return Err(wrong()),
            }
        }
        Ok(Self(steps))
    }
}

/// What someone who reads the keyboard letter by letter hears.
fn struck(window: Entity, key: Key, code: KeyCode, text: Option<char>) -> KeyboardInput {
    KeyboardInput {
        key_code: code,
        logical_key: key,
        state: ButtonState::Pressed,
        text: text.map(|t| t.to_string().into()),
        repeat: false,
        window,
    }
}

pub struct HandPlugin(pub Script);

#[derive(Resource)]
pub struct Hand {
    steps: std::vec::IntoIter<Step>,
    wait: f32,
    /// Where the mouse is, in parts of the window.
    at: Option<Vec2>,
    /// Where the mouse of the computer is.
    real: Option<Vec2>,
}

impl Plugin for HandPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Hand {
            steps: self.0.0.clone().into_iter(),
            wait: SETTLING,
            at: None,
            real: None,
        })
        // Goes on when the window is not in front.
        .insert_resource(WinitSettings::continuous())
        // Before whoever looks at the keys, or a press might be missed.
        .add_systems(
            PreUpdate,
            act.in_set(InputSystems)
                .after(keyboard_input_system)
                .after(mouse_button_input_system),
        )
        .add_systems(PostUpdate, give_back);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn act(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut hand: ResMut<Hand>,
    mut window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut wheel: MessageWriter<MouseWheel>,
    mut typed: MessageWriter<KeyboardInput>,
    mut exit: MessageWriter<AppExit>,
) {
    hand.wait -= time.delta_secs();
    if hand.wait <= 0.0 {
        hand.wait = PACE;
        match hand.steps.next() {
            Some(Step::At(at)) => hand.at = Some(at),
            Some(Step::Down) => mouse.press(MouseButton::Left),
            Some(Step::Up) => mouse.release(MouseButton::Left),
            Some(Step::RightDown) => mouse.press(MouseButton::Right),
            Some(Step::RightUp) => mouse.release(MouseButton::Right),
            Some(Step::Press(key)) => {
                keys.press(key);
                let meaning = match key {
                    KeyCode::Escape => Some(Key::Escape),
                    KeyCode::Tab => Some(Key::Tab),
                    KeyCode::Enter => Some(Key::Enter),
                    KeyCode::Backspace => Some(Key::Backspace),
                    KeyCode::ArrowUp => Some(Key::ArrowUp),
                    KeyCode::ArrowDown => Some(Key::ArrowDown),
                    _ => None,
                };
                if let Some(meaning) = meaning {
                    typed.write(struck(window.0, meaning, key, None));
                }
            }
            Some(Step::Letter(letter)) => {
                let key = Key::Character(letter.to_string().into());
                let code = KeyCode::Unidentified(NativeKeyCode::Unidentified);
                typed.write(struck(window.0, key, code, Some(letter)));
            }
            Some(Step::Release(key)) => keys.release(key),
            Some(Step::Wheel(y)) => {
                wheel.write(MouseWheel {
                    unit: MouseScrollUnit::Line,
                    x: 0.0,
                    y,
                    window: window.0,
                    phase: bevy::input::touch::TouchPhase::Moved,
                });
            }
            Some(Step::Wait(seconds)) => hand.wait = seconds,
            Some(Step::Shot(path)) => {
                hand.wait = EXPOSURE;
                (commands.spawn(Screenshot::primary_window())).observe(save_to_disk(path));
            }
            None => {
                exit.write(AppExit::Success);
            }
        }
    }
    // Without a sign of a change, or the mouse of the computer would be moved.
    let window = window.1.bypass_change_detection();
    hand.real = window.physical_cursor_position();
    let size = window.physical_size().as_vec2();
    window.set_physical_cursor_position(hand.at.map(|at| (at * size).as_dvec2()));
}

fn give_back(hand: Res<Hand>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    let window = window.bypass_change_detection();
    window.set_physical_cursor_position(hand.real.map(|at| at.as_dvec2()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_script() {
        let script: Script = "at=0.5,0.25 click key=I shot=a.png".parse().unwrap();
        assert_eq!(script.0.len(), 6);
        assert_eq!(script.0[0], Step::At(Vec2::new(0.5, 0.25)));
        assert_eq!(script.0[3], Step::Press(KeyCode::KeyI));
        let script: Script = "type=a+b".parse().unwrap();
        assert_eq!(script.0[1], Step::Letter(' '));
        assert!("jump".parse::<Script>().is_err());
        assert!("key=Q".parse::<Script>().is_err());
        let script: Script = "hold=#207 rdown free=#207".parse().unwrap();
        assert_eq!(script.0[0], Step::Press(KeyCode::End));
        assert!("key=#999".parse::<Script>().is_err());
    }
}

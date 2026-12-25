//! The menu of the game itself, the saved games and the boxes with questions.

use crate::canvas::bounds;
use crate::markup::Spot;
use crate::parts::{AMBER, INK, Painter, SHORT};
use crate::session::{Action, Choices, Question, Stand, TAKEN, Wish};
use crate::text::Align;

/// A line of a menu: its place, the key of its text, the text without the
/// files, and what it does. Those that do nothing yet are faint.
type Line = (&'static str, &'static str, &'static str, Option<Wish>);

const MAIN: [Line; 8] = [
    (
        "initial_tutorial_button",
        "ui_start_tutorial",
        "Play Tutorial",
        Some(Wish::Tutorial),
    ),
    (
        "initial_start_new_game_button",
        "ui_start_a_new_game",
        "Start a New Game",
        Some(Wish::New),
    ),
    (
        "initial_resume_game_button",
        "ui_restore_a_saved_game",
        "Load Game",
        Some(Wish::Loads),
    ),
    (
        "initial_multiplayer_button",
        "ui_multiplayer",
        "Multiplayer",
        None,
    ),
    (
        "initial_custom_battle_button",
        "ui_custom_battle",
        "Custom Battle",
        None,
    ),
    (
        "initial_options_button",
        "ui_options",
        "Options",
        Some(Wish::Options),
    ),
    ("initial_credits_button", "ui_credits", "Credits", None),
    (
        "initial_quit_button",
        "ui_exit_to_windows",
        "Exit",
        Some(Wish::Quit),
    ),
];

const ESCAPE: [Line; 6] = [
    (
        "escape_return_button",
        "ui_return_to_game",
        "Return to Game",
        Some(Wish::Continue),
    ),
    (
        "escape_options_button",
        "ui_options",
        "Options",
        Some(Wish::Options),
    ),
    (
        "escape_save_exit_button",
        "ui_save_and_exit",
        "Save & Exit",
        Some(Wish::SaveAndQuit),
    ),
    (
        "escape_save_button",
        "ui_save",
        "Save",
        Some(Wish::SaveAgain),
    ),
    (
        "escape_save_as_button",
        "ui_save_as",
        "Save As",
        Some(Wish::Saves),
    ),
    (
        "escape_exit_button",
        "ui_quit_without_saving",
        "Quit without Saving",
        Some(Wish::Quit),
    ),
];

/// Darkens the parchment behind the places of saved games.
const SHADE: [f32; 4] = [0.05, 0.05, 0.08, 0.6];
const SHADE_EDGE: f32 = 0.014;
/// Saved games beside each other.
const ACROSS: usize = 3;

impl Painter<'_> {
    pub fn system(&mut self, choices: &Choices) {
        match choices.stand {
            Stand::Main => {
                self.back("main_menu_nord");
                self.logo("initial_game_logo");
                self.lines(&MAIN, choices);
                let version = format!("Warhorn {}", env!("CARGO_PKG_VERSION"));
                let spot = self.markup.spot("initial_version_info");
                let spot = Spot {
                    at: [spot.at[0] - 0.02, spot.at[1]],
                    size: [0.0; 2],
                    flags: 0x8,
                    ..spot
                };
                self.label(&spot, &version);
            }
            Stand::Escape => {
                self.texture("escape_menu");
                self.logo("escape_game_logo");
                self.lines(&ESCAPE, choices);
            }
            Stand::Slots => self.slots(choices),
            Stand::Options => {
                if let Some(sheet) = &choices.sheet {
                    self.options(choices, sheet);
                }
            }
        }
    }

    fn logo(&mut self, name: &str) {
        let spot = self.markup.spot(name);
        self.stretched("warrider_logo", spot.at, spot.max(), 1.0);
    }

    fn lines(&mut self, lines: &[Line], choices: &Choices) {
        for &(spot, key, usual, wish) in lines {
            let spot = self.markup.spot(spot);
            let text = self.say(key, usual);
            let wish = wish.filter(|w| choices.line(*w).is_some());
            self.link(&spot, &text, wish.map(Action::Wish));
        }
    }

    fn slots(&mut self, choices: &Choices) {
        self.back("load_window");
        let number = |name: &str, usual| self.markup.number(name, usual);
        let corner = [
            number("save_b_save_x", 0.015),
            number("save_b_save_y", 0.51),
        ];
        let step = [
            number("save_b_save_x_a", 0.32),
            number("save_b_save_y_a", 0.21),
        ];
        let height = number("save_b_save_size_y", 0.2);
        let size = number("save_b_save_t_s", 0.03);
        let name = [number("save_t_name_x", 0.05), number("save_t_name_y", 0.12)];
        let info = [number("save_t_info_x", 0.05), number("save_t_info_y", 0.07)];
        let usual = self.markup.color("save_b_save_t_c").unwrap_or(INK);
        let lit = self.markup.color("save_b_save_t_h_c").unwrap_or(AMBER);
        let games = (choices.lines.iter())
            .filter(|(_, wish)| matches!(wish, Wish::Save(_) | Wish::Load(_)));
        for (at, (text, wish)) in games.enumerate() {
            let place = [
                corner[0] + (at % ACROSS) as f32 * step[0],
                corner[1] - (at / ACROSS) as f32 * step[1],
            ];
            let mut max = [place[0] + step[0] - 0.01, place[1] + height];
            let over = self.hovers(place, max);
            let mesh = if over {
                "restore_game_panel_down"
            } else {
                "restore_game_panel"
            };
            if let Some(mesh) = self.meshes.mesh(mesh) {
                let (_, [_, high]) = bounds(mesh, [0.0; 2], [1.0; 2]);
                let part = height / high.max(1e-6);
                // The panel lets the parchment through, and the text is light.
                let (low, high) = bounds(mesh, place, [part; 2]);
                let inner = [low[0] + SHADE_EDGE, low[1] + SHADE_EDGE];
                let outer = [high[0] - SHADE_EDGE, high[1] - SHADE_EDGE];
                self.canvas.rect(inner, outer, SHADE);
                self.canvas.mesh(mesh, place, [part; 2], 1.0);
                max = bounds(mesh, place, [part; 2]).1;
            }
            let color = if over { lit } else { usual };
            let text = text.split_once(": ").map_or(text.as_str(), |(_, t)| t);
            let (title, rest) = text.split_once(TAKEN).unwrap_or((text, ""));
            for (text, off, size) in [(title, name, size), (rest, info, size * 0.7)] {
                let at = [place[0] + off[0], place[1] + off[1]];
                let limit = max[0] - at[0] - 0.02;
                self.squeezed(text, at, [size; 2], limit, Align::Left, color);
            }
            self.canvas.area(place, max, Action::Wish(*wish));
        }
        let back = choices.line(Wish::Menu).map(|_| Action::Wish(Wish::Menu));
        let text = self.say("ui_cancel", "Cancel");
        let spot = self.markup.spot("save_b_cancel");
        self.button_at(SHORT, &spot, &text, back);
    }

    /// A box over everything else.
    pub fn question(&mut self, question: &Question) {
        const CORNER: [f32; 2] = [0.25, 0.2];
        const HEIGHT: f32 = 0.05;
        /// The text stays between the ornaments.
        const ROOM: f32 = 0.42;
        let max = [CORNER[0] + 0.5, CORNER[1] + 0.436];
        if self.meshes.mesh("message_window").is_some() {
            self.stretched("message_window", CORNER, max, 1.0);
        } else {
            self.canvas.rect(CORNER, max, [0.80, 0.73, 0.58, 1.0]);
        }
        if !question.title.is_empty() {
            let spot = self.markup.spot("yes_no_text_title").moved(CORNER);
            self.label(&spot, &question.title);
        }
        let mut spot = self.markup.spot("yes_no_text_question").moved(CORNER);
        let extra = (spot.size[0] - ROOM).max(0.0);
        spot.at[0] += extra / 2.0;
        spot.size[0] -= extra;
        // Long texts may begin higher and go down to the buttons.
        let lines = crate::text::wrap(
            self.font,
            &question.text,
            crate::text::scale(spot.letters[1]),
            spot.size[0],
        );
        let spot = if lines.len() > 8 {
            Spot {
                at: [spot.at[0], CORNER[1] + 0.12],
                size: [spot.size[0], 0.27],
                flags: spot.flags | 1,
                ..spot
            }
        } else {
            spot
        };
        self.passage(&spot, &question.text, INK);
        let answers: &[(&str, &str, &str, bool)] = if question.asks() {
            &[
                ("yes_no_button1", "ui_yes", "Yes", true),
                ("yes_no_button2", "ui_no", "No", false),
            ]
        } else {
            &[("yes_no_button", "ui_ok", "OK", true)]
        };
        for &(name, key, usual, answer) in answers {
            let mut spot = self.markup.spot(name).moved(CORNER);
            spot.height = HEIGHT;
            let text = self.say(key, usual);
            self.button_at(SHORT, &spot, &text, Some(Action::Answer(answer)));
        }
    }
}

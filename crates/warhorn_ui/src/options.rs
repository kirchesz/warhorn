//! The window with the options. What there is to choose, and what that does, is
//! up to whoever opens it. The places were measured in pictures of the
//! original.

use crate::markup::Spot;
use crate::parts::{INK, Painter, SHORT};
use crate::session::{Action, Choices, Wish};
use crate::text::Align;

/// The pages: the key of their name, the usual name and the pictures of the tab.
pub const PAGES: [(&str, &str, &str); 3] = [
    ("ui_general_options", "General Options", "ui_general_op"),
    ("ui_video_options", "Video Options", "ui_video_op"),
    ("ui_controls", "Controls", "ui_control"),
];

/// The list of the window that can be moved.
const LIST: usize = 0;

/// Something that can be set.
#[derive(Debug, Clone, PartialEq)]
pub enum Knob {
    /// From 0 to 1, with a word beside it.
    Slider(f32, String),
    Check(bool),
    /// One of a few things, with arrows on both sides.
    Pick(String),
    /// The same as a box to press.
    List(String),
    /// Nothing to set, only words.
    Words(String),
    /// The same with a button that would change them.
    Fixed(String, String),
}

/// A line of the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub name: String,
    pub knob: Knob,
    /// Lines without an effect are faint and cannot be changed.
    pub works: bool,
    /// Whether there is some room above it.
    pub apart: bool,
}

/// The page that is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub page: usize,
    /// The first line that can be seen.
    pub top: usize,
    pub settings: Vec<Setting>,
    /// What the box beside the page says, under its title.
    pub aside: Option<[String; 2]>,
}

/// How something is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Less,
    More,
    /// To a part of the slider in percent.
    To(u8),
}

/// The middle of the first line, the way to the next one, the room above those
/// that stand apart, and where the last one may be.
const FIRST: f32 = 0.6320;
/// How much lower the first page begins.
const LOWER: f32 = 0.0045;
const STEP: f32 = 0.0401;
const APART: f32 = 0.0195;
const LAST: f32 = 0.060;
/// How far below the middle of a line its letters stand, for their size.
const FOOT: f32 = 0.25;
const LETTERS: f32 = 0.0259;
const TITLES: f32 = 0.0270;
const FAINT: f32 = 0.45;
/// The middle of the handle at both ends of a slider.
const SLIDE: [f32; 2] = [0.4406, 0.6453];

impl Sheet {
    /// The middles of the lines that can be seen from `top`.
    fn places(&self, top: usize) -> Vec<f32> {
        let mut y = FIRST - if self.page == 0 { LOWER } else { 0.0 };
        let mut places = Vec::new();
        for (at, setting) in self.settings.iter().enumerate().skip(top) {
            if at > top {
                y -= STEP + if setting.apart { APART } else { 0.0 };
            }
            if y < LAST {
                break;
            }
            places.push(y);
        }
        places
    }

    /// The last line that the page can begin with.
    pub fn most(&self) -> usize {
        let count = self.settings.len();
        let all = |top: &usize| top + self.places(*top).len() >= count;
        (0..count).find(all).unwrap_or(0)
    }
}

impl Painter<'_> {
    pub fn options(&mut self, choices: &Choices, sheet: &Sheet) {
        self.back("options_window");
        // The open page covers the tabs of the others.
        let tabs = PAGES.iter().enumerate();
        let (open, others): (Vec<_>, Vec<_>) = tabs.partition(|(at, _)| *at == sheet.page);
        for (at, (key, usual, mesh)) in others.into_iter().chain(open) {
            if at == sheet.page {
                self.stretched("ui_options_bg", [0.03, 0.028], [0.9675, 0.668], 1.0);
            }
            let left = 0.0315 + at as f32 * 0.2195;
            let (min, max) = ([left, 0.6480], [left + 0.2205, 0.7140]);
            let kind = match at == sheet.page {
                true => "on",
                false if self.hovers(min, max) => "hl",
                false => "off",
            };
            self.stretched(&format!("{mesh}_{kind}"), min, max, 1.0);
            let place = [(min[0] + max[0]) / 2.0, 0.6765];
            let text = self.say(key, usual);
            self.squeezed(&text, place, [TITLES; 2], 0.19, Align::Center, INK);
            if at != sheet.page {
                self.canvas.area(min, max, Action::Wish(Wish::Page(at)));
            }
        }
        let logo = self.markup.spot("options_game_logo").size;
        let size = if logo[0] > 0.0 { logo } else { [0.24, 0.06] };
        let corner = [
            self.markup.number("options_game_logo_pos_x", 0.72),
            self.markup.number("options_game_logo_pos_y", 0.66),
        ];
        let end = [corner[0] + size[0], corner[1] + size[1]];
        self.stretched("warrider_logo", corner, end, 1.0);

        let places = sheet.places(sheet.top);
        for (line, y) in places.iter().enumerate() {
            let at = sheet.top + line;
            self.setting(at, &sheet.settings[at], *y);
        }
        let track = [[0.7324, 0.0535], [0.7617, 0.6410]];
        let page = [[0.033, 0.03], [0.77, 0.66]];
        let (count, most) = (sheet.settings.len(), sheet.most());
        if most == 0 {
            self.stretched("scrollbar", track[0], track[1], 1.0);
        }
        self.strip(LIST, sheet.top, page, track, [count, count - most, 1]);

        if let Some([title, text]) = &sheet.aside {
            let place = [0.8727, 0.6070];
            self.squeezed(title, place, [0.0252; 2], 0.17, Align::Center, INK);
            self.stretched("button_drop", [0.7836, 0.5602], [0.9586, 0.5844], 0.6);
            let faint = [INK[0], INK[1], INK[2], FAINT];
            let place = [0.8715, 0.5680];
            self.squeezed(text, place, [0.0155; 2], 0.15, Align::Center, faint);
        }
        let done = choices.line(Wish::Menu).map(|_| Action::Wish(Wish::Menu));
        let spot = Spot {
            at: [
                self.markup.number("options_done_button_posx", 0.80),
                self.markup.number("options_done_button_posy", 0.04) - 0.0015,
            ],
            height: 0.0514,
            ..Spot::default()
        };
        let text = self.say("ui_done", "Done");
        self.button_at(SHORT, &spot, "", done);
        self.squeezed(
            &text,
            [0.8775, 0.0530],
            [0.0277; 2],
            0.14,
            Align::Center,
            INK,
        );
    }

    fn setting(&mut self, at: usize, setting: &Setting, y: f32) {
        let turn = |how| Action::Wish(Wish::Turn(at, how));
        let fade = if setting.works { 1.0 } else { FAINT };
        let ink = [INK[0], INK[1], INK[2], fade];
        let picture = if setting.works { 1.0 } else { 0.6 };
        let checks = matches!(setting.knob, Knob::Check(_));
        let left = if checks { 0.0850 } else { 0.0555 };
        // Long lines are smaller, but not narrower.
        const ROOM: f32 = 0.3135;
        let long = crate::text::width(self.font, &setting.name, crate::text::scale(LETTERS));
        let size = LETTERS * (ROOM / long.max(1e-6)).min(1.0);
        let place = [left, y - size * FOOT];
        (self.canvas).line(
            self.font,
            &setting.name,
            place,
            crate::text::scale(size),
            Align::Left,
            ink,
        );
        let middle = [0.5438, y - 0.0205 * FOOT];
        match &setting.knob {
            Knob::Slider(part, note) => {
                let (min, max) = ([0.4240, y - 0.0103], [0.6632, y + 0.0103]);
                self.stretched("slider_hor", min, max, picture);
                let x = SLIDE[0] + (SLIDE[1] - SLIDE[0]) * part.clamp(0.0, 1.0);
                let (low, high) = ([x - 0.0110, y - 0.0205], [x + 0.0110, y + 0.0205]);
                self.stretched("handle_hor", low, high, picture);
                let place = [0.6680, y - 0.0190 * FOOT];
                self.squeezed(note, place, [0.0177; 2], 0.065, Align::Left, ink);
                if setting.works {
                    self.canvas.slides.push(Slide {
                        setting: at,
                        min: [min[0], y - 0.0180],
                        max: [max[0], y + 0.0180],
                        ends: SLIDE,
                    });
                }
            }
            Knob::Check(on) => {
                let (min, max) = ([0.0550, y - 0.0106], [0.0758, y + 0.0106]);
                let mesh = if *on { "checkbox_on" } else { "checkbox_off" };
                self.stretched(mesh, min, max, picture);
                if setting.works {
                    let end = [left + long * size / LETTERS, y + 0.0150];
                    self.canvas
                        .area([min[0], y - 0.0150], end, turn(Turn::More));
                }
            }
            Knob::Pick(text) => {
                self.stretched(
                    "cb_ui_title_panel",
                    [0.4235, y - 0.0195],
                    [0.6640, y + 0.0195],
                    picture,
                );
                for (from, to, name, how) in [
                    (0.3800, 0.4225, "l", Turn::Less),
                    (0.6675, 0.7085, "r", Turn::More),
                ] {
                    let (min, max) = ([from, y - 0.0185], [to, y + 0.0185]);
                    let lit = setting.works && self.hovers(min, max);
                    let kind = if lit { "hl" } else { "d" };
                    let mesh = format!("cb_ui_comp_arrow_{name}_{kind}");
                    self.stretched(&mesh, min, max, picture);
                    if setting.works {
                        self.canvas.area(min, max, turn(how));
                    }
                }
                self.squeezed(text, middle, [0.0203; 2], 0.205, Align::Center, ink);
            }
            Knob::List(text) => {
                let (min, max) = ([0.4180, y - 0.0176], [0.6710, y + 0.0176]);
                let lit = setting.works && self.hovers(min, max);
                let mesh = if lit { "button_drop_hl" } else { "button_drop" };
                self.stretched(mesh, min, max, picture);
                self.squeezed(text, middle, [0.0202; 2], 0.20, Align::Center, ink);
                if setting.works {
                    self.canvas.area(min, max, turn(Turn::More));
                }
            }
            Knob::Fixed(text, button) => {
                let place = [0.4255, y - LETTERS * FOOT];
                self.squeezed(text, place, [LETTERS; 2], 0.115, Align::Left, ink);
                let place = [0.5510, y - 0.0160];
                self.button(SHORT, button, place, 0.0310, [None; 2], None);
            }
            Knob::Words(text) => {
                self.squeezed(text, middle, [LETTERS; 2], 0.24, Align::Center, ink);
            }
        }
    }
}

/// A slider that the mouse can hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    pub setting: usize,
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// Where the handle is at nothing and at all.
    pub ends: [f32; 2],
}

impl Slide {
    /// Where the mouse has moved the handle to.
    pub fn at(&self, x: f32) -> Turn {
        let [from, to] = self.ends;
        let part = ((x - from) / (to - from)).clamp(0.0, 1.0);
        Turn::To((part * 100.0).round() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(count: usize) -> Sheet {
        let setting = Setting {
            name: "Volume".to_owned(),
            knob: Knob::Check(true),
            works: true,
            apart: false,
        };
        Sheet {
            settings: vec![setting; count],
            ..Sheet::default()
        }
    }

    #[test]
    fn a_page_ends_with_its_last_line() {
        assert_eq!(sheet(15).most(), 0);
        let sheet = sheet(20);
        assert_eq!(sheet.most(), 5);
        assert_eq!(sheet.places(5).len(), 15);
        assert_eq!(super::tests::sheet(0).most(), 0);
    }

    #[test]
    fn sliders_follow_the_mouse() {
        let slide = Slide {
            setting: 0,
            min: [0.0; 2],
            max: [1.0; 2],
            ends: [0.4, 0.6],
        };
        assert_eq!(slide.at(0.1), Turn::To(0));
        assert_eq!(slide.at(0.5), Turn::To(50));
        assert_eq!(slide.at(0.9), Turn::To(100));
    }
}

//! What all windows are made of: words, buttons, lists that can be moved and
//! boxes beside the mouse. The proportions were measured in pictures of the
//! original.

use std::collections::HashMap;

use warhorn_data::{Font, Resources};
use warhorn_formats::brf;

use crate::canvas::{Canvas, Picture, Strip, bounds};
use crate::desk::Words;
use crate::markup::{Markup, Spot};
use crate::session::{Action, Popup, Remark};
use crate::text::{Align, line_height, scale, width, wrap};

pub(crate) const INK: [f32; 4] = [0.06, 0.04, 0.01, 1.0];
pub(crate) const LIGHT: [f32; 4] = [0.95, 0.90, 0.80, 1.0];
pub(crate) const WHITE: [f32; 4] = [1.0; 4];
pub(crate) const DARK: [f32; 4] = [0.05, 0.04, 0.03, 1.0];
pub(crate) const RED: [f32; 4] = [1.0, 0.10, 0.08, 1.0];
pub(crate) const AMBER: [f32; 4] = [1.0, 0.62, 0.20, 1.0];
/// Text of buttons under the mouse, if the file says nothing about it.
pub(crate) const HOVER: [f32; 4] = [0.16, 0.42, 0.0, 1.0];

/// How high the meshes of buttons are without their edges.
const BUTTON_HEIGHT: f32 = 0.0726;
const SQUARE_HEIGHT: f32 = 0.0755;
/// The size of the text on a button, and how much a button has for all of its
/// letters: many of them are smaller, whatever their width.
const BUTTON_TEXT: f32 = 0.65;
const BUTTON_LETTERS: f32 = 1.34;
/// How far above the middle of a button the middle of its letters is.
const BUTTON_RISE: f32 = 0.05;
/// How wide the text on a button can be.
const BUTTON_ROOM: f32 = 0.86;
/// How visible buttons are that do nothing now.
const FAINT: f32 = 0.45;
const FAINT_FRAME: f32 = 0.6;
/// How far below the top of its box a text begins that hangs from it.
const HANGS: f32 = 0.031;

/// Where interface meshes come from.
pub trait Meshes {
    /// The mesh by its name.
    fn mesh(&self, name: &str) -> Option<&brf::Mesh>;

    /// All the parts of a model.
    fn model(&self, name: &str) -> Vec<&brf::Mesh> {
        self.mesh(name).into_iter().collect()
    }
}

impl Meshes for Resources {
    fn mesh(&self, name: &str) -> Option<&brf::Mesh> {
        Resources::mesh(self, name)
    }

    fn model(&self, name: &str) -> Vec<&brf::Mesh> {
        Resources::model(self, name, 0)
    }
}

/// Meshes that buttons are made of, by how long they are.
pub(crate) const SHORT: &str = "short_button";
pub(crate) const MEDIUM: &str = "medium_button";
pub(crate) const LONG: &str = "longer_button";
/// For a single sign. The mesh called `square_button` shows an empty part of
/// its texture.
const SQUARE: &str = "button1_up";
const SQUARE_LIT: &str = "button1_hl";

pub(crate) struct Painter<'a> {
    pub canvas: Canvas,
    pub font: &'a Font,
    pub meshes: &'a dyn Meshes,
    pub markup: &'a Markup,
    pub words: &'a HashMap<String, String>,
    /// Where the mouse is.
    pub pointer: Option<[f32; 2]>,
}

/// What is written in a box beside the mouse.
pub(crate) type Note = (String, [f32; 4], f32);

impl Painter<'_> {
    pub fn hovers(&self, min: [f32; 2], max: [f32; 2]) -> bool {
        self.pointer
            .is_some_and(|[x, y]| (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&y))
    }

    /// The text of the original for a key.
    pub fn say(&self, key: &str, usual: &str) -> String {
        self.words
            .get(key)
            .map_or_else(|| usual.to_owned(), |t| t.trim().to_owned())
    }

    /// A mesh in its own place.
    pub fn picture(&mut self, name: &str) -> bool {
        match self.meshes.mesh(name) {
            Some(mesh) => {
                self.canvas.mesh(mesh, [0.0; 2], [1.0; 2], 1.0);
                true
            }
            None => false,
        }
    }

    /// A mesh stretched to a place.
    pub fn stretched(&mut self, name: &str, min: [f32; 2], max: [f32; 2], alpha: f32) -> bool {
        match self.meshes.mesh(name) {
            Some(mesh) => {
                self.canvas.fill(mesh, min, max, alpha);
                true
            }
            None => false,
        }
    }

    /// The whole screen behind a window.
    pub fn back(&mut self, name: &str) {
        if !self.stretched(name, [0.0; 2], [1.0, 0.75], 1.0) {
            let paper = [0.72, 0.64, 0.48, 1.0];
            self.canvas.rect([0.0; 2], [1.0, 0.75], paper);
        }
    }

    /// A texture that no mesh carries, on the whole screen.
    pub fn texture(&mut self, name: &str) {
        let picture = Picture::Material(name.to_owned());
        self.canvas.image(picture, [0.0; 2], [1.0, 0.75]);
    }

    /// One line in the place of a spot. Words that are too long are made
    /// narrower.
    pub fn label(&mut self, spot: &Spot, text: &str) {
        self.tinted(spot, text, spot.color.unwrap_or(INK));
    }

    pub fn tinted(&mut self, spot: &Spot, text: &str, color: [f32; 4]) {
        let ([left, y], [wide, _]) = (spot.at, spot.size);
        let (x, align) = if spot.is_centered() {
            (left + wide / 2.0, Align::Center)
        } else if spot.is_right() {
            (left + wide, Align::Right)
        } else {
            (left, Align::Left)
        };
        let room = if wide > 0.0 { wide } else { 1.0 };
        self.squeezed(text, [x, y], spot.letters, room, align, color);
    }

    /// One line that is no wider than `room`.
    pub fn squeezed(
        &mut self,
        text: &str,
        at: [f32; 2],
        [wide, high]: [f32; 2],
        room: f32,
        align: Align,
        color: [f32; 4],
    ) {
        let length = width(self.font, text, scale(wide)).max(1e-6);
        let wide = wide * (room / length).min(1.0);
        let scales = [scale(wide), scale(high)];
        self.canvas
            .letters(self.font, text, at, scales, align, color);
    }

    /// Words of a window in the place that the file gives them, moved from the
    /// corner of the part that they belong to.
    pub fn words(&mut self, words: &Words, corner: [f32; 2]) {
        let spot = self.markup.spot(words.spot).moved(corner);
        self.label(&spot, &words.text);
    }

    /// Lines in the place of a spot. Returns where the last one is.
    pub fn passage(&mut self, spot: &Spot, text: &str, color: [f32; 4]) -> f32 {
        let limit = spot.size[0];
        let mut size = spot.letters[1];
        let (first, room) = if spot.is_from_top() {
            (spot.max()[1] - HANGS, spot.size[1] - HANGS)
        } else {
            (spot.at[1], spot.at[1] - 0.1)
        };
        let mut lines = wrap(self.font, text, scale(size), limit);
        while (lines.len() as f32 - 1.0) * line_height(scale(size)) > room && size > 0.013 {
            size -= 0.001;
            lines = wrap(self.font, text, scale(size), limit);
        }
        let (x, align) = if spot.is_centered() {
            (spot.at[0] + limit / 2.0, Align::Center)
        } else {
            (spot.at[0], Align::Left)
        };
        let mut y = first;
        for line in &lines {
            self.squeezed(line, [x, y], [size; 2], limit, align, color);
            y -= line_height(scale(size));
        }
        y
    }

    /// A button with its left end at a point. Without an action it is faint.
    pub fn button(
        &mut self,
        mesh: &str,
        text: &str,
        at: [f32; 2],
        height: f32,
        [usual, lit]: [Option<[f32; 4]>; 2],
        action: Option<Action>,
    ) {
        let Some(shape) = self.meshes.mesh(mesh) else {
            // Without the files of the game only the words are left.
            let max = [at[0] + height * 3.0, at[1] + height];
            self.pressed(text, at, max, height, [usual, lit], action);
            return;
        };
        let part = height / BUTTON_HEIGHT;
        let (min, max) = bounds(shape, at, [part; 2]);
        let lights = action.is_some() && self.hovers(min, max);
        let down = self.meshes.mesh(&format!("{mesh}_down"));
        let shape = down.filter(|_| lights).unwrap_or(shape);
        let alpha = if action.is_some() { 1.0 } else { FAINT_FRAME };
        self.canvas.mesh(shape, at, [part; 2], alpha);
        self.pressed(text, min, max, height, [usual, lit], action);
    }

    /// A little button with a plus.
    pub fn plus(&mut self, at: [f32; 2], height: f32, action: Action) {
        let part = height / SQUARE_HEIGHT;
        let max = [at[0] + height, at[1] + height];
        let name = if self.hovers(at, max) {
            SQUARE_LIT
        } else {
            SQUARE
        };
        if let Some(mesh) = self.meshes.mesh(name) {
            self.canvas.mesh(mesh, at, [part; 2], 1.0);
        }
        let middle = [at[0] + height * 0.49, at[1] + height * 0.27];
        let size = scale(height * 0.8);
        (self.canvas).line(self.font, "+", middle, size, Align::Center, INK);
        self.canvas.area(at, max, action);
    }

    /// The words of a button and the place where it can be pressed.
    fn pressed(
        &mut self,
        text: &str,
        min: [f32; 2],
        max: [f32; 2],
        height: f32,
        [usual, lit]: [Option<[f32; 4]>; 2],
        action: Option<Action>,
    ) {
        let mut color = usual.unwrap_or(INK);
        if action.is_none() {
            color[3] *= FAINT;
        } else if self.hovers(min, max) {
            color = lit.unwrap_or(HOVER);
        }
        let long = max[0] - min[0];
        let count = text.chars().count().max(1) as f32;
        let size = (height * BUTTON_TEXT).min(long * BUTTON_LETTERS / count);
        let middle = (min[1] + max[1]) / 2.0 + height * BUTTON_RISE;
        let at = [(min[0] + max[0]) / 2.0, middle - size * 0.35];
        self.squeezed(
            text,
            at,
            [size; 2],
            long * BUTTON_ROOM,
            Align::Center,
            color,
        );
        if let Some(action) = action {
            self.canvas.area(min, max, action);
        }
    }

    /// The button of a spot.
    pub fn button_at(&mut self, mesh: &str, spot: &Spot, text: &str, action: Option<Action>) {
        let colors = [spot.color, spot.lit];
        self.button(mesh, text, spot.at, spot.height, colors, action);
    }

    /// Words that can be pressed, without a button around them.
    pub fn link(&mut self, spot: &Spot, text: &str, action: Option<Action>) {
        let (min, max) = (
            [spot.at[0], spot.at[1] - spot.letters[1] * 0.3],
            [spot.max()[0], spot.at[1] + spot.letters[1]],
        );
        let mut color = spot.color.unwrap_or(INK);
        match action {
            Some(action) => {
                if self.hovers(min, max) {
                    color = spot.lit.unwrap_or(HOVER);
                }
                self.canvas.area(min, max, action);
            }
            None => color[3] *= FAINT,
        }
        self.tinted(spot, text, color);
    }

    /// Lets a list be moved, and returns its first line. `shown` lines fit
    /// between the corners; `step` of them go with one turn of the wheel.
    pub fn strip(
        &mut self,
        list: usize,
        top: usize,
        [min, max]: [[f32; 2]; 2],
        track: [[f32; 2]; 2],
        [count, shown, step]: [usize; 3],
    ) -> usize {
        let most = count.saturating_sub(shown).next_multiple_of(step.max(1));
        if most == 0 {
            return 0;
        }
        let top = top.min(most);
        let (low, high) = (track[0], track[1]);
        self.stretched("scrollbar", low, high, 1.0);
        let length = high[1] - low[1];
        let handle = length * (shown as f32 / count as f32).clamp(0.08, 1.0);
        let end = high[1] - (length - handle) * top as f32 / most as f32;
        let inset = (high[0] - low[0]) * 0.2;
        let (from, to) = ([low[0] + inset, end - handle], [high[0] - inset, end]);
        if !self.stretched("scrollbar_handle", from, to, 1.0) {
            self.canvas.rect(from, to, INK);
        }
        self.canvas.strips.push(Strip {
            list,
            min,
            max,
            track,
            top,
            most,
            step,
        });
        top
    }

    /// Lines in a box near a point, wherever there is room for it.
    pub fn popup(&mut self, notes: &[Note], [x, y]: [f32; 2], back: [f32; 4]) {
        const EDGE: f32 = 0.010;
        let step = |size: f32| line_height(scale(size)) * 1.05;
        let inner = notes
            .iter()
            .map(|(text, _, size)| width(self.font, text, scale(*size)))
            .fold(0.0, f32::max);
        let size = [
            inner + EDGE * 2.6,
            notes.iter().map(|n| step(n.2)).sum::<f32>() + EDGE * 2.0,
        ];
        let left = if x + 0.02 + size[0] < 0.995 {
            x + 0.02
        } else {
            (x - 0.01 - size[0]).max(0.005)
        };
        let bottom = (y - size[1] / 2.0).clamp(0.005, (0.745 - size[1]).max(0.005));
        self.boxed(notes, [left, bottom], size, back);
    }

    fn boxed(&mut self, notes: &[Note], min: [f32; 2], size: [f32; 2], back: [f32; 4]) {
        const EDGE: f32 = 0.010;
        let max = [min[0] + size[0], min[1] + size[1]];
        self.canvas.rect(min, max, back);
        let mut rim = LIGHT;
        rim[3] = 0.6;
        const THIN: f32 = 0.0012;
        for (low, high) in [
            (min, [max[0], min[1] + THIN]),
            ([min[0], max[1] - THIN], max),
            (min, [min[0] + THIN, max[1]]),
            ([max[0] - THIN, min[1]], max),
        ] {
            self.canvas.rect(low, high, rim);
        }
        let mut y = max[1] - EDGE;
        for (text, color, size) in notes {
            y -= line_height(scale(*size)) * 1.05;
            let at = [(min[0] + max[0]) / 2.0, y + size * 0.15];
            self.canvas
                .line(self.font, text, at, scale(*size), Align::Center, *color);
        }
    }

    /// The menu of a party on the map, hanging from where the right button was
    /// pressed. How the original draws it was not looked at.
    pub fn map_menu(&mut self, popup: &Popup) {
        const LETTERS: f32 = 0.0210;
        const LINE: f32 = 0.030;
        const EDGE: f32 = 0.012;
        const BACK: [f32; 4] = [0.10, 0.10, 0.06, 0.92];
        let long = |(text, _): &(String, i64)| width(self.font, text, scale(LETTERS));
        let wide = popup.lines.iter().map(long).fold(0.0, f32::max) + EDGE * 2.0;
        let high = popup.lines.len() as f32 * LINE + EDGE;
        let left = popup.at[0].clamp(0.004, (0.996 - wide).max(0.004));
        let top = popup.at[1].clamp((high + 0.004).min(0.746), 0.746);
        self.canvas
            .rect([left, top - high], [left + wide, top], BACK);
        let mut y = top - EDGE / 2.0;
        for (at, (text, _)) in popup.lines.iter().enumerate() {
            let (min, max) = ([left, y - LINE], [left + wide, y]);
            let color = if self.hovers(min, max) { AMBER } else { LIGHT };
            let place = [left + EDGE, y - LINE + 0.008];
            self.canvas
                .line(self.font, text, place, scale(LETTERS), Align::Left, color);
            self.canvas.area(min, max, Action::Context(at));
            y -= LINE;
        }
    }

    /// What is known about something on the map, in a dark box around its
    /// place. The lines about troops are smaller and stand under each other.
    pub fn card(&mut self, remarks: &[Remark], [x, y]: [f32; 2]) {
        // Measured in a picture of the original.
        const SIZES: [f32; 2] = [0.0210, 0.0152];
        const STEPS: [f32; 2] = [0.0213, 0.0150];
        const EDGE: f32 = 0.0142;
        const HEAD: f32 = 0.0265;
        const FOOT: f32 = 0.0205;
        const LISTED: f32 = 0.25;
        const RISE: f32 = 0.023;
        const BACK: [f32; 4] = [0.10, 0.10, 0.06, 0.82];
        let size = |r: &Remark| SIZES[usize::from(r.listed)];
        let mut wide = 0.0f32;
        for remark in remarks {
            let long = width(self.font, &remark.text, scale(size(remark)));
            wide = wide.max(if remark.listed {
                (long + EDGE) / (1.0 - LISTED)
            } else {
                long + EDGE * 2.0
            });
        }
        // A line is as far from the one before it as that one is large.
        let step = |r: &Remark| STEPS[usize::from(r.listed)];
        let others = remarks.len().saturating_sub(1);
        let lines: f32 = remarks[..others].iter().map(step).sum();
        let high = lines + HEAD + FOOT * 0.7;
        let left = (x - wide / 2.0).clamp(0.004, (0.996 - wide).max(0.004));
        let top = (y + RISE).clamp((high + 0.004).min(0.746), 0.746);
        let (min, max) = ([left, top - high], [left + wide, top]);
        self.canvas.rect(min, max, BACK);
        self.corners(min, max);
        let mut y = max[1] - HEAD;
        for (at, remark) in remarks.iter().enumerate() {
            if at > 0 {
                y -= step(&remarks[at - 1]);
            }
            let (x, align) = if remark.listed {
                (min[0] + wide * LISTED, Align::Left)
            } else {
                ((min[0] + max[0]) / 2.0, Align::Center)
            };
            let scale = scale(size(remark));
            (self.canvas).line(self.font, &remark.text, [x, y], scale, align, remark.color);
        }
    }

    /// The ornaments in the corners of a box. Measured in pictures of the
    /// original, where their lines are as bright as 100 of 255. Colors are mixed
    /// in another way here, so the number is another one.
    pub fn corners(&mut self, min: [f32; 2], max: [f32; 2]) {
        const SIZE: f32 = 0.049;
        /// Their empty edge hangs over the box.
        const OVER: f32 = 0.0026;
        const FAINT: f32 = 0.2;
        let (left, low) = (min[0] - OVER, min[1] - OVER);
        let (right, high) = (max[0] + OVER - SIZE, max[1] + OVER - SIZE);
        for (name, [x, y]) in [
            ("frame_corner_a", [left, high]),
            ("frame_corner_b", [right, high]),
            ("frame_corner_c", [right, low]),
            ("frame_corner_d", [left, low]),
        ] {
            self.stretched(name, [x, y], [x + SIZE, y + SIZE], FAINT);
        }
    }

    /// The name of a place, with a wide dark edge, around the middle of its
    /// letters.
    pub fn sign(&mut self, text: &str, [x, y]: [f32; 2], size: f32, color: [f32; 4]) {
        const SHADE: [f32; 4] = [0.18, 0.16, 0.10, 1.0];
        let y = y - size * 0.25;
        let written = self.canvas.words.len();
        for step in 0..8 {
            let (sin, cos) = (step as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let at = [x + cos * size * 0.05, y + sin * size * 0.05];
            (self.canvas).line(self.font, text, at, scale(size), Align::Center, SHADE);
        }
        self.canvas.words.truncate(written);
        (self.canvas).line(self.font, text, [x, y], scale(size), Align::Center, color);
    }

    /// White words with a dark edge, for text over the world.
    pub fn outlined(
        &mut self,
        text: &str,
        [x, y]: [f32; 2],
        size: f32,
        align: Align,
        color: [f32; 4],
    ) {
        let off = size * 0.03;
        let shade = [0.0, 0.0, 0.0, 0.75 * color[3]];
        for (dx, dy) in [(off, -off), (-off, -off), (off, off), (-off, off)] {
            let at = [x + dx, y + dy];
            self.canvas
                .line(self.font, text, at, scale(size), align, shade);
        }
        // Only what can be read counts as written.
        let words = self.canvas.words.len().saturating_sub(4);
        if !text.is_empty() {
            self.canvas.words.truncate(words);
        }
        self.canvas
            .line(self.font, text, [x, y], scale(size), align, color);
    }
}

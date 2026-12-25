//! What is written over a scene: health, the shield, arrows and messages.

use std::collections::HashMap;

use bevy::ecs::resource::Resource;
use warhorn_data::Font;
use warhorn_world::overlays::Presentation;

use crate::canvas::{Canvas, Lie};
use crate::markup::Markup;
use crate::parts::{AMBER, Meshes, Painter, WHITE};
use crate::text::{Align, line_height, scale, width, wrap};

/// The mark of a weapon that is not loaded.
const DULL: [f32; 4] = [0.45, 0.06, 0.06, 1.0];

/// What is before the player, and what the action key does with it. Either may
/// be empty: things that are far away have only a name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Offer {
    pub name: String,
    pub action: String,
}

/// The state of whoever the player controls, and words over the scene.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct Hud {
    /// From 0 to 1.
    pub health: Option<f32>,
    pub horse: Option<f32>,
    pub shield: Option<f32>,
    pub shots: Option<i64>,
    /// The mesh of what is shot, if it has a picture of its own.
    pub missile: Option<String>,
    /// Whether the weapon has to be loaded first.
    pub empty: bool,
    /// Whoever aims sees where, and how far (radians) a shot may go astray.
    pub aim: Option<f32>,
    /// Where a blow comes from or a guard goes to: to the right and up.
    pub way: Option<[i8; 2]>,
    /// A line that stays until it is taken away.
    pub hint: String,
    /// What was told lately, the newest last.
    pub said: Vec<(String, [f32; 4])>,
    /// The lines of the menu with the orders, and whether each can be given.
    pub orders: Vec<(String, bool)>,
    /// A presentation of the module that goes on over the scene.
    pub presentation: Option<Presentation>,
    /// Where the mouse is, while the presentation takes it.
    pub pointer: Option<[f32; 2]>,
    /// The destructible prop that the player looks at: what is left of it, from
    /// 0 to 1, and the words below the bar.
    pub prop: Option<(f32, String)>,
    pub offer: Offer,
}

impl Painter<'_> {
    fn hud(&mut self, hud: &Hud) {
        let corner = self.markup.spot("game_ui_container").at;
        for (part, back, name) in [
            (hud.horse, "status_background_horse", "game_ui_horse"),
            (hud.health, "status_background_player", "game_ui_player"),
        ] {
            let Some(part) = part else { continue };
            let spot = self.markup.spot(name).moved(corner);
            self.stretched(back, spot.at, spot.max(), 1.0);
            let bar = self.markup.spot(&format!("{name}_health")).moved(corner);
            let max = [bar.at[0] + bar.size[0] * part.clamp(0.0, 1.0), bar.max()[1]];
            if part > 0.0 && !self.stretched("status_health_bar", bar.at, max, 1.0) {
                self.canvas.rect(bar.at, max, [0.8, 0.05, 0.03, 1.0]);
            }
        }
        if let Some((part, below)) = &hud.prop {
            // A little below the middle, 0.4 of the width, red, and black where
            // hit points are lost, and words on a dark plate below, as seen in
            // pictures of the original. The height, the size of the letters and
            // that of the plate are estimates.
            const SIZE: f32 = 0.022;
            let (low, high) = ([0.3, 0.319], [0.7, 0.331]);
            self.canvas.rect(low, high, [0.0, 0.0, 0.0, 1.0]);
            let max = [low[0] + (high[0] - low[0]) * part.clamp(0.0, 1.0), high[1]];
            if *part > 0.0 && !self.stretched("status_health_bar", low, max, 1.0) {
                self.canvas.rect(low, max, [0.8, 0.05, 0.03, 1.0]);
            }
            let half = width(self.font, below, scale(SIZE)) / 2.0 + 0.01;
            let plate = ([0.5 - half, 0.288], [0.5 + half, 0.313]);
            self.canvas.rect(plate.0, plate.1, [0.0, 0.0, 0.0, 0.72]);
            self.outlined(below, [0.5, 0.292], SIZE, Align::Center, WHITE);
        }
        if let Some(part) = hud.shield {
            // One picture for every fifth of its strength.
            let state = ((part * 5.0).ceil() * 20.0).clamp(20.0, 100.0);
            let at = self.markup.spot("game_ui_shield_status").moved(corner).at;
            if let Some(mesh) = self.meshes.mesh(&format!("status_shield_{state}")) {
                self.canvas.mesh(mesh, at, [1.0; 2], 1.0);
            }
        }
        if let Some(shots) = hud.shots {
            let at = self.markup.spot("game_ui_ammo_status").moved(corner).at;
            let missile = hud.missile.as_ref().map(|m| self.meshes.model(m));
            if let Some(parts) = missile.filter(|parts| !parts.is_empty()) {
                const HALF: f32 = 0.0275;
                let min = at.map(|v| v - HALF);
                let max = at.map(|v| v + HALF);
                self.canvas.icon(&parts, Lie::Blade, min, max);
            } else if let Some(mesh) = self.meshes.mesh("status_arrow") {
                self.canvas.mesh(mesh, at, [1.0; 2], 1.0);
            }
            if hud.empty {
                self.canvas
                    .dot([at[0] + 0.0175, at[1] - 0.0225], 0.004, DULL);
            }
            let spot = self.markup.spot("game_ui_ammo").moved(corner);
            let place = [spot.at[0] + 0.005, spot.at[1]];
            let text = shots.to_string();
            self.outlined(&text, place, spot.letters[1], Align::Left, WHITE);
        }
        if let Some(spread) = hud.aim {
            self.reticle(spread);
        }
        let arrow = match hud.way {
            Some([x, _]) if x > 0 => "arrow_right",
            Some([x, _]) if x < 0 => "arrow_left",
            Some([_, y]) if y > 0 => "arrow_up",
            Some(_) => "arrow_down",
            None => "",
        };
        if let Some(mesh) = self.meshes.mesh(arrow) {
            self.canvas.mesh(mesh, [0.5, 0.375], [1.0; 2], 1.0);
        }
        self.orders(&hud.orders);
        self.offer(&hud.offer);
        const SIZE: f32 = 0.022;
        let step = line_height(scale(SIZE)) * 1.1;
        if !hud.hint.is_empty() {
            let lines = wrap(self.font, &hud.hint, scale(SIZE), 0.6);
            for (at, line) in lines.iter().enumerate() {
                let y = 0.71 - at as f32 * step;
                self.outlined(line, [0.5, y], SIZE, Align::Center, WHITE);
            }
        }
        // Measured in a picture of the original.
        const SAID: f32 = 0.0187;
        let mut y = 0.0875;
        for (text, color) in hud.said.iter().rev() {
            for line in wrap(self.font, text, scale(SAID), 0.75).iter().rev() {
                self.outlined(line, [0.021, y], SAID, Align::Left, *color);
                y += 0.0192;
            }
        }
    }

    /// A dark plate with the name of something and below it what can be done
    /// with it. Measured in pictures of the original.
    fn offer(&mut self, offer: &Offer) {
        const NAME: f32 = 0.027;
        const ACTION: f32 = 0.035;
        const EDGE: f32 = 0.0105;
        const TOP: f32 = 0.2578;
        /// From the top of the plate to the feet of the first letters, from
        /// there to those of the next line, and to the end of the plate.
        const FIRST: f32 = 0.0288;
        const NEXT: f32 = 0.0365;
        const FEET: [f32; 2] = [0.0196, 0.0144];
        /// Half of the light comes through the plate of the original. Colors are
        /// mixed in another way here, so the number is another one.
        const BACK: [f32; 4] = [0.0, 0.0, 0.0, 0.65];
        let lines = [(&offer.name, NAME, WHITE), (&offer.action, ACTION, AMBER)];
        let lines = lines.into_iter().filter(|line| !line.0.is_empty());
        let lines: Vec<_> = lines.collect();
        if lines.is_empty() {
            return;
        }
        let long = |(text, size, _): &(&String, f32, _)| width(self.font, text, scale(*size));
        let half = lines.iter().map(long).fold(0.0, f32::max) / 2.0 + EDGE;
        let last = TOP - FIRST - NEXT * (lines.len() - 1) as f32;
        let (min, max) = (
            [0.5 - half, last - FEET[lines.len() - 1]],
            [0.5 + half, TOP],
        );
        self.canvas.rect(min, max, BACK);
        self.corners(min, max);
        let mut y = TOP - FIRST;
        for (text, size, color) in lines {
            (self.canvas).line(self.font, text, [0.5, y], scale(size), Align::Center, color);
            y -= NEXT;
        }
    }

    /// The circle that shows where a shot goes. Its parts move away from each
    /// other when that is less sure.
    fn reticle(&mut self, spread: f32) {
        const MIDDLE: [f32; 2] = [0.5, 0.375];
        const APART: f32 = 0.25;
        const FARTHEST: f32 = 0.05;
        let far = (spread * APART).min(FARTHEST);
        for (name, [x, y]) in [
            ("crosshair_up", [0.0, 1.0]),
            ("crosshair_left", [-0.87, -0.5]),
            ("crosshair_right", [0.87, -0.5]),
        ] {
            if let Some(mesh) = self.meshes.mesh(name) {
                let at = [MIDDLE[0] + x * far, MIDDLE[1] + y * far];
                self.canvas.mesh(mesh, at, [1.0; 2], 1.0);
            }
        }
        self.canvas.dot(MIDDLE, 0.0011, [0.75, 0.10, 0.08, 1.0]);
    }

    /// The menu with the orders, one box for each line.
    fn orders(&mut self, lines: &[(String, bool)]) {
        const TOP: f32 = 0.0125;
        const STEP: f32 = 0.0300;
        const BOX: [f32; 2] = [0.279, 0.0275];
        const LETTERS: f32 = 0.0208;
        const BACK: [f32; 4] = [0.0, 0.0, 0.0, 0.72];
        const RIM: [f32; 4] = [0.80, 0.78, 0.42, 1.0];
        const EDGE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
        const INK: [f32; 4] = [0.80, 0.80, 0.84, 1.0];
        let spot = self.markup.spot("game_ui_orders_container");
        let top = if spot.size[1] > 0.0 {
            spot.max()[1]
        } else {
            0.6
        } - TOP;
        for (at, (text, can)) in lines.iter().enumerate() {
            let max = [spot.at[0] + BOX[0], top - at as f32 * STEP];
            let min = [spot.at[0], max[1] - BOX[1]];
            self.canvas.rect(min, max, BACK);
            for (inset, color) in [(0.0, EDGE), (0.0008, RIM)] {
                self.rim(min, max, inset, color);
            }
            let mut color = INK;
            if !can {
                color[3] = 0.45;
            }
            let place = [min[0] + 0.0065, min[1] + 0.0088];
            let size = scale(LETTERS);
            (self.canvas).line(self.font, text, place, size, Align::Left, color);
        }
    }

    /// A thin frame inside a box.
    fn rim(&mut self, min: [f32; 2], max: [f32; 2], inset: f32, color: [f32; 4]) {
        const THIN: f32 = 0.0012;
        let (min, max) = (min.map(|v| v + inset), max.map(|v| v - inset));
        for (low, high) in [
            (min, [max[0], min[1] + THIN]),
            ([min[0], max[1] - THIN], max),
            (min, [min[0] + THIN, max[1]]),
            ([max[0] - THIN, min[1]], max),
        ] {
            self.canvas.rect(low, high, color);
        }
    }
}

/// What a scene shows over itself.
pub fn draw_hud(
    hud: &Hud,
    font: &Font,
    meshes: &dyn Meshes,
    markup: &Markup,
    words: &HashMap<String, String>,
    // The mesh resources of the module, for the pictures of presentations.
    resources: &[String],
) -> Canvas {
    let mut painter = Painter {
        canvas: Canvas::default(),
        font,
        meshes,
        markup,
        words,
        pointer: None,
    };
    painter.hud(hud);
    if let Some(shown) = &hud.presentation {
        painter.pointer = hud.pointer;
        painter.overlays(shown, resources);
        // Nothing can be pressed of one that leaves the mouse alone.
        if !shown.takes_mouse {
            painter.canvas.areas.clear();
            painter.canvas.rails.clear();
        }
    }
    painter.canvas
}

//! Draws the windows of the engine in the places that the file of the module
//! gives them. A few places that it does not give were measured in pictures of
//! the original.

use crate::canvas::{Picture, Stance};
use crate::desk::{
    ACROSS, Board, Button, Cell, Column, Content, Desk, LEFT, LEFT_BELOW, Press, Print, RIGHT,
    RIGHT_BELOW, Row, page_of,
};
use crate::markup::Spot;
use crate::parts::{AMBER, HOVER, INK, LIGHT, LONG, MEDIUM, Note, Painter, RED, SHORT, WHITE};
use crate::session::Action;
use crate::text::{Align, line_height, scale, width, wrap};
use warhorn_world::links;
use warhorn_world::windows::Window;

/// Rows of a bag that are shown at once. The last one is cut off.
const ROWS: usize = 7;
/// The size of a place for an item.
const SLOT: [f32; 2] = [0.0875, 0.0875];
/// The corners of a place that is so many times wider and higher than the
/// module says, from the same lower left corner. That is how figures and their
/// shadows are in pictures of the original at 1280x960. Why is not known.
fn grown(spot: Spot, times: [f32; 2]) -> [[f32; 2]; 2] {
    let [x, y] = spot.at;
    let [width, height] = spot.size;
    [spot.at, [x + width * times[0], y + height * times[1]]]
}

/// Behind a box with words.
const BOX: [f32; 4] = [0.03, 0.10, 0.05, 0.88];
/// How large the text in such a box is.
const NOTE: f32 = 0.02;
/// How large text is that the file gives no size.
const USUAL: f32 = 0.024;
/// The width of a button of the party list for each unit of its height.
const LIST_SCALE: f32 = 0.058;
/// How large the picture of a page is.
const PAGE_PICTURE: f32 = 0.35;
/// Where the letters of a line stand, as a part of its height.
const FLOOR: f32 = 0.22;
/// Names that lead to a page of the notes.
const LINK: [f32; 4] = [0.06, 0.06, 0.55, 1.0];

impl Painter<'_> {
    pub fn window(&mut self, desk: &Desk) {
        let board = &desk.board;
        match desk.window {
            Window::Trade(_) | Window::Loot(_) | Window::Bags(_) => self.bags(desk),
            Window::Party | Window::Exchange { .. } | Window::Give(_) | Window::Captives => {
                self.party(desk);
            }
            Window::Character(_) => self.person(board),
            Window::Notes(_) => self.pages(desk),
        }
    }

    fn complain(&mut self, board: &Board, at: [f32; 2]) {
        if let Some(why) = &board.complaint {
            let limit = 0.29;
            self.squeezed(
                why,
                at,
                [NOTE; 2],
                limit,
                Align::Center,
                [0.65, 0.05, 0.02, 1.0],
            );
        }
    }

    // The bags.

    fn bags(&mut self, desk: &Desk) {
        let board = &desk.board;
        self.back("inventory_window_b");
        for hinge in ["inv_hinge1", "inv_hinge2", "inv_hinge3", "inv_hinge4"] {
            let spot = self.markup.spot(hinge);
            self.stretched("inventory_window_hinge", spot.at, spot.max(), 1.0);
        }
        let shift = self.markup.number("inv_equipment_menu_x_a", 0.333_333);
        let equips = !board.worn[1].is_empty();
        if equips {
            let spot = self.markup.spot("inv_i_equipment_pangel_bg");
            self.stretched("inventory_equipment_panel", spot.at, spot.max(), 1.0);
        }
        let carries = desk.carried().is_some();
        if carries {
            // Wherever nothing else is, the item goes back.
            let all = [[-0.1; 2], [1.1, 0.85]];
            self.canvas
                .area(all[0], all[1], Action::Press(Press::LetGo));
            for (left, right, other) in [(0.0, shift, true), (1.0 - shift, 1.0, false)] {
                let action = Action::Press(Press::Side(other));
                self.canvas.area([left, 0.0], [right, 0.75], action);
            }
        }
        for (at, person) in ["inv_i_character", "inv_i_character2"].iter().enumerate() {
            if let Some(troop) = board.figures[at] {
                let shadow = ["inv_i_character_shadow", "inv_i_character_shadow2"][at];
                let shadow = self.markup.spot(shadow);
                self.shade(shadow);
                let spot = self.markup.spot(person);
                let [min, max] = grown(spot, [1.06, 1.08]);
                (self.canvas).figure(troop, Stance::Bags, min, max);
            }
        }
        // The cell under the mouse and what it says.
        let mut note = None;
        for (list, name) in [(LEFT, "2"), (RIGHT, "1")] {
            let Some(Column {
                content: Content::Cells(cells),
                ..
            }) = &board.lists[list]
            else {
                continue;
            };
            let outer = self.markup.spot(&format!("inv_sc_inventory{name}_outer"));
            let bar = self.markup.spot(&format!("inv_s_inventory{name}"));
            let height = self.markup.number("inv_visible_inventory_area", 0.598);
            let step = SLOT[1];
            let [left, top] = outer.at;
            let shown = ACROSS * ROWS;
            let first = self.strip(
                list,
                desk.tops[list],
                [[left, top - height], [bar.max()[0], top]],
                [bar.at, bar.max()],
                [cells.len(), shown, ACROSS],
            );
            let outside = self.canvas.enter();
            for (at, cell) in cells.iter().skip(first).take(shown).enumerate() {
                let x = left + (at % ACROSS) as f32 * SLOT[0];
                let y = top - (at / ACROSS + 1) as f32 * step;
                if cell.mesh.is_none() || cell.picked {
                    self.stretched("inv_slot", [x, y], [x + SLOT[0], y + step], 1.0);
                }
                note = note.or(self.cell(cell, [x, y], [SLOT[0], step], carries));
            }
            let right = left + ACROSS as f32 * SLOT[0];
            (self.canvas).leave(outside, [left, top - height], [right, top]);
        }
        let menu = self.markup.spot("inv_im_equipment_menu").at;
        let arms = [
            self.markup.number("inv_equipment_x", 0.2125),
            self.markup.number("inv_equipment_y", 0.2953),
        ];
        let armor = self.markup.number("inv_armor_x", 0.111);
        let horse = self.markup.number("inv_horse_y", 0.007);
        for (person, worn) in board.worn.iter().enumerate() {
            let left = menu[0] - person as f32 * shift;
            for (at, cell) in worn.iter().enumerate() {
                let hands = armor - SLOT[0];
                let (x, y) = match at {
                    0..=3 => (arms[0], arms[1] - at as f32 * SLOT[1]),
                    4..=6 => (armor, arms[1] - (at - 4) as f32 * SLOT[1]),
                    7 => (hands, arms[1] - SLOT[1]),
                    8 => (hands, horse),
                    _ => continue,
                };
                let corner = [left + x, menu[1] + y];
                if at == 8 && person == 0 {
                    // The shape of the horse looks the other way in the file.
                    const EDGE: f32 = 0.003;
                    let (min, max) = (
                        corner.map(|v| v + EDGE),
                        [corner[0] + SLOT[0] - EDGE, corner[1] + SLOT[1] - EDGE],
                    );
                    let outside = self.canvas.enter();
                    let panel = self.markup.spot("inv_i_equipment_pangel_bg");
                    self.stretched("inventory_equipment_panel", panel.at, panel.max(), 1.0);
                    self.canvas.mirror(min[0], max[0]);
                    self.canvas.leave(outside, min, max);
                }
                note = note.or(self.cell(cell, corner, SLOT, carries));
                let (key, usual, middle) = match at {
                    0 => ("ui_arms", "Arms", x + SLOT[0] / 2.0),
                    4 => ("ui_outfit", "Outfit", armor),
                    8 => ("ui_horse", "Horse", x + SLOT[0] / 2.0),
                    _ => continue,
                };
                let place = [left + middle, corner[1] + SLOT[1] + 0.006];
                let text = self.say(key, usual);
                self.squeezed(&text, place, [USUAL; 2], SLOT[0] * 1.5, Align::Center, INK);
            }
            let name = ["inv_t_armor_base", "inv_t_armor_base2"][person];
            let step = self.markup.number("inv_t_armor_y_a", 0.024);
            let spot = self.markup.spot(name);
            for (at, line) in board.armor[person].iter().enumerate() {
                self.label(&spot.moved([0.0, -(at as f32) * step]), line);
            }
        }
        for words in &board.words {
            self.words(words, [0.0; 2]);
        }
        self.complain(board, [0.5, 0.268]);
        for button in &board.buttons {
            self.window_button(button, SHORT, [0.0; 2]);
        }
        if let Some((facts, at)) = note {
            self.facts(facts, at);
        }
        self.carry(desk);
    }

    /// Draws a place for an item. Returns what is to be said about it, if the
    /// mouse is there.
    fn cell<'c>(
        &mut self,
        cell: &'c Cell,
        min: [f32; 2],
        size: [f32; 2],
        carries: bool,
    ) -> Option<(&'c [String], [f32; 2])> {
        const EDGE: f32 = 0.004;
        let max = [min[0] + size[0], min[1] + size[1]];
        self.canvas.area(min, max, Action::Press(cell.press));
        let over = self.hovers(min, max);
        let (low, high) = (min.map(|v| v + EDGE), max.map(|v| v - EDGE));
        if over && (carries || cell.mesh.is_some()) {
            self.canvas.rect(low, high, [1.0, 0.95, 0.7, 0.10]);
        }
        if !cell.picked
            && let Some(name) = &cell.mesh
        {
            // Covers the hand or the helmet that is drawn there.
            self.stretched("inv_slot", min, max, 1.0);
            let parts = self.meshes.model(name);
            self.canvas.icon(&parts, cell.lie, low, high);
        }
        if !cell.picked && !cell.note.is_empty() {
            let at = [max[0] - EDGE * 1.5, min[1] + EDGE * 1.5];
            self.outlined(&cell.note, at, 0.015, Align::Right, WHITE);
        }
        let speaks = over && !carries && !cell.facts.is_empty();
        speaks.then(|| (&cell.facts[..], [max[0], (min[1] + max[1]) / 2.0]))
    }

    pub(crate) fn facts(&mut self, facts: &[String], at: [f32; 2]) {
        let line = |(at, text): (usize, &String)| -> Note {
            let color = if at == 0 { AMBER } else { LIGHT };
            (text.clone(), color, NOTE)
        };
        let notes: Vec<Note> = facts.iter().enumerate().map(line).collect();
        self.popup(&notes, at, BOX);
    }

    /// The item that was picked up, at the mouse.
    fn carry(&mut self, desk: &Desk) {
        let Some([x, y]) = self.pointer.filter(|_| desk.carried().is_some()) else {
            return;
        };
        let lists = desk.board.lists.iter().flatten();
        let cells = lists.filter_map(|c| match &c.content {
            Content::Cells(cells) => Some(cells),
            Content::Rows(_) => None,
        });
        let cells = cells.flatten().chain(desk.board.worn.iter().flatten());
        let picked = cells.into_iter().find(|c| c.picked);
        if let Some(cell) = picked
            && let Some(name) = &cell.mesh
        {
            let half = SLOT[0] / 2.0;
            let parts = self.meshes.model(name);
            let (min, max) = ([x - half, y - half], [x + half, y + half]);
            self.canvas.icon(&parts, cell.lie, min, max);
        }
    }

    fn window_button(&mut self, button: &Button, mesh: &str, corner: [f32; 2]) {
        let mut spot = self.markup.spot(button.spot).moved(corner);
        if spot.height == 0.0 {
            spot.height = 0.05;
        }
        let action = button.press.map(Action::Press);
        self.button_at(mesh, &spot, &button.text, action);
    }

    // The party.

    fn party(&mut self, desk: &Desk) {
        let board = &desk.board;
        self.texture("party_window");
        let info = self.markup.spot("party_bo_info").at;
        if let Some(troop) = board.figures[0] {
            let spot = self.markup.spot("party_i_character");
            (self.canvas).figure(troop, Stance::Party, spot.at, spot.max());
        }
        let right = self.markup.spot("party_bo_party1").at;
        let left = self.markup.spot("party_bo_party2").at;
        for (list, corner, below) in [
            (LEFT, left, false),
            (LEFT_BELOW, left, true),
            (RIGHT, right, false),
            (RIGHT_BELOW, right, true),
        ] {
            let Some(Column {
                content: Content::Rows(rows),
                ..
            }) = &board.lists[list]
            else {
                continue;
            };
            if list == LEFT && desk.window == Window::Party {
                self.party_skills(rows, desk.tops[list]);
            } else {
                self.stacks(rows, corner, below, (list, desk.tops[list]));
            }
        }
        for words in &board.words {
            match words.spot {
                "party_t_prisoner_management" => {
                    let spot = self.markup.spot(words.spot).moved(right);
                    self.passage(&spot, &words.text, spot.color.unwrap_or(INK));
                }
                "party_t_upgrade" | "party_t_troop_cost" | "party_t_selected_troop_name" => {
                    self.words(words, info);
                }
                _ => self.words(words, [0.0; 2]),
            }
        }
        self.complain(board, [0.5, 0.335]);
        for button in &board.buttons {
            let (mesh, corner) = match button.spot {
                "party_b_reset" | "party_b_done" => (SHORT, [0.0; 2]),
                "party_b_upgrade1" | "party_b_upgrade2" => (LONG, info),
                _ => (SHORT, info),
            };
            self.window_button(button, mesh, corner);
        }
    }

    /// Stacks of a party as buttons one under another.
    fn stacks(&mut self, rows: &[Row], corner: [f32; 2], below: bool, (list, top): (usize, usize)) {
        let (member, box_name, bar, usual) = if below {
            (
                "party_bo_member2",
                "party_sc_members2",
                "party_s_members2",
                [0.106, 0.135],
            )
        } else {
            (
                "party_bo_member1",
                "party_sc_members1",
                "party_s_members1",
                [0.296, 0.391],
            )
        };
        let bottom = self.markup.number(&format!("{member}_y"), usual[0]);
        let height = self.markup.number(&format!("{member}_h"), usual[1]);
        let step = self.markup.number("party_b_members_h", 0.0262);
        let left = corner[0] + self.markup.spot(box_name).at[0];
        let track = self.markup.spot(bar).moved([corner[0], 0.0]);
        let shown = ((height + 0.002) / step) as usize;
        let first = self.strip(
            list,
            top,
            [[left, bottom], [track.max()[0], bottom + height]],
            [track.at, track.max()],
            [rows.len(), shown, 1],
        );
        let origin = left + self.markup.number("party_b_members_x", 0.03);
        let middle = origin + step * self.markup.number("party_b_members_width_ratio", 7.8) / 2.0;
        let color = self.markup.color("party_b_member_t_c").unwrap_or(INK);
        let hurt = self
            .markup
            .color("party_b_member_t_c_wounded")
            .unwrap_or(RED);
        for (at, row) in rows.iter().skip(first).take(shown).enumerate() {
            let y = bottom + height - (at + 1) as f32 * step;
            let (min, max) = ([left, y], [left + 0.27, y + step]);
            let name = if row.picked || row.press.is_some() && self.hovers(min, max) {
                "party_member_button_pressed"
            } else {
                "party_member_button"
            };
            if let Some(mesh) = self.meshes.mesh(name) {
                let part = step / LIST_SCALE;
                self.canvas.mesh(mesh, [origin, y], [part; 2], 1.0);
            }
            let color = if row.hurt { hurt } else { color };
            let place = [middle, y + step * 0.30];
            self.squeezed(&row.text, place, [0.017; 2], 0.215, Align::Center, color);
            if let Some(press) = row.press {
                self.canvas.area(min, max, Action::Press(press));
            }
        }
    }

    fn party_skills(&mut self, rows: &[Row], top: usize) {
        let spot = self.markup.spot("party_sc_skills");
        let bar = self.markup.spot("party_s_skills");
        let number = |name: &str, usual| {
            self.markup
                .number(&format!("party_bo_skills_t_{name}"), usual)
        };
        let (left, deep) = (number("x", 0.045), number("x_deep", 0.06));
        let (first, step, short) = (
            number("y", -0.035),
            number("y_a", 0.03),
            number("y_a_short", 0.025),
        );
        // Every line is at least as high as a short one.
        let shown = ((spot.size[1] + first) / short) as usize;
        let top = self.strip(
            LEFT,
            top,
            [spot.at, spot.max()],
            [bar.at, bar.max()],
            [rows.len(), shown, 1],
        );
        let mut y = spot.max()[1] + first;
        for row in rows.iter().skip(top) {
            if y < spot.at[1] {
                break;
            }
            let x = if row.heading { left } else { deep };
            let limit = bar.at[0] - x - 0.01;
            self.squeezed(&row.text, [x, y], [USUAL; 2], limit, Align::Left, INK);
            y -= if row.heading { step } else { short };
        }
    }

    /// The shadow at the feet of a figure.
    fn shade(&mut self, spot: Spot) {
        let picture = Picture::Material("chr_win_shadow".to_owned());
        let [min, max] = grown(spot, [1.57, 1.0]);
        // Black of half the strength leaves more light here than in the original,
        // where colors are mixed as they are stored. Twice is nearly the same.
        for _ in 0..2 {
            self.canvas.image(picture.clone(), min, max);
        }
    }

    // The character.

    fn person(&mut self, board: &Board) {
        self.back("character_window");
        if let Some(troop) = board.figures[0] {
            let shadow = self.markup.spot("char_i_character_shadow");
            self.shade(shadow);
            let spot = self.markup.spot("char_i_character");
            let [min, max] = grown(spot, [1.0, 1.335]);
            (self.canvas).figure(troop, Stance::Character, min, max);
        }
        let info = self.markup.spot("char_bo_general_info");
        for words in &board.words {
            match words.spot {
                "char_tb_character_name" => self.name(&words.text),
                name if name.starts_with("char_t_") => {
                    let number = |end| self.markup.number(&format!("{name}_{end}"), 0.0);
                    let at = [info.at[0] + number("x"), info.at[1] + number("y")];
                    let spot = Spot { at, ..info };
                    self.label(&spot, &words.text);
                }
                _ => self.words(words, [0.0; 2]),
            }
        }
        for (list, title) in [
            (LEFT, "char_t_attributes_title"),
            (RIGHT, "char_t_skills_title"),
            (LEFT_BELOW, "char_t_weapon_proficiencies_title"),
        ] {
            let Some(column) = &board.lists[list] else {
                continue;
            };
            let spot = self.markup.spot(title);
            // A title goes on past its box.
            let spot = Spot {
                size: [0.0; 2],
                ..spot
            };
            self.label(&spot, &column.title);
            if let Content::Rows(rows) = &column.content {
                match list {
                    LEFT => self.attributes(rows),
                    RIGHT => self.skills(rows),
                    _ => self.proficiencies(rows),
                }
            }
        }
        if !board.about.is_empty() {
            let spot = self.markup.spot("char_bo_skill_desc");
            self.passage(&spot, &board.about, spot.color.unwrap_or(INK));
        }
        if let Some(why) = &board.complaint {
            let corner = self.markup.spot("char_bo_skill_desc").at;
            let spot = self.markup.spot("char_t_explanation").moved(corner);
            let at = [spot.at[0] + spot.size[0] / 2.0, spot.at[1] - 0.075];
            let color = spot.color.unwrap_or(RED);
            self.squeezed(why, at, spot.letters, spot.size[0], Align::Center, color);
        }
        for button in &board.buttons {
            let mesh = if button.spot == "char_b_reset" {
                MEDIUM
            } else {
                SHORT
            };
            self.window_button(button, mesh, [0.0; 2]);
        }
    }

    /// The name of someone in its frame.
    fn name(&mut self, name: &str) {
        const FRAME: &str = "party_button";
        /// The size of the frame that the numbers of the file mean.
        const FULL: [f32; 2] = [0.577, 0.068];
        let spot = self.markup.spot("char_tb_character_name");
        if let Some(mesh) = self.meshes.mesh(FRAME) {
            let size = [spot.size[0] / FULL[0], spot.size[1] / FULL[1]];
            self.canvas.mesh(mesh, spot.at, size, 1.0);
        }
        let empty = name.starts_with('*');
        let color = if empty {
            self.markup
                .color("char_tb_character_name_t_c")
                .unwrap_or(RED)
        } else {
            INK
        };
        let at = [
            spot.at[0] + spot.size[0] / 2.0,
            spot.at[1]
                + self
                    .markup
                    .number("char_tb_character_name_text_position_y", 0.015),
        ];
        let limit = spot.size[0] * 0.8;
        self.squeezed(name, at, [USUAL; 2], limit, Align::Center, color);
    }

    /// Words that explain themselves when they are pressed.
    fn talent(&mut self, spot: &Spot, text: &str, row: &Row, width: f32) {
        let min = [spot.at[0], spot.at[1] - spot.letters[1] * 0.25];
        let max = [min[0] + width, spot.at[1] + spot.letters[1] * 0.75];
        let mut color = spot.color.unwrap_or(INK);
        if self.hovers(min, max) {
            color = spot.lit.unwrap_or(HOVER);
        }
        self.squeezed(text, spot.at, spot.letters, width, Align::Left, color);
        if let Some(press) = row.press {
            self.canvas.area(min, max, Action::Press(press));
        }
    }

    fn better(&mut self, row: &Row, at: [f32; 2], height: f32) {
        if let Some(press) = row.more {
            Painter::plus(self, at, height, Action::Press(press));
        }
    }

    fn attributes(&mut self, rows: &[Row]) {
        /// Where the text begins in its box, and how far above its edge the
        /// button stands.
        const INSET: f32 = 0.005;
        let corner = self.markup.spot("char_bo_attribs").at;
        let base = self.markup.spot("char_b_attribs_base").moved(corner);
        let step = self.markup.number("char_b_attribs_y_a", 0.03);
        let x = corner[0] + self.markup.number("char_b_attrib_increment_x", 0.17);
        let height = self.markup.number("char_b_attrib_increment_h", 0.025);
        for (at, row) in rows.iter().enumerate() {
            let spot = base.moved([INSET, -(at as f32) * step]);
            let text = format!("{}: {}", row.text, row.note);
            self.talent(&spot, &text, row, base.size[0]);
            self.better(row, [x, spot.at[1]], height);
        }
    }

    fn skills(&mut self, rows: &[Row]) {
        /// The text stands above the lower edge of its line.
        const FLOOR: f32 = 0.0045;
        let corner = self.markup.spot("char_sc_skills_outer").at;
        let base = self.markup.spot("char_b_skills_base").moved(corner);
        let number = |name: &str, usual| self.markup.number(&format!("char_b_skill{name}"), usual);
        let step = number("s_y_a", 0.0175);
        let levels = corner[0] + number("_levels_x", 0.24) + number("_levels_w", 0.02) * 1.75;
        let plus = corner[0] + number("s_x_a", 0.025) + number("_increment_x", 0.2625);
        let height = step - number("_increment_h_a", 0.002);
        for (at, row) in rows.iter().rev().enumerate() {
            let y = at as f32 * step;
            let spot = base.moved([0.0, y + FLOOR]);
            self.talent(&spot, &row.text, row, 0.22);
            let place = [levels, spot.at[1]];
            let color = spot.color.unwrap_or(INK);
            self.squeezed(&row.note, place, [0.015; 2], 0.03, Align::Center, color);
            self.better(row, [plus, base.at[1] + y], height);
        }
    }

    fn proficiencies(&mut self, rows: &[Row]) {
        const INSET: f32 = 0.0055;
        let base = self.markup.spot("char_b_weapon_proficiencies_base");
        let step = self.markup.number("char_b_weapon_proficiencies_y_a", 0.03);
        let number = |name: &str, usual| {
            let name = format!("char_b_weapon_proficiency_increment_{name}");
            self.markup.number(&name, usual)
        };
        let (x, y) = (number("x", 0.935), number("y", 0.375));
        let (down, height) = (number("y_a", 0.03), number("h", 0.024));
        for (at, row) in rows.iter().enumerate() {
            let spot = base.moved([INSET, -(at as f32) * step]);
            let text = format!("{}:  {}", row.text, row.note);
            self.talent(&spot, &text, row, base.size[0]);
            self.better(row, [x, y - at as f32 * down], height);
        }
    }

    // The notes.

    fn pages(&mut self, desk: &Desk) {
        let board = &desk.board;
        let is_log = board.lists[RIGHT].is_none();
        self.back(if is_log {
            "game_log_window"
        } else {
            "note_window"
        });
        let number = |name: &str, usual| self.markup.number(&format!("note_button_{name}"), usual);
        let (x, step, y, height) = (
            number("x", 0.012),
            number("x_a", 0.123),
            number("y", 0.01),
            number("h", 0.038),
        );
        let place = |at: usize| [x + at as f32 * step, y];
        for (at, (text, press, picked)) in board.tabs.iter().enumerate() {
            // The chapter that is open cannot be opened.
            let action = (!picked).then_some(Action::Press(*press));
            self.button(SHORT, text, place(at), height, [None; 2], action);
        }
        for button in &board.buttons {
            let action = button.press.map(Action::Press);
            let (at, height) = if button.spot == "note_b_done" {
                (place(board.tabs.len()), height)
            } else {
                let small = self.markup.number("note_button_sm_h", 0.024);
                (self.markup.spot(button.spot).at, small)
            };
            self.button(SHORT, &button.text, at, height, [None; 2], action);
        }
        for words in &board.words {
            if is_log && words.spot == "note_t_title" {
                let spot = self.markup.spot(words.spot);
                let at = [0.5, spot.at[1]];
                self.squeezed(&words.text, at, spot.letters, 0.6, Align::Center, INK);
            } else {
                self.words(words, [0.0; 2]);
            }
        }
        if let Some(Column {
            content: Content::Rows(rows),
            ..
        }) = &board.lists[RIGHT]
        {
            self.topics(rows, desk.tops[RIGHT]);
        }
        if let Some(Column {
            content: Content::Rows(rows),
            ..
        }) = &board.lists[LEFT]
        {
            self.page(rows, board.picture.as_ref(), desk.tops[LEFT], is_log);
        }
    }

    /// The names of all pages.
    fn topics(&mut self, rows: &[Row], top: usize) {
        let spot = self.markup.spot("note_sc_keys");
        let bar = self.markup.spot("note_s_keys");
        let size = self.markup.spot("note_t_keys").letters;
        let step = line_height(scale(size[1]));
        let shown = (spot.size[1] / step) as usize;
        let first = self.strip(
            RIGHT,
            top,
            [spot.at, spot.max()],
            [bar.at, bar.max()],
            [rows.len(), shown, 1],
        );
        let outside = self.canvas.enter();
        for (at, row) in rows.iter().skip(first).take(shown + 1).enumerate() {
            let y = spot.max()[1] - (at + 1) as f32 * step;
            let (min, max) = ([spot.at[0], y], [bar.at[0] - 0.005, y + step]);
            let color = if row.picked {
                INK
            } else if self.hovers(min, max) {
                HOVER
            } else {
                LINK
            };
            let place = [spot.at[0], y + step * FLOOR];
            let limit = max[0] - min[0];
            self.squeezed(&row.text, place, size, limit, Align::Left, color);
            if let Some(press) = row.press.filter(|_| !row.picked) {
                self.canvas.area(min, max, Action::Press(press));
            }
        }
        self.canvas.leave(outside, spot.at, spot.max());
    }

    /// The text of a page, with a picture above it.
    fn page(&mut self, rows: &[Row], picture: Option<&Print>, top: usize, is_log: bool) {
        let mut spot = self.markup.spot("note_sc_data");
        let mut bar = self.markup.spot("note_s_data");
        let size = self.markup.spot("note_t_data").letters[1];
        let mut limit = self.markup.spot("note_t_data").size[0];
        if is_log {
            // The page of the log goes over both parts.
            let wide = 1.0 - spot.at[0] * 2.0;
            (spot.size[0], limit) = (wide, wide - 0.05);
            bar.at[0] = spot.max()[0] - bar.size[0];
        }
        let step = line_height(scale(size));
        let tall = match picture {
            Some(Print::Figure(..)) => PAGE_PICTURE,
            Some(Print::Mesh(_, ratio)) => PAGE_PICTURE * ratio,
            None => 0.0,
        };
        let above = if picture.is_some() {
            (tall / step).ceil() as usize + 1
        } else {
            0
        };
        let mut lines = vec![String::new(); above];
        for row in rows {
            lines.extend(wrap(self.font, &row.text, scale(size), limit));
        }
        let shown = (spot.size[1] / step) as usize;
        let first = self.strip(
            LEFT,
            top,
            [spot.at, spot.max()],
            [bar.at, bar.max()],
            [lines.len(), shown, 3],
        );
        let outside = self.canvas.enter();
        // Pictures go up with their page.
        let high = spot.max()[1] + first as f32 * step;
        if high - tall < spot.max()[1] {
            let middle = spot.at[0] + limit / 2.0;
            let half = PAGE_PICTURE / 2.0;
            let (min, max) = ([middle - half, high - tall], [middle + half, high]);
            match picture {
                Some(&Print::Figure(who, stance)) => {
                    self.canvas.figure(who, stance, min, max);
                }
                Some(Print::Mesh(name, _)) => {
                    self.stretched(name, min, max, 1.0);
                }
                None => {}
            }
        }
        for (at, line) in lines.iter().skip(first).take(shown + 1).enumerate() {
            let y = spot.max()[1] - (at as f32 + 1.0 - FLOOR) * step;
            self.linked(line, [spot.at[0], y], size, limit);
        }
        self.canvas.leave(outside, spot.at, spot.max());
    }

    /// A line with names that can be pressed.
    fn linked(&mut self, line: &str, [left, y]: [f32; 2], size: f32, limit: f32) {
        let whole = width(self.font, line, scale(size)).max(1e-6);
        let wide = size * (limit / whole).min(1.0);
        let mut x = left;
        for (text, goal) in links::parts(line) {
            let end = x + width(self.font, &text, scale(wide));
            let (min, max) = ([x, y - size * 0.25], [end, y + size * 0.75]);
            let color = match goal {
                Some(_) if self.hovers(min, max) => HOVER,
                Some(_) => LINK,
                None => INK,
            };
            let scales = [scale(wide), scale(size)];
            (self.canvas).letters(self.font, &text, [x, y], scales, Align::Left, color);
            if let Some(goal) = goal {
                self.canvas.area(min, max, Action::Press(page_of(goal)));
            }
            x = end;
        }
    }
}

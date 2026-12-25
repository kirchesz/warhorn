//! Places the parts of each screen. Conversations take their places from
//! `game_variables.txt`, and presentations say where their overlays are. Menus
//! and the words on the map are placed by the original engine in a way that no
//! file describes, so those places are our own.

use warhorn_data::Font;
use warhorn_world::PLAYER;
use warhorn_world::overlays::{Kind, Overlay, Presentation, text_flags};
use warhorn_world::screens::{Choice, Menu, Talk};
use warhorn_world::windows::Window;

use crate::canvas::{Canvas, Rail, bounds};
use crate::markup::Markup;
use crate::parts::{DARK, HOVER, INK, LIGHT, MEDIUM, Meshes, Painter, WHITE};
use crate::session::{Action, Overview, Screen, Session, Stand};
use crate::text::{Align, line_height, scale, width, wrap};

/// The parchment behind menus and presentations.
const PAPER: &str = "load_window";

const LINK: [f32; 4] = [0.30, 0.14, 0.02, 1.0];
const GREY: [f32; 4] = [0.40, 0.36, 0.30, 0.8];
const NAME: [f32; 4] = [0.0, 0.07, 0.27, 1.0];
/// A place on the screen and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub at: [f32; 2],
    pub size: [f32; 2],
}

impl Frame {
    fn read(markup: &Markup, name: &str, usual: [f32; 4]) -> Self {
        let find = |end: &str, usual| markup.number(&format!("{name}_{end}"), usual);
        Self {
            at: [find("position_x", usual[0]), find("position_y", usual[1])],
            size: [find("size_x", usual[2]), find("size_y", usual[3])],
        }
    }
    fn top(&self) -> f32 {
        self.at[1] + self.size[1]
    }

    fn right(&self) -> f32 {
        self.at[0] + self.size[0]
    }
}

/// The parts of a conversation. The usual values are those of Native.
pub struct TalkLayout {
    /// Where the one who is spoken to stands.
    pub portrait: Frame,
}

impl TalkLayout {
    pub fn new(markup: &Markup) -> Self {
        let usual = [0.008, 0.29, 0.292, 0.452];
        Self {
            portrait: Frame::read(markup, "conversation_conversation_mesh", usual),
        }
    }
}

impl Painter<'_> {
    fn menu(&mut self, menu: &Menu) {
        // The places were measured in pictures of the original.
        const MIDDLE: f32 = 0.337;
        const WIDTH: f32 = 0.64;
        const TOP: f32 = 0.6745;
        const SIZE: f32 = 0.024;
        /// The first option, the space from one to the next, and where the
        /// last one may be.
        const FIRST: f32 = 0.2405;
        const STEP: f32 = 0.039;
        const LAST: f32 = 0.0455;
        self.back(PAPER);
        // The meshes of menu pictures have their own places.
        if let Some(name) = &menu.background {
            self.picture(name);
        }
        let options = menu.options.len().max(1) as f32;
        let step = STEP.min((TOP - 0.1) / options);
        let first = FIRST.max(LAST + (options - 1.0) * step);
        let room = TOP - first - step;
        let mut size = SIZE;
        let lines = loop {
            let lines = wrap(self.font, &menu.text, scale(size), WIDTH);
            let height = (lines.len() as f32 - 1.0) * line_height(scale(size));
            if height <= room || size < 0.013 {
                break lines;
            }
            size -= 0.001;
        };
        for (at, line) in lines.iter().enumerate() {
            let y = TOP - at as f32 * line_height(scale(size));
            let place = [MIDDLE, y];
            self.squeezed(line, place, [size; 2], WIDTH, Align::Center, INK);
        }
        for (at, option) in menu.options.iter().enumerate() {
            let y = first - at as f32 * step;
            let half = width(self.font, &option.text, scale(SIZE)).min(WIDTH) / 2.0 + 0.01;
            let (min, max) = (
                [MIDDLE - half, y - step * 0.28],
                [MIDDLE + half, y + step * 0.68],
            );
            let color = if !option.enabled {
                GREY
            } else if self.hovers(min, max) {
                HOVER
            } else {
                INK
            };
            let place = [MIDDLE, y];
            self.squeezed(&option.text, place, [SIZE; 2], WIDTH, Align::Center, color);
            if option.enabled {
                self.canvas.area(min, max, Action::Option(at));
            }
        }
    }
    fn talk(&mut self, talk: &Talk, name: &str, portrait: Frame) {
        // The one who speaks is drawn under the window, so it has a hole there.
        const RIM: f32 = 0.0012;
        let (low, high) = (portrait.at.map(|v| v + RIM), {
            [portrait.right() - RIM, portrait.top() - RIM]
        });
        for (min, max) in [
            // Wide windows show more than the screen.
            ([-1.0, -1.0], [2.0, low[1]]),
            ([-1.0, low[1]], [low[0], 2.0]),
            ([high[0], low[1]], [2.0, 2.0]),
            ([low[0], high[1]], [high[0], 2.0]),
        ] {
            self.canvas.rect(min, max, DARK);
            let outside = self.canvas.enter();
            self.stretched("conversation_window", [0.0; 2], [1.0, 0.75], 1.0);
            self.canvas.leave(outside, min, max);
        }
        let board = self.markup.spot("conv_bo_board").at;
        let spot = self.markup.spot("conv_t_utterer_name").moved(board);
        let color = spot.color.unwrap_or(NAME);
        let speaker = format!("{name}:");
        self.squeezed(&speaker, spot.at, spot.letters, 0.55, Align::Left, color);

        // The places below were measured in a picture of the original.
        const FIRST: f32 = 0.045;
        let spot = self.markup.spot("conv_t_partner").moved(board);
        let color = spot.color.unwrap_or(INK);
        let mut size = spot.letters[1];
        let first = spot.max()[1] - FIRST;
        let lines = loop {
            let lines = wrap(self.font, &talk.text, scale(size), spot.size[0]);
            let height = (lines.len() as f32 - 1.0) * line_height(scale(size));
            if first - height > board[1] + 0.02 || size < 0.013 {
                break lines;
            }
            size -= 0.001;
        };
        let middle = spot.at[0] + spot.size[0] / 2.0;
        for (at, line) in lines.iter().enumerate() {
            let place = [middle, first - at as f32 * line_height(scale(size))];
            self.squeezed(line, place, [size; 2], spot.size[0], Align::Center, color);
        }
        if talk.replies.is_empty() {
            let spot = self.markup.spot("conv_t_press_mouse");
            let text = self.say(
                "ui_press_left_mouse_button_to_continue",
                "Press left mouse button to continue...",
            );
            self.tinted(&spot, &text, spot.color.unwrap_or(LIGHT));
            self.canvas.area([0.0; 2], [1.0, 0.75], Action::Continue);
        } else {
            self.replies(&talk.replies);
        }
    }

    /// The buttons with the replies, one under another.
    fn replies(&mut self, replies: &[Choice]) {
        const LEFT: f32 = 0.0117;
        const RIGHT: f32 = 0.9825;
        const TOP: f32 = 0.2827;
        /// All of them have so much room.
        const ROOM: f32 = 0.268;
        const LETTERS: f32 = 0.0264;
        /// The height of a button with one line, and of each other line.
        const LINE: f32 = 0.0410;
        const MORE: f32 = 0.0225;
        const WIDTH: f32 = 0.86;
        let texts: Vec<Vec<String>> = (replies.iter())
            .map(|r| wrap(self.font, &r.text, scale(LETTERS), WIDTH))
            .collect();
        let height = |lines: &Vec<String>| LINE + (lines.len() as f32 - 1.0) * MORE;
        let all: f32 = texts.iter().map(height).sum();
        let part = (ROOM / all).min(1.0);
        let mut top = TOP;
        for (at, (reply, lines)) in replies.iter().zip(&texts).enumerate() {
            let bottom = top - height(lines) * part;
            // The buttons overlap a little, as their shades do.
            let (min, max) = ([LEFT, bottom - 0.0109 * part], [RIGHT, top]);
            let lights = reply.enabled && self.hovers([LEFT, bottom], max);
            let mesh = if lights {
                "dlg_button_down"
            } else {
                "dlg_button"
            };
            let alpha = if reply.enabled { 1.0 } else { 0.6 };
            self.stretched(mesh, min, max, alpha);
            let color = if reply.enabled { INK } else { GREY };
            let size = LETTERS * part.max(0.5);
            let step = MORE * part;
            let middle = (bottom + top) / 2.0 - 0.0110 * part;
            let first = middle + (lines.len() as f32 - 1.0) * step / 2.0;
            for (line, text) in lines.iter().enumerate() {
                let place = [0.486, first - line as f32 * step];
                self.squeezed(text, place, [size; 2], WIDTH, Align::Center, color);
            }
            if reply.enabled {
                self.canvas.area([LEFT, bottom], max, Action::Reply(at));
            }
            top = bottom;
        }
    }
    // The places were measured in pictures of the original.
    fn map(&mut self, overview: &Overview) {
        const DIAL: ([f32; 2], f32) = ([0.047, 0.094], 0.65);
        const SAID: f32 = 0.0187;
        for label in &overview.labels {
            if label.beside {
                let scale = scale(label.size);
                (self.canvas).line(
                    self.font,
                    &label.text,
                    label.at,
                    scale,
                    Align::Left,
                    label.color,
                );
            } else {
                self.sign(&label.text, label.at, label.size, label.color);
            }
        }
        if let Some(mesh) = self.meshes.mesh("compass") {
            self.canvas.dial(mesh, DIAL.0, DIAL.1, overview.view);
        }
        for (at, (text, color)) in overview.messages.iter().rev().enumerate() {
            let y = 0.0836 + at as f32 * 0.0188;
            self.outlined(text, [0.021, y], SAID, Align::Left, *color);
        }
        if overview.rests {
            let text = self.say("ui_paused", "Paused");
            self.outlined(&text, [0.49, 0.0766], 0.0308, Align::Center, WHITE);
        }
        if let Some((at, remarks)) = &overview.near {
            self.card(remarks, *at);
        }
        // Its lower part is not on the screen.
        match self.meshes.mesh("map_bar") {
            Some(bar) => self.canvas.mesh(bar, [0.0, -0.0137], [1.0; 2], 1.0),
            None => (self.canvas).rect([0.0; 2], [1.0, 0.049], [0.45, 0.33, 0.22, 1.0]),
        }
        const FIRST: f32 = 0.0992;
        const FLOOR: f32 = 0.0072;
        const HEIGHT: f32 = 0.0305;
        const STEP: f32 = 0.1160;
        let bag = Action::Look(Window::Bags(PLAYER));
        let person = Action::Look(Window::Character(PLAYER));
        for (at, (key, usual, action)) in [
            ("ui_camp", "Camp", Action::Camp),
            ("ui_reports", "Reports", Action::Reports),
            ("ui_quests", "Notes", Action::Look(Window::Notes(None))),
            ("ui_inventory", "Inventory", bag),
            ("ui_character", "Character", person),
            ("ui_party", "Party", Action::Look(Window::Party)),
        ]
        .into_iter()
        .enumerate()
        {
            let text = self.say(key, usual);
            let place = [FIRST + at as f32 * STEP, FLOOR];
            self.button(MEDIUM, &text, place, HEIGHT, [None; 2], Some(action));
        }
        for (text, y) in overview.clock.iter().zip([0.027, 0.005]) {
            let at = [0.9008, y];
            self.squeezed(text, at, [0.022; 2], 0.18, Align::Center, INK);
        }
    }
    fn presentation(&mut self, shown: &Presentation, background: &str, meshes: &[String]) {
        if background == "none" || !self.picture(background) {
            self.picture(PAPER);
        }
        self.overlays(shown, meshes);
    }

    /// The overlays of a presentation, without what is behind them.
    pub(crate) fn overlays(&mut self, shown: &Presentation, meshes: &[String]) {
        for (id, overlay) in shown.overlays.iter().enumerate() {
            if !overlay.visible {
                continue;
            }
            // Overlays of a container are placed from its corner.
            let mut at = overlay.position;
            let mut outer = overlay.container;
            while let Some(found) = outer.and_then(|c| shown.overlays.get(c)) {
                at = [at[0] + found.position[0], at[1] + found.position[1]];
                outer = found.container;
            }
            let before = self.canvas.mark();
            self.overlay(id, overlay, at, meshes);
            self.canvas.hover(id, before);
        }
        if let Some(details) = &shown.details {
            self.facts(&details.lines, details.at);
        }
    }

    fn overlay(&mut self, id: usize, overlay: &Overlay, at: [f32; 2], meshes: &[String]) {
        let alpha = overlay.alpha.clamp(0, 255) as f32 / 255.0;
        let color = |fallback: [f32; 4]| {
            let [r, g, b, _] = fallback;
            let [r, g, b] = overlay.color.map_or([r, g, b], |rgb| {
                [16, 8, 0].map(|shift| ((rgb >> shift) & 0xff) as f32 / 255.0)
            });
            [r, g, b, alpha]
        };
        let mesh_of = |resource: i64| {
            let name = meshes.get(usize::try_from(resource).ok()?)?;
            self.meshes.mesh(name)
        };
        let size = overlay.size;
        match &overlay.kind {
            Kind::Text | Kind::TextBox => {
                let scale = size[1].max(0.1);
                let align = if overlay.flags & text_flags::CENTER != 0 {
                    Align::Center
                } else if overlay.flags & text_flags::RIGHT != 0 {
                    Align::Right
                } else {
                    Align::Left
                };
                let area = overlay.area.filter(|a| a[0] > 0.0);
                let limit = area.map_or(0.96, |a| a[0]);
                let lines = wrap(self.font, &overlay.text, scale, limit);
                // The position is under the last line; scrolled text starts at
                // the top of its area.
                let mut y = at[1]
                    + area.map_or((lines.len() - 1) as f32 * line_height(scale), |a| {
                        a[1] - line_height(scale)
                    });
                for line in lines {
                    if area.is_some() && y < at[1] - 0.001 {
                        break;
                    }
                    if overlay.flags & text_flags::OUTLINE != 0 {
                        // Under the letters; only they count as written.
                        let off = 0.0008 * scale;
                        let words = self.canvas.words.len();
                        for (dx, dy) in [(off, -off), (-off, -off), (off, off), (-off, off)] {
                            let place = [at[0] + dx, y + dy];
                            let shade = [0.0, 0.0, 0.0, 0.75 * alpha];
                            self.canvas
                                .line(self.font, &line, place, scale, align, shade);
                        }
                        self.canvas.words.truncate(words);
                    }
                    self.canvas
                        .line(self.font, &line, [at[0], y], scale, align, color(INK));
                    y -= line_height(scale);
                }
            }
            Kind::Button | Kind::Combo | Kind::NumberBox => {
                let scale = size[1].max(0.1);
                let (label, action) = match overlay.kind {
                    Kind::Combo => {
                        let count = overlay.items.len().max(1) as i64;
                        let item = overlay.items.get(overlay.value.rem_euclid(count) as usize);
                        (
                            format!("< {} >", item.map_or("", String::as_str)),
                            Action::Overlay(id, (overlay.value + 1).rem_euclid(count)),
                        )
                    }
                    Kind::NumberBox => {
                        let [low, high] = overlay.bounds;
                        let next = if overlay.value + 1 > high {
                            low
                        } else {
                            overlay.value + 1
                        };
                        (format!("< {} >", overlay.value), Action::Overlay(id, next))
                    }
                    _ => (overlay.text.clone(), Action::Overlay(id, 0)),
                };
                let half = width(self.font, &label, scale) / 2.0 + 0.006;
                let height = line_height(scale);
                let (min, max) = (
                    [at[0] - half, at[1] - height * 0.3],
                    [at[0] + half, at[1] + height],
                );
                let tint = if self.hovers(min, max) {
                    [HOVER[0], HOVER[1], HOVER[2], alpha]
                } else {
                    color(LINK)
                };
                self.canvas
                    .line(self.font, &label, at, scale, Align::Center, tint);
                self.canvas.area(min, max, action);
            }
            &Kind::Mesh(resource) => {
                if let Some(mesh) = mesh_of(resource) {
                    self.canvas
                        .turned(mesh, at, size, overlay.turn, color(WHITE));
                }
            }
            &Kind::ImageButton(up, down) | &Kind::CheckBox(up, down) => {
                let checked = matches!(overlay.kind, Kind::CheckBox(..));
                let Some(mesh) = mesh_of(up) else { return };
                let (min, max) = bounds(mesh, at, size);
                let pressed = if checked {
                    overlay.value != 0
                } else {
                    self.hovers(min, max)
                };
                let mesh = mesh_of(down).filter(|_| pressed).unwrap_or(mesh);
                self.canvas
                    .turned(mesh, at, size, overlay.turn, color(WHITE));
                let value = i64::from(checked && overlay.value == 0);
                self.canvas.area(min, max, Action::Overlay(id, value));
            }
            Kind::Slider | Kind::Progress => {
                let [low, high] = overlay.bounds;
                let part = (overlay.value - low) as f32 / (high - low).max(1) as f32;
                let length = 0.25 * size[0];
                let slider = overlay.kind == Kind::Slider;
                let from = if slider { at[0] - length / 2.0 } else { at[0] };
                let height = 0.012 * size[1];
                self.canvas.rect(
                    [from, at[1]],
                    [from + length, at[1] + height],
                    [0.2, 0.15, 0.1, alpha * 0.6],
                );
                self.canvas.rect(
                    [from, at[1]],
                    [from + length * part.clamp(0.0, 1.0), at[1] + height],
                    color(HOVER),
                );
                if slider {
                    self.canvas.rails.push(Rail {
                        overlay: id,
                        from,
                        length,
                        min: [from - length / 20.0, at[1] - 0.01],
                        max: [from + length * 1.05, at[1] + height + 0.01],
                        bounds: overlay.bounds,
                    });
                    // Ten places to press along the bar.
                    for step in 0..=10 {
                        let value = low + (high - low) * step / 10;
                        let x = from + length * step as f32 / 10.0;
                        self.canvas.area(
                            [x - length / 20.0, at[1] - 0.01],
                            [x + length / 20.0, at[1] + height + 0.01],
                            Action::Overlay(id, value),
                        );
                    }
                }
            }
            // Faces and banners in frames are not rendered yet.
            Kind::Tableau(_) => {}
            Kind::List => self.list(id, overlay, at, alpha),
        }
    }
}

impl Painter<'_> {
    /// A list stands on its position, the first item at its top, as the lists
    /// of two and of four lines in the battle map of the modules line up. Its
    /// width and the height of its lines are estimates from the same.
    fn list(&mut self, id: usize, overlay: &Overlay, at: [f32; 2], alpha: f32) {
        const WIDTH: f32 = 0.225;
        const ROW: f32 = 0.029;
        let letters = overlay.size[1].max(0.1);
        let row = ROW * letters;
        let width = WIDTH * overlay.size[0].max(0.1);
        let count = overlay.items.len();
        let top = at[1] + row * count as f32;
        // Dark letters, as other words of presentations have them unless a
        // script says otherwise, on a pale ground that is as thick as the
        // overlay. The colors are estimates.
        self.canvas
            .rect(at, [at[0] + width, top], [1.0, 1.0, 1.0, alpha * 0.6]);
        for (index, item) in overlay.items.iter().enumerate() {
            let min = [at[0], top - row * (index + 1) as f32];
            let max = [at[0] + width, min[1] + row];
            if overlay.value == index as i64 {
                self.canvas.rect(min, max, [0.78, 0.6, 0.3, 0.8]);
            } else if self.hovers(min, max) {
                self.canvas.rect(min, max, [1.0, 0.85, 0.5, 0.6]);
            }
            let place = [min[0] + 0.006, min[1] + row * 0.22];
            // Narrower where it would not fit.
            let length = crate::text::width(self.font, item, letters).max(1e-6);
            let fitted = letters * ((width - 0.01) / length).min(1.0);
            self.canvas
                .line(self.font, item, place, fitted, Align::Left, INK);
            self.canvas
                .area(min, max, Action::Overlay(id, index as i64));
        }
    }
}

/// The width of a picture that is never stretched, for its height.
const WIDE: f32 = 16.0 / 9.0;

/// The part of a window, by its width for each unit of its height, that such a
/// picture fills.
fn inside(aspect: f32) -> [f32; 2] {
    [(WIDE / aspect).min(1.0), (aspect / WIDE).min(1.0)]
}

/// What the screen of a session looks like with the mouse at `pointer`.
/// `aspect` is the width of the window for each unit of its height.
pub fn draw(
    session: &Session,
    font: &Font,
    meshes: &dyn Meshes,
    pointer: Option<[f32; 2]>,
    aspect: f32,
) -> Canvas {
    let frame = match &session.screen {
        Screen::System(choices) if choices.stand == Stand::Escape => inside(aspect),
        _ => [1.0; 2],
    };
    let [across, up] = frame;
    let inner = |[x, y]: [f32; 2]| [0.5 + (x - 0.5) / across, 0.375 + (y - 0.375) / up];
    let mut painter = Painter {
        canvas: Canvas::default(),
        font,
        meshes,
        markup: &session.markup,
        words: &session.machine.host.module.interface,
        pointer: pointer.map(inner),
    };
    let world = &session.machine.host;
    match &session.screen {
        Screen::Menu(menu) => painter.menu(menu),
        Screen::Talk(talk) => {
            let name = world.troop(talk.partner).map(|t| t.name.as_str());
            let layout = TalkLayout::new(&session.markup);
            painter.talk(talk, name.unwrap_or(""), layout.portrait);
        }
        Screen::Map(overview) => match &session.popup {
            Some(popup) => {
                // The card under the mouse would be in the way of the menu.
                let near = None;
                let overview = crate::session::Overview {
                    near,
                    ..overview.clone()
                };
                painter.map(&overview);
                painter.map_menu(popup);
            }
            None => painter.map(overview),
        },
        Screen::Window(desk) => painter.window(desk),
        Screen::System(choices) => painter.system(choices),
        Screen::Scene => {}
        Screen::Presentation => {
            if let Some(shown) = &world.ui.presentation {
                let module = &world.module;
                let background = (module.presentations.get(shown.id as usize))
                    .map_or("none", |p| p.mesh.as_str());
                let resources: Vec<String> = (module.mesh_resources.iter())
                    .map(|m| m.mesh.clone())
                    .collect();
                painter.presentation(shown, background, &resources);
            }
        }
        Screen::Closed(why) => {
            painter
                .canvas
                .line(font, why, [0.5, 0.4], 1.2, Align::Center, LIGHT);
        }
    }
    if frame != [1.0; 2] {
        painter.canvas.shrink(frame);
        painter.pointer = pointer;
    }
    if let Some(note) = &session.note {
        painter.outlined(note, [0.5, 0.13], 0.024, Align::Center, LIGHT);
    }
    if let Some(question) = session.questions.front() {
        // What is behind it cannot be pressed.
        painter.canvas.areas.clear();
        painter.question(question);
    }
    painter.canvas
}

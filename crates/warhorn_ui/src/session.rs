//! Which screen is open and where each choice leads.

use std::collections::VecDeque;

use warhorn_script::Machine;
use warhorn_world::screens::{self, Menu, Next, Talk};
use warhorn_world::windows::{self, Window};
use warhorn_world::{PLAYER, Slot, World, doors, overlays, read_books, travel};

use crate::desk::{After, Desk, Press, describe};
use crate::markup::{Markup, fill};
use crate::options::{Sheet, Turn};

/// Screens that open each other without the player, at most.
const HOPS: usize = 10;

/// What a new character may spend on attributes, skills and proficiencies. An
/// estimate.
const NEW_POINTS: [i64; 3] = [4, 2, 10];

/// Stands in the line of a saved game between its name and the rest. The line
/// of an empty place does not have it.
pub const TAKEN: char = '\n';

/// What the player presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The n-th option of the menu that is shown.
    Option(usize),
    /// The n-th reply.
    Reply(usize),
    /// A line that needs no reply.
    Continue,
    /// An overlay of the presentation, with its new value.
    Overlay(usize, i64),
    /// The camp menu, from the map.
    Camp,
    /// The menu with the reports, from the map.
    Reports,
    /// Something in a window of the engine.
    Press(Press),
    /// The same with the key that takes a whole stack, or sends an item to the
    /// other side at once.
    Swift(Press),
    /// Opens a window from the map or in a scene.
    Look(Window),
    /// The menu of the game itself.
    System,
    /// A line of that menu.
    Wish(Wish),
    /// The answer to a question, or a box that was read.
    Answer(bool),
    /// The n-th button of the menu that a right click has opened on the map.
    Context(usize),
    /// Closes that menu.
    Dismiss,
}

/// The menu that a right click opens on a party of the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    pub party: i64,
    /// Where the click was, as the screens count.
    pub at: [f32; 2],
    /// Words, and the numbers that say what they do.
    pub lines: Vec<(String, i64)>,
}

/// What the player wants from the game itself. Whoever owns the files does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// The menu itself.
    Menu,
    Continue,
    New,
    /// The tutorial of the module.
    Tutorial,
    /// The saved games: to write one, or to load one.
    Saves,
    Loads,
    Save(usize),
    Load(usize),
    /// Saves where the game was saved last.
    SaveAgain,
    SaveAndQuit,
    Quit,
    /// The window with the options, one of its pages, and its first line.
    Options,
    Page(usize),
    Top(usize),
    /// Changes a line of that window.
    Turn(usize, Turn),
}

/// Which of the menus of the game itself is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stand {
    /// Before a game is begun.
    #[default]
    Main,
    /// During a game.
    Escape,
    /// The saved games.
    Slots,
    /// The options.
    Options,
}

/// The menu of the game itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choices {
    pub stand: Stand,
    pub lines: Vec<(String, Wish)>,
    /// What the window with the options shows.
    pub sheet: Option<Sheet>,
}

impl Choices {
    /// The words of a line. Lines that are not there cannot be chosen.
    pub(crate) fn line(&self, wish: Wish) -> Option<&str> {
        let found = self.lines.iter().find(|(_, w)| *w == wish);
        found.map(|(text, _)| text.as_str())
    }
}

/// A mission that scripts have asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    pub scene: usize,
    /// The entry point, if a door leads to it.
    pub entry: Option<u32>,
}

/// Who waits for the answer to a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// Nobody: it only has to be read.
    Nothing,
    /// A script in a scene.
    Script,
    /// A window with things that will be left behind.
    Dump,
    /// What will be done after a yes.
    Wish(Wish),
}

/// A box over everything else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub text: String,
    pub about: About,
}

impl Question {
    /// Whether it wants a yes or a no.
    pub fn asks(&self) -> bool {
        self.about != About::Nothing
    }
}

/// Words on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// The middle of the line, and of the letters.
    pub at: [f32; 2],
    pub text: String,
    /// The size of the letters.
    pub size: f32,
    pub color: [f32; 4],
    /// A number that begins at the place, at the feet of its letters, and has
    /// no dark edge.
    pub beside: bool,
}

/// A line about something on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Remark {
    pub text: String,
    pub color: [f32; 4],
    /// One of the smaller lines of a list, such as those about the troops.
    pub listed: bool,
}

/// What is written over the campaign map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overview {
    pub labels: Vec<Label>,
    /// The date and the hour.
    pub clock: [String; 2],
    /// Whether time stands still.
    pub rests: bool,
    /// What is known about the place or the party under the mouse, and where
    /// it is.
    pub near: Option<([f32; 2], Vec<Remark>)>,
    /// The last messages, the newest last.
    pub messages: Vec<(String, [f32; 4])>,
    /// How the camera is turned and how steeply it looks down, for the compass.
    pub view: [f32; 2],
}

pub enum Screen {
    Menu(Menu),
    Talk(Talk),
    Presentation,
    /// The campaign map. Whoever draws it fills in the words.
    Map(Overview),
    /// A window of the engine.
    Window(Box<Desk>),
    /// The menu of the game itself.
    System(Choices),
    /// A scene is open, and nothing is over it.
    Scene,
    /// No screen of this crate is open. Says why.
    Closed(String),
}

pub struct Session {
    pub machine: Machine<World>,
    /// Where the parts of the windows are.
    pub markup: Markup,
    pub screen: Screen,
    /// A word about something that could not be done.
    pub note: Option<String>,
    pub quit: bool,
    /// Whether scripts that leave the game lead back to the menu of the game
    /// instead of ending the program: so in the tutorial.
    pub quits_to_menu: bool,
    /// The menu that follows character creation. The engine of the original
    /// opens it; the module does not ask for it.
    arrival: Option<usize>,
    /// Whether closing a screen leads to the campaign map.
    on_map: bool,
    /// Whether missions can start. Otherwise the menus stay.
    pub plays: bool,
    /// Whether a scene is open, maybe behind a screen.
    pub in_scene: bool,
    /// The scene to open next. Whoever runs the scenes takes it.
    pub call: Option<Call>,
    /// Scripts want the scene to end.
    pub scene_ends: bool,
    pub questions: VecDeque<Question>,
    /// The answer to the question of a script in a scene.
    pub answer: Option<bool>,
    pub wish: Option<Wish>,
    /// The menu of a party on the map, while the map is open.
    pub popup: Option<Popup>,
    /// What was open before a window.
    behind: Option<Screen>,
    /// The overlay of the presentation that the mouse is on.
    hovered: Option<usize>,
}

impl Session {
    pub fn new(machine: Machine<World>) -> Self {
        Self {
            markup: Markup::new(&machine.host.module.game_variables),
            machine,
            screen: Screen::Closed("nothing is open".to_owned()),
            note: None,
            quit: false,
            quits_to_menu: false,
            arrival: None,
            on_map: false,
            plays: false,
            in_scene: false,
            call: None,
            scene_ends: false,
            questions: VecDeque::new(),
            answer: None,
            wish: None,
            popup: None,
            behind: None,
            hovered: None,
        }
    }

    /// Opens a loaded campaign on the map.
    pub fn resume(&mut self, machine: Machine<World>) {
        let plays = self.plays;
        *self = Self::new(machine);
        self.plays = plays;
        self.on_map = true;
        self.screen = Screen::Map(Overview::default());
    }

    /// Closes everything that belongs to a game.
    pub fn shut(&mut self) {
        (self.behind, self.call, self.arrival) = (None, None, None);
        (self.in_scene, self.scene_ends, self.on_map) = (false, false, false);
        self.popup = None;
        self.questions.clear();
        self.screen = Screen::Closed(String::new());
    }

    /// The screen that is open, or the one behind the menu of the game itself.
    pub fn base(&self) -> &Screen {
        match (&self.screen, &self.behind) {
            (Screen::System(_), Some(behind)) => behind,
            (screen, _) => screen,
        }
    }

    /// Whether time stands still in the scene.
    pub fn covers_scene(&self) -> bool {
        !matches!(self.screen, Screen::Scene) || !self.questions.is_empty()
    }

    /// Takes the boxes and the question that scripts have made.
    pub fn collect(&mut self) {
        let world = &mut self.machine.host;
        for (title, text) in std::mem::take(&mut world.ui.boxes) {
            let about = About::Nothing;
            self.questions.push_back(Question { title, text, about });
        }
        if let Some(text) = world.stage.field.question.take() {
            self.ask(text, About::Script);
        }
    }

    /// Asks the player for a yes or a no.
    pub fn ask(&mut self, text: String, about: About) {
        let title = String::new();
        self.questions.push_back(Question { title, text, about });
    }

    /// The text of the original for a key.
    pub fn say(&self, key: &str, usual: &str) -> String {
        let words = &self.machine.host.module.interface;
        words
            .get(key)
            .map_or_else(|| usual.to_owned(), |t| t.trim().to_owned())
    }

    /// Goes on with what scripts have asked for in a scene.
    pub fn follow_scene(&mut self) {
        self.collect();
        let next = screens::next_in_scene(&mut self.machine);
        if next != Next::Stay {
            self.go(next);
        }
    }

    /// Talks to someone in the scene.
    pub fn talk_in_scene(&mut self, troop: i64, agent: i64) {
        self.machine.host.ui.partner_agent = Some(agent);
        self.go(Next::Talk(troop));
    }

    /// Goes through a door to another scene.
    pub fn go_through(&mut self, door: doors::Arrival) {
        self.machine.host.realm.mission.requested = false;
        (self.call, self.screen) = (
            Some(Call {
                scene: door.scene,
                entry: Some(door.entry),
            }),
            Screen::Scene,
        );
    }

    /// The scene is over. The menu that led to it, or the one that scripts have
    /// asked for in the meantime, opens.
    pub fn scene_over(&mut self) {
        (self.in_scene, self.scene_ends) = (false, false);
        doors::clear(&mut self.machine);
        let world = &mut self.machine.host;
        world.realm.mission.clear();
        (world.ui.leave, world.ui.partner_agent) = (false, None);
        world.ui.hint = None;
        // What was shown over the scene goes with it.
        world.ui.presentation.take_if(|p| p.over_scene);
        self.back();
    }

    /// Returns to what is behind a screen that has closed.
    fn back(&mut self) {
        // Books may have changed hands.
        if matches!(self.screen, Screen::Window(_)) {
            read_books(&mut self.machine);
        }
        if let Some(behind) = self.behind.take() {
            self.screen = behind;
            if let Screen::Talk(talk) = &self.screen
                && talk.is_over()
            {
                let talk = talk.clone();
                self.talked(talk);
            }
            return;
        }
        if self.in_scene {
            self.screen = Screen::Scene;
            self.follow_scene();
            return;
        }
        let next = screens::next(&mut self.machine);
        self.close("back to the map".to_owned());
        match (next, self.machine.host.ui.menu) {
            (Next::Stay, Some(menu)) => self.go(Next::Menu(menu)),
            (Next::Stay, None) if self.on_map => travel::leave(&mut self.machine.host),
            (next, _) => self.go(next),
        }
    }

    /// Opens the menu of the game itself over whatever is open.
    pub fn open_system(&mut self, choices: Choices) {
        let before = std::mem::replace(&mut self.screen, Screen::System(choices));
        if !matches!(before, Screen::System(_)) {
            self.behind = Some(before);
        }
    }

    fn open_window(&mut self, window: Window) {
        self.machine.host.ui.dump.clear();
        read_books(&mut self.machine);
        let desk = Desk::open(&mut self.machine, window);
        self.screen = Screen::Window(Box::new(desk));
    }

    /// Goes to the campaign map. From now on, screens close to it.
    pub fn open_map(&mut self) {
        self.on_map = true;
        self.arrival = None;
        self.machine.host.ui.menu = None;
        travel::leave(&mut self.machine.host);
        self.screen = Screen::Map(Overview::default());
    }

    /// Lets one step of campaign time pass, if the map is open.
    pub fn travel(&mut self) {
        if matches!(self.screen, Screen::Map(_)) {
            let next = travel::step(&mut self.machine);
            self.go(next);
            self.collect_messages();
            if !matches!(self.screen, Screen::Map(_)) {
                self.popup = None;
            }
        }
    }

    /// Opens the menu of a party that the right button was pressed on. Does
    /// nothing if the module offers nothing for it.
    pub fn open_popup(&mut self, party: i64, at: [f32; 2]) {
        self.popup = None;
        if !matches!(self.screen, Screen::Map(_)) || !self.questions.is_empty() {
            return;
        }
        let lines = windows::context_menu(&mut self.machine, party);
        self.popup = Some(Popup { party, at, lines }).filter(|p| !p.lines.is_empty());
    }

    /// Does what a button of that menu says.
    fn choose_popup(&mut self, line: usize) {
        let Some(popup) = self.popup.take() else {
            return;
        };
        let Some(&(_, value)) = popup.lines.get(line) else {
            return;
        };
        windows::context_button(&mut self.machine, popup.party, value);
        match screens::next(&mut self.machine) {
            // A window closes back to the map.
            Next::Window(window) => {
                let before = std::mem::replace(&mut self.screen, Screen::Scene);
                self.behind = Some(before);
                self.open_window(window);
            }
            next => self.go(next),
        }
    }

    fn close(&mut self, why: String) {
        self.screen = if self.in_scene {
            Screen::Scene
        } else if self.on_map {
            Screen::Map(Overview::default())
        } else {
            Screen::Closed(why)
        };
    }

    fn find_menu(&self, id: &str) -> Option<usize> {
        let menus = &self.machine.host.module.menus;
        let full = format!("menu_{id}");
        menus.iter().position(|m| m.id == id || m.id == full)
    }

    pub fn open_menu(&mut self, id: &str) -> Result<(), String> {
        let index = self
            .find_menu(id)
            .ok_or_else(|| format!("there is no menu {id:?}"))?;
        if self.machine.host.module.menus[index].id == "menu_start_game_0" {
            self.arrival = self.find_menu("menu_start_phase_2");
        }
        self.go(Next::Menu(index));
        Ok(())
    }

    /// A troop (`trp_x` or `x`) to talk to, or a line of the dialogs.
    pub fn open_dialog(&mut self, id: &str) -> Result<(), String> {
        let module = self.machine.host.module.clone();
        let full = format!("trp_{id}");
        let talk = if let Some(troop) = module
            .troops
            .iter()
            .position(|t| t.id == id || t.id == full)
        {
            screens::talk(&mut self.machine, troop as i64)
        } else {
            let line = (module.dialogs.iter())
                .position(|d| d.id == id || d.id.strip_prefix("dlga_") == Some(id))
                .ok_or_else(|| format!("there is no troop or dialog line {id:?}"))?;
            screens::talk_from(&mut self.machine, line).ok_or("the line cannot be said")?
        };
        if talk.is_over() {
            return Err(format!("{id:?} has nothing to say"));
        }
        self.screen = Screen::Talk(talk);
        Ok(())
    }

    pub fn open_presentation(&mut self, id: &str) -> Result<(), String> {
        let presentations = &self.machine.host.module.presentations;
        let full = format!("prsnt_{id}");
        let index = (presentations.iter())
            .position(|p| p.id == id || p.id == full)
            .ok_or_else(|| format!("there is no presentation {id:?}"))?;
        self.go(Next::Presentation(index as i64));
        Ok(())
    }

    /// Takes the n-th choice of whatever is open.
    pub fn pick(&mut self, at: usize) {
        let action = match &self.screen {
            _ if !self.questions.is_empty() => Action::Answer(true),
            Screen::Menu(_) => Action::Option(at),
            Screen::Talk(talk) if talk.replies.is_empty() => Action::Continue,
            Screen::Talk(_) => Action::Reply(at),
            Screen::Presentation => Action::Overlay(at, 0),
            Screen::System(choices) => match choices.lines.get(at) {
                Some((_, wish)) => Action::Wish(*wish),
                None => return,
            },
            Screen::Window(desk) => match desk.board.buttons.get(at) {
                Some(crate::desk::Button {
                    press: Some(press), ..
                }) => Action::Press(*press),
                _ => return,
            },
            Screen::Map(_) if self.popup.is_some() => Action::Context(at),
            Screen::Map(_) | Screen::Scene | Screen::Closed(_) => return,
        };
        self.act(action);
    }

    /// Shows a menu on its own, as `all-menus` does. False if it moves on as it
    /// opens.
    pub fn preview_menu(&mut self, index: usize) -> bool {
        self.machine.host.ui = Default::default();
        self.machine.host.realm.menu = None;
        let opened = screens::open(&mut self.machine, index);
        let shows = opened.is_ok();
        self.screen = match opened {
            Ok(menu) => Screen::Menu(menu),
            Err(_) => Screen::Closed(String::new()),
        };
        shows
    }

    /// Does what the player pressed.
    pub fn act(&mut self, action: Action) {
        self.note = None;
        if let Action::Answer(yes) = action {
            match self.questions.pop_front().map(|q| q.about) {
                Some(About::Script) => self.answer = Some(yes),
                Some(About::Dump) if yes => {
                    self.machine.host.ui.dump.clear();
                    self.back();
                }
                Some(About::Wish(wish)) if yes => self.wish = Some(wish),
                _ => {}
            }
            return;
        }
        // A question has to be answered first.
        if !self.questions.is_empty() {
            return;
        }
        // Whatever else is pressed closes the menu of a party.
        match action {
            Action::Context(line) => {
                self.choose_popup(line);
                self.collect_messages();
                return;
            }
            Action::Dismiss => {
                self.popup = None;
                return;
            }
            _ => self.popup = None,
        }
        if let Screen::Window(desk) = &mut self.screen {
            let (press, swift) = match action {
                Action::Press(press) => (press, false),
                Action::Swift(press) => (press, true),
                _ => return,
            };
            let naming = desk.naming.is_some();
            let after = desk.press(&mut self.machine, press, swift);
            // The player has a name now.
            if naming && after == After::Close {
                windows::name_player_party(&mut self.machine);
            }
            self.finish_press(after);
            return;
        }
        match (&self.screen, action) {
            (_, Action::Wish(Wish::Continue)) => self.back(),
            (Screen::System(_), Action::Press(Press::Scroll(_, top))) => {
                self.wish = Some(Wish::Top(top));
            }
            (Screen::System(choices), Action::Wish(wish)) => {
                // Another game is there already.
                let taken = choices.line(wish).and_then(|text| text.split_once(TAKEN));
                let taken = taken.filter(|_| matches!(wish, Wish::Save(_)));
                if let Some((name, _)) = taken {
                    let name = name.split_once(": ").map_or(name, |(_, name)| name);
                    let usual = "Savegame for %s will be overwritten. Are you sure?";
                    let text = fill(&self.say("ui_confirm_overwrite", usual), &[&name]);
                    self.ask(text, About::Wish(wish));
                } else {
                    self.wish = Some(wish);
                }
            }
            (_, Action::Wish(wish)) => self.wish = Some(wish),
            (_, Action::System) => self.wish = Some(Wish::Menu),
            (Screen::Map(_) | Screen::Scene, Action::Look(window)) => {
                let before = std::mem::replace(&mut self.screen, Screen::Scene);
                self.behind = Some(before);
                self.open_window(window);
            }
            (Screen::Menu(menu), Action::Option(at)) => {
                let Some(option) = menu.options.get(at).filter(|o| o.enabled) else {
                    return;
                };
                let next = screens::choose(&mut self.machine, menu.index, option.index);
                // An option that leads nowhere may have changed the menu.
                let next = match next {
                    Next::Stay => Next::Menu(menu.index),
                    other => other,
                };
                self.go(next);
            }
            (Screen::Talk(talk), Action::Reply(at)) => {
                let talk = screens::answer(&mut self.machine, talk, at);
                self.talked(talk);
            }
            (Screen::Talk(talk), Action::Continue) => {
                let talk = screens::proceed(&mut self.machine, talk);
                self.talked(talk);
            }
            (Screen::Presentation, Action::Overlay(id, value)) => {
                overlays::change(&mut self.machine, id, value);
                self.settle_presentation();
            }
            (Screen::Map(_), Action::Camp) => {
                if let Err(error) = self.open_menu("camp") {
                    self.note = Some(error);
                }
            }
            (Screen::Map(_), Action::Reports) => {
                if let Err(error) = self.open_menu("reports") {
                    self.note = Some(error);
                }
            }
            _ => {}
        }
        self.collect_messages();
    }

    /// Boxes that scripts have made outside of scenes are shown at once.
    fn collect_messages(&mut self) {
        if !self.in_scene {
            self.collect();
        }
    }

    fn finish_press(&mut self, after: After) {
        match after {
            After::Nothing => {}
            After::Close => self.back(),
            After::Statistics => {
                let text = windows::statistics(&mut self.machine).join("\n");
                let title = self.say("ui_statistics", "Statistics");
                let about = About::Nothing;
                self.questions.push_back(Question { title, text, about });
            }
            After::Ask(number) => {
                let (key, usual) = if number == 1 {
                    (
                        "ui_dumping_value_item",
                        "One item will be permanently lost, are you sure?",
                    )
                } else {
                    (
                        "ui_dumping_value_items",
                        "%d items will be permanently lost, are you sure?",
                    )
                };
                let text = fill(&self.say(key, usual), &[&number]);
                self.ask(text, About::Dump);
            }
            After::Talk { troop, captive } => {
                let talk = screens::talk_to_own(&mut self.machine, troop, captive);
                match talk.filter(|t| !t.is_over()) {
                    Some(talk) => self.screen = Screen::Talk(talk),
                    None => self.note = Some("They have nothing to say.".to_owned()),
                }
            }
        }
    }

    /// Whether letters belong to the name of a new character.
    pub fn is_naming(&self) -> bool {
        matches!(&self.screen, Screen::Window(desk) if desk.naming.is_some())
    }

    pub fn write(&mut self, letter: Option<char>) {
        if let Screen::Window(desk) = &mut self.screen {
            desk.write(&mut self.machine, letter);
        }
    }

    /// A key or a button, by the number that scripts use, was pressed and let
    /// go in this frame. For whoever shows the screens without a keyboard.
    pub fn key(&mut self, number: i64) {
        let ui = &mut self.machine.host.ui;
        ui.begin_frame();
        ui.keys.press(number);
        ui.keys.release(number);
    }

    /// The overlay that the mouse is on.
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Tells a presentation that the mouse has moved to another overlay.
    pub fn hover(&mut self, over: Option<usize>) {
        if !matches!(self.screen, Screen::Presentation) || over == self.hovered {
            return;
        }
        if let Some(left) = std::mem::replace(&mut self.hovered, over) {
            overlays::point_at(&mut self.machine, left, true);
        }
        if let Some(entered) = over {
            overlays::point_at(&mut self.machine, entered, false);
        }
        self.settle_presentation();
    }

    /// Tells a presentation that a button of the mouse was pressed on an
    /// overlay.
    pub fn press_overlay(&mut self, overlay: usize, button: i64) {
        if matches!(self.screen, Screen::Presentation) {
            overlays::press_on(&mut self.machine, overlay, button);
            self.settle_presentation();
        }
    }

    /// Writes what the box about an item says, if a script has just asked
    /// for it.
    fn describe_details(&mut self) {
        let presentation = self.machine.host.ui.presentation.as_ref();
        let Some(details) = presentation.and_then(|p| p.details.as_ref()) else {
            return;
        };
        if !details.lines.is_empty() {
            return;
        }
        let (item, modifier, price) = (details.item, details.modifier, details.price);
        let slot = Slot {
            item,
            modifier,
            amount: 0,
        };
        let mut lines = describe(&mut self.machine, slot);
        let value = self.machine.host.item(item).map_or(0, |i| i.value);
        if price > 0 {
            let price = value * price / 100;
            lines.push(fill(&self.say("ui_price", "Price: %d"), &[&price]));
        }
        let presentation = self.machine.host.ui.presentation.as_mut();
        if let Some(details) = presentation.and_then(|p| p.details.as_mut()) {
            details.lines = lines;
        }
    }

    /// Lets time pass: presentations run and end.
    pub fn frame(&mut self, hundredths: i64) {
        if matches!(self.screen, Screen::Presentation) && hundredths > 0 {
            overlays::frame(&mut self.machine, hundredths);
            self.settle_presentation();
        }
    }

    fn talked(&mut self, talk: Talk) {
        // A window that opens during the talk goes before the next words.
        let window = self.machine.host.ui.window.take();
        if let Some(window) = window {
            self.behind = Some(Screen::Talk(talk));
            self.open_window(window);
            return;
        }
        if talk.is_over() && self.in_scene {
            self.screen = Screen::Scene;
            self.machine.host.ui.partner_agent = None;
            self.follow_scene();
        } else if talk.is_over() {
            let next = screens::next(&mut self.machine);
            self.close("the conversation is over".to_owned());
            match (next, self.machine.host.ui.menu) {
                (Next::Stay, Some(menu)) if self.on_map => self.go(Next::Menu(menu)),
                (Next::Stay, _) => {
                    // The party that was met on the map goes on.
                    if self.on_map {
                        travel::leave(&mut self.machine.host);
                    }
                }
                (next, _) => self.go(next),
            }
        } else {
            self.screen = Screen::Talk(talk);
        }
    }

    fn settle_presentation(&mut self) {
        self.describe_details();
        let over = (self.machine.host.ui.presentation.as_ref()).is_none_or(|p| p.is_over());
        // A presentation may start another one, or itself anew.
        if let Some(id) = self.machine.host.ui.start_presentation.take() {
            self.go(Next::Presentation(id));
        } else if over {
            self.machine.host.ui.presentation = None;
            self.close("the presentation is over".to_owned());
            let next = screens::next(&mut self.machine);
            if next != Next::Stay {
                self.go(next);
            }
        }
    }

    fn go(&mut self, mut next: Next) {
        for _ in 0..HOPS {
            match next {
                Next::Menu(index) => match screens::open(&mut self.machine, index) {
                    Ok(menu) => {
                        self.screen = Screen::Menu(menu);
                        return;
                    }
                    Err(other) => next = other,
                },
                Next::Presentation(id) => {
                    if let Err(error) = overlays::start(&mut self.machine, id) {
                        self.note = Some(error.0);
                        return;
                    }
                    self.screen = Screen::Presentation;
                    self.hovered = None;
                    self.settle_presentation();
                    return;
                }
                Next::Talk(troop) => {
                    let talk = screens::talk(&mut self.machine, troop);
                    self.talked(talk);
                    return;
                }
                Next::Map if self.in_scene => {
                    self.scene_ends = true;
                    return;
                }
                Next::Map => match self.arrival.take() {
                    Some(menu) => {
                        self.machine.host.realm.menu = None;
                        self.machine.host.ui.menu = Some(menu);
                        if self.plays {
                            // Time to spend the first points and to choose a
                            // name.
                            let module = self.machine.host.module.clone();
                            if let Ok(player) = self.machine.host.troop_mut(PLAYER) {
                                player.points = NEW_POINTS;
                                // The module puts everything into the bags.
                                player.equip(&module);
                            }
                            self.open_window(Window::Character(PLAYER));
                            if let Screen::Window(desk) = &mut self.screen {
                                desk.naming = Some(String::new());
                                desk.write(&mut self.machine, None);
                            }
                            return;
                        }
                        next = Next::Menu(menu);
                    }
                    None => {
                        self.close("back to the map".to_owned());
                        return;
                    }
                },
                Next::Window(window) => {
                    self.open_window(window);
                    return;
                }
                Next::Mission if self.plays => {
                    let scene = self.machine.host.realm.mission.scene;
                    let scene = scene.and_then(|s| usize::try_from(s).ok()).unwrap_or(0);
                    self.call = Some(Call { scene, entry: None });
                    self.screen = Screen::Scene;
                    return;
                }
                Next::Mission => {
                    let mission = &self.machine.host.realm.mission;
                    let scene = (mission.scene)
                        .and_then(|s| self.machine.host.module.scenes.get(s as usize))
                        .map_or("?", |s| s.id.as_str());
                    let why = format!("a mission starts in {scene}");
                    let menu = self.machine.host.ui.menu.filter(|_| self.on_map);
                    let Some(menu) = menu else {
                        self.screen = Screen::Closed(why);
                        return;
                    };
                    // Missions do not start from the map yet, so the menu that
                    // asked for one stays, and not the one that follows it.
                    self.note = Some(format!("not made yet: {why}"));
                    self.machine.host.realm.menu = None;
                    next = Next::Menu(menu);
                }
                Next::Quit => {
                    if self.quits_to_menu {
                        self.wish = Some(Wish::Quit);
                    } else {
                        self.quit = true;
                    }
                    return;
                }
                Next::Missing(screen) => {
                    self.note = Some(format!("the {screen} screen is not made yet"));
                    return;
                }
                Next::Stay => return,
            }
        }
    }
}

//! The windows of the engine: what they list, what can be pressed in them and
//! what that does. Where the parts stand is up to the file of the module, see
//! [`crate::markup`].

use warhorn_formats::text::{Item, decode};
use warhorn_script::{Kind, Machine};
use warhorn_world::links::Goal;
use warhorn_world::modifiers::modified;
use warhorn_world::tableaux;
use warhorn_world::windows::{self, DUMP, Deal, Place, Window};
use warhorn_world::{EQUIPMENT, MAIN_PARTY, PLAYER, Party, Slot, Stack, Troop, World, demand};

use crate::canvas::{Lie, Stance};
use crate::markup::fill;

/// Letters in a name.
const LONGEST_NAME: usize = 24;
/// The lists of a window: on the left, on the right, and those below them.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;
pub const LEFT_BELOW: usize = 2;
pub const RIGHT_BELOW: usize = 3;

/// Items in a row of a bag, and the places that are always there on the other
/// side.
pub(crate) const ACROSS: usize = 3;
const LEAST: usize = 9;

/// A stack of soldiers or prisoners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    pub party: i64,
    pub troop: i64,
    pub captive: bool,
}

/// Something about a person that has an explanation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Talent {
    Attribute(usize),
    Skill(usize),
    Proficiency(usize),
}

/// A chapter of the notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// What has happened.
    Log,
    /// The same with everything that was said on the way.
    Recent,
    Notes(Kind),
    /// Pages about the game that belong to the module.
    Concepts,
}

/// Something that can be pressed in a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Picks an item up, or puts the one that was picked up there.
    Place(Place),
    /// Puts the item that was picked up on the other side, or on the own one.
    Side(bool),
    /// Forgets what was picked up.
    LetGo,
    Unit(Unit),
    /// Whose character is shown: the one before or the one after.
    Person(bool),
    /// Moves a list to a line.
    Scroll(usize, usize),
    Tab(Tab),
    /// A page of the notes.
    Page(Tab, i64),
    /// The page that was open before, or the one after it.
    Turn(bool),
    Explain(Talent),
    Improve(Talent),
    Deed(Deed),
    /// Undoes what was done in the window.
    Reset,
    /// What the module says the player has done.
    Statistics,
    Close,
}

/// What can be done with the stack that was picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    /// To the other party.
    March,
    Dismiss,
    Upgrade(usize),
    Reorder(bool),
    Sell,
    Talk,
}

/// A place for an item.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub press: Press,
    pub mesh: Option<String>,
    pub lie: Lie,
    /// What is left of it.
    pub note: String,
    pub picked: bool,
    /// What a player wants to know about it. The first line is the name.
    pub facts: Vec<String>,
}

/// A line of a list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub text: String,
    /// Stands at the right end.
    pub note: String,
    pub press: Option<Press>,
    /// A button beside it.
    pub more: Option<Press>,
    pub picked: bool,
    /// Whether the lines below belong to it.
    pub heading: bool,
    /// Whether nobody in it can fight.
    pub hurt: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Cells(Vec<Cell>),
    Rows(Vec<Row>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub title: String,
    pub content: Content,
}

/// What is shown above the text of a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Print {
    Figure(i64, Stance),
    /// A flat mesh, and how high it is for its width.
    Mesh(String, f32),
}

/// A text in a place that the file of the module describes.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    pub spot: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub spot: &'static str,
    pub text: String,
    /// Nothing, if it cannot be pressed now.
    pub press: Option<Press>,
}

/// Everything a window shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    /// By [`LEFT`] and the other numbers.
    pub lists: [Option<Column>; 4],
    /// What the player and a companion wear.
    pub worn: [Vec<Cell>; 2],
    /// What that protects from.
    pub armor: [Vec<String>; 2],
    /// Those who are shown: in the middle and on the left.
    pub figures: [Option<i64>; 2],
    /// The picture of a page of the notes.
    pub picture: Option<Print>,
    pub tabs: Vec<(String, Press, bool)>,
    pub words: Vec<Words>,
    /// The explanation of something.
    pub about: String,
    /// What went wrong.
    pub complaint: Option<String>,
    pub buttons: Vec<Button>,
}

impl Board {
    fn say(&mut self, spot: &'static str, text: impl Into<String>) {
        let text = text.into();
        self.words.push(Words { spot, text });
    }

    fn button(&mut self, spot: &'static str, text: impl Into<String>, press: Option<Press>) {
        let text = text.into();
        self.buttons.push(Button { spot, text, press });
    }
}

/// What a window can undo.
#[derive(Debug, Clone)]
struct Before {
    parties: Vec<(i64, Party)>,
    troops: Vec<(i64, Troop)>,
}

/// An open window.
#[derive(Debug, Clone)]
pub struct Desk {
    pub window: Window,
    pub board: Board,
    /// The first line of each list that is shown.
    pub tops: [usize; 4],
    person: i64,
    place: Option<Place>,
    unit: Option<Unit>,
    tab: Tab,
    topic: Option<i64>,
    /// The pages that were read, and which of them is open.
    history: Vec<(Tab, Option<i64>)>,
    open: usize,
    talent: Option<Talent>,
    complaint: Option<String>,
    /// The name of a new character while it is being written.
    pub naming: Option<String>,
    before: Option<Before>,
}

/// What a press leads to, apart from changes in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Nothing,
    Close,
    /// So many things would be left behind.
    Ask(usize),
    /// Shows the statistics of the player.
    Statistics,
    /// A talk with someone of the party.
    Talk {
        troop: i64,
        captive: bool,
    },
}

/// The mesh that an inventory shows for an item. Some have their own.
fn picture(item: &Item) -> Option<String> {
    const VARIANT: u32 = 60;
    const INVENTORY: i64 = 1;
    let variant = |wanted: i64| (item.meshes.iter()).find(|(_, bits)| bits >> VARIANT == wanted);
    let found = variant(INVENTORY)
        .or_else(|| variant(0))
        .or(item.meshes.first());
    found.map(|(mesh, _)| mesh.clone())
}

/// How an item lies in its place, by its kind.
fn lie(item: &Item) -> Lie {
    match item.flags & 0xff {
        // Swords, axes, spears, bows and what is thrown.
        2..=4 | 8 | 10 => Lie::Blade,
        5 | 6 => Lie::Arrow,
        9 => Lie::Crossbow,
        _ => Lie::Upright,
    }
}

/// The text of the original for a key.
fn say(world: &World, key: &str, usual: &str) -> String {
    let words = &world.module.interface;
    words
        .get(key)
        .map_or_else(|| usual.to_owned(), |t| t.trim().to_owned())
}

/// The four attributes and the six proficiencies: the keys of their names and
/// explanations, and what they are called without the files.
const ATTRIBUTES: [(&str, &str, &str); 4] = [
    ("ui_str", "ui_explanation_strength", "STR"),
    ("ui_agi", "ui_explanation_agility", "AGI"),
    ("ui_int", "ui_explanation_intelligence", "INT"),
    ("ui_cha", "ui_explanation_charisma", "CHA"),
];
const PROFICIENCIES: [(&str, &str, &str); 7] = [
    (
        "ui_one_handed_weapons",
        "ui_explanation_one_handed_weapon",
        "One Handed Weapons",
    ),
    (
        "ui_two_handed_weapons",
        "ui_explanation_two_handed_weapon",
        "Two Handed Weapons",
    ),
    ("ui_polearms", "ui_explanation_polearm", "Polearms"),
    ("ui_archery", "ui_explanation_archery", "Archery"),
    ("ui_crossbows", "ui_explanation_crossbow", "Crossbows"),
    ("ui_throwing", "ui_explanation_throwing", "Throwing"),
    ("ui_firearms", "ui_explanation_firearms", "Firearms"),
];

/// Whether the character window lists a proficiency. `module.ini` can say so
/// with `display_wp_*`; without the key all but firearms are listed.
fn shows_proficiency(world: &World, at: usize) -> bool {
    const KEYS: [&str; 7] = [
        "display_wp_one_handed",
        "display_wp_two_handed",
        "display_wp_polearms",
        "display_wp_archery",
        "display_wp_crossbows",
        "display_wp_throwing",
        "display_wp_firearms",
    ];
    let key = KEYS.get(at).copied().unwrap_or_default();
    world.module.ini.flag(key).unwrap_or(at + 1 < KEYS.len())
}
/// The attribute of a skill is in the low bits of its flags.
const SKILL_ATTRIBUTE: i64 = 0xf;
/// Skills that are not in use.
const UNUSED_SKILL: i64 = 0x100;

/// What the morale is called. Where one name ends and the next one begins is an
/// estimate.
const MORALE: [(i64, &str, &str); 7] = [
    (90, "ui_excellent", "Excellent"),
    (75, "ui_very_high", "Very high"),
    (60, "ui_above_average", "Above average"),
    (45, "ui_average", "Average"),
    (30, "ui_below_average", "Below average"),
    (15, "ui_low", "Low"),
    (i64::MIN, "ui_very_low", "Very low"),
];

impl Desk {
    pub fn open(machine: &mut Machine<World>, window: Window) -> Self {
        let (tab, topic) = match window {
            Window::Notes(Some((kind, id))) => (Tab::Notes(kind), Some(id)),
            _ => (Tab::Notes(Kind::Quest), None),
        };
        let mut desk = Self {
            window,
            board: Board::default(),
            tops: [0; 4],
            person: match window {
                Window::Bags(troop) | Window::Character(troop) => troop,
                _ => PLAYER,
            },
            place: None,
            unit: None,
            tab,
            topic,
            history: vec![(tab, topic)],
            open: 0,
            talent: None,
            complaint: None,
            naming: None,
            before: None,
        };
        windows::refresh(machine);
        desk.remember(&machine.host);
        desk.refresh(machine);
        desk
    }

    /// Writes down what a reset brings back.
    fn remember(&mut self, world: &World) {
        let (parties, troops) = match self.window {
            Window::Character(_) => (vec![], vec![self.person]),
            Window::Party | Window::Exchange { .. } | Window::Give(_) | Window::Captives => {
                let parties = std::iter::once(MAIN_PARTY).chain(self.other_party());
                (parties.collect(), vec![PLAYER])
            }
            _ => return,
        };
        self.before = Some(Before {
            parties: (parties.into_iter())
                .filter_map(|id| Some((id, world.party(id).ok()?.clone())))
                .collect(),
            troops: (troops.into_iter())
                .filter_map(|id| Some((id, world.troop(id).ok()?.clone())))
                .collect(),
        });
    }

    fn reset(&mut self, world: &mut World) {
        let Some(before) = self.before.clone() else {
            return;
        };
        for (id, old) in before.parties {
            if let Ok(party) = world.party_mut(id) {
                *party = old;
            }
        }
        for (id, old) in before.troops {
            if let Ok(troop) = world.troop_mut(id) {
                let name = [&mut troop.name, &mut troop.plural].map(std::mem::take);
                *troop = old;
                // The name has its own line to be changed in.
                [troop.name, troop.plural] = name;
            }
        }
        self.unit = None;
    }

    /// Whoever is on the other side.
    fn other(&self) -> Option<i64> {
        match self.window {
            Window::Trade(troop) | Window::Loot(troop) => Some(troop),
            Window::Bags(troop) if troop != PLAYER => Some(troop),
            _ => None,
        }
    }

    fn other_party(&self) -> Option<i64> {
        match self.window {
            Window::Exchange { party, .. } | Window::Give(party) => Some(party),
            _ => None,
        }
    }

    /// Writes a letter of the name of a new character, or takes one back.
    pub fn write(&mut self, machine: &mut Machine<World>, letter: Option<char>) {
        let Some(name) = &mut self.naming else { return };
        match letter {
            Some(letter) if name.chars().count() < LONGEST_NAME => name.push(letter),
            Some(_) => {}
            None => {
                name.pop();
            }
        }
        let written = name.trim().to_owned();
        if !written.is_empty()
            && let Ok(person) = machine.host.troop_mut(self.person)
        {
            (person.name, person.plural) = (written.clone(), written);
        }
        self.refresh(machine);
    }

    /// The item that was picked up.
    pub fn carried(&self) -> Option<Place> {
        self.place
    }

    /// Does what was pressed. `swift` means all of a stack at once, and an item
    /// that goes to the other side without being carried there.
    pub fn press(&mut self, machine: &mut Machine<World>, press: Press, swift: bool) -> After {
        self.complaint = None;
        let mut after = After::Nothing;
        let mut result = Ok(());
        match press {
            Press::Close => {
                return match machine.host.ui.dump.len() {
                    0 => After::Close,
                    number => After::Ask(number),
                };
            }
            Press::Place(place) if swift => {
                self.place = None;
                result = self.send(machine, place);
            }
            Press::Place(place) => result = self.touch(machine, place),
            Press::Side(other) => {
                if let Some(place) = self.place.take()
                    && self.is_theirs(place) != other
                {
                    result = self.cross(machine, place);
                }
            }
            Press::LetGo => self.place = None,
            Press::Unit(unit) => {
                self.unit = Some(unit);
                if swift && self.window != Window::Party {
                    let deed = if self.window == Window::Captives {
                        Deed::Sell
                    } else {
                        Deed::March
                    };
                    result = self.command(machine, unit, deed, true);
                }
            }
            Press::Person(next) => {
                let all = windows::companions(&machine.host);
                let at = all.iter().position(|t| *t == self.person).unwrap_or(0);
                let step = if next { 1 } else { all.len() - 1 };
                self.person = all[(at + step) % all.len()];
                self.remember(&machine.host);
            }
            // Only the painter knows the lines that a list has.
            Press::Scroll(list, top) => {
                if let Some(old) = self.tops.get_mut(list) {
                    *old = top;
                }
                return after;
            }
            Press::Tab(tab) => {
                (self.tab, self.topic, self.tops) = (tab, None, [0; 4]);
                self.note_down();
            }
            Press::Page(tab, id) => {
                if self.tab != tab {
                    self.tops[RIGHT] = 0;
                }
                (self.tab, self.topic, self.tops[LEFT]) = (tab, Some(id), 0);
                self.note_down();
            }
            Press::Turn(on) => {
                let to = if on {
                    self.open + 1
                } else {
                    self.open.wrapping_sub(1)
                };
                if let Some(&(tab, topic)) = self.history.get(to) {
                    (self.tab, self.topic, self.tops, self.open) = (tab, topic, [0; 4], to);
                }
            }
            Press::Explain(talent) => self.talent = Some(talent),
            Press::Improve(talent) => {
                self.talent = Some(talent);
                self.improve(machine, talent);
            }
            Press::Reset => self.reset(&mut machine.host),
            Press::Statistics => after = After::Statistics,
            Press::Deed(Deed::Talk) => {
                if let Some(Unit { troop, captive, .. }) = self.unit {
                    after = After::Talk { troop, captive };
                }
            }
            Press::Deed(deed) => {
                if let Some(unit) = self.unit {
                    result = self.command(machine, unit, deed, swift);
                }
            }
        }
        self.complaint = result.err();
        self.refresh(machine);
        after
    }

    /// Remembers the page that was opened. Those that were turned back from are
    /// forgotten.
    fn note_down(&mut self) {
        self.history.truncate(self.open + 1);
        let page = (self.tab, self.topic);
        if self.history.last() != Some(&page) {
            self.history.push(page);
        }
        self.open = self.history.len() - 1;
    }

    /// Whether a place is on the other side.
    fn is_theirs(&self, place: Place) -> bool {
        place.troop == DUMP || Some(place.troop) == self.other()
    }

    /// The first touch picks an item up, the second one puts it down.
    fn touch(&mut self, machine: &mut Machine<World>, place: Place) -> Result<(), String> {
        let world = &mut machine.host;
        let Some(from) = self.place.take() else {
            self.place = windows::held(world, place).map(|_| place);
            return Ok(());
        };
        if from == place {
            return Ok(());
        }
        let trades = matches!(self.window, Window::Trade(_));
        let ways = (self.is_theirs(from), self.is_theirs(place));
        if from.troop == DUMP && place.troop != DUMP {
            return windows::pick_up(world, from.slot, Some(place));
        }
        // Goods of a merchant stay where they are.
        if ways == (true, true) && (trades || from.troop == DUMP) {
            return Ok(());
        }
        if ways.0 != ways.1 && (trades || place.troop == DUMP) {
            return self.cross(machine, from);
        }
        windows::swap(world, from, place)
    }

    /// Takes an item to the other side.
    fn cross(&mut self, machine: &mut Machine<World>, from: Place) -> Result<(), String> {
        let world = &mut machine.host;
        match (self.window, self.other()) {
            (Window::Trade(with), _) => windows::trade(machine, from, with).map(|_| ()),
            (_, Some(other)) => {
                let to = if from.troop == other { PLAYER } else { other };
                if matches!(self.window, Window::Bags(_)) && to == other {
                    return windows::hand(world, from, other);
                }
                windows::send(world, from, to)
            }
            _ if from.troop == DUMP => windows::pick_up(world, from.slot, None),
            _ => {
                windows::drop_item(world, from);
                Ok(())
            }
        }
    }

    /// Takes an item where it most likely should go.
    fn send(&mut self, machine: &mut Machine<World>, place: Place) -> Result<(), String> {
        let is_worn = place.troop == PLAYER && place.slot < EQUIPMENT as i64;
        // In the own bags, things are put on and taken off.
        if is_worn || place.troop == PLAYER && self.window == Window::Bags(PLAYER) {
            return windows::send(&mut machine.host, place, PLAYER);
        }
        self.cross(machine, place)
    }

    fn improve(&mut self, machine: &mut Machine<World>, talent: Talent) {
        let attribute = match talent {
            Talent::Skill(at) => attribute_of(&machine.host, at),
            _ => 0,
        };
        let levels = machine.host.rules.levels;
        if let Ok(person) = machine.host.troop_mut(self.person) {
            match talent {
                Talent::Attribute(at) => person.improve_attribute(at),
                Talent::Skill(at) => person.improve_skill(at, attribute, levels),
                Talent::Proficiency(at) => person.improve_proficiency(at),
            };
        }
        // Leadership lets more soldiers join.
        windows::refresh(machine);
    }

    /// Does something with the stack that was picked.
    fn command(
        &mut self,
        machine: &mut Machine<World>,
        unit: Unit,
        deed: Deed,
        all: bool,
    ) -> Result<(), String> {
        let Some(stack) = find_stack(&machine.host, unit) else {
            return Ok(());
        };
        let number = if all { stack.count } else { 1 };
        let world = &mut machine.host;
        match deed {
            Deed::March => {
                let other = self.other_party().unwrap_or(MAIN_PARTY);
                let own = unit.party == MAIN_PARTY;
                if own || !matches!(self.window, Window::Give(_)) {
                    let way = [unit.party, if own { other } else { MAIN_PARTY }];
                    windows::send_soldiers(world, way, unit.troop, number, unit.captive)?;
                }
            }
            Deed::Dismiss => windows::dismiss(world, unit.troop, number, unit.captive),
            Deed::Reorder(up) => {
                let members = &world.party(MAIN_PARTY).map_err(|e| e.0)?.members;
                if let Some(at) = members.iter().position(|s| s.troop == unit.troop) {
                    windows::reorder(world, at, up);
                }
            }
            Deed::Upgrade(path) => {
                if windows::upgrade(machine, unit.troop, path, number) == 0 {
                    let why = "(Can't upgrade: not enough money)";
                    return Err(say(&machine.host, "ui_notification_cant_upgrade", why));
                }
            }
            Deed::Sell => {
                windows::sell_prisoners(machine, unit.troop, number);
            }
            Deed::Talk => {}
        }
        if find_stack(&machine.host, unit).is_none() {
            self.unit = None;
        }
        Ok(())
    }

    /// Writes down again what the window shows.
    fn refresh(&mut self, machine: &mut Machine<World>) {
        self.board = match self.window {
            Window::Trade(_) | Window::Loot(_) | Window::Bags(_) => self.items(machine),
            Window::Party | Window::Exchange { .. } | Window::Give(_) | Window::Captives => {
                self.soldiers(machine)
            }
            Window::Character(_) => self.character(machine),
            Window::Notes(_) => self.notes(machine),
        };
        self.board.complaint.clone_from(&self.complaint);
    }

    fn cell(&self, machine: &mut Machine<World>, place: Place) -> Cell {
        let mut cell = Cell {
            press: Press::Place(place),
            mesh: None,
            lie: Lie::Upright,
            note: String::new(),
            picked: self.place == Some(place),
            facts: Vec::new(),
        };
        let Some(slot) = windows::held(&machine.host, place) else {
            return cell;
        };
        cell.facts = describe(machine, slot);
        if let Ok(item) = machine.host.item(slot.item) {
            cell.mesh = picture(item);
            cell.lie = lie(item);
            let full = item.stats[8];
            if full > 0 && slot.amount < full {
                cell.note = format!("{}/{full}", slot.amount);
            }
        }
        cell.facts.extend(self.price(machine, place, slot));
        cell
    }

    /// What an item costs in a shop.
    fn price(&self, machine: &mut Machine<World>, place: Place, slot: Slot) -> Option<String> {
        let Window::Trade(with) = self.window else {
            return None;
        };
        let (deal, key, usual) = if place.troop == with {
            (Deal::Buy, "ui_buying_price", "Buying price: %d")
        } else {
            (Deal::Sell, "ui_sell_price", "Sell price: %d")
        };
        let price = windows::price(machine, slot, deal);
        Some(fill(&say(&machine.host, key, usual), &[&price]))
    }

    fn items(&mut self, machine: &mut Machine<World>) -> Board {
        let mut board = Board::default();
        let first = EQUIPMENT as i64;
        let world = &machine.host;
        let (name, gold, capacity) = world.troop(PLAYER).map_or_else(
            |_| (String::new(), 0, 0),
            |t| (t.name.clone(), t.gold, t.capacity() as i64),
        );
        let equips = matches!(self.window, Window::Bags(t) if t != PLAYER);
        // What is on the other side, with the most valuable things of a kind
        // first.
        let mut theirs: Vec<Place> = match self.other() {
            Some(troop) if !equips => {
                let slots = world.troop(troop).map_or(0, |t| t.capacity() as i64) + first;
                let mut places: Vec<_> = (0..slots)
                    .map(|slot| Place { troop, slot })
                    .filter_map(|p| Some((p, windows::held(world, p)?)))
                    .collect();
                if matches!(self.window, Window::Trade(_)) {
                    places.sort_by_key(|(_, slot)| {
                        let item = world.item(slot.item);
                        item.map_or((0, 0), |i| (i.flags & 0xff, -i.value))
                    });
                }
                places.into_iter().map(|(p, _)| p).collect()
            }
            _ => (0..world.ui.dump.len() as i64)
                .map(|slot| Place { troop: DUMP, slot })
                .collect(),
        };
        let title = match self.window {
            Window::Trade(troop) => {
                let merchant = world.troop(troop);
                let gold = merchant.map_or(0, |t| t.gold);
                let text = purse(machine, gold);
                board.say("inv_t_gold2", text);
                let world = &machine.host;
                (world.troop(troop)).map_or_else(|_| String::new(), |t| t.name.clone())
            }
            Window::Loot(_) => say(world, "ui_loot", "Loot"),
            _ if equips => {
                (world.troop(self.person)).map_or_else(|_| String::new(), |t| t.name.clone())
            }
            _ => say(world, "ui_dump", "Discard"),
        };
        let mut wears = vec![PLAYER];
        if equips {
            board.say("inv_t_name2", title);
            theirs.clear();
            wears.push(self.person);
        } else {
            let mut content: Vec<Cell> =
                theirs.into_iter().map(|p| self.cell(machine, p)).collect();
            // There is always a place to put something down.
            let places = content.len().next_multiple_of(ACROSS).max(LEAST);
            content.resize_with(places, || Cell {
                press: Press::Side(true),
                mesh: None,
                lie: Lie::Upright,
                note: String::new(),
                picked: false,
                facts: Vec::new(),
            });
            board.say("inv_t_name2", title.clone());
            board.lists[LEFT] = Some(Column {
                title,
                content: Content::Cells(content),
            });
        }
        let own = (first..first + capacity)
            .map(|slot| {
                let troop = PLAYER;
                self.cell(machine, Place { troop, slot })
            })
            .collect();
        board.say("inv_t_name1", name.clone());
        let gold = purse(machine, gold);
        board.say("inv_t_gold1", gold);
        board.lists[RIGHT] = Some(Column {
            title: name,
            content: Content::Cells(own),
        });
        for (at, troop) in wears.into_iter().enumerate() {
            board.worn[at] = (0..first)
                .map(|slot| self.cell(machine, Place { troop, slot }))
                .collect();
            board.armor[at] = protection(&machine.host, troop);
            board.figures[at] = Some(troop);
        }
        let held = self
            .place
            .and_then(|p| Some((p, windows::held(&machine.host, p)?)));
        let price = held.and_then(|(place, slot)| self.price(machine, place, slot));
        let price = price.unwrap_or_else(|| say(&machine.host, "ui_no_cost", "No cost"));
        board.say("inv_t_total_cost", price);
        let done = say(&machine.host, "ui_return", "Return");
        board.button("inv_b_leave", done, Some(Press::Close));
        board
    }

    fn list(&self, world: &World, party: i64, captive: bool) -> Vec<Row> {
        let Ok(found) = world.party(party) else {
            return Vec::new();
        };
        let stacks = if captive {
            &found.prisoners
        } else {
            &found.members
        };
        let mut out = Vec::new();
        for (at, stack) in stacks.iter().enumerate() {
            let Ok(troop) = world.troop(stack.troop) else {
                continue;
            };
            // The leader of another party goes with it only if a script says so.
            let stays = matches!(self.window, Window::Exchange { with_leader, .. }
                if !with_leader && party != MAIN_PARTY && at == 0 && !captive);
            let unit = Unit {
                party,
                troop: stack.troop,
                captive,
            };
            let member = |end: &str, usual: &str| {
                say(world, &format!("ui_button_party_member_{end}"), usual)
            };
            let (text, hurt) = if troop.is_hero() {
                let hurt = world.is_wounded(stack.troop);
                let pattern = if hurt {
                    member("hero_percentage_wounded", "%s (%d%% - Wounded)")
                } else {
                    member("hero_percentage", "%s (%d%%)")
                };
                (fill(&pattern, &[&troop.name, &troop.health]), hurt)
            } else {
                let name = if stack.count > 1 {
                    &troop.plural
                } else {
                    &troop.name
                };
                let healthy = stack.count - stack.wounded;
                let text = if stack.wounded > 0 {
                    let pattern = member("healthy_total", "%s (%d/%d)");
                    fill(&pattern, &[name, &healthy, &stack.count])
                } else {
                    fill(&member("total", "%s (%d)"), &[name, &stack.count])
                };
                (text, healthy <= 0)
            };
            out.push(Row {
                text,
                hurt,
                press: (!stays).then_some(Press::Unit(unit)),
                picked: self.unit == Some(unit),
                ..Row::default()
            });
        }
        out
    }

    fn soldiers(&mut self, machine: &mut Machine<World>) -> Board {
        let mut board = Board::default();
        let world = &machine.host;
        let other = self.other_party();
        for (party, at, below) in [
            (other, LEFT, LEFT_BELOW),
            (Some(MAIN_PARTY), RIGHT, RIGHT_BELOW),
        ] {
            let Some(party) = party else { continue };
            for (at, captive) in [(at, false), (below, true)] {
                board.lists[at] = Some(Column {
                    title: String::new(),
                    content: Content::Rows(self.list(world, party, captive)),
                });
            }
        }
        let count = |captive| windows::size(world, MAIN_PARTY, captive);
        let limited = |key: &str, usual: &str, (number, limit): (i64, Option<i64>)| {
            fill(&say(world, key, usual), &[&number, &limit.unwrap_or(0)])
        };
        board.say(
            "party_t_max_companions",
            limited("ui_company", "Company: %d / %d", count(false)),
        );
        let captives = count(true);
        board.say(
            "party_t_max_prisoners",
            limited("ui_prisoners_equal_value", "Prisoners: %d / %d", captives),
        );
        if captives == (0, Some(0)) {
            let why = "You need to learn Prisoner Management skill in order to take prisoners.";
            let text = say(world, "ui_need_to_learn_prisoner_management", why);
            board.say("party_t_prisoner_management", text);
        }
        if other.is_some() {
            let text = say(world, "ui_choose_companions", "Choose Companions");
            board.say("party_t_choose_companions", text);
            let text = say(world, "ui_choose_prisoners", "Choose Prisoners");
            board.say("party_t_choose_prisoners", text);
        } else {
            let text = say(world, "ui_party_skills", "Party Skills");
            board.say("party_t_party_skills", text);
            board.lists[LEFT] = Some(Column {
                title: String::new(),
                content: Content::Rows(skills(world)),
            });
        }
        let morale = world.party(MAIN_PARTY).map_or(0, |p| p.morale);
        let rate = MORALE.iter().find(|(from, ..)| morale >= *from);
        if let Some((_, key, usual)) = rate {
            let rate = say(world, key, usual);
            let text = fill(&say(world, "ui_morale", "Morale: %s"), &[&rate]);
            board.say("party_t_morale", text);
        }
        let gold = world.troop(PLAYER).map_or(0, |t| t.gold);
        let text = purse(machine, gold);
        board.say("party_t_gold", text);
        let wages = windows::wages(machine);
        if wages > 0 {
            let wages = windows::money(machine, wages);
            let pattern = say(&machine.host, "ui_weekly_cost_value", "Weekly cost: %s");
            board.say("party_t_weekly_cost", fill(&pattern, &[&wages]));
        }
        let unit = self.unit;
        let stack = unit.and_then(|u| find_stack(&machine.host, u));
        let picked = unit.zip(stack.as_ref());
        self.orders(machine, picked, &mut board);
        let (reset, done) = (
            say(&machine.host, "ui_reset", "Reset"),
            say(&machine.host, "ui_done", "Done"),
        );
        board.button("party_b_reset", reset, Some(Press::Reset));
        board.button("party_b_done", done, Some(Press::Close));
        board
    }

    /// What can be done with a stack.
    fn orders(
        &self,
        machine: &mut Machine<World>,
        picked: Option<(Unit, &Stack)>,
        board: &mut Board,
    ) {
        let world = &machine.host;
        let troop = picked.and_then(|(unit, _)| world.troop(unit.troop).ok());
        let is_hero = troop.is_some_and(Troop::is_hero);
        let is_other = picked.is_some_and(|(unit, _)| unit.troop != PLAYER);
        if let (Some(troop), Some((unit, _))) = (troop, picked) {
            board.say("party_t_selected_troop_name", troop.name.clone());
            board.figures[0] = Some(unit.troop);
        }
        let when = |yes: bool, deed| yes.then_some(Press::Deed(deed));
        if self.other_party().is_some() {
            let own = picked.is_none_or(|(unit, _)| unit.party == MAIN_PARTY);
            let gives_only = matches!(self.window, Window::Give(_));
            let captive = picked.is_some_and(|(unit, _)| unit.captive);
            let text = match (own, captive) {
                (true, _) => say(world, "ui_give", "Give"),
                (false, true) => say(world, "ui_take_prisoner", "Take prisoner"),
                (false, false) => say(world, "ui_take", "Take"),
            };
            let can = is_other && (own || !gives_only);
            board.button("party_b_talk", text, when(can, Deed::March));
            return;
        }
        if self.window == Window::Captives {
            let mut can = false;
            if let Some((unit, _)) = picked.filter(|(unit, _)| unit.captive)
                && let Some(price) = windows::ransom(machine, unit.troop)
            {
                can = true;
                let pattern = say(&machine.host, "ui_sell_price", "Sell price: %d");
                board.say("party_t_troop_cost", fill(&pattern, &[&price]));
            }
            let text = say(&machine.host, "ui_sell", "Sell");
            board.button("party_b_talk", text, when(can, Deed::Sell));
            return;
        }
        let captive = picked.is_some_and(|(unit, _)| unit.captive);
        let free = if captive {
            say(world, "ui_release_one", "Release one")
        } else {
            say(world, "ui_disband", "Disband")
        };
        let members = world.main_party().map_or(&[][..], |p| &p.members);
        let at = picked
            .filter(|_| !captive)
            .and_then(|(unit, _)| members.iter().position(|s| s.troop == unit.troop));
        let (up, down) = (
            at.is_some_and(|at| at > 1),
            at.is_some_and(|at| at > 0 && at + 1 < members.len()),
        );
        board.button(
            "party_b_talk",
            say(world, "ui_talk", "Talk"),
            when(is_other, Deed::Talk),
        );
        if picked.is_some() && !is_hero {
            board.button("party_b_release", free, when(true, Deed::Dismiss));
        }
        board.button(
            "party_b_move_up",
            say(world, "ui_move_up", "Move Up"),
            when(up, Deed::Reorder(true)),
        );
        board.button(
            "party_b_move_down",
            say(world, "ui_move_down", "Move Down"),
            when(down, Deed::Reorder(false)),
        );
        let Some((unit, stack)) = picked.filter(|_| is_other && !captive) else {
            return;
        };
        let wage = windows::wage(machine, unit.troop);
        if wage > 0 {
            let pattern = say(&machine.host, "ui_weekly_wage", "Weekly wage: %d denars");
            board.say("party_t_troop_cost", fill(&pattern, &[&wage]));
        }
        let upgrades = windows::upgrades(machine, stack);
        let world = &machine.host;
        if let Some(first) = upgrades.first().filter(|u| u.ready > 0) {
            let pattern = say(
                world,
                "ui_number_ready_to_upgrade",
                "%d ready to be upgraded.",
            );
            board.say("party_t_upgrade", fill(&pattern, &[&first.ready]));
        }
        for (option, spot) in (upgrades.iter()).zip(["party_b_upgrade1", "party_b_upgrade2"]) {
            let next = world.troop(option.troop).map_or("", |t| t.name.as_str());
            let pattern = say(world, "ui_upgrade_to_value", "Upgrade to %s (%dd)");
            let text = fill(&pattern, &[&next, &option.cost]);
            board.button(
                spot,
                text,
                when(option.ready > 0, Deed::Upgrade(option.path)),
            );
        }
    }

    fn character(&mut self, machine: &mut Machine<World>) -> Board {
        let world = &machine.host;
        let mut board = Board::default();
        let Ok(person) = world.troop(self.person) else {
            return board;
        };
        // Others say only what they are.
        let companions = windows::companions(world);
        let own = companions.contains(&self.person);
        let row = |text: String, note: i64, talent, better: bool| Row {
            text,
            note: note.to_string(),
            press: Some(Press::Explain(talent)),
            more: (own && better).then_some(Press::Improve(talent)),
            ..Row::default()
        };
        let [attribute_points, skill_points, weapon_points] = person.points;
        let attributes = (ATTRIBUTES.iter().enumerate())
            .map(|(at, (key, _, usual))| {
                let better = attribute_points > 0;
                let value = person.attributes[at];
                row(say(world, key, usual), value, Talent::Attribute(at), better)
            })
            .collect();
        let proficiencies = (PROFICIENCIES.iter().enumerate())
            .filter(|(at, _)| shows_proficiency(world, *at))
            .map(|(at, (key, _, usual))| {
                let better = person.can_improve_proficiency(at);
                let value = person.proficiencies[at];
                row(
                    say(world, key, usual),
                    value,
                    Talent::Proficiency(at),
                    better,
                )
            })
            .collect();
        // The file begins with those that stand at the end.
        let skills = (world.module.skills.iter().enumerate().rev())
            .filter(|(_, skill)| skill.flags & UNUSED_SKILL == 0)
            .map(|(at, skill)| {
                let attribute = attribute_of(world, at);
                let better = person.can_improve_skill(at, attribute, world.rules.levels);
                let level = person.skills.get(at).copied().unwrap_or(0);
                row(decode(&skill.name), level, Talent::Skill(at), better)
            })
            .collect();
        for (list, title, rows) in [
            (LEFT, ("ui_attributes", "Attributes"), attributes),
            (RIGHT, ("ui_skills", "Skills"), skills),
            (
                LEFT_BELOW,
                ("ui_weapon_proficiencies", "Proficiencies"),
                proficiencies,
            ),
        ] {
            board.lists[list] = Some(Column {
                title: say(world, title.0, title.1),
                content: Content::Rows(rows),
            });
        }
        for (spot, key, usual, points) in [
            (
                "character_text_attribute_points",
                "ui_attribute_points",
                "Attribute points: %d",
                attribute_points,
            ),
            (
                "character_text_skill_points",
                "ui_skill_points",
                "Skill points: %d",
                skill_points,
            ),
            (
                "character_text_weapon_prop_points",
                "ui_weapon_points",
                "Weapon points: %d",
                weapon_points,
            ),
        ] {
            board.say(spot, fill(&say(world, key, usual), &[&points]));
        }
        let [health, full] = person.hit_points();
        let next = person.next_level();
        for (spot, key, usual, values) in [
            ("char_t_level", "ui_level", "Level: %d", vec![person.level]),
            (
                "char_t_health",
                "ui_health_player",
                "Health: %d/%d",
                vec![health, full],
            ),
            (
                "char_t_xp",
                "ui_experience",
                "Experience: %d",
                vec![person.experience],
            ),
            (
                "char_t_next_level_at",
                "ui_next_level_at",
                "Next level at: %d",
                vec![next],
            ),
        ] {
            let values: Vec<&dyn std::fmt::Display> =
                values.iter().map(|v| v as &dyn std::fmt::Display).collect();
            board.say(spot, fill(&say(world, key, usual), &values));
        }
        let name = match &self.naming {
            Some(name) if name.is_empty() => say(world, "ui_enter_name_here", "*Enter Name Here*"),
            Some(name) => format!("{name}_"),
            None => person.name.clone(),
        };
        board.say("char_tb_character_name", name);
        board.figures[0] = Some(self.person);
        if let Some(talent) = self.talent {
            let person = person.clone();
            (board.about, board.complaint) = explain(world, &person, talent);
            self.complaint = board.complaint.clone().filter(|_| own);
        }
        if own && companions.len() > 1 {
            let previous = say(world, "ui_previous", "Previous");
            board.button("char_b_prev", previous, Some(Press::Person(false)));
            let next = say(world, "ui_next", "Next");
            board.button("char_b_next", next, Some(Press::Person(true)));
        }
        let changed = (self.before.as_ref())
            .and_then(|b| b.troops.first())
            .is_some_and(|(_, old)| old.points != person.points);
        if changed {
            let reset = say(world, "ui_reset_changes", "Reset Changes");
            board.button("char_b_reset", reset, Some(Press::Reset));
        }
        let writes = machine.program.script("game_get_statistics_line").is_some();
        if self.person == PLAYER && writes {
            let statistics = say(world, "ui_statistics", "Statistics");
            board.button("char_b_stats", statistics, Some(Press::Statistics));
        }
        let done = say(world, "ui_done", "Done");
        board.button("char_b_done", done, Some(Press::Close));
        board
    }

    fn notes(&mut self, machine: &mut Machine<World>) -> Board {
        const TABS: [(Tab, &str, &str); 7] = [
            (Tab::Log, "ui_game_log", "Game Log"),
            (Tab::Recent, "ui_recent_messages", "Recent Messages"),
            (Tab::Notes(Kind::Quest), "ui_quests", "Notes"),
            (Tab::Concepts, "ui_info_pages", "Game Concepts"),
            (Tab::Notes(Kind::Troop), "ui_troops2", "Characters"),
            (Tab::Notes(Kind::Party), "ui_locations", "Locations"),
            (Tab::Notes(Kind::Faction), "ui_factions", "Factions"),
        ];
        /// Messages that are still recent.
        const RECENT: usize = 100;
        let mut board = Board::default();
        let tab = self.tab;
        let world = &machine.host;
        let mut lines = Vec::new();
        let mut title = String::new();
        for (which, key, usual) in TABS {
            let name = say(world, key, usual);
            if which == tab {
                title.clone_from(&name);
            }
            (board.tabs).push((name, Press::Tab(which), which == tab));
        }
        if matches!(tab, Tab::Log | Tab::Recent) {
            let is_log = tab == Tab::Log;
            let all = world.realm.messages.iter().rev();
            let told = all.filter(|m| m.logged || !is_log);
            let most = if is_log { usize::MAX } else { RECENT };
            lines.extend(told.take(most).map(|m| m.text.clone()));
        } else {
            let mut pages: Vec<(String, i64)> = match tab {
                Tab::Notes(kind) => (windows::pages(world, kind).into_iter())
                    .map(|id| (windows::page_name(world, kind, id), id))
                    .collect(),
                _ => (world.module.info_pages.iter().zip(0..))
                    .map(|(page, id)| (decode(&page.name), id))
                    .collect(),
            };
            if matches!(tab, Tab::Notes(kind) if kind != Kind::Quest) {
                pages.sort();
            }
            let topic = self.topic.or(pages.first().map(|p| p.1));
            let rows = (pages.iter())
                .map(|(name, id)| Row {
                    text: name.clone(),
                    press: Some(Press::Page(tab, *id)),
                    picked: Some(*id) == topic,
                    ..Row::default()
                })
                .collect();
            board.say("note_t_keys_title", title.clone());
            board.lists[RIGHT] = Some(Column {
                title: title.clone(),
                content: Content::Rows(rows),
            });
            if let Some(id) = topic {
                title = match tab {
                    Tab::Notes(kind) => windows::page_name(world, kind, id),
                    _ => {
                        (pages.iter().find(|p| p.1 == id)).map_or_else(String::new, |p| p.0.clone())
                    }
                };
                match tab {
                    Tab::Notes(kind) => {
                        board.picture = print(machine, kind, id);
                        lines = windows::note(machine, kind, id);
                    }
                    _ => lines = windows::info_page(machine, id),
                }
                if lines.is_empty() {
                    let empty = "This page contains no information";
                    let key = "ui_this_page_contains_no_information";
                    lines.push(say(&machine.host, key, empty));
                }
            }
        }
        board.say("note_t_title", title);
        let rows = (lines.into_iter())
            .map(|text| Row {
                text,
                ..Row::default()
            })
            .collect();
        board.lists[LEFT] = Some(Column {
            title: String::new(),
            content: Content::Rows(rows),
        });
        for (spot, key, usual, on, can) in [
            ("note_b_back", "ui_back", "Back", false, self.open > 0),
            (
                "note_b_forward",
                "ui_forward",
                "Forward",
                true,
                self.open + 1 < self.history.len(),
            ),
        ] {
            let text = say(&machine.host, key, usual);
            board.button(spot, text, can.then_some(Press::Turn(on)));
        }
        let done = say(&machine.host, "ui_return", "Return");
        board.button("note_b_done", done, Some(Press::Close));
        board
    }
}

/// How much money someone has, in words.
fn purse(machine: &mut Machine<World>, gold: i64) -> String {
    let gold = windows::money(machine, gold);
    fill(&say(&machine.host, "ui_money_value", "Money: %s"), &[&gold])
}

/// The picture that scripts have chosen for a page.
fn print(machine: &mut Machine<World>, kind: Kind, id: i64) -> Option<Print> {
    let stored = machine.host.realm.notes.pictures.get(&(kind, id)).copied();
    match kind {
        Kind::Troop => Some(Print::Figure(id, Stance::Portrait)),
        Kind::Party => stored.map(|_| Print::Figure(id, Stance::Place)),
        Kind::Faction => {
            let painting = tableaux::paint(machine, stored?, id)?;
            let mesh = usize::try_from(painting.layers.first()?.mesh).ok()?;
            let mesh = machine.host.module.mesh_resources.get(mesh)?;
            let [wide, high] = painting.view;
            Some(Print::Mesh(mesh.mesh.clone(), high / wide))
        }
        _ => None,
    }
}

/// The page that a name in a text leads to.
pub(crate) fn page_of(goal: Goal) -> Press {
    match goal {
        Goal::Note(kind, id) => Press::Page(Tab::Notes(kind), id),
        Goal::Info(id) => Press::Page(Tab::Concepts, id),
    }
}

fn find_stack(world: &World, unit: Unit) -> Option<Stack> {
    let party = world.party(unit.party).ok()?;
    let stacks = if unit.captive {
        &party.prisoners
    } else {
        &party.members
    };
    stacks.iter().find(|s| s.troop == unit.troop).cloned()
}

/// The attribute that limits a skill.
fn attribute_of(world: &World, skill: usize) -> i64 {
    let flags = world.module.skills.get(skill).map_or(0, |s| s.flags);
    flags & SKILL_ATTRIBUTE
}

/// The skills of the party, under the names of those who have them.
fn skills(world: &World) -> Vec<Row> {
    let mut all = windows::party_skills(world);
    // Those that the file has first stand at the end in other windows; here
    // they are the first.
    let order = windows::companions(world);
    all.sort_by_key(|s| order.iter().position(|t| *t == s.troop));
    let mut out = Vec::new();
    let mut before = None;
    for found in all {
        if before.replace(found.troop) != Some(found.troop) {
            let name = world.troop(found.troop).map_or("", |t| t.name.as_str());
            out.push(Row {
                text: format!("{name}:"),
                heading: true,
                ..Row::default()
            });
        }
        let name = decode(&world.module.skills[found.skill].name);
        let mut text = format!("{name} ({})", found.level);
        if found.bonus > 0 {
            text += &format!("(+{})", found.bonus);
        }
        out.push(Row {
            text,
            ..Row::default()
        });
    }
    out
}

/// What something is good for, and why it cannot be better.
fn explain(world: &World, person: &Troop, talent: Talent) -> (String, Option<String>) {
    match talent {
        Talent::Attribute(at) => (say(world, ATTRIBUTES[at].1, ""), None),
        Talent::Proficiency(at) => {
            let (key, about, usual) = PROFICIENCIES[at];
            let text = format!("{}: {}", say(world, key, usual), say(world, about, ""));
            let limited = person.points[2] > 0 && !person.can_improve_proficiency(at);
            let why = limited.then(|| say(world, "ui_at_learning_limit", "(At learning limit)"));
            (text, why)
        }
        Talent::Skill(at) => {
            let Some(skill) = world.module.skills.get(at) else {
                return (String::new(), None);
            };
            let text = format!("{}: {}", decode(&skill.name), decode(&skill.description));
            let attribute = attribute_of(world, at);
            let why = if person.points[1] == 0 {
                let usual = "(Not enough skill points to learn)";
                Some(say(world, "ui_not_enough_skill_points_to_learn", usual))
            } else if !person.can_improve_skill(at, attribute, world.rules.levels) {
                const NAMES: [&str; 4] = ["strength", "agility", "intelligence", "charisma"];
                let name = NAMES.get(attribute as usize).copied().unwrap_or("skill");
                let name = say(world, &format!("ui_{name}"), name);
                let key = "ui_not_enough_attributetype_to_learn_this_skill";
                let pattern = say(world, key, "(Not enough %s to learn this skill)");
                Some(fill(&pattern, &[&name]))
            } else {
                None
            };
            (text, why)
        }
    }
}

/// What the things that someone wears protect from, and what they weigh.
fn protection(world: &World, troop: i64) -> Vec<String> {
    let Ok(person) = world.troop(troop) else {
        return Vec::new();
    };
    let worn = || {
        let slots = person.equipment.iter().enumerate();
        slots.filter_map(|(at, slot)| Some((at, world.item(slot.as_ref()?.item).ok()?)))
    };
    // Shields and horses have numbers of their own there.
    let armor = |stat: usize| -> i64 {
        let clothes = worn().filter(|(at, _)| (4..8).contains(at));
        clothes.map(|(_, item)| item.stats[stat]).sum()
    };
    let weight: f32 = worn()
        .filter(|(at, _)| *at < 8)
        .map(|(_, item)| item.weight)
        .sum();
    vec![
        fill(&say(world, "ui_head_armor", "Head Armor: %d"), &[&armor(0)]),
        fill(&say(world, "ui_body_armor", "Body Armor: %d"), &[&armor(1)]),
        fill(&say(world, "ui_leg_armor", "Leg Armor: %d"), &[&armor(2)]),
        fill(
            &say(world, "ui_encumbrance", "Encumbrance: %2.1f"),
            &[&weight],
        ),
    ]
}

/// The name of an item with its state, and what a player wants to know.
pub(crate) fn describe(machine: &mut Machine<World>, slot: Slot) -> Vec<String> {
    let world = &machine.host;
    let Ok(item) = world.item(slot.item) else {
        return Vec::new();
    };
    let changed = modified(&world.module, item, slot.modifier);
    let item = &*changed;
    let modifier = (world.module.item_modifiers).get(slot.modifier as usize);
    let name = decode(&item.name);
    let name = match modifier.map(|m| decode(&m.name)) {
        Some(prefix) if prefix.contains("%s") => prefix.replace("%s", &name),
        _ => name,
    };
    let [
        head,
        body,
        legs,
        _,
        points,
        speed,
        flight,
        size,
        _,
        thrust,
        swing,
    ] = item.stats;
    let weight = item.weight;
    let mut out = vec![name];
    out.push(fill(&say(world, "ui_weight", "Weight: %2.1f"), &[&weight]));
    let mut add = |key: &str, usual: &str, value: i64| {
        if value > 0 {
            out.push(fill(&say(world, key, usual), &[&value, &value]));
        }
    };
    let kind = item.flags & 0xff;
    match kind {
        // Horses.
        1 => {
            add("ui_armor", "Armor: %d", body);
            add("ui_speed", "Speed: %d", flight);
            add("ui_maneuver", "Maneuver: %d", speed);
            add("ui_charge", "Charge: %d", thrust & 0xff);
            add("ui_hit_points", "Hit Points: %d/%d", points);
        }
        12..=15 => {
            add("ui_head_armor", "Head Armor: %d", head);
            add("ui_body_armor", "Body Armor: %d", body);
            add("ui_leg_armor", "Leg Armor: %d", legs);
        }
        7 => {
            add("ui_resistance", "Resistance: %d", body);
            add("ui_hit_points", "Hit Points: %d/%d", points);
            add("ui_size", "Size: %d", size);
            add("ui_speed_rating", "Speed rating: %d", speed);
        }
        // Goods.
        11 => {}
        _ => {
            let shoots = matches!(kind, 5 | 6 | 8 | 9 | 10);
            let mut harm = |key: &str, usual: &str, value: i64| {
                const KINDS: [(&str, &str); 3] = [
                    ("ui_cut_short", "c"),
                    ("ui_pierce_short", "p"),
                    ("ui_blunt_short", "b"),
                ];
                let (short, letter) = KINDS[((value >> 8) & 3).min(2) as usize];
                if value & 0xff > 0 {
                    let letter = say(world, short, letter);
                    let values: [&dyn std::fmt::Display; 2] = [&(value & 0xff), &letter];
                    out.push(fill(&say(world, key, usual), &values));
                }
            };
            if shoots {
                harm("ui_damage", "Damage: %d%s", thrust);
            } else {
                harm("ui_swing", "Swing: %d%s", swing);
                harm("ui_thrust", "Thrust: %d%s", thrust);
            }
            if !matches!(kind, 5 | 6) {
                let mut add = |key: &str, usual: &str, value: i64| {
                    if value > 0 {
                        out.push(fill(&say(world, key, usual), &[&value]));
                    }
                };
                add("ui_speed_rating", "Speed rating: %d", speed);
                if shoots {
                    add("ui_accuracy", "Accuracy: %d", legs);
                } else {
                    add("ui_weapon_reach", "Weapon reach: %d", size);
                }
            }
        }
    }
    let (skill, needed) = demand(item);
    if needed > 0 {
        let what = match skill.and_then(|s| world.module.skills.get(s)) {
            Some(skill) => decode(&skill.name),
            None => say(world, "ui_strength", "strength"),
        };
        let pattern = say(world, "ui_requires_value_difficulty", "Requires %s: %d");
        out.push(fill(&pattern, &[&what, &needed]));
    }
    out.extend(windows::remarks(machine, slot));
    out
}

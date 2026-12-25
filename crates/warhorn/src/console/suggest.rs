//! What could stand where the cursor is: commands, and what each of them takes.

use std::collections::BTreeSet;

use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_mission::fight::Fight;
use warhorn_render::Library;
use warhorn_script::{OPERATIONS, tag};
use warhorn_ui::WindowUi;
use warhorn_world::listing::{self, KINDS};
use warhorn_world::overlays::Kind;

use super::data::{kind, title};
use super::scene::name;
use super::script::SLOTTED;
use super::view::describe;
use super::{Console, GROUPS, commands, draw, machine, module, words};
use crate::settings::Settings;

/// Shorter words are only looked for where a part of a name begins.
const LONG: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// What would be written.
    pub text: String,
    pub about: String,
}

#[derive(Default)]
pub struct Offers {
    pub list: Vec<Offer>,
    /// The one that Tab takes.
    pub at: usize,
    /// Whether the arrows have chosen it, so that Enter takes it, too.
    pub moved: bool,
    /// How the command is used, once it is there.
    pub usage: String,
    /// The letters of the line that it replaces.
    pub from: usize,
    to: usize,
    /// Whether something can follow.
    goes_on: bool,
}

/// Where the words for an argument come from.
enum Source {
    Words(&'static [(&'static str, &'static str)]),
    Commands,
    Groups,
    /// Records of a kind.
    Records(u8),
    /// Whatever has an id that scripts can use.
    Any,
    /// Whatever has code.
    Coded,
    Globals,
    Operations,
    /// Those that exist now, also without an id.
    Parties,
    Fighters,
    /// The troops that are in the scene, and its props.
    Here,
    Props,
    Overlays,
    Options,
    Slotted,
    Meshes,
    /// The choices of the open screen.
    Choices,
    /// What can be pressed of what scripts show over the scene.
    Shown,
}

/// What a command takes after the words that are there already.
fn wanted(command: &str, done: &[String]) -> Vec<Source> {
    use Source::*;
    let one = match (command, done.len()) {
        ("help", 0) => return vec![Groups, Commands],
        ("perf", 0) => Words(&[("reset", "forgets the frames so far")]),
        ("assets", 0) => Words(&[("images", "each picture")]),
        ("set", 0) => Options,
        ("show", 0) => Any,
        ("code", 0) => Coded,
        ("resource", 0) => Meshes,
        ("parties", 0) => Records(listing::PARTY),
        ("party" | "goto" | "context", 0) => Parties,
        ("troop" | "kit" | "dialog" | "join", 0) | ("xp", 1) => Records(listing::TROOP),
        ("factions", 0) => Records(listing::FACTION),
        ("give", 0) => Records(listing::ITEM),
        ("saves", 0) => Words(&[("check", "saves and reads the game in memory")]),
        ("triggers", 0) => Words(&[("campaign", "those of the campaign")]),
        ("agents", 0) => Here,
        ("agent" | "gauge" | "heal" | "dismount" | "drop" | "kick" | "mode", 0) => Fighters,
        ("pickup", 0) => Fighters,
        ("mount", 0 | 1) => Fighters,
        ("director", 0) => Words(&[("off", "gives the camera back to the player")]),
        ("kill", 0) => {
            const ENEMIES: &[(&str, &str)] = &[("enemies", "all of them")];
            return vec![Words(ENEMIES), Fighters];
        }
        ("props" | "strike", 0) => Props,
        ("surface", 0) => Words(&[
            ("full", "relief and gloss"),
            ("relief", "no gloss"),
            ("gloss", "no relief"),
            ("plain", "neither"),
        ]),
        ("costs", 0) => Words(&[
            ("on", "starts to measure"),
            ("off", "measures nothing anymore"),
        ]),
        ("draw", _) => return vec![Overlays, Words(&[("off", "hides everything")])],
        ("burst", 0) => Records(listing::PARTICLES),
        ("teleport", 0) => Words(&[("entry", "to an entry point")]),
        ("report", 0) => Words(&[
            ("unknown", "operations that are not implemented"),
            ("partial", "operations that leave something out"),
            ("faults", "what went wrong"),
            ("reset", "forgets everything so far"),
        ]),
        ("profile", 0) => Words(&[
            ("on", "measures from now on"),
            ("off", "does not measure any more"),
            ("steps", "sorted by operations, not by time"),
        ]),
        ("watch" | "call", 0) => Records(tag::SCRIPT),
        ("op", 0) => Operations,
        ("global", 0) => Globals,
        ("call" | "op", _) | ("global" | "reg", 1) => return vec![Globals, Any],
        ("slot", 0) => Slotted,
        ("slot", 1) => match SLOTTED.iter().find(|k| k.0 == done[0]) {
            Some(("party", ..)) => Parties,
            Some(("agent", ..)) => Fighters,
            Some((_, _, tag)) if *tag != 0 => Records(*tag),
            _ => return Vec::new(),
        },
        ("play", 0) => Records(listing::SOUND),
        ("track", 0) => Records(listing::TRACK),
        ("press", 0) => Choices,
        ("click", 0) => Shown,
        ("menu", 0) => Records(listing::MENU),
        ("presentation", 0) => Records(listing::PRESENTATION),
        _ => return Vec::new(),
    };
    vec![one]
}

/// Collects what goes with a word, the best first.
struct Search {
    word: String,
    /// Words in names are not joined by lines.
    spoken: String,
    found: Vec<(u8, Offer)>,
}

impl Search {
    fn new(word: &str) -> Self {
        let word = word.to_lowercase();
        Self {
            spoken: word.replace('_', " "),
            word,
            found: Vec::new(),
        }
    }

    /// `bare` is the text without what all of its kind begin with. The name is
    /// looked through as well.
    fn add(&mut self, text: &str, bare: &str, name: &str, about: impl FnOnce() -> String) {
        let word = self.word.as_str();
        let small = text.to_lowercase();
        let long = word.chars().count() >= LONG && word.parse::<f64>().is_err();
        let part = || {
            small
                .match_indices(word)
                .any(|(at, _)| small[..at].ends_with('_'))
        };
        let rank = if small == word {
            0
        } else if small.starts_with(word) {
            1
        } else if bare.to_lowercase().starts_with(word) {
            2
        } else if part() {
            3
        } else if long && small.contains(word) {
            4
        } else if long && name.to_lowercase().contains(&self.spoken) {
            5
        } else {
            return;
        };
        let text = text.to_owned();
        let about = about();
        self.found.push((rank, Offer { text, about }));
    }

    fn plain(&mut self, text: &str, about: &str) {
        self.add(text, text, "", || about.to_owned());
    }

    fn record(&mut self, module: &Module, tag: u8, index: usize, id: &str, says_kind: bool) {
        let start = KINDS.iter().find(|k| k.0 == tag).map_or("", |k| k.2);
        let name = title(module, tag, index).unwrap_or_default();
        let about = || match says_kind {
            true => format!("{} {name}", kind(tag)).trim_end().to_owned(),
            false => name.clone(),
        };
        // Scripts are the only ones whose names lack it.
        let whole = format!("{start}{id}");
        let text = if tag == tag::SCRIPT { &whole } else { id };
        let bare = text.strip_prefix(start).unwrap_or(text);
        self.add(text, bare, &name, about);
    }

    fn records(&mut self, module: &Module, tag: u8, says_kind: bool) {
        let all = (0..).map_while(|index| Some((index, listing::id(module, tag, index)?)));
        for (index, id) in all {
            self.record(module, tag, index, id, says_kind);
        }
    }

    fn look(&mut self, app: &World, source: &Source) {
        let module = module(app);
        match source {
            Source::Words(all) => all.iter().for_each(|(text, about)| self.plain(text, about)),
            Source::Commands => {
                let mut all: Vec<_> = commands().collect();
                all.sort_by_key(|c| c.name);
                for command in all {
                    let usage = command.usage;
                    let gap = if usage.is_empty() { "" } else { "  " };
                    self.plain(command.name, &format!("{usage}{gap}{}", command.about));
                }
            }
            Source::Groups => {
                for (name, commands) in GROUPS {
                    self.plain(name, &format!("a group of {} commands", commands.len()));
                }
            }
            Source::Records(tag) => {
                if let Some(module) = module {
                    self.records(&module, *tag, false);
                }
            }
            Source::Any | Source::Coded => {
                // There is too much of it to choose from without a letter.
                let Some(module) = module.filter(|_| !self.word.is_empty()) else {
                    return;
                };
                let coded = [
                    tag::SCRIPT,
                    listing::MENU,
                    listing::MISSION,
                    listing::ITEM,
                    listing::PROP,
                    listing::PRESENTATION,
                ];
                for (tag, ..) in KINDS {
                    let fits = match source {
                        Source::Coded => coded.contains(&tag),
                        // Pieces of music are called by their files.
                        _ => tag != listing::TRACK,
                    };
                    if fits {
                        self.records(&module, tag, true);
                    }
                }
            }
            Source::Globals => {
                let Some(module) = module else { return };
                let values = machine(app).map(|m| m.state.globals.as_slice());
                let values = values.unwrap_or_default();
                for (index, name) in module.variables.iter().enumerate() {
                    let value = values.get(index).map(|v| format!("= {v}"));
                    let value = value.unwrap_or_default();
                    self.add(&format!("${name}"), name, "", || value);
                }
            }
            Source::Operations => {
                for operation in OPERATIONS {
                    self.plain(operation.name, "");
                }
            }
            Source::Parties => {
                let Ok(machine) = machine(app) else { return };
                let world = &machine.host;
                for (id, party) in world.parties.iter().enumerate() {
                    let Some(party) = party else { continue };
                    let text = listing::called(&world.module, listing::PARTY, id as i64);
                    let bare = text.strip_prefix("p_").unwrap_or(&text);
                    self.add(&text, bare, &party.name, || party.name.clone());
                }
            }
            Source::Fighters => {
                let (Some(fight), Some(module)) = (app.get_resource::<Fight>(), module) else {
                    return;
                };
                for (index, fighter) in fight.battle.fighters.iter().enumerate() {
                    let name = name(&module, fighter);
                    let state = match (fight.player == Some(index), fighter.is_up()) {
                        (true, _) => ", the player",
                        (false, true) => "",
                        (false, false) => ", down",
                    };
                    let text = index.to_string();
                    let about = || format!("{name}, team {}{state}", fighter.team);
                    self.add(&text, &text, &name, about);
                }
            }
            Source::Here => {
                let (Some(fight), Some(module)) = (app.get_resource::<Fight>(), module) else {
                    return;
                };
                let all = fight.battle.fighters.iter().map(|f| name(&module, f));
                self.kinds(all.collect());
            }
            Source::Props => {
                let Ok(machine) = machine(app) else { return };
                let world = &machine.host;
                let props = world.stage.props.iter();
                let all = props.map(|p| listing::called(&world.module, listing::PROP, p.kind));
                self.kinds(all.collect());
            }
            Source::Overlays => {
                for (text, about) in draw::KINDS {
                    self.plain(text, about);
                }
            }
            Source::Options => {
                if let Some(settings) = app.get_resource::<Settings>() {
                    for (name, value) in settings.all() {
                        self.plain(name, &format!("= {value}"));
                    }
                }
            }
            Source::Slotted => SLOTTED.iter().for_each(|k| self.plain(k.0, "")),
            Source::Meshes => {
                if let Some(library) = app.get_resource::<Library>() {
                    let names = library.data.mesh_names.iter();
                    names.for_each(|name| self.plain(name, ""));
                }
            }
            Source::Shown => {
                let Ok(machine) = machine(app) else { return };
                let shown = machine.host.ui.presentation.iter();
                for presentation in shown.filter(|p| p.takes_mouse) {
                    for (at, overlay) in presentation.overlays.iter().enumerate() {
                        if overlay.is_button() || overlay.kind == Kind::Slider {
                            let text = at.to_string();
                            let words = match overlay.items.is_empty() {
                                true => overlay.text.clone(),
                                false => overlay.items.join(" | "),
                            };
                            self.add(&text, &text, &words, || words.clone());
                        }
                    }
                }
            }
            Source::Choices => {
                if let Some(ui) = app.get_resource::<WindowUi>() {
                    for (at, choice) in describe(ui).1.into_iter().enumerate() {
                        let text = at.to_string();
                        self.add(&text, &text, &choice, || choice.clone());
                    }
                }
            }
        }
    }

    /// Ids, each of them once.
    fn kinds(&mut self, ids: BTreeSet<String>) {
        for id in ids {
            let bare = id.split_once('_').map_or(id.as_str(), |(_, bare)| bare);
            self.add(&id, bare, "", String::new);
        }
    }
}

/// The words before the one at the cursor, that word up to the cursor, and the
/// letters that it takes.
fn split(line: &[char], cursor: usize) -> (Vec<String>, String, usize, usize) {
    let (mut from, mut quoted) = (0, false);
    for (at, letter) in line[..cursor].iter().enumerate() {
        match letter {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => from = at + 1,
            _ => {}
        }
    }
    let rest = &line[cursor..];
    let quote = rest.iter().position(|c| *c == '"').filter(|_| quoted);
    let space = rest.iter().position(|c| c.is_whitespace());
    let to = cursor + quote.map(|q| q + 1).or(space).unwrap_or(rest.len());
    let word = line[from..cursor].iter().filter(|c| **c != '"').collect();
    let before: String = line[..from].iter().collect();
    (words(&before), word, from, to)
}

fn find(app: &World, line: &[char], cursor: usize) -> Offers {
    let (done, word, from, to) = split(line, cursor);
    // `code =name` wants exactly that one.
    let exact = word.starts_with('=');
    let mut search = Search::new(word.trim_start_matches('='));
    let mut out = Offers {
        from,
        to,
        goes_on: true,
        ..default()
    };
    match done.split_first() {
        None => search.look(app, &Source::Commands),
        Some((name, done)) => {
            let command = commands().find(|c| c.name.eq_ignore_ascii_case(name));
            let Some(command) = command else { return out };
            out.usage = format!("{} {}", command.name, command.usage);
            out.usage = format!("{}  {}", out.usage.trim_end(), command.about);
            for source in wanted(command.name, done) {
                search.look(app, &source);
            }
        }
    }
    // Where the beginning fits, the shortest is the likeliest.
    let length = |rank: u8, offer: &Offer| match rank {
        1 | 2 if !word.is_empty() => offer.text.len(),
        _ => 0,
    };
    (search.found).sort_by_key(|(rank, offer)| (*rank, length(*rank, offer)));
    out.list = search.found.into_iter().map(|(_, offer)| offer).collect();
    if exact {
        for offer in &mut out.list {
            offer.text.insert(0, '=');
        }
    }
    out
}

/// Looks again after the line has changed. An empty line offers something only
/// if it was asked for.
pub fn refresh(app: &mut World, asked: bool) {
    let console = app.resource::<Console>();
    let empty = console.line.iter().all(|c| c.is_whitespace());
    let offers = if empty && !asked {
        Offers::default()
    } else {
        find(app, &console.line, console.cursor)
    };
    app.resource_mut::<Console>().offers = offers;
}

/// Writes the chosen one into the line.
pub fn take(app: &mut World) {
    let mut console = app.resource_mut::<Console>();
    let offers = std::mem::take(&mut console.offers);
    let Some(offer) = offers.list.get(offers.at) else {
        return;
    };
    let is_command = console.line[..offers.from]
        .iter()
        .all(|c| c.is_whitespace());
    let goes_on = offers.goes_on
        && !(is_command && commands().any(|c| c.name == offer.text && c.usage.is_empty()));
    let mut text: Vec<char> = if offer.text.contains(char::is_whitespace) {
        format!("\"{}\"", offer.text).chars().collect()
    } else {
        offer.text.chars().collect()
    };
    let spaced = (console.line.get(offers.to)).is_some_and(|c| c.is_whitespace());
    if goes_on && !spaced {
        text.push(' ');
    }
    let cursor = offers.from + text.len() + usize::from(goes_on && spaced);
    console.line.splice(offers.from..offers.to, text);
    console.cursor = cursor;
    if goes_on {
        refresh(app, false);
    }
}

/// What is offered at the end of a line.
#[cfg(test)]
pub fn offered(app: &World, line: &str) -> Vec<String> {
    let line: Vec<char> = line.chars().collect();
    let offers = find(app, &line, line.len());
    offers.list.into_iter().map(|o| o.text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(line: &str, cursor: usize) -> World {
        let mut app = World::new();
        let mut console = Console::default();
        console.write(line);
        console.cursor = cursor;
        app.insert_resource(console);
        app
    }

    #[test]
    fn the_word_at_the_cursor_is_found() {
        let line: Vec<char> = "goto \"King Har\" x".chars().collect();
        let (done, word, from, to) = split(&line, 14);
        assert_eq!((done, word.as_str()), (vec!["goto".to_owned()], "King Har"));
        assert_eq!((from, to), (5, 15));
        let (done, word, from, to) = split(&line, 2);
        assert_eq!((done.len(), word.as_str(), from, to), (0, "go", 0, 4));
        let (done, word, from, to) = split(&line, 17);
        assert_eq!((done.len(), word.as_str(), from, to), (2, "x", 16, 17));
    }

    #[test]
    fn the_best_comes_first() {
        let app = World::new();
        let found = offered(&app, "pa");
        assert_eq!(found[..4], ["party", "pause", "parties", "particles"]);
        assert_eq!(offered(&app, "party")[0], "party");
        assert_eq!(offered(&app, "draw pat"), ["paths"]);
        assert_eq!(offered(&app, "help scri"), ["scripts"]);
        assert!(offered(&app, "xyz").is_empty());
        assert!(offered(&app, "xyz a").is_empty());

        let mut search = Search::new("har");
        search.add("trp_kharif", "kharif", "", String::new);
        search.add("trp_king", "king", "King Harlaus", String::new);
        search.add("trp_x_harp", "x_harp", "", String::new);
        search.add("trp_harbor", "harbor", "", String::new);
        search.add("trp_other", "other", "Other", String::new);
        search.found.sort_by_key(|(rank, _)| *rank);
        let found: Vec<&str> = search.found.iter().map(|(_, o)| o.text.as_str()).collect();
        assert_eq!(
            found,
            ["trp_harbor", "trp_x_harp", "trp_kharif", "trp_king"]
        );
    }

    #[test]
    fn taking_one_replaces_the_word() {
        for (line, cursor, wanted, at) in [
            ("camp", 4, "campaign", 8),
            ("dra", 3, "draw ", 5),
            ("dr solids", 2, "draw solids", 5),
            ("draw sol", 8, "draw solids ", 12),
        ] {
            let mut app = typed(line, cursor);
            refresh(&mut app, false);
            take(&mut app);
            let console = app.resource::<Console>();
            assert_eq!((console.typed().as_str(), console.cursor), (wanted, at));
        }
        // Nothing is offered on an empty line until someone asks.
        let mut app = typed("", 0);
        refresh(&mut app, false);
        assert!(app.resource::<Console>().offers.list.is_empty());
        refresh(&mut app, true);
        let all = app.resource::<Console>().offers.list.len();
        assert_eq!(all, commands().count());
    }

    #[test]
    fn whoever_adds_a_command_thinks_of_what_it_takes() {
        // Numbers, texts and files.
        const FREE: [&str; 20] = [
            "detail", "riders", "step", "speed", "exec", "wait", "log", "shot", "messages", "gold",
            "hours", "find", "str", "pos", "reg", "face", "ini", "overlays", "zoom", "rush",
        ];
        for command in commands() {
            let known = match command.name {
                "xp" => !wanted("xp", &["1".to_owned()]).is_empty(),
                name => !wanted(name, &[]).is_empty(),
            };
            let free = command.usage.is_empty() || FREE.contains(&command.name);
            assert_ne!(known, free, "{}", command.name);
        }
    }
}

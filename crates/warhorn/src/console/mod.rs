//! The console: commands that look into every part of the game while it runs.
//! The key left of 1 opens it, and `--console` runs commands without a player.
//!
//! A command is a function that gets the whole Bevy world and gives back text,
//! so it works the same from the keyboard, from the command line and in tests.

mod campaign;
mod data;
mod draw;
mod engine;
mod own;
mod scene;
mod script;
mod sound;
mod suggest;
mod view;

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::winit::WinitSettings;
use warhorn_data::Module;
use warhorn_mission::Catalog;
use warhorn_mission::props::Campaign;
use warhorn_script::Machine;
use warhorn_ui::WindowUi;

use crate::play::Play;

/// So many lines can be scrolled back.
const KEPT: usize = 5000;
const HISTORY: usize = 200;
/// Seconds before the first command from the command line, for the textures.
const SETTLING: f32 = 1.5;

/// What a command says, or why it could not be done.
type Answer = Result<String, String>;

struct Command {
    name: &'static str,
    /// Its arguments.
    usage: &'static str,
    about: &'static str,
    /// Whether it can change the game, and not only look at it.
    changes: bool,
    run: fn(&mut World, &[&str]) -> Answer,
}

const fn look(
    name: &'static str,
    usage: &'static str,
    about: &'static str,
    run: fn(&mut World, &[&str]) -> Answer,
) -> Command {
    Command {
        name,
        usage,
        about,
        changes: false,
        run,
    }
}

const fn change(
    name: &'static str,
    usage: &'static str,
    about: &'static str,
    run: fn(&mut World, &[&str]) -> Answer,
) -> Command {
    Command {
        name,
        usage,
        about,
        changes: true,
        run,
    }
}

/// The commands by the part of the game that they are about.
const GROUPS: [(&str, &[Command]); 8] = [
    ("console", own::COMMANDS),
    ("engine", engine::COMMANDS),
    ("data", data::COMMANDS),
    ("scripts", script::COMMANDS),
    ("campaign", campaign::COMMANDS),
    ("scene", scene::COMMANDS),
    ("sound", sound::COMMANDS),
    ("screens", view::COMMANDS),
];

fn commands() -> impl Iterator<Item = &'static Command> {
    GROUPS.iter().flat_map(|(_, commands)| commands.iter())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Input,
    Output,
    Error,
}

#[derive(Resource, Default)]
pub struct Console {
    open: bool,
    /// What is being typed, and the letter before which the cursor stands.
    line: Vec<char>,
    cursor: usize,
    history: Vec<String>,
    /// The line of the history that is shown.
    recalled: Option<usize>,
    said: VecDeque<(Tone, String)>,
    /// Lines between the last one and the lowest that is shown.
    scroll: usize,
    /// Commands that still have to run, and the seconds until then.
    queue: VecDeque<String>,
    wait: f32,
    log: Option<File>,
    /// What could be written next.
    offers: suggest::Offers,
}

impl Console {
    /// Whether it has the keyboard.
    pub fn is_open(&self) -> bool {
        self.open
    }

    fn say(&mut self, tone: Tone, text: &str) {
        for line in text.lines() {
            // Whoever started the game from a terminal can copy it there.
            println!("{line}");
            if let Some(log) = &mut self.log {
                _ = writeln!(log, "{line}");
            }
            if self.said.len() >= KEPT {
                self.said.pop_front();
            }
            self.said.push_back((tone, line.to_owned()));
        }
        self.scroll = 0;
    }

    fn typed(&self) -> String {
        self.line.iter().collect()
    }

    fn write(&mut self, text: &str) {
        self.line = text.chars().collect();
        self.cursor = self.line.len();
    }

    /// Goes to an older line of the history, or to a newer one.
    fn recall(&mut self, older: bool) {
        let last = self.history.len();
        let at = self.recalled.unwrap_or(last);
        let at = if older {
            at.saturating_sub(1)
        } else {
            (at + 1).min(last)
        };
        self.recalled = (at < last).then_some(at);
        let line = self.history.get(at).cloned().unwrap_or_default();
        self.write(&line);
    }
}

/// Splits a line into words. Quotes keep words together.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut word, mut quoted, mut begun) = (String::new(), false, false);
    for letter in line.chars() {
        match letter {
            '"' => (quoted, begun) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if std::mem::take(&mut begun) {
                    out.push(std::mem::take(&mut word));
                }
            }
            c => {
                word.push(c);
                begun = true;
            }
        }
    }
    if begun {
        out.push(word);
    }
    out
}

/// Splits what stands between semicolons, but not inside quotes.
fn split(text: &str) -> VecDeque<String> {
    let mut quoted = false;
    let parts = text.split(|c| {
        quoted ^= c == '"';
        matches!(c, ';' | '\n') && !quoted
    });
    let parts = parts.map(|p| p.trim().to_owned());
    // Files with commands can have remarks.
    parts
        .filter(|p| !p.is_empty() && !p.starts_with('#'))
        .collect()
}

/// Runs a command and says what it answers.
pub fn answer(app: &mut World, line: &str) -> Answer {
    let words = words(line);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let Some((name, arguments)) = words.split_first() else {
        return Ok(String::new());
    };
    let command = commands().find(|c| c.name.eq_ignore_ascii_case(name));
    let command = command.ok_or_else(|| format!("there is no command {name:?}; try `help`"))?;
    (command.run)(app, arguments)
}

/// The same, with the line and the answer in the console.
fn run(app: &mut World, line: &str) {
    let mut console = app.resource_mut::<Console>();
    console.say(Tone::Input, &format!("> {line}"));
    if console.history.last().is_none_or(|last| last != line) {
        console.history.push(line.to_owned());
        if console.history.len() > HISTORY {
            console.history.remove(0);
        }
    }
    console.recalled = None;
    let answer = answer(app, line);
    let mut console = app.resource_mut::<Console>();
    match answer {
        Ok(text) => console.say(Tone::Output, &text),
        Err(error) => console.say(Tone::Error, &format!("error: {error}")),
    }
}

/// Runs what waits, one command in a frame.
fn work(app: &mut World) {
    let passed = app.resource::<Time<Real>>().delta_secs();
    let mut console = app.resource_mut::<Console>();
    if console.queue.is_empty() {
        return;
    }
    console.wait -= passed;
    if console.wait > 0.0 {
        return;
    }
    console.wait = 0.0;
    if let Some(line) = console.queue.pop_front() {
        run(app, &line);
    }
}

/// The module that is loaded.
fn module(app: &World) -> Option<Arc<Module>> {
    let ui = app.get_resource::<WindowUi>();
    ui.map(|ui| Arc::clone(&ui.session.machine.host.module))
        .or_else(|| Some(Arc::clone(&app.get_resource::<Catalog>()?.module)))
}

fn need_module(app: &World) -> Result<Arc<Module>, String> {
    module(app).ok_or_else(|| "no module is loaded".to_owned())
}

/// Whether the scene has the campaign, and not the screens.
fn in_scene(app: &World) -> bool {
    match app.get_resource::<Play>() {
        Some(play) => play.is_lent(),
        None => !app.contains_resource::<WindowUi>(),
    }
}

const NO_CAMPAIGN: &str = "there is no campaign here";

/// The campaign that runs, wherever it is now.
fn machine(app: &World) -> Result<&Machine<warhorn_world::World>, String> {
    let machine = if in_scene(app) {
        app.get_resource::<Campaign>().map(|c| &c.0)
    } else {
        app.get_resource::<WindowUi>().map(|ui| &ui.session.machine)
    };
    machine.ok_or_else(|| NO_CAMPAIGN.to_owned())
}

fn machine_mut(app: &mut World) -> Result<&mut Machine<warhorn_world::World>, String> {
    let machine = if in_scene(app) {
        let campaign = app.get_resource_mut::<Campaign>();
        campaign.map(|c| &mut c.into_inner().0)
    } else {
        let ui = app.get_resource_mut::<WindowUi>();
        ui.map(|ui| &mut ui.into_inner().session.machine)
    };
    machine.ok_or_else(|| NO_CAMPAIGN.to_owned())
}

/// A resource, or what to say without it.
fn need<'a, T: Resource>(app: &'a World, without: &str) -> Result<&'a T, String> {
    app.get_resource::<T>().ok_or_else(|| without.to_owned())
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{text:?} is not a number that fits here"))
}

/// The first lines of a list, and how many more there are.
fn cut(lines: Vec<String>, most: usize) -> String {
    let more = lines.len().saturating_sub(most);
    let mut out = lines[..lines.len() - more].join("\n");
    if more > 0 {
        out += &format!("\n… and {more} more");
    }
    out
}

pub struct ConsolePlugin {
    /// Commands that run by themselves.
    pub commands: Option<String>,
}

impl ConsolePlugin {
    /// Whether the commands end the game, so that nobody plays.
    pub fn is_alone(&self) -> bool {
        let commands = self.commands.as_deref().map(split);
        commands.is_some_and(|c| c.iter().any(|c| c == "quit"))
    }
}

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        let queue = self.commands.as_deref().map(split).unwrap_or_default();
        if !queue.is_empty() {
            // Goes on when the window is not in front.
            app.insert_resource(WinitSettings::continuous());
            // Lets the graphics card tell how long it works.
            app.add_plugins(RenderDiagnosticsPlugin);
        }
        app.insert_resource(Console {
            queue,
            wait: SETTLING,
            ..default()
        })
        .add_plugins((engine::EnginePlugin, draw::DrawPlugin, view::WindowPlugin))
        .add_systems(First, work.after(bevy::time::TimeSystems));
    }
}

#[cfg(test)]
pub use suggest::offered;

/// What the commands need, without a window.
#[cfg(test)]
pub fn without_window(app: &mut App) {
    app.init_resource::<Console>()
        .init_resource::<draw::Overlays>()
        .add_plugins(engine::EnginePlugin);
}

#[cfg(test)]
mod tests;

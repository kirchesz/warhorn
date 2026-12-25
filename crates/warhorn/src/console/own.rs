//! Commands about the console itself.

use std::fs::{self, File};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

use super::{Answer, Command, Console, GROUPS, commands, look, number, split};

pub const COMMANDS: &[Command] = &[
    look("help", "[command or group]", "says what there is", help),
    look("clear", "", "empties the console", clear),
    look("exec", "<file>", "runs the commands in a file", exec),
    look(
        "wait",
        "<seconds>",
        "before the next command of a file or of --console",
        wait,
    ),
    look(
        "log",
        "[file]",
        "writes everything below into a file, too; without one, ends that",
        log,
    ),
    look("shot", "<file.png>", "saves a picture of the window", shot),
    look("quit", "", "ends the game without saving", quit),
];

fn usage(command: &Command) -> String {
    let star = if command.changes { " *" } else { "" };
    let call = format!("{} {}", command.name, command.usage);
    format!("  {call:<34} {}{star}", command.about)
}

fn help(_: &mut World, words: &[&str]) -> Answer {
    let Some(&wanted) = words.first() else {
        let mut out: Vec<String> = (GROUPS.iter())
            .map(|(name, commands)| {
                let names: Vec<&str> = commands.iter().map(|c| c.name).collect();
                format!("{name:<9} {}", names.join(", "))
            })
            .collect();
        out.push(
            "`help <group>` or `help <command>` says more. Tab takes what is offered,".to_owned(),
        );
        out.push(
            "the arrows choose from it or bring back old lines, PageUp and PageDown scroll."
                .to_owned(),
        );
        return Ok(out.join("\n"));
    };
    if let Some((_, commands)) = GROUPS.iter().find(|(name, _)| *name == wanted) {
        let mut out: Vec<String> = commands.iter().map(usage).collect();
        if commands.iter().any(|c| c.changes) {
            out.push("  * can change the game".to_owned());
        }
        return Ok(out.join("\n"));
    }
    let found = commands().find(|c| c.name == wanted).map(usage);
    found.ok_or_else(|| format!("there is no command or group {wanted:?}"))
}

fn clear(app: &mut World, _: &[&str]) -> Answer {
    app.resource_mut::<Console>().said.clear();
    Ok(String::new())
}

fn exec(app: &mut World, words: &[&str]) -> Answer {
    let path = words.first().ok_or("which file?")?;
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut console = app.resource_mut::<Console>();
    // Before whatever else waits.
    for line in split(&text).into_iter().rev() {
        console.queue.push_front(line);
    }
    Ok(String::new())
}

fn wait(app: &mut World, words: &[&str]) -> Answer {
    let seconds = number(words.first().ok_or("how many seconds?")?)?;
    app.resource_mut::<Console>().wait = seconds;
    Ok(String::new())
}

fn log(app: &mut World, words: &[&str]) -> Answer {
    let mut console = app.resource_mut::<Console>();
    let Some(path) = words.first() else {
        console.log = None;
        return Ok("nothing is written any more".to_owned());
    };
    console.log = Some(File::create(path).map_err(|e| format!("{path}: {e}"))?);
    Ok(format!("goes on in {path}"))
}

fn shot(app: &mut World, words: &[&str]) -> Answer {
    /// Seconds until the picture is written.
    const EXPOSURE: f32 = 0.5;
    let path = words.first().ok_or("into which file?")?.to_string();
    app.spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.clone()));
    app.resource_mut::<Console>().wait = EXPOSURE;
    Ok(path)
}

fn quit(app: &mut World, _: &[&str]) -> Answer {
    app.write_message(AppExit::Success);
    Ok(String::new())
}

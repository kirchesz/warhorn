use std::collections::HashSet;

use super::*;

#[test]
fn words_can_be_quoted() {
    assert_eq!(
        words("  find  \"King Harlaus\" x "),
        ["find", "King Harlaus", "x"]
    );
    assert_eq!(words("say \"\""), ["say", ""]);
    assert!(words("  ").is_empty());
}

#[test]
fn semicolons_separate_commands() {
    let found = split("perf; find \"a;b\";;\n# nothing\nquit");
    assert_eq!(found, ["perf", "find \"a;b\"", "quit"]);
}

#[test]
fn every_command_has_a_name_of_its_own() {
    let mut names = HashSet::new();
    for command in commands() {
        assert!(
            names.insert(command.name),
            "{} is there twice",
            command.name
        );
        assert!(!command.about.is_empty(), "{}", command.name);
    }
}

#[test]
fn the_history_comes_back() {
    let mut console = Console {
        history: vec!["one".to_owned(), "two".to_owned()],
        ..default()
    };
    console.recall(true);
    assert_eq!(console.typed(), "two");
    console.recall(true);
    console.recall(true);
    assert_eq!(console.typed(), "one");
    console.recall(false);
    assert_eq!(console.typed(), "two");
    console.recall(false);
    assert_eq!(console.typed(), "");
}

#[test]
fn old_lines_are_forgotten() {
    let mut console = Console::default();
    for line in 0..KEPT + 5 {
        console.say(Tone::Output, &line.to_string());
    }
    assert_eq!(console.said.len(), KEPT);
    assert_eq!(console.said[0].1, "5");
}

#[test]
fn unknown_commands_and_missing_parts_are_errors() {
    let mut app = World::new();
    app.init_resource::<Console>();
    app.init_resource::<draw::Overlays>();
    assert!(answer(&mut app, "fly away").is_err());
    // Nothing is loaded here, and still nothing may panic.
    for (_, group) in GROUPS.iter().filter(|(name, _)| *name != "engine") {
        // `log` would write files.
        for command in group.iter().filter(|c| !["quit", "log"].contains(&c.name)) {
            _ = answer(&mut app, command.name);
            _ = answer(&mut app, &format!("{} 1 2 3", command.name));
            _ = answer(&mut app, &format!("{} ж -5", command.name));
        }
    }
}

//! The window of the console, its keyboard, and commands about the screens.

use bevy::input::InputSystems;
use bevy::input::keyboard::{Key, KeyboardInput, keyboard_input_system};
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseWheel, accumulate_mouse_motion_system,
    accumulate_mouse_scroll_system, mouse_button_input_system,
};
use bevy::prelude::*;
use bevy::text::Font;
use bevy::ui::UiSystems;
use bevy::window::PrimaryWindow;
use warhorn_ui::{Screen, Shown, WindowUi};
use warhorn_world::keys;

use super::{Answer, Command, Console, Tone, change, cut, look, machine, number, run, suggest};

pub const COMMANDS: &[Command] = &[
    look("screen", "", "what is open, and what can be chosen", screen),
    look(
        "areas",
        "",
        "everything that can be pressed, and where",
        areas,
    ),
    change("press", "<number>", "takes a choice of `screen`", press),
    change("menu", "<id>", "opens a menu of the module", menu),
    change("dialog", "<troop>", "talks to someone", dialog),
    change("presentation", "<id>", "opens a presentation", presentation),
    look(
        "keys",
        "",
        "the keys that scripts see as held, and those that they ask about",
        keys,
    ),
];

fn keys(app: &mut World, _: &[&str]) -> Answer {
    let ui = &machine(app)?.host.ui;
    let named = |codes: Vec<i64>| {
        let names = codes.iter().map(|&c| format!("{c} {}", keys::name(c)));
        let all = names.collect::<Vec<_>>().join(", ");
        if all.is_empty() {
            "none".to_owned()
        } else {
            all
        }
    };
    let (asked, game) = ui.keys.asked();
    let game = game.into_iter().map(|g| {
        let bound = keys::bound(g).iter().map(|&c| keys::name(c));
        format!("{g} ({})", bound.collect::<Vec<_>>().join(" or "))
    });
    Ok(format!(
        "held: {}\nlatest presses: {}\nasked about: {}\ngame keys asked about: {}\nomitted: {}",
        named(ui.keys.down().collect()),
        named(ui.keys.latest(6).collect()),
        named(asked),
        game.collect::<Vec<_>>().join(", "),
        named(ui.omitted.clone()),
    ))
}

/// The part of the window that it covers.
const HEIGHT: f32 = 0.62;
const SIZE: f32 = 15.0;
/// Pixels from one line to the next.
const LINE: f32 = 18.0;
const MARGIN: f32 = 8.0;
/// Lines that the wheel turns.
const TURN: usize = 3;
/// The most lines that are offered at once.
const OFFERED: usize = 9;
/// Spaces around the words of what is offered.
const PAD: f32 = 6.0;
/// Letters before what is typed.
const MARK: usize = 2;

pub struct WindowPlugin;

impl Plugin for WindowPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            // Before anyone else looks at the keys.
            .add_systems(
                PreUpdate,
                read.in_set(InputSystems)
                    .after(keyboard_input_system)
                    .after(mouse_button_input_system)
                    .after(accumulate_mouse_motion_system)
                    .after(accumulate_mouse_scroll_system)
                    .after(crate::hand::act),
            )
            .add_systems(PostUpdate, (show, offer).before(UiSystems::Prepare));
    }
}

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct Sheet;

/// What is offered, under the line that is typed.
#[derive(Component)]
struct Menu;

/// A line of it. They stay, because what is new lies under its background
/// at first.
#[derive(Component)]
struct Row(usize);

/// The words of such a line.
#[derive(Component)]
struct Letters(usize);

/// The font of the console, and the width of a letter as a part of its size.
#[derive(Resource)]
pub struct Face(TextFont, f32);

impl Face {
    /// For words in the scene.
    pub fn small(&self) -> TextFont {
        self.0.clone().with_font_size(13.0)
    }
}

/// Bevy's own font knows only English letters. Windows has one that knows more.
fn face(fonts: &mut Assets<Font>) -> Face {
    let folder = std::env::var_os("WINDIR").map(std::path::PathBuf::from);
    let data = folder.and_then(|f| std::fs::read(f.join("Fonts").join("consola.ttf")).ok());
    let font = TextFont::from_font_size(SIZE);
    match data {
        Some(data) => Face(font.with_font(fonts.add(Font::from_bytes(data))), 0.55),
        None => Face(font, 0.6),
    }
}

fn setup(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let face = face(&mut fonts);
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(HEIGHT * 100.0),
                padding: UiRect::all(px(MARGIN)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.035, 0.05, 0.9)),
            GlobalZIndex(i32::MAX),
            Visibility::Hidden,
        ))
        .with_child((
            Sheet,
            Text::default(),
            face.0.clone(),
            bevy::text::LineHeight::Px(LINE),
            TextLayout::linebreak(LineBreak::NoWrap),
        ));
    // Two more lines are for the usage and the count.
    let rows: Vec<Entity> = (0..OFFERED + 2)
        .map(|row| commands.spawn(line_of_menu(row, &face)).id())
        .collect();
    let mut menu = commands.spawn((
        Menu,
        Node {
            position_type: PositionType::Absolute,
            top: percent(HEIGHT * 100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BackgroundColor(Color::srgba(0.09, 0.1, 0.14, 0.96)),
        GlobalZIndex(i32::MAX),
        Visibility::Hidden,
    ));
    menu.add_children(&rows);
    commands.insert_resource(face);
}

fn line_of_menu(row: usize, face: &Face) -> impl Bundle {
    let height = bevy::text::LineHeight::Px(LINE);
    let node = Node {
        padding: UiRect::horizontal(px(PAD)),
        ..default()
    };
    let about = (
        Letters(row),
        TextSpan::default(),
        face.0.clone(),
        height,
        TextColor(Color::srgb(0.55, 0.6, 0.66)),
    );
    let text = (
        Letters(row),
        Text::default(),
        face.0.clone(),
        height,
        TextColor(color(Tone::Output)),
        TextLayout::linebreak(LineBreak::NoWrap),
        children![about],
    );
    (
        Row(row),
        node,
        BackgroundColor(Color::NONE),
        children![text],
    )
}

/// How many letters and lines there is room for.
fn room(window: &Window, face: &Face) -> [usize; 2] {
    let wide = (window.width() - 2.0 * MARGIN) / (SIZE * face.1);
    let high = (window.height() * HEIGHT - 2.0 * MARGIN) / LINE;
    [wide.max(20.0) as usize, high.max(3.0) as usize]
}

/// Takes the keyboard and the mouse away from the game while it is open.
fn read(app: &mut World) {
    let toggles = (app.resource::<ButtonInput<KeyCode>>()).just_pressed(KeyCode::Backquote);
    let mut console = app.resource_mut::<Console>();
    let was_open = console.open;
    if toggles {
        console.open = !was_open;
        console.offers = default();
    }
    if !was_open && !toggles {
        return;
    }
    let typed: Vec<KeyboardInput> = app
        .resource_mut::<Messages<KeyboardInput>>()
        .drain()
        .collect();
    let turns: f32 = (app.resource_mut::<Messages<MouseWheel>>().drain())
        .map(|w| w.y)
        .sum();
    let keys = app.resource::<ButtonInput<KeyCode>>();
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    app.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::ZERO;
    app.resource_mut::<AccumulatedMouseScroll>().delta = Vec2::ZERO;
    app.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    let held = control.then_some([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let mut keys = app.resource_mut::<ButtonInput<KeyCode>>();
    let held: Vec<KeyCode> = (held.into_iter().flatten())
        .filter(|k| keys.pressed(*k))
        .collect();
    keys.reset_all();
    for key in held {
        keys.press(key);
        keys.clear_just_pressed(key);
    }
    if was_open && !toggles {
        if turns != 0.0 {
            scroll(app, turns > 0.0, TURN);
        }
        for key in typed.iter().filter(|k| k.state.is_pressed()) {
            press_key(app, key, control);
        }
    }
}

fn scroll(app: &mut World, up: bool, lines: usize) {
    let mut console = app.resource_mut::<Console>();
    let most = console.said.len();
    console.scroll = if up {
        (console.scroll + lines).min(most)
    } else {
        console.scroll.saturating_sub(lines)
    };
}

fn press_key(app: &mut World, key: &KeyboardInput, control: bool) {
    let mut console = app.resource_mut::<Console>();
    let at = console.cursor;
    let offered = console.offers.list.len();
    match (&key.logical_key, key.key_code) {
        (Key::Escape, _) if offered > 0 => {
            console.offers = default();
            return;
        }
        (Key::Escape, _) => console.open = false,
        (Key::Tab, _) if offered == 0 => return suggest::refresh(app, true),
        (Key::Tab, _) => return suggest::take(app),
        (Key::Enter, _) if console.offers.moved => return suggest::take(app),
        // Over the first one are the old lines.
        (Key::ArrowUp, _) if console.offers.at > 0 => {
            console.offers.at -= 1;
            console.offers.moved = true;
            return;
        }
        (Key::ArrowDown, _) if offered > 0 => {
            console.offers.at = (console.offers.at + 1).min(offered - 1);
            console.offers.moved = true;
            return;
        }
        (Key::PageUp, _) => return scroll(app, true, 15),
        (Key::PageDown, _) => return scroll(app, false, 15),
        (Key::Enter, _) => {
            console.offers = default();
            let line = console.typed().trim().to_owned();
            console.write("");
            if !line.is_empty() {
                run(app, &line);
            }
            return;
        }
        (Key::ArrowUp | Key::ArrowDown, _) => {
            console.recall(key.logical_key == Key::ArrowUp);
            console.offers = default();
            return;
        }
        (Key::ArrowLeft, _) => console.cursor = at.saturating_sub(1),
        (Key::ArrowRight, _) => console.cursor = (at + 1).min(console.line.len()),
        (Key::Home, _) => console.cursor = 0,
        (Key::End, _) => console.cursor = console.line.len(),
        (Key::Backspace, _) if at > 0 => {
            console.line.remove(at - 1);
            console.cursor -= 1;
        }
        (Key::Delete, _) if at < console.line.len() => {
            console.line.remove(at);
        }
        (_, KeyCode::KeyU) if control => console.write(""),
        (_, KeyCode::KeyL) if control => console.said.clear(),
        _ if control => {}
        _ => {
            let text = key.text.as_deref().unwrap_or("");
            for letter in text.chars().filter(|c| !c.is_control()) {
                let at = console.cursor;
                console.line.insert(at, letter);
                console.cursor += 1;
            }
        }
    }
    suggest::refresh(app, false);
}

fn color(tone: Tone) -> Color {
    match tone {
        Tone::Input => Color::srgb(1.0, 0.82, 0.45),
        Tone::Output => Color::srgb(0.86, 0.88, 0.9),
        Tone::Error => Color::srgb(1.0, 0.45, 0.4),
    }
}

/// Breaks a line that is too long.
fn wrapped(line: &str, width: usize) -> Vec<String> {
    let letters: Vec<char> = line.chars().collect();
    if letters.is_empty() {
        return vec![String::new()];
    }
    let parts = letters.chunks(width.max(1));
    parts.map(|part| part.iter().collect()).collect()
}

fn show(
    mut commands: Commands,
    console: Res<Console>,
    face: Res<Face>,
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    sheet: Single<Entity, With<Sheet>>,
) {
    if !console.is_changed() && !window.is_changed() {
        return;
    }
    panel.set_if_neq(if console.open {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if !console.open {
        return;
    }
    let [width, height] = room(&window, &face);
    let height = height - 1;
    let mut lines: Vec<(Tone, String)> = Vec::new();
    for (tone, line) in console.said.iter().rev().skip(console.scroll) {
        if lines.len() >= height {
            break;
        }
        lines.extend(wrapped(line, width).into_iter().rev().map(|l| (*tone, l)));
    }
    lines.truncate(height);
    let mut parts: Vec<(Color, String)> = Vec::new();
    // The newest lines stand right over the one that is typed.
    parts.push((Color::NONE, "\n".repeat(height - lines.len())));
    for (tone, line) in lines.into_iter().rev() {
        let color = color(tone);
        match parts.last_mut() {
            Some((last, text)) if *last == color => *text += &format!("{line}\n"),
            _ => parts.push((color, format!("{line}\n"))),
        }
    }
    let (before, after) = console.line.split_at(console.cursor);
    let text = |part: &[char]| part.iter().collect::<String>();
    let mark = if console.scroll > 0 { "^ " } else { "> " };
    parts.push((color(Tone::Input), format!("{mark}{}", text(before))));
    parts.push((Color::WHITE, "|".to_owned()));
    parts.push((color(Tone::Input), text(after)));
    let mut sheet = commands.entity(*sheet);
    sheet.despawn_related::<Children>();
    sheet.with_children(|sheet| {
        for (color, text) in parts.into_iter().filter(|(_, t)| !t.is_empty()) {
            sheet.spawn((
                TextSpan::new(text),
                face.0.clone(),
                bevy::text::LineHeight::Px(LINE),
                TextColor(color),
            ));
        }
    });
}

/// The first letters of a line, and a sign if there are more.
fn shortened(line: &str, width: usize) -> String {
    if line.chars().count() <= width {
        return line.to_owned();
    }
    let kept = line.chars().take(width.saturating_sub(1));
    kept.chain(['…']).collect()
}

/// Shows what is offered under the word that it would replace.
#[allow(clippy::type_complexity)]
fn offer(
    console: Res<Console>,
    face: Res<Face>,
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    menu: Single<(&mut Visibility, &mut Node), (With<Menu>, Without<Row>)>,
    mut rows: Query<(&Row, &mut Node, &mut BackgroundColor)>,
    mut texts: Query<(&Letters, &mut Text)>,
    mut abouts: Query<(&Letters, &mut TextSpan)>,
) {
    /// The most letters of a word that the rest is lined up with.
    const COLUMN: usize = 44;
    if !console.is_changed() && !window.is_changed() {
        return;
    }
    let (mut visibility, mut node) = menu.into_inner();
    let offers = &console.offers;
    let shown = console.open && !(offers.list.is_empty() && offers.usage.is_empty());
    visibility.set_if_neq(if shown {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if !shown {
        return;
    }
    // Two more lines are for the usage and the count.
    let high = window.height() * (1.0 - HEIGHT) / LINE - 2.0;
    let most = (high.max(1.0) as usize).min(OFFERED);
    let first = (offers.at + 1).saturating_sub(most);
    let some = offers.list.iter().enumerate().skip(first).take(most);
    let some: Vec<_> = some.collect();
    let column = some.iter().map(|(_, o)| o.text.chars().count()).max();
    let column = column.unwrap_or(0).min(COLUMN);
    let letter = SIZE * face.1;
    let wide = ((window.width() - 2.0 * PAD) / letter).max(20.0) as usize;

    let mut lines: Vec<(bool, String, String)> = Vec::new();
    if !offers.usage.is_empty() {
        lines.push((false, String::new(), shortened(&offers.usage, wide)));
    }
    for (at, offer) in some {
        let text = shortened(&format!("{:<column$}", offer.text), wide);
        let left = wide - text.chars().count();
        let about = match &offer.about {
            about if about.is_empty() || left < 5 => String::new(),
            about => shortened(&format!("  {about}"), left),
        };
        lines.push((at == offers.at, text, about));
    }
    if offers.list.len() > most {
        let count = format!("{} of {}", offers.at + 1, offers.list.len());
        lines.push((false, String::new(), count));
    }
    let widest = (lines.iter()).map(|(_, a, b)| a.chars().count() + b.chars().count());
    let widest = widest.max().unwrap_or(0) as f32 * letter + 2.0 * PAD;
    let place = MARGIN + (MARK + offers.from) as f32 * letter - PAD;
    node.left = px(place.min(window.width() - widest).max(0.0));
    for (row, mut node, mut back) in &mut rows {
        let line = lines.get(row.0);
        node.display = match line {
            Some(_) => Display::Flex,
            None => Display::None,
        };
        back.0 = match line {
            Some((true, ..)) => Color::srgb(0.2, 0.32, 0.5),
            _ => Color::NONE,
        };
    }
    for (row, mut text) in &mut texts {
        text.0 = lines.get(row.0).map_or_else(String::new, |l| l.1.clone());
    }
    for (row, mut about) in &mut abouts {
        about.0 = lines.get(row.0).map_or_else(String::new, |l| l.2.clone());
    }
}
const NO_SCREENS: &str = "there are no screens here";

/// The name of what is open, and its choices.
pub fn describe(ui: &WindowUi) -> (String, Vec<String>) {
    let session = &ui.session;
    let module = &session.machine.host.module;
    let option = |c: &warhorn_world::screens::Choice| {
        let off = if c.enabled { "" } else { " (off)" };
        format!("{}{off}", c.text)
    };
    match &session.screen {
        Screen::Menu(menu) => {
            let id = module.menus.get(menu.index).map_or("?", |m| &m.id);
            (id.to_owned(), menu.options.iter().map(option).collect())
        }
        Screen::Talk(talk) => {
            let line = talk.line.and_then(|l| module.dialogs.get(l));
            let line = line.map_or("no line", |l| &l.id);
            let title = format!("conversation with troop {}, {line}", talk.partner);
            let mut replies: Vec<String> = talk.replies.iter().map(option).collect();
            if replies.is_empty() {
                replies.push("(goes on)".to_owned());
            }
            (title, replies)
        }
        Screen::Presentation => {
            let open = session.machine.host.ui.presentation.is_some();
            let title = if open {
                "presentation"
            } else {
                "no presentation"
            };
            (title.to_owned(), Vec::new())
        }
        Screen::Map(_) => ("campaign map".to_owned(), Vec::new()),
        Screen::Window(desk) => {
            let buttons = desk.board.buttons.iter();
            let buttons = buttons.map(|b| {
                let off = if b.press.is_some() { "" } else { " (off)" };
                format!("{}{off}", b.text)
            });
            (format!("window {:?}", desk.window), buttons.collect())
        }
        Screen::System(choices) => {
            let lines = choices.lines.iter();
            let lines = lines.map(|(text, wish)| format!("{} ({wish:?})", text.replace('\n', " ")));
            (format!("own menu {:?}", choices.stand), lines.collect())
        }
        Screen::Scene => ("scene".to_owned(), Vec::new()),
        Screen::Closed(why) => (format!("nothing ({why})"), Vec::new()),
    }
}

fn screen(app: &mut World, _: &[&str]) -> Answer {
    let ui = super::need::<WindowUi>(app, NO_SCREENS)?;
    let session = &ui.session;
    let (title, choices) = describe(ui);
    let mut out = vec![title];
    out.extend((choices.iter().enumerate()).map(|(at, text)| format!("  {at}: {text}")));
    for question in &session.questions {
        out.push(format!("asks: {:?} {:?}", question.text, question.about));
    }
    if let Some(note) = &session.note {
        out.push(format!("note: {note}"));
    }
    let flags = [
        (session.in_scene, "in a scene"),
        (session.call.is_some(), "a scene is called"),
        (session.scene_ends, "the scene ends"),
        (session.quit, "quits"),
    ];
    out.extend(flags.iter().filter(|f| f.0).map(|f| f.1.to_owned()));
    if let Some(shown) = app.get_resource::<Shown>() {
        let canvas = &shown.0;
        let triangles: usize = canvas.pieces.iter().map(|p| p.indices.len() / 3).sum();
        out.push(format!(
            "drawn with {} pieces, {triangles} triangles, {} lines of text, {} areas, {} lists",
            canvas.pieces.len(),
            canvas.words.len(),
            canvas.areas.len(),
            canvas.strips.len()
        ));
    }
    Ok(out.join("\n"))
}

fn areas(app: &mut World, _: &[&str]) -> Answer {
    let shown = super::need::<Shown>(app, NO_SCREENS)?;
    let lines = shown.0.areas.iter().map(|area| {
        let ([x0, y0], [x1, y1]) = (area.min, area.max);
        format!("{x0:.3},{y0:.3} .. {x1:.3},{y1:.3}  {:?}", area.action)
    });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        return Ok("nothing can be pressed".to_owned());
    }
    Ok(cut(lines, 100))
}

/// Does something with the screens and says what is open then.
fn with_screens(app: &mut World, act: impl FnOnce(&mut WindowUi) -> Result<(), String>) -> Answer {
    if super::in_scene(app) {
        return Err("not in a scene, where the screens have no campaign".to_owned());
    }
    let mut ui = app.get_resource_mut::<WindowUi>().ok_or(NO_SCREENS)?;
    act(&mut ui)?;
    screen(app, &[])
}

fn press(app: &mut World, words: &[&str]) -> Answer {
    let at: usize = number(words.first().ok_or("which one?")?)?;
    with_screens(app, |ui| {
        let count = describe(ui).1.len();
        // A question is answered before anything else.
        if ui.session.questions.is_empty() && at >= count {
            return Err(format!("there are {count} choices"));
        }
        ui.session.pick(at);
        Ok(())
    })
}

fn menu(app: &mut World, words: &[&str]) -> Answer {
    let id = words.first().ok_or("which menu?")?;
    let id = id.trim_start_matches("menu_");
    with_screens(app, |ui| ui.session.open_menu(id))
}

fn dialog(app: &mut World, words: &[&str]) -> Answer {
    let id = words.first().ok_or("with whom?")?;
    let id = id.trim_start_matches("trp_");
    with_screens(app, |ui| ui.session.open_dialog(id))
}

fn presentation(app: &mut World, words: &[&str]) -> Answer {
    let id = words.first().ok_or("which presentation?")?;
    let id = id.trim_start_matches("prsnt_");
    with_screens(app, |ui| ui.session.open_presentation(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;

    /// The game with a keyboard, a mouse and the console.
    fn keyboard() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
            .init_resource::<Console>()
            .init_resource::<super::super::draw::Overlays>()
            .add_systems(
                PreUpdate,
                read.in_set(InputSystems)
                    .after(keyboard_input_system)
                    .after(mouse_button_input_system)
                    .after(accumulate_mouse_motion_system)
                    .after(accumulate_mouse_scroll_system),
            );
        app
    }

    fn strike(app: &mut App, code: KeyCode, key: Key, text: Option<&str>) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code: code,
                logical_key: key.clone(),
                state,
                text: text.map(Into::into),
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        app.update();
    }

    fn write(app: &mut App, code: KeyCode, letter: &str) {
        strike(app, code, Key::Character(letter.into()), Some(letter));
    }

    fn heard(app: &App, code: KeyCode) -> bool {
        app.world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(code)
    }

    #[test]
    fn the_game_does_not_hear_what_is_typed() {
        let mut app = keyboard();
        write(&mut app, KeyCode::KeyI, "i");
        assert!(heard(&app, KeyCode::KeyI));
        write(&mut app, KeyCode::Backquote, "ё");
        assert!(app.world().resource::<Console>().open);
        for letter in ["h", "e", "l", "x"] {
            write(&mut app, KeyCode::KeyI, letter);
            assert!(!heard(&app, KeyCode::KeyI));
        }
        strike(&mut app, KeyCode::Backspace, Key::Backspace, None);
        write(&mut app, KeyCode::KeyP, "p");
        strike(&mut app, KeyCode::Enter, Key::Enter, None);
        let console = app.world().resource::<Console>();
        assert_eq!(console.history, ["help"]);
        assert_eq!(console.typed(), "");
        assert!(
            console
                .said
                .iter()
                .any(|(_, line)| line.starts_with("campaign"))
        );
        strike(&mut app, KeyCode::Escape, Key::Escape, None);
        assert!(!heard(&app, KeyCode::Escape));
        assert!(!app.world().resource::<Console>().open);
        write(&mut app, KeyCode::KeyI, "i");
        assert!(heard(&app, KeyCode::KeyI));
    }

    #[test]
    fn what_is_offered_can_be_taken() {
        let mut app = keyboard();
        write(&mut app, KeyCode::Backquote, "`");
        let line = |app: &App| app.world().resource::<Console>().typed();
        for letter in ["p", "a"] {
            write(&mut app, KeyCode::KeyP, letter);
        }
        // Tab takes the first, and Enter what the arrows have chosen.
        strike(&mut app, KeyCode::ArrowDown, Key::ArrowDown, None);
        strike(&mut app, KeyCode::ArrowDown, Key::ArrowDown, None);
        strike(&mut app, KeyCode::ArrowDown, Key::ArrowDown, None);
        strike(&mut app, KeyCode::ArrowUp, Key::ArrowUp, None);
        strike(&mut app, KeyCode::Enter, Key::Enter, None);
        assert_eq!(line(&app), "parties ");
        assert!(app.world().resource::<Console>().history.is_empty());
        strike(&mut app, KeyCode::Enter, Key::Enter, None);
        assert_eq!(app.world().resource::<Console>().history, ["parties"]);
        for letter in ["d", "r"] {
            write(&mut app, KeyCode::KeyD, letter);
        }
        strike(&mut app, KeyCode::Tab, Key::Tab, None);
        strike(&mut app, KeyCode::Tab, Key::Tab, None);
        assert_eq!(line(&app), "draw solids ");
        // Escape hides what is offered first.
        strike(&mut app, KeyCode::Escape, Key::Escape, None);
        assert!(app.world().resource::<Console>().open);
        // Without it, the arrows bring back old lines.
        strike(&mut app, KeyCode::ArrowUp, Key::ArrowUp, None);
        assert_eq!(line(&app), "parties");
        strike(&mut app, KeyCode::Escape, Key::Escape, None);
        assert!(!app.world().resource::<Console>().open);
    }

    #[test]
    fn long_lines_are_broken() {
        assert_eq!(shortened("жизнь", 5), "жизнь");
        assert_eq!(shortened("жизнь", 3), "жи…");
        assert_eq!(wrapped("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(wrapped("жизнь", 3), ["жиз", "нь"]);
        assert_eq!(wrapped("", 4), [""]);
    }
}

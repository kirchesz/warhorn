//! What the screens ask of the scripts of a module, with a module made here.

use std::sync::Arc;

use warhorn_data::Module;
use warhorn_formats::ini::ModuleIni;
use warhorn_formats::text::{InfoPage, Named, Operation, Party, Script, Troop};
use warhorn_script::op;
use warhorn_ui::{Action, Content, Press, Screen, Session, Tab};
use warhorn_world::travel::behavior;
use warhorn_world::windows::Window;
use warhorn_world::{MAIN_PARTY, PLAYER, campaign};

const REGISTER: i64 = 1 << 56;
const LOCAL: i64 = 17 << 56;
const WORDS: i64 = 22 << 56;

fn step(opcode: u32, arguments: &[i64]) -> Operation {
    Operation {
        opcode,
        negated: false,
        this_or_next: false,
        arguments: arguments.to_vec(),
    }
}

fn script(name: &str, operations: Vec<Operation>) -> Script {
    Script {
        name: name.to_owned(),
        operations,
    }
}

fn party(name: &str) -> Party {
    Party {
        id: format!("p_{name}"),
        name: name.to_owned(),
        values: [0; 9],
        positions: [0.0; 6],
        stacks: Vec::new(),
        bearing: 0.0,
    }
}

/// A player and two parties, and the scripts that the engine calls by name.
fn session(ini: &str) -> Session {
    let player = Troop {
        id: "trp_player".into(),
        name: "Aoi".into(),
        plural: "Aoi".into(),
        image: "0".into(),
        flags: 0x10,
        scene: 0,
        reserved: 0,
        faction: 0,
        upgrades: [0, 0],
        inventory: Vec::new(),
        attributes: [7, 6, 5, 4, 1],
        proficiencies: [15; 7],
        skills: [0; 6],
        face_keys: [0; 8],
    };
    let words = [
        "Move_here",
        "Accompany",
        "View_notes",
        "Line",
        "From_script",
    ];
    let scripts = vec![
        script(
            "game_context_menu_get_buttons",
            [-7, -6, 5]
                .iter()
                .enumerate()
                .map(|(at, value)| step(op::context_menu_add_item, &[WORDS | at as i64, *value]))
                .collect(),
        ),
        script(
            "game_event_context_menu_button_clicked",
            vec![
                step(op::store_script_param_1, &[REGISTER | 1]),
                step(op::store_script_param_2, &[REGISTER | 2]),
            ],
        ),
        script(
            "game_get_statistics_line",
            vec![
                step(op::store_script_param_1, &[LOCAL]),
                step(op::try_begin, &[]),
                step(op::gt, &[2, LOCAL]),
                step(op::str_store_string, &[1, WORDS | 3]),
                step(op::set_result_string, &[1]),
                step(op::try_end, &[]),
            ],
        ),
        script(
            "game_get_info_page_note",
            vec![
                step(op::store_script_param, &[LOCAL, 1]),
                step(op::store_script_param, &[LOCAL | 1, 2]),
                step(op::try_begin, &[]),
                step(op::eq, &[LOCAL, 1]),
                step(op::eq, &[LOCAL | 1, 0]),
                step(op::str_store_string, &[0, WORDS | 4]),
                step(op::set_trigger_result, &[1]),
                step(op::try_end, &[]),
            ],
        ),
        script(
            "game_reset_player_party_name",
            vec![
                step(op::str_store_troop_name, &[5, PLAYER]),
                step(op::party_set_name, &[MAIN_PARTY, 5]),
            ],
        ),
    ];
    let page = |name: &str, text: &str| InfoPage {
        id: format!("ip_{name}"),
        name: name.to_owned(),
        text: text.to_owned(),
    };
    let module = Module {
        ini: ModuleIni::parse(ini),
        scripts,
        troops: vec![player],
        parties: vec![party("Main"), party("Band")],
        quick_strings: words
            .iter()
            .map(|text| Named {
                id: format!("qstr_{text}"),
                text: (*text).to_owned(),
            })
            .collect(),
        info_pages: vec![page("A_page", "Of_the_file"), page("B_page", "Also")],
        ..Module::default()
    };
    let mut session = Session::new(campaign(Arc::new(module), 1));
    session.open_map();
    session
}

#[test]
fn a_right_click_offers_what_the_module_says() {
    let mut session = session("");
    session.open_popup(1, [0.5, 0.4]);
    let popup = session.popup.as_ref().unwrap();
    let lines: Vec<(&str, i64)> = (popup.lines.iter())
        .map(|(text, value)| (text.as_str(), *value))
        .collect();
    assert_eq!(
        lines,
        [("Move here", -7), ("Accompany", -6), ("View notes", 5)]
    );
    let now = |s: &Session| {
        let main = s.machine.host.party(MAIN_PARTY).unwrap();
        [main.ai.behavior, main.ai.object]
    };
    session.act(Action::Context(0));
    assert_eq!(now(&session), [behavior::TRAVEL_TO_PARTY, 1]);
    assert!(session.popup.is_none());
    session.open_popup(1, [0.5, 0.4]);
    session.act(Action::Context(1));
    assert_eq!(now(&session), [behavior::ESCORT_PARTY, 1]);
    // Other numbers go back to the module with the party.
    session.open_popup(1, [0.5, 0.4]);
    session.act(Action::Context(2));
    assert_eq!(session.machine.state.registers[1..3], [1, 5]);
    // Anything else closes the menu.
    session.open_popup(1, [0.5, 0.4]);
    session.act(Action::Dismiss);
    assert!(session.popup.is_none());
}

#[test]
fn the_character_window_shows_the_statistics_of_the_module() {
    let mut session = session("");
    session.act(Action::Look(Window::Character(PLAYER)));
    let Screen::Window(desk) = &session.screen else {
        panic!("no window");
    };
    let button = desk.board.buttons.iter().find(|b| b.spot == "char_b_stats");
    assert_eq!(button.unwrap().press, Some(Press::Statistics));
    session.act(Action::Press(Press::Statistics));
    let question = session.questions.front().unwrap();
    assert_eq!(question.text, "Line\nLine");
    assert!(!question.asks());
}

#[test]
fn the_keys_of_the_module_choose_the_proficiencies() {
    let shown = |ini: &str| {
        let mut session = session(ini);
        session.act(Action::Look(Window::Character(PLAYER)));
        let Screen::Window(desk) = &session.screen else {
            panic!("no window");
        };
        let mut lists = desk.board.lists.iter().flatten();
        let column = lists.find(|c| c.title == "Proficiencies");
        let Some(Content::Rows(rows)) = column.map(|c| &c.content) else {
            panic!("no proficiencies");
        };
        rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(shown("").len(), 6);
    let firearms = shown("display_wp_firearms = 1\ndisplay_wp_throwing = 0");
    assert_eq!(firearms.len(), 6);
    assert_eq!(firearms.last().unwrap(), "Firearms");
    assert!(!firearms.iter().any(|name| name == "Throwing"));
}

#[test]
fn a_page_about_the_game_shows_what_the_module_writes() {
    let mut session = session("");
    session.act(Action::Look(Window::Notes(None)));
    session.act(Action::Press(Press::Tab(Tab::Concepts)));
    let lines = |session: &Session| {
        let Screen::Window(desk) = &session.screen else {
            panic!("no window");
        };
        let Some(Content::Rows(rows)) = desk.board.lists[0].as_ref().map(|c| &c.content) else {
            panic!("no page");
        };
        rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>()
    };
    // The text of the record, where the script writes nothing.
    assert_eq!(lines(&session), ["Of the file"]);
    session.act(Action::Press(Press::Page(Tab::Concepts, 1)));
    assert_eq!(lines(&session), ["From script"]);
}

#[test]
fn the_module_names_the_party_of_the_player() {
    let mut session = session("");
    let name = |s: &Session| s.machine.host.party(MAIN_PARTY).unwrap().name.clone();
    assert_eq!(name(&session), "Main");
    warhorn_world::windows::name_player_party(&mut session.machine);
    assert_eq!(name(&session), "Aoi");
}

//! Character creation, pressed through on the screen.

use std::sync::Arc;

use warhorn_data::{Font, Resources, Translation, module};
use warhorn_ui::{
    Action, Canvas, Choices, Content, Desk, Hud, Knob, Markup, Offer, Press, Screen, Session,
    Setting, Sheet, Stand, Turn, Wish, draw, draw_hud,
};
use warhorn_vfs::GameDir;
use warhorn_world::windows::Window;
use warhorn_world::{PLAYER, campaign};

fn start(name: &str, language: &str) -> (Session, Font, Resources) {
    let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
    let game = GameDir::discover(Some(dir.as_ref())).unwrap();
    let mut loaded = module::load(&game, name).unwrap();
    loaded.translate(&Translation::load(&game, name, language).unwrap());
    let mut machine = campaign(Arc::new(loaded), 1);
    let script = machine.program.script("game_start").unwrap();
    machine.call(script, &[]);
    let font = Font::load(&game, name).unwrap();
    let resources = Resources::load(&game, name).unwrap();
    let mut session = Session::new(machine);
    session.open_menu("start_game_0").unwrap();
    (session, font, resources)
}

/// Presses the first thing that can be pressed until the menu where the
/// player chooses a town.
fn create(name: &str, language: &str) {
    let (mut session, font, resources) = start(name, language);
    for _ in 0..30 {
        let canvas = draw(&session, &font, &resources, None, 1.6);
        for character in canvas.words.iter().flat_map(|w| w.chars()) {
            assert!(
                character == ' ' || font.has(character),
                "the font has no {character:?}"
            );
        }
        if let Screen::Menu(menu) = &session.screen
            && session.machine.host.module.menus[menu.index].id == "menu_start_phase_2"
        {
            assert!(canvas.areas.len() >= 6);
            return;
        }
        match session.screen {
            Screen::Presentation => {
                // A ready banner, in Native and in Diplomacy's own screen.
                let banner = canvas.areas.iter().map(|a| a.action).nth(1);
                session.act(banner.expect("a banner"));
                if matches!(session.screen, Screen::Presentation) {
                    // Diplomacy asks for more; its banner screen is enough.
                    assert_ne!(name, "Native");
                    return;
                }
            }
            _ => {
                let first = canvas.areas.first().expect("something to press");
                let centre = [
                    (first.min[0] + first.max[0]) / 2.0,
                    (first.min[1] + first.max[1]) / 2.0,
                ];
                let pressed = canvas.at(centre).unwrap().action;
                assert!(matches!(pressed, Action::Option(_)), "{pressed:?}");
                session.act(pressed);
            }
        }
    }
    panic!("character creation does not end");
}

#[test]
#[ignore = "needs the game"]
fn creates_a_character_in_english() {
    create("Native", "en");
}

#[test]
#[ignore = "needs the game"]
fn creates_a_character_in_russian() {
    create("Diplomacy 4.litdum", "ru");
}

#[test]
#[ignore = "needs the game"]
fn talks() {
    let (mut session, font, resources) = start("Native", "en");
    session.open_dialog("ramun_the_slave_trader").unwrap();
    for _ in 0..5 {
        let canvas = draw(&session, &font, &resources, None, 1.6);
        if matches!(session.screen, Screen::Closed(_)) {
            return;
        }
        let last = canvas.areas.last().expect("a reply").action;
        session.act(last);
    }
}

/// Hints of the module are read before anything else.
fn read(session: &mut Session) {
    while !session.questions.is_empty() {
        session.act(Action::Answer(true));
    }
}

fn desk(session: &Session) -> &Desk {
    match &session.screen {
        Screen::Window(desk) => desk,
        _ => panic!("no window is open"),
    }
}

/// Everything that can be pressed is on the screen.
fn fits(canvas: &Canvas) {
    assert!(!canvas.areas.is_empty());
    for area in &canvas.areas {
        assert!(area.min[0] >= -0.02 && area.min[1] >= -0.02, "{area:?}");
        assert!(area.max[0] <= 1.02 && area.max[1] <= 0.77, "{area:?}");
    }
}

#[test]
#[ignore = "needs the game"]
fn every_window_is_drawn() {
    let (mut session, font, resources) = start("Native", "en");
    session.open_map();
    let windows = [
        (Window::Bags(PLAYER), "Discard", "Return"),
        (Window::Party, "Company", "Done"),
        (Window::Character(PLAYER), "Proficiencies", "Done"),
        (Window::Notes(None), "Recent Messages", "Return"),
        (
            Window::Exchange {
                party: 1,
                with_leader: false,
            },
            "Company",
            "Done",
        ),
    ];
    for (window, title, close) in windows {
        session.act(Action::Look(window));
        let canvas = draw(&session, &font, &resources, Some([0.5, 0.4]), 1.6);
        fits(&canvas);
        // Figures have the proportions of the camera in the scripts.
        let wanted = match window {
            Window::Bags(_) => Some([0.18, 0.27]),
            Window::Character(_) => Some([0.27, 0.534]),
            _ => None,
        };
        if let Some(wanted) = wanted {
            let size = canvas.figures[0].size;
            let near = |at: usize| (size[at] - wanted[at]).abs() < 0.002;
            assert!(near(0) && near(1), "{window:?}: {size:?}");
        }
        let words = canvas.words.join(" ");
        assert!(words.contains(title), "{title} is not in {words:?}");
        assert!(words.contains(close), "{close} is not in {words:?}");
        session.act(Action::Press(Press::Close));
        read(&mut session);
        assert!(matches!(session.screen, Screen::Map(_)), "{window:?}");
    }
}

/// An item goes from hand to hand, and is lost only after a question.
#[test]
#[ignore = "needs the game"]
fn throws_things_away() {
    let (mut session, ..) = start("Native", "en");
    session.open_map();
    let world = &mut session.machine.host;
    let ids = &world.module.items;
    let sword = ids
        .iter()
        .position(|i| i.id == "itm_sword_medieval_a")
        .unwrap() as i64;
    let slot = warhorn_world::Slot {
        item: sword,
        modifier: 0,
        amount: 0,
    };
    let bag = &mut world.troop_mut(PLAYER).unwrap().bag;
    bag.resize(bag.len().max(1), None);
    bag[0] = Some(slot);
    session.act(Action::Look(Window::Bags(PLAYER)));
    let cell = |session: &Session, list: usize| {
        let column = desk(session).board.lists[list].as_ref().unwrap();
        match &column.content {
            Content::Cells(cells) => Action::Press(cells[0].press),
            Content::Rows(_) => panic!("no cells"),
        }
    };
    let has = |session: &Session| {
        let player = session.machine.host.troop(PLAYER).unwrap();
        player.bag.iter().flatten().any(|s| s.item == sword)
    };
    session.act(cell(&session, 1));
    assert!(desk(&session).carried().is_some());
    session.act(Action::Press(Press::Side(true)));
    assert!(desk(&session).carried().is_none() && !has(&session));
    session.act(Action::Press(Press::Close));
    assert_eq!(session.questions.len(), 1);
    session.act(Action::Answer(false));
    assert!(session.questions.is_empty());
    // It is still there and can be taken back.
    session.act(cell(&session, 0));
    session.act(cell(&session, 1));
    assert!(has(&session));
    session.act(Action::Press(Press::Close));
    assert!(matches!(session.screen, Screen::Map(_)));
}

#[test]
#[ignore = "needs the game"]
fn shows_health_and_arrows() {
    let (session, font, resources) = start("Native", "en");
    let module = &session.machine.host.module;
    let markup = Markup::new(&module.game_variables);
    let paint = |hud: &Hud| draw_hud(hud, &font, &resources, &markup, &module.interface, &[]);
    assert!(paint(&Hud::default()).pieces.is_empty());
    let canvas = paint(&Hud {
        health: Some(0.5),
        horse: Some(1.0),
        shield: Some(0.3),
        shots: Some(17),
        said: vec![("Battle won".to_owned(), [1.0; 4])],
        orders: vec![("F1 - Charge".to_owned(), true)],
        aim: Some(0.02),
        way: Some([0, 1]),
        offer: Offer {
            name: "Mercenary Horseman".to_owned(),
            action: "Talk".to_owned(),
        },
        ..Hud::default()
    });
    assert!(canvas.pieces.len() > 3);
    let words = [
        "17",
        "F1 - Charge",
        "Mercenary Horseman",
        "Talk",
        "Battle won",
    ];
    assert_eq!(canvas.words, words);
}

/// Everything in the window with the options can be pressed, unless it does
/// nothing.
#[test]
#[ignore = "needs the game"]
fn options_are_drawn() {
    let (mut session, font, resources) = start("Native", "en");
    let line = |knob: Knob, works: bool| Setting {
        name: "Something".to_owned(),
        knob,
        works,
        apart: false,
    };
    let knobs = [
        Knob::Slider(0.5, "50%".to_owned()),
        Knob::Check(true),
        Knob::Pick("High".to_owned()),
        Knob::List("1280x960".to_owned()),
    ];
    let works = knobs.iter().map(|k| line(k.clone(), true));
    let idle = knobs.iter().map(|k| line(k.clone(), false));
    let settings: Vec<Setting> = works.chain(idle).collect();
    session.open_system(Choices {
        stand: Stand::Options,
        lines: vec![("Done".to_owned(), Wish::Menu)],
        sheet: Some(Sheet {
            settings,
            ..Sheet::default()
        }),
    });
    let canvas = draw(&session, &font, &resources, None, 1.6);
    fits(&canvas);
    let words = canvas.words.join(" ");
    assert!(words.contains("Video Options") && words.contains("1280x960"));
    let turns = (canvas.areas.iter()).filter_map(|area| match area.action {
        Action::Wish(Wish::Turn(at, _)) => Some(at),
        _ => None,
    });
    // A box to check, two arrows and a list.
    assert_eq!(turns.collect::<Vec<_>>(), [1, 2, 2, 3]);
    assert_eq!(canvas.slides.len(), 1);
    session.act(Action::Wish(Wish::Turn(1, Turn::More)));
    assert_eq!(session.wish, Some(Wish::Turn(1, Turn::More)));
}

/// The check of stage 10: the player travels to a town and enters its menu,
/// leaves again and opens the camp.
#[test]
#[ignore = "needs the game"]
fn travels_to_a_town_and_enters_it() {
    let (mut session, font, resources) = start("Native", "en");
    session.open_map();
    let world = &mut session.machine.host;
    let ids = &world.module.parties;
    let find = |id: &str| ids.iter().position(|p| p.id == id).unwrap() as i64;
    let (from, to) = (find("p_town_7"), find("p_town_3"));
    world.put_near(0, from, 3.0).unwrap();
    world.order(warhorn_world::travel::Order::Party(to));
    let menu = |session: &Session| match &session.screen {
        Screen::Menu(menu) => Some(session.machine.host.module.menus[menu.index].id.clone()),
        _ => None,
    };
    for _ in 0..8 * 72 {
        session.travel();
        if !matches!(session.screen, Screen::Map(_)) {
            break;
        }
    }
    assert_eq!(menu(&session).as_deref(), Some("menu_town"));
    let canvas = draw(&session, &font, &resources, None, 1.6);
    let words = canvas.words.join(" ");
    let name = session.machine.host.party(to).unwrap().name.clone();
    assert!(words.contains(&name), "{name} is not in {words:?}");

    read(&mut session);
    let Screen::Menu(open) = &session.screen else {
        unreachable!()
    };
    let leave = open
        .options
        .iter()
        .position(|o| o.text.starts_with("Leave"));
    session.act(Action::Option(leave.expect("a way out")));
    assert_eq!((menu(&session), session.note.clone()), (None, None));
    assert!(matches!(session.screen, Screen::Map(_)));
    assert_eq!(session.machine.host.travel.encounter, None);
    read(&mut session);
    session.act(Action::Camp);
    assert_eq!(menu(&session).as_deref(), Some("menu_camp"));
}

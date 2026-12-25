//! Game menus and conversations, and what scripts ask the interface to do.
//! Nothing here draws: whoever shows a screen gets its text and its choices,
//! and says which one the player takes.

use warhorn_formats::text::{Dialog, decode};
use warhorn_script::{
    Call, Code, Entry, Kind, Machine, OK, Outcome, Position, done, expand, op, partial,
};

use crate::keys::{self, Keys, bound};
use crate::overlays::Presentation;
use crate::windows::{self, Window};
use crate::{PLAYER, Slot, World, record};

/// Menus may jump to other menus as they open, but not forever.
const JUMPS: usize = 20;
/// Lines that follow each other without the player, at most.
const AUTO_LINES: usize = 50;

/// Flags of the partner of a dialog line.
const TROOP: i64 = 0xfff;
const ANYONE: i64 = 0xfff;
const REPEAT: i64 = 0x7000;
const BY_PLAYER: i64 = 0x1_0000;
const PARTY_TEMPLATE: i64 = 0x2_0000;
const AUTO_PROCEED: i64 = 0x4_0000;

const REPEAT_FACTIONS: i64 = 0x1000;
const REPEAT_PARTIES: i64 = 0x2000;
const REPEAT_TROOPS: i64 = 0x3000;
const REPEAT_100: i64 = 0x4000;
const REPEAT_1000: i64 = 0x5000;

impl Ui {
    /// Begins a frame of input. A key that was omitted and has been let go is
    /// heeded again.
    pub fn begin_frame(&mut self) {
        let released = self.keys.begin_frame();
        self.omitted.retain(|key| !released.contains(key));
    }
}

/// What scripts asked for, until whoever shows the screens takes it.
#[derive(Debug, Clone, Default)]
pub struct Ui {
    pub presentation: Option<Presentation>,
    /// A presentation to start.
    pub start_presentation: Option<i64>,
    /// What is held and was pressed, by the numbers of scripts.
    pub keys: Keys,
    /// Where the mouse is, as overlays count: x from 0 to 1, y from 0 to
    /// 0.75 upwards. Whoever shows the game says so.
    pub mouse: [f32; 2],
    /// Keys that the game shall not heed once, by their numbers.
    pub omitted: Vec<i64>,
    /// The menu of orders has to close.
    pub close_order_menu: bool,
    /// The group that a script has chosen for the orders of the player: 9 is
    /// everyone.
    pub order_listener: Option<i64>,
    /// A presentation that the player has to answer, but that a scene shows
    /// without stopping: the one that shows the orders.
    pub over_scene: Option<i64>,
    /// Leave the menu for the map.
    pub leave: bool,
    pub quit: bool,
    /// A window of the engine to open.
    pub window: Option<Window>,
    /// A screen of the game that does not exist here yet.
    pub missing: Option<&'static str>,
    /// Boxes that wait to be read: the title and the text.
    pub boxes: Vec<(String, String)>,
    /// A line that stays over the scene until it is taken away.
    pub hint: Option<String>,
    /// What the player has taken out of the bags to leave it behind.
    pub dump: Vec<Slot>,
    /// What can be done to a party on the map, while scripts answer that: the
    /// text and the number of the action.
    pub offers: Vec<(String, i64)>,
    /// The menu that was opened last. The player returns to it after a talk.
    pub menu: Option<usize>,
    /// The mesh resource behind the menu.
    pub background: Option<i64>,
    /// The option whose conditions run is shown but cannot be taken.
    disabled: bool,
    /// A troop to talk to.
    pub start_talk: Option<i64>,
    pub partner: Option<i64>,
    /// The agent of the scene that is spoken to.
    pub partner_agent: Option<i64>,
    /// Whether a conversation is going on.
    pub talking: bool,
    pub partner_template: Option<i64>,
    repeat: i64,
}

/// Something the player can take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The option of the menu, or the line of the dialog.
    pub index: usize,
    pub text: String,
    pub enabled: bool,
    /// What the repeated line is about.
    pub repeat: i64,
}

#[derive(Debug, Clone)]
pub struct Menu {
    pub index: usize,
    pub text: String,
    /// The mesh behind the menu, if it asks for one.
    pub background: Option<String>,
    pub options: Vec<Choice>,
}

/// Where the player goes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Menu(usize),
    Presentation(i64),
    /// A conversation with a troop.
    Talk(i64),
    /// The screen closes; scripts may have asked for a mission.
    Map,
    Mission,
    Window(Window),
    Quit,
    /// A screen of the engine that is not made yet.
    Missing(&'static str),
    Stay,
}

fn run(
    machine: &mut Machine<World>,
    operations: &warhorn_formats::text::Block,
    name: &str,
) -> bool {
    machine.run(&Code::new(operations), name, &[])
}

fn mesh_name(world: &World, resource: i64) -> Option<String> {
    let found = usize::try_from(resource).ok()?;
    Some(world.module.mesh_resources.get(found)?.mesh.clone())
}

/// What the last scripts asked for.
pub fn next(machine: &mut Machine<World>) -> Next {
    let world = &mut machine.host;
    let ui = &mut world.ui;
    if std::mem::take(&mut ui.quit) {
        return Next::Quit;
    }
    if let Some(id) = ui.start_presentation.take() {
        return Next::Presentation(id);
    }
    if let Some(troop) = ui.start_talk.take() {
        return Next::Talk(troop);
    }
    if let Some(window) = ui.window.take() {
        return Next::Window(window);
    }
    if let Some(screen) = ui.missing.take() {
        return Next::Missing(screen);
    }
    if std::mem::take(&mut world.realm.mission.requested) {
        return Next::Mission;
    }
    let menu = world.realm.menu.take();
    if std::mem::take(&mut world.ui.leave) {
        // A menu asked for before leaving is shown when the player returns.
        world.realm.menu = menu;
        world.ui.menu = None;
        crate::travel::part(world);
        return Next::Map;
    }
    match menu.and_then(|m| usize::try_from(m).ok()) {
        Some(menu) => Next::Menu(menu),
        None => Next::Stay,
    }
}

/// What scripts have asked for while a scene is open. [`Next::Map`] means that
/// the scene ends; the menu behind it opens again. A menu that scripts have
/// asked for waits until then.
pub fn next_in_scene(machine: &mut Machine<World>) -> Next {
    let world = &mut machine.host;
    let ends = std::mem::take(&mut world.ui.leave);
    let menu = world.realm.menu.take();
    let next = next(machine);
    machine.host.realm.menu = menu;
    match next {
        Next::Stay if ends => Next::Map,
        other => other,
    }
}

/// Opens a menu: runs what it does on entry and asks every option whether it is
/// there. A menu that jumps or leaves on entry gives that instead.
pub fn open(machine: &mut Machine<World>, mut index: usize) -> Result<Menu, Next> {
    let module = machine.host.module.clone();
    windows::refresh(machine);
    for _ in 0..JUMPS {
        let Some(menu) = module.menus.get(index) else {
            return Err(Next::Stay);
        };
        machine.host.ui.menu = Some(index);
        machine.host.ui.background = None;
        run(machine, &menu.on_enter, &menu.id);
        match next(machine) {
            Next::Stay => {}
            Next::Menu(other) => {
                index = other;
                continue;
            }
            other => return Err(other),
        }
        let text = machine.host.text(&machine.state, &menu.text);
        let mut options = Vec::new();
        for (at, option) in menu.options.iter().enumerate() {
            machine.host.ui.disabled = false;
            let passes = run(machine, &option.conditions, &option.id);
            let disabled = std::mem::take(&mut machine.host.ui.disabled);
            if passes {
                options.push(Choice {
                    index: at,
                    text: machine.host.text(&machine.state, &option.text),
                    enabled: !disabled,
                    repeat: 0,
                });
            }
        }
        let background = (machine.host.ui.background)
            .and_then(|b| mesh_name(&machine.host, b))
            .or_else(|| (menu.mesh != "none").then(|| menu.mesh.clone()));
        return Ok(Menu {
            index,
            text,
            background,
            options,
        });
    }
    Err(Next::Stay)
}

/// Takes an option of a menu.
pub fn choose(machine: &mut Machine<World>, menu: usize, option: usize) -> Next {
    let module = machine.host.module.clone();
    let Some(option) = module.menus.get(menu).and_then(|m| m.options.get(option)) else {
        return Next::Stay;
    };
    run(machine, &option.consequences, &option.id);
    next(machine)
}

/// One moment of a conversation.
#[derive(Debug, Clone)]
pub struct Talk {
    /// Who is spoken to.
    pub partner: i64,
    /// What they say.
    pub text: String,
    /// The line of the module that they say.
    pub line: Option<usize>,
    pub replies: Vec<Choice>,
    /// Where the conversation goes if the player has no reply to pick.
    state: i64,
}

impl Talk {
    pub fn is_over(&self) -> bool {
        self.line.is_none() && self.replies.is_empty()
    }
}

fn state_named(world: &World, name: &str) -> Option<i64> {
    let states = &world.module.dialog_states;
    states.iter().position(|s| s == name).map(|i| i as i64)
}

/// Whether a line is one for this partner.
fn fits(world: &World, line: &Dialog) -> bool {
    let who = line.partner & TROOP;
    if line.partner & PARTY_TEMPLATE != 0 {
        return world.ui.partner_template == Some(who);
    }
    who == ANYONE || world.ui.partner == Some(who)
}

/// Starts a conversation with a troop.
pub fn talk(machine: &mut Machine<World>, troop: i64) -> Talk {
    windows::refresh(machine);
    machine.host.ui.partner = Some(troop);
    machine.host.ui.talking = true;
    // Lines for a party template are for the party that the player has met.
    let met = machine.host.travel.encounter;
    let met = met.and_then(|e| machine.host.party(e.party).ok());
    machine.host.ui.partner_template = met.map(|p| p.template);
    // "start" is the first state.
    let talk = speak(machine, troop, 0);
    machine.host.ui.talking = !talk.is_over();
    talk
}

/// Starts a conversation in the state that the module has for members of the
/// party or for prisoners.
pub fn talk_to_own(machine: &mut Machine<World>, troop: i64, captive: bool) -> Option<Talk> {
    let name = if captive {
        "prisoner_chat"
    } else {
        "member_chat"
    };
    let state = state_named(&machine.host, name)?;
    let ui = &mut machine.host.ui;
    (ui.partner, ui.partner_template) = (Some(troop), None);
    let talk = speak(machine, troop, state);
    machine.host.ui.talking = !talk.is_over();
    Some(talk)
}

/// Starts a conversation at a line of the module, whatever its conditions.
pub fn talk_from(machine: &mut Machine<World>, line: usize) -> Option<Talk> {
    let module = machine.host.module.clone();
    let found = module.dialogs.get(line)?;
    let who = found.partner & TROOP;
    // Anyone: the first troop that is not the player.
    let partner = if who == ANYONE { 1 } else { who };
    machine.host.ui.partner = Some(partner);
    machine.host.ui.partner_template = (found.partner & PARTY_TEMPLATE != 0).then_some(who);
    run(machine, &found.conditions, &found.id);
    Some(said(machine, partner, line))
}

/// The line of the other side for a state, and the replies to it.
fn speak(machine: &mut Machine<World>, partner: i64, state: i64) -> Talk {
    let module = machine.host.module.clone();
    for (index, line) in module.dialogs.iter().enumerate() {
        if line.input_state == state
            && line.partner & BY_PLAYER == 0
            && fits(&machine.host, line)
            && run(machine, &line.conditions, &line.id)
        {
            return said(machine, partner, index);
        }
    }
    Talk {
        partner,
        text: String::new(),
        line: None,
        replies: replies(machine, state),
        state,
    }
}

/// What follows from a line of the other side.
fn said(machine: &mut Machine<World>, partner: i64, index: usize) -> Talk {
    let module = machine.host.module.clone();
    let mut index = index;
    let close = state_named(&machine.host, "close_window");
    for _ in 0..AUTO_LINES {
        let line = &module.dialogs[index];
        let text = machine.host.text(&machine.state, &line.text);
        run(machine, &line.consequences, &line.id);
        let state = line.output_state;
        if line.partner & AUTO_PROCEED != 0 {
            let next = speak(machine, partner, state);
            match next.line {
                Some(line) => {
                    index = line;
                    continue;
                }
                None => return next,
            }
        }
        let replies = if Some(state) == close {
            Vec::new()
        } else {
            replies(machine, state)
        };
        return Talk {
            partner,
            text,
            line: Some(index),
            replies,
            state,
        };
    }
    Talk {
        partner,
        text: String::new(),
        line: None,
        replies: Vec::new(),
        state: 0,
    }
}

/// What a repeated line goes through.
fn repeats(world: &World, flags: i64) -> Vec<i64> {
    let count = |n: usize| (0..n as i64).collect();
    match flags & REPEAT {
        REPEAT_FACTIONS => count(world.module.factions.len()),
        REPEAT_PARTIES => (0..world.parties.len() as i64)
            .filter(|&p| world.party(p).is_ok())
            .collect(),
        REPEAT_TROOPS => count(world.troops.len()),
        REPEAT_100 => (0..100).collect(),
        REPEAT_1000 => (0..1000).collect(),
        _ => vec![0],
    }
}

fn replies(machine: &mut Machine<World>, state: i64) -> Vec<Choice> {
    let module = machine.host.module.clone();
    let mut out = Vec::new();
    for (index, line) in module.dialogs.iter().enumerate() {
        if line.input_state != state || line.partner & BY_PLAYER == 0 || !fits(&machine.host, line)
        {
            continue;
        }
        for repeat in repeats(&machine.host, line.partner) {
            machine.host.ui.repeat = repeat;
            if run(machine, &line.conditions, &line.id) {
                out.push(Choice {
                    index,
                    text: machine.host.text(&machine.state, &line.text),
                    enabled: true,
                    repeat,
                });
            }
        }
    }
    out
}

/// Takes a reply.
pub fn answer(machine: &mut Machine<World>, talk: &Talk, reply: usize) -> Talk {
    let module = machine.host.module.clone();
    let Some(choice) = talk.replies.get(reply) else {
        return talk.clone();
    };
    let line = &module.dialogs[choice.index];
    machine.host.ui.repeat = choice.repeat;
    // Conditions fill in what the consequences use.
    run(machine, &line.conditions, &line.id);
    run(machine, &line.consequences, &line.id);
    if Some(line.output_state) == state_named(&machine.host, "close_window") {
        machine.host.ui.talking = false;
        return ended(talk.partner);
    }
    let talk = speak(machine, talk.partner, line.output_state);
    machine.host.ui.talking = !talk.is_over();
    talk
}

/// Goes on when there is nothing to reply.
pub fn proceed(machine: &mut Machine<World>, talk: &Talk) -> Talk {
    if Some(talk.state) == state_named(&machine.host, "close_window") || talk.line.is_none() {
        machine.host.ui.talking = false;
        return ended(talk.partner);
    }
    let talk = speak(machine, talk.partner, talk.state);
    machine.host.ui.talking = !talk.is_over();
    talk
}

fn ended(partner: i64) -> Talk {
    Talk {
        partner,
        text: String::new(),
        line: None,
        replies: Vec::new(),
        state: 0,
    }
}

impl World {
    /// Module text as the player sees it.
    pub fn text(&self, state: &warhorn_script::State, text: &str) -> String {
        expand(&decode(text), state, self)
    }
}

fn leave_for(w: &mut World, screen: &'static str) -> Outcome {
    w.ui.missing = Some(screen);
    OK
}

fn window(w: &mut World, window: Window) -> Outcome {
    w.ui.window = Some(window);
    OK
}

/// The troop or party that an operation is about, or the one that the player
/// talks to or has met.
fn partner(w: &World, c: &Call, at: usize) -> Result<i64, warhorn_script::Fault> {
    c.int_or(at, w.ui.partner.unwrap_or(PLAYER))
}

fn met(w: &World, c: &Call, at: usize) -> Result<i64, warhorn_script::Fault> {
    c.int_or(at, w.travel.encounter.map_or(crate::NOBODY, |e| e.party))
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        // Pictures of characters in menus are not rendered yet.
        op::set_game_menu_tableau_mesh => partial(|_, _| OK),
        op::set_background_mesh => done(|w, c| {
            w.ui.background = Some(c.int(0)?);
            OK
        }),
        op::disable_menu_option => done(|w, _| {
            w.ui.disabled = true;
            OK
        }),
        op::start_presentation => done(|w, c| {
            let id = c.int(0)?;
            record(&w.module.presentations, id, "presentation")?;
            w.ui.start_presentation = Some(id);
            // What comes up with the key for the orders while a battle runs is
            // seen over it, as the original shows it. An estimate.
            let asks = bound(keys::VIEW_ORDERS)
                .iter()
                .any(|&k| w.ui.keys.is_clicked(k));
            // One that runs over the scene stays there when its own triggers
            // start it anew.
            let again = (w.ui.presentation.as_ref()).is_some_and(|p| p.id == id && p.over_scene);
            w.ui.over_scene = (again || asks && !w.stage.agents.is_empty()).then_some(id);
            OK
        }),
        op::change_screen_return | op::change_screen_map => done(|w, _| {
            w.ui.leave = true;
            OK
        }),
        op::change_screen_quit => done(|w, _| {
            w.ui.quit = true;
            OK
        }),
        op::change_screen_trade => done(|w, c| {
            let merchant = partner(w, c, 0)?;
            window(w, Window::Trade(merchant))
        }),
        op::change_screen_loot => done(|w, c| {
            let owner = c.int(0)?;
            window(w, Window::Loot(owner))
        }),
        op::change_screen_equip_other => done(|w, c| {
            let owner = partner(w, c, 0)?;
            window(w, Window::Bags(owner))
        }),
        op::change_screen_view_character => done(|w, c| {
            let who = partner(w, c, 0)?;
            window(w, Window::Character(who))
        }),
        op::change_screen_exchange_members => done(|w, c| {
            let (with_leader, party) = (c.int_or(0, 0)? != 0, met(w, c, 1)?);
            window(w, Window::Exchange { party, with_leader })
        }),
        op::change_screen_exchange_with_party => done(|w, c| {
            let party = c.int(0)?;
            let with_leader = true;
            window(w, Window::Exchange { party, with_leader })
        }),
        op::change_screen_give_members => done(|w, c| {
            let party = met(w, c, 0)?;
            window(w, Window::Give(party))
        }),
        op::change_screen_trade_prisoners => done(|w, _| window(w, Window::Captives)),
        op::change_screen_notes => done(|w, c| {
            let kind = match c.int(0)? {
                1 => Kind::Troop,
                2 => Kind::Faction,
                3 => Kind::Party,
                _ => Kind::Quest,
            };
            let page = Some((kind, c.int(1)?));
            window(w, Window::Notes(page))
        }),
        op::change_screen_buy_mercenaries => partial(|w, _| leave_for(w, "mercenaries")),
        op::change_screen_controls | op::change_screen_options => {
            partial(|w, _| leave_for(w, "options"))
        }
        op::context_menu_add_item => done(|w, c| {
            let offer = (c.text(w, 0)?, c.int(1)?);
            w.ui.offers.push(offer);
            OK
        }),
        op::tutorial_box => partial(|w, c| {
            let text = c.text(w, 0)?;
            let title = if c.has(1) {
                c.text(w, 1)?
            } else {
                String::new()
            };
            w.ui.boxes.push((title, text));
            OK
        }),
        // The time after which it closes is not kept.
        op::tutorial_message => partial(|w, c| {
            let ends = matches!(c.int(0), Ok(-1));
            w.ui.hint = if ends { None } else { Some(c.text(w, 0)?) };
            OK
        }),
        op::tutorial_message_set_position
        | op::tutorial_message_set_size
        | op::tutorial_message_set_center_justify
        | op::tutorial_message_set_background => partial(|_, _| OK),
        // The menu that comes after the conversation offers the fight.
        op::encounter_attack => done(|_, _| OK),
        op::start_mission_conversation => done(|w, c| {
            w.ui.start_talk = Some(c.int(0)?);
            OK
        }),
        op::store_conversation_agent => done(|w, c| {
            c.set(0, w.ui.partner_agent.unwrap_or(crate::NOBODY))?;
            OK
        }),
        op::set_conversation_speaker_troop => partial(|w, c| {
            w.ui.partner = Some(c.int(0)?);
            OK
        }),
        op::start_map_conversation | op::change_screen_map_conversation => done(|w, c| {
            w.ui.start_talk = Some(c.int(0)?);
            OK
        }),
        op::conversation_screen_is_active => done(|w, _| Ok(w.ui.talking)),
        op::store_conversation_troop => done(|w, c| {
            let partner = w.ui.partner.unwrap_or(PLAYER);
            c.set(0, partner)?;
            OK
        }),
        op::store_repeat_object => done(|w, c| {
            c.set(0, w.ui.repeat)?;
            OK
        }),
        op::key_is_down => done(|w, c| {
            let key = c.int(0)?;
            w.ui.keys.ask(key);
            Ok(w.ui.keys.is_down(key))
        }),
        op::key_clicked => done(|w, c| {
            let key = c.int(0)?;
            w.ui.keys.ask(key);
            Ok(w.ui.keys.is_clicked(key))
        }),
        // The numbers of some game keys are estimates.
        op::game_key_is_down => partial(|w, c| {
            let key = c.int(0)?;
            w.ui.keys.ask_game(key);
            Ok(bound(key).iter().any(|&k| w.ui.keys.is_down(k)))
        }),
        op::game_key_clicked => partial(|w, c| {
            let key = c.int(0)?;
            w.ui.keys.ask_game(key);
            Ok(bound(key).iter().any(|&k| w.ui.keys.is_clicked(k)))
        }),
        op::mouse_get_position => done(|w, c| {
            let [x, y] = w.ui.mouse;
            let place = Position {
                origin: [x, y, 0.0],
                ..Position::default()
            };
            c.set_position(0, place)?;
            OK
        }),
        // The modules omit 2 and 3, the keys 1 and 2, and 238 and 239, the
        // wheel: until it is let go the next time. Presentations say it in
        // every frame.
        op::omit_key_once => partial(|w, c| {
            let key = c.int(0)?;
            if w.ui.omitted.len() < MOST_OMITTED && !w.ui.omitted.contains(&key) {
                w.ui.omitted.push(key);
            }
            OK
        }),
        op::clear_omitted_keys => done(|w, _| {
            w.ui.omitted.clear();
            OK
        }),
        // The first of the keys of it.
        op::game_key_get_mapped_key_name => partial(|_, c| {
            let name = bound(c.int(1)?).first().map_or("?", |&k| keys::name(k));
            c.set_text(0, name.to_owned())?;
            OK
        }),
        op::close_order_menu => done(|w, _| {
            w.ui.close_order_menu = true;
            OK
        }),
        _ => return None,
    })
}

/// More than this many keys are never omitted at once.
const MOST_OMITTED: usize = 32;

//! `play`: the game itself. The campaign map, the menus and the windows are
//! one session; the scenes and the battles that they lead to open over the
//! map, and what happens in them goes back into the campaign.

use std::error::Error;
use std::path::PathBuf;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_data::Module;
use warhorn_mission::battle::Saddle;
use warhorn_mission::fight::{Fight, FightPlugin};
use warhorn_mission::mission::Muster;
use warhorn_mission::nav::Paths;
use warhorn_mission::props::{self, Campaign};
use warhorn_mission::sky::TimeOfDay;
use warhorn_mission::walker::{Limits, Solid, Walker};
use warhorn_mission::{Catalog, EYES, Passage, SceneEntity};
use warhorn_render::rig::Animator;
use warhorn_ui::{Action, Choices, Offer, PAGES, Session, Stand, Style, TAKEN, WindowUi, Wish};
use warhorn_vfs::GameDir;
use warhorn_world::windows::Window as Panel;
use warhorn_world::{PLAYER, World, campaign, doors};

use crate::battle::{
    ControlPlugin, Controls, Message, Offered, SceneCamera, enact, saddle_for, view, words,
};
use crate::din::Ground;
use crate::keys::{self, Listening};
use crate::map::{DISTANCE, Journey, MapCamera, MapPlugin};
use crate::portrait::{SeenInScene, TALK_FAR, TALK_HEIGHT, TALK_VIEW, put_into, talk_frame};
use crate::saves::{AUTOSAVE, Saves};
use crate::settings::{Computer, Id, Machinery, SCRIPTED, Settings};
use crate::stage::Stage;
use crate::ui;

/// How far away people and things can be reached, in meters.
const REACH: f32 = 2.6;
/// The same for doors: along the ground, and up or down. In the towns of Native
/// those who come through a door stand up to 3.4 m away from it.
const DOOR: [f32; 2] = [3.5, 3.0];
/// How far away the name of a door can be read, and the cosine of the angle
/// around it to look at.
const SIGHT: f32 = 30.0;
const SIGHT_ANGLE: f32 = 0.985;
/// The same for the names of people. In a picture of the original it shows over
/// about 6 m; how far it goes is an estimate.
const PEOPLE_SIGHT: f32 = 10.0;
/// Meters that something right before the player may be farther away than
/// something at the side.
const ASIDE: f32 = 4.0;
/// The first menu of a new game.
const FIRST_MENU: &str = "start_game_0";
/// The menu that the tutorial of a module begins with, by its name.
const TUTORIAL: &str = "menu_tutorial";

#[derive(clap::Args, Debug, Clone)]
pub struct Options {
    /// The module, instead of --module
    module: Option<String>,
    /// The language of the text, such as ru
    #[arg(long, default_value = "en")]
    language: String,
    /// Begin a new game at once
    #[arg(long)]
    new: bool,
    /// Load this saved game at once; 0 is the autosave
    #[arg(long, value_name = "NUMBER", conflicts_with = "new")]
    load: Option<usize>,
    /// Keep the saved games in this folder
    #[arg(long, value_name = "PATH")]
    saves: Option<PathBuf>,
    /// How many fight at the same time, whatever the options say
    #[arg(long)]
    size: Option<usize>,
    #[arg(long)]
    seed: Option<u64>,
    #[command(flatten)]
    journey: Journey,
    /// Open this window
    #[arg(long)]
    window: Option<Shows>,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum Shows {
    Inventory,
    Party,
    Character,
    Notes,
}

impl Options {
    pub fn module<'a>(&'a self, usual: &'a str) -> &'a str {
        self.module.as_deref().unwrap_or(usual)
    }

    /// What the player has chosen in the options.
    pub fn settings(&self, game: &GameDir) -> Result<Settings, Box<dyn Error>> {
        Settings::open(game, self.saves.as_deref())
    }
}

/// The game between the screens and the scenes.
#[derive(Resource)]
pub struct Play {
    saves: Saves,
    /// How many fight at once, if the command line says so.
    size: Option<usize>,
    /// The page of the options, and its first line.
    page: [usize; 2],
    seed: u64,
    /// The scene has the campaign; otherwise the session has it.
    lent: bool,
    /// How many scenes have been opened.
    scenes: u64,
    passages: Vec<Passage>,
    /// The day of the last autosave.
    day: i64,
    /// Whether a game was begun or loaded.
    begun: bool,
    /// Where the player saved it last.
    slot: Option<usize>,
}

pub struct Prepared {
    pub style: Style,
    pub window: WindowUi,
    pub play: Play,
    pub campaign: Campaign,
    pub catalog: Catalog,
}

/// A new campaign at its first menu.
fn begin(session: &mut Session, seed: u64) {
    begin_at(session, seed, FIRST_MENU);
}

/// A new campaign that opens a menu of the module.
fn begin_at(session: &mut Session, seed: u64, menu: &str) {
    let module = session.machine.host.module.clone();
    let mut machine = campaign(module, seed);
    if let Some(script) = machine.program.script("game_start") {
        machine.call(script, &[]);
    }
    session.resume(machine);
    if let Err(error) = session.open_menu(menu) {
        // A module without character creation begins on the map.
        println!("{error}");
    }
}

pub fn prepare(
    game: &GameDir,
    usual_module: &str,
    options: &Options,
) -> Result<Prepared, Box<dyn Error>> {
    let name = options.module(usual_module);
    let seed = options.seed.unwrap_or_else(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.map_or(1, |d| d.as_nanos() as u64)
    });
    let mut window = ui::begin(game, name, &options.language, seed)?;
    let module = window.session.machine.host.module.clone();
    let saves = Saves::open(game, &module.name, options.saves.as_deref())?;
    let session = &mut window.session;
    session.plays = true;
    if let Some(slot) = options.load {
        let machine = saves.read(slot, &session.machine)?;
        session.resume(machine);
    } else if options.new {
        begin(session, seed);
    } else {
        session.open_system(choices(&saves, &module, Mode::Start));
    }
    options.journey.make(session)?;
    if let Some(window) = options.window {
        session.act(Action::Look(match window {
            Shows::Inventory => Panel::Bags(PLAYER),
            Shows::Party => Panel::Party,
            Shows::Character => Panel::Character(PLAYER),
            Shows::Notes => Panel::Notes(None),
        }));
    }
    let catalog = Catalog::new(module.clone(), warhorn_data::noise(game)?);
    let campaign = Campaign(campaign(module.clone(), 0));
    let play = Play {
        saves,
        size: options.size.map(|size| size.max(2)),
        page: [0; 2],
        seed,
        lent: false,
        scenes: 0,
        passages: Vec::new(),
        day: 0,
        begun: options.new || options.load.is_some(),
        slot: options.load.filter(|slot| *slot != AUTOSAVE),
    };
    let style = ui::style(game, &module)?;
    Ok(Prepared {
        style,
        window,
        play,
        campaign,
        catalog,
    })
}

/// Where the menu of the game opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Start,
    Map,
    /// In a scene or over another screen, where a game cannot be saved.
    Elsewhere,
}

/// The buttons of the start menu, by the keys of `module.ini`.
fn start_lines(module: &Module, has_games: bool) -> Vec<(&'static str, Wish, bool)> {
    let plays = module.ini.flag("has_single_player").unwrap_or(true);
    let teaches = module.ini.flag("has_tutorial").unwrap_or(false)
        && module.menus.iter().any(|m| m.id == TUTORIAL);
    vec![
        ("New", Wish::New, plays),
        ("Load", Wish::Loads, plays && has_games),
        ("Tutorial", Wish::Tutorial, teaches),
        ("Options", Wish::Options, true),
        ("Quit", Wish::Quit, true),
    ]
}

fn choices(saves: &Saves, module: &Module, mode: Mode) -> Choices {
    let has_games = !saves.lines(false, "").is_empty();
    let on_map = mode == Mode::Map;
    let (stand, lines) = if mode == Mode::Start {
        (Stand::Main, start_lines(module, has_games))
    } else {
        let lines = vec![
            ("Continue", Wish::Continue, true),
            ("Options", Wish::Options, true),
            ("Save and quit", Wish::SaveAndQuit, on_map),
            ("Save", Wish::SaveAgain, on_map),
            ("Save as", Wish::Saves, on_map),
            ("Quit", Wish::Quit, true),
        ];
        (Stand::Escape, lines)
    };
    let lines = lines.into_iter().filter(|(.., can)| *can);
    Choices {
        stand,
        lines: lines.map(|(t, wish, _)| (t.to_owned(), wish)).collect(),
        sheet: None,
    }
}

/// The saved games, to write one or to load one.
fn slots(saves: &Saves, session: &Session, writes: bool) -> Choices {
    let mut lines = saves.lines(writes, &session.say("ui_empty_slot", "Empty Slot"));
    lines.push(("Cancel".to_owned(), Wish::Menu));
    Choices {
        stand: Stand::Slots,
        lines,
        sheet: None,
    }
}

/// The window with the options.
fn sheet(
    [page, top]: [usize; 2],
    settings: &Settings,
    session: &Session,
    machinery: &Machinery,
) -> Choices {
    let mut lines = vec![("Done".to_owned(), Wish::Menu)];
    let pages = PAGES.iter().enumerate();
    lines.extend(pages.map(|(at, page)| (page.1.to_owned(), Wish::Page(at))));
    let module = &session.machine.host.module;
    Choices {
        stand: Stand::Options,
        lines,
        sheet: Some(settings.sheet(module, page, top, machinery)),
    }
}

/// Tells the scripts what the player has chosen, and the player what the
/// scripts have.
fn exchange(
    mut settings: ResMut<Settings>,
    mut ui: ResMut<WindowUi>,
    mut campaign: ResMut<Campaign>,
) {
    let session = &mut ui.bypass_change_detection().session;
    let campaign = &mut campaign.bypass_change_detection().0;
    for options in [
        &mut session.machine.host.options,
        &mut campaign.host.options,
    ] {
        if std::mem::take(&mut options.changed) {
            for (id, value) in SCRIPTED.into_iter().zip(options.values) {
                settings.set(id, value);
            }
        }
        options.values = settings.for_scripts();
    }
}

pub struct PlayPlugin {
    pub free_mouse: bool,
}

impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        debug_assert!(!app.is_plugin_added::<FightPlugin>());
        app.insert_resource(Controls {
            active: false,
            follows_mouse: true,
            free_mouse: self.free_mouse,
        })
        .add_plugins((MapPlugin { distance: DISTANCE }, ControlPlugin))
        .add_systems(PreUpdate, interact.after(Listening))
        .add_systems(Update, face.after(view))
        .add_systems(
            PostUpdate,
            (
                follow,
                wishes,
                exchange,
                change_scene,
                lend,
                cameras,
                autosave,
            )
                .chain(),
        );
    }
}

impl Play {
    /// Whether the campaign is in the scene, and not in the session.
    pub fn is_lent(&self) -> bool {
        self.lent
    }

    pub fn has_begun(&self) -> bool {
        self.begun
    }

    /// What is saved, for people.
    pub fn saved(&self) -> Vec<String> {
        let lines = self.saves.lines(false, "").into_iter();
        lines.map(|(text, _)| text.replace(TAKEN, ", ")).collect()
    }

    /// Leaves the game for the main menu.
    fn close(&mut self, session: &mut Session) {
        (self.begun, self.slot) = (false, None);
        session.shut();
        session.quits_to_menu = false;
        let module = session.machine.host.module.clone();
        session.open_system(choices(&self.saves, &module, Mode::Start));
    }

    /// Gives the campaign back to the session.
    fn take_back(&mut self, ui: &mut WindowUi, campaign: &mut Campaign) {
        if std::mem::take(&mut self.lent) {
            std::mem::swap(&mut ui.session.machine, &mut campaign.0);
        }
    }

    fn give(&mut self, ui: &mut WindowUi, campaign: &mut Campaign) {
        if !std::mem::replace(&mut self.lent, true) {
            std::mem::swap(&mut ui.session.machine, &mut campaign.0);
        }
    }
}

type SceneEye<'w, 's> = Single<
    'w,
    's,
    (
        &'static mut Camera,
        &'static mut Transform,
        &'static mut Projection,
    ),
    (With<SceneCamera>, Without<Walker>),
>;

/// During a conversation in a scene, its camera looks at the one who is spoken
/// to, through the frame in the window.
#[allow(clippy::too_many_arguments)]
fn face(
    ui: Res<WindowUi>,
    fight: Option<Res<Fight>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut seen: ResMut<SeenInScene>,
    camera: Option<SceneEye>,
    mut bodies: Query<(&Transform, &mut Visibility), With<Walker>>,
    animators: Query<&Animator>,
    joints_at: Query<&GlobalTransform>,
) {
    let mut found = None;
    if let (warhorn_ui::Screen::Talk(talk), Some(fight), true) =
        (&ui.session.screen, &fight, ui.session.in_scene)
    {
        let fighters = &fight.battle.fighters;
        let from = fight.player.map_or(Vec3::ZERO, |p| fighters[p].feet);
        let partner = (0..fighters.len())
            .filter(|&i| Some(i) != fight.player && !fighters[i].is_horse())
            .filter(|&i| fighters[i].troop == talk.partner && fighters[i].is_up())
            .min_by(|&a, &b| {
                let far = |i: usize| fighters[i].feet.distance(from);
                far(a).total_cmp(&far(b))
            });
        found = partner.and_then(|p| Some((fight.body(p)?, fight.figure(p)?)));
    }
    let Some(camera) = camera else {
        seen.set_if_neq(SeenInScene(false));
        return;
    };
    let (mut camera, mut eye, mut projection) = camera.into_inner();
    let place = found.and_then(|(body, figure)| Some((figure, *bodies.get(body).ok()?.0)));
    seen.set_if_neq(SeenInScene(place.is_some()));
    let view = if place.is_some() {
        TALK_VIEW
    } else {
        PerspectiveProjection::default().fov
    };
    if let Projection::Perspective(lens) = projection.bypass_change_detection()
        && lens.fov != view
    {
        lens.fov = view;
        projection.set_changed();
    }
    let Some((figure, place)) = place else {
        put_into(&mut camera, None);
        return;
    };
    put_into(&mut camera, Some(talk_frame(&ui, &window)));
    // Those who sit are lower. The joint of the head is under it.
    const HEAD: f32 = 1.6;
    let joints = animators
        .get(figure)
        .ok()
        .into_iter()
        .flat_map(|a| &a.joints);
    let heights = joints.filter_map(|j| Some(joints_at.get(*j).ok()?.translation().y));
    let lower = heights.max_by(f32::total_cmp).map_or(0.0, |top| {
        (top - place.translation.y - HEAD).clamp(-0.8, 0.0)
    });
    let middle = place.translation + Vec3::Y * (TALK_HEIGHT + lower);
    let ahead = place.rotation * Vec3::new(0.05, 0.0, -1.0).normalize();
    *eye = Transform::from_translation(middle + ahead * TALK_FAR).looking_at(middle, Vec3::Y);
    if let Some(me) = fight.and_then(|f| f.body(f.player?))
        && let Ok((_, mut visibility)) = bodies.get_mut(me)
    {
        visibility.set_if_neq(Visibility::Hidden);
    }
}

/// Whether scripts in a scene want something that the session has to do.
fn asks(world: &World) -> bool {
    let ui = &world.ui;
    ui.window.is_some()
        || ui.start_talk.is_some()
        || (ui.start_presentation)
            .is_some_and(|id| !warhorn_world::overlays::runs_over_the_scene(world, id))
        || ui.missing.is_some()
        || !ui.boxes.is_empty()
        || ui.leave
        || ui.quit
        || world.realm.mission.requested
        || world.stage.field.question.is_some()
}

/// Goes on with what the scripts of the scene have asked for.
fn follow(
    mut play: ResMut<Play>,
    mut ui: ResMut<WindowUi>,
    mut campaign: ResMut<Campaign>,
    fight: Option<Res<Fight>>,
) {
    if !play.lent {
        return;
    }
    let is_over = fight.is_some_and(|f| f.mission.outcome.is_some());
    if is_over || asks(&campaign.0.host) {
        play.take_back(&mut ui, &mut campaign);
        if is_over {
            // What was asked for last is done after the scene.
            ui.session.collect();
            ui.session.scene_ends = true;
        } else {
            ui.session.follow_scene();
        }
    }
}

/// Does what the player chose in the menu of the game.
fn wishes(
    mut play: ResMut<Play>,
    mut ui: ResMut<WindowUi>,
    mut campaign: ResMut<Campaign>,
    mut settings: ResMut<Settings>,
    computer: Computer,
    mut clearing: Clearing,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(wish) = ui.bypass_change_detection().session.wish.take() else {
        return;
    };
    play.take_back(&mut ui, &mut campaign);
    let play = &mut *play;
    let mode = if !play.begun {
        Mode::Start
    } else if matches!(ui.session.base(), warhorn_ui::Screen::Map(_)) {
        Mode::Map
    } else {
        Mode::Elsewhere
    };
    // Without a place that the player has chosen, one has to be chosen.
    let wish = match (wish, play.slot) {
        (Wish::SaveAgain | Wish::SaveAndQuit, None) => Wish::Saves,
        (Wish::SaveAgain, Some(slot)) => Wish::Save(slot),
        (other, _) => other,
    };
    match wish {
        Wish::Menu => {
            let module = ui.session.machine.host.module.clone();
            ui.session.open_system(choices(&play.saves, &module, mode));
        }
        Wish::Saves | Wish::Loads => {
            let writes = wish == Wish::Saves;
            let slots = slots(&play.saves, &ui.session, writes);
            ui.session.open_system(slots);
        }
        Wish::Options | Wish::Page(_) | Wish::Top(_) | Wish::Turn(..) => {
            let mut machinery = computer.describe();
            match wish {
                Wish::Page(page) => play.page = [page, 0],
                Wish::Top(top) => play.page[1] = top,
                Wish::Turn(at, turn) => {
                    let before = [Id::BattleSize, Id::Resolution].map(|id| settings.get(id));
                    settings.turn(play.page[0], at, turn, &machinery);
                    if settings.get(Id::BattleSize) != before[0] {
                        play.size = None;
                    }
                    if settings.get(Id::Resolution) != before[1] {
                        machinery.window = settings.window_size().unwrap_or(machinery.window);
                    }
                }
                _ => play.page = [0; 2],
            }
            let sheet = sheet(play.page, &settings, &ui.session, &machinery);
            ui.session.open_system(sheet);
        }
        Wish::Continue | Wish::SaveAgain => {}
        Wish::New => {
            clearing.clear();
            play.seed = play.seed.wrapping_add(1);
            begin(&mut ui.session, play.seed);
            (play.begun, play.slot) = (true, None);
        }
        // The module leaves the game when its lessons are over.
        Wish::Tutorial => {
            clearing.clear();
            play.seed = play.seed.wrapping_add(1);
            begin_at(&mut ui.session, play.seed, TUTORIAL);
            ui.session.quits_to_menu = true;
            (play.begun, play.slot) = (true, None);
        }
        Wish::Save(slot) => {
            let result = play.saves.write(slot, &ui.session.machine);
            if result.is_ok() {
                play.slot = Some(slot);
            }
            ui.session.act(Action::Wish(Wish::Continue));
            match result {
                Ok(()) => {
                    for (key, usual) in [
                        ("ui_game_saved_successfully", "Game saved successfully."),
                        ("ui_game_saved", "Game saved..."),
                    ] {
                        let text = ui.session.say(key, usual);
                        ui.session.machine.host.realm.say(text, None, false);
                    }
                }
                Err(error) => ui.session.note = Some(error),
            }
        }
        Wish::SaveAndQuit => {
            let slot = play.slot.unwrap_or(AUTOSAVE);
            match play.saves.write(slot, &ui.session.machine) {
                Ok(()) => {
                    clearing.clear();
                    play.close(&mut ui.session);
                }
                Err(error) => ui.session.note = Some(error),
            }
        }
        Wish::Load(slot) => match play.saves.read(slot, &ui.session.machine) {
            Ok(machine) => {
                clearing.clear();
                ui.session.resume(machine);
                play.begun = true;
                play.slot = Some(slot).filter(|slot| *slot != AUTOSAVE);
            }
            Err(error) => ui.session.note = Some(error),
        },
        // First to the main menu, and from there out of the program.
        Wish::Quit if play.begun => {
            clearing.clear();
            play.close(&mut ui.session);
        }
        Wish::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

/// Everything that belongs to a scene.
#[derive(bevy::ecs::system::SystemParam)]
struct Clearing<'w, 's> {
    commands: Commands<'w, 's>,
    entities: Query<'w, 's, Entity, With<SceneEntity>>,
}

impl Clearing<'_, '_> {
    fn clear(&mut self) {
        for entity in &self.entities {
            self.commands.entity(entity).try_despawn();
        }
        self.commands.remove_resource::<Fight>();
        self.commands.remove_resource::<Paths>();
        self.commands.remove_resource::<Limits>();
        self.commands.remove_resource::<Ground>();
    }
}

/// Closes a scene that is over and opens the next one.
#[allow(clippy::too_many_arguments)]
fn change_scene(
    mut play: ResMut<Play>,
    mut ui: ResMut<WindowUi>,
    mut campaign: ResMut<Campaign>,
    catalog: Res<Catalog>,
    fight: Option<Res<Fight>>,
    settings: Res<Settings>,
    mut clearing: Clearing,
    mut stage: Stage,
) {
    let session = &ui.bypass_change_detection().session;
    if !session.scene_ends && session.call.is_none() {
        return;
    }
    play.take_back(&mut ui, &mut campaign);
    let call = ui.session.call.take();
    if let Some(fight) = &fight {
        let hurts = !fight.mission.is_practice;
        ui.session.machine.host.conclude(hurts);
    }
    clearing.clear();
    let Some(call) = call else {
        ui.session.scene_over();
        return;
    };
    let module = &catalog.module;
    let id = module.scenes.get(call.scene).map_or("", |s| s.id.as_str());
    let loaded = match catalog.load(&stage.library.game, id) {
        Ok(loaded) => loaded,
        Err(error) => {
            println!("error: {error}");
            ui.session.scene_over();
            ui.session.note = Some(error);
            return;
        }
    };
    play.scenes += 1;
    let world = &ui.session.machine.host;
    let time = TimeOfDay::at(world.realm.time_of_day());
    let weather = world.weather();
    let seed = play.seed ^ (world.realm.hours as u64) << 20 ^ play.scenes;
    let size = play.size.unwrap_or(settings.get(Id::BattleSize) as usize);
    let muster = Muster::called(world, call.scene, call.entry, size, seed & 0xf_ffff);
    play.give(&mut ui, &mut campaign);
    props::open(&mut campaign, &catalog, &loaded);
    play.passages = loaded.passages();
    enact(
        &mut stage,
        &catalog,
        &mut campaign,
        &loaded,
        muster,
        time,
        weather,
    );
    ui.session.in_scene = true;
    ui.session.scene_ends = false;
}

/// Lends the campaign to the scene while nothing is over it, and takes it back
/// as soon as a screen opens.
pub fn lend(
    mut play: ResMut<Play>,
    mut ui: ResMut<WindowUi>,
    mut campaign: ResMut<Campaign>,
    fight: Option<ResMut<Fight>>,
    mut controls: ResMut<Controls>,
) {
    let session = &mut ui.bypass_change_detection().session;
    let runs = session.in_scene && !session.covers_scene();
    controls.active = runs && fight.is_some();
    let Some(mut fight) = fight else { return };
    if fight.paused == runs {
        fight.paused = !runs;
    }
    if runs {
        play.give(&mut ui, &mut campaign);
        if let Some(yes) = ui.bypass_change_detection().session.answer.take() {
            fight.mission.answer(&mut campaign, yes);
        }
    } else {
        play.take_back(&mut ui, &mut campaign);
    }
}

fn cameras(
    ui: Res<WindowUi>,
    mut map: Query<&mut Camera, (With<MapCamera>, Without<SceneCamera>)>,
) {
    for mut camera in &mut map {
        let active = !ui.session.in_scene;
        if camera.is_active != active {
            camera.is_active = active;
        }
    }
}

/// Saves the game once a day of the campaign.
fn autosave(mut play: ResMut<Play>, ui: Res<WindowUi>) {
    if !matches!(ui.session.screen, warhorn_ui::Screen::Map(_)) || ui.session.in_scene {
        return;
    }
    let machine = &ui.session.machine;
    let day = machine.hours() as i64 / 24;
    if day == play.day {
        return;
    }
    // Loading a game or beginning one is no reason to save it.
    let next = day == play.day + 1;
    play.day = day;
    if next && let Err(error) = play.saves.write(AUTOSAVE, machine) {
        println!("error: the game was not saved: {error}");
    }
}

/// What F would do now.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Person(usize),
    Door(Passage),
    Prop(usize),
    /// Something that lies there, by its number among the props.
    Thing(usize),
    /// Something that is looked at from too far away to be taken: only its name
    /// shows.
    Named(usize),
    /// A horse to get on, or the own one to get off.
    Saddle(Saddle),
}

/// The nearest thing before the player that can be used. Things on the ground
/// have to be looked at through the `camera`.
fn target(
    play: &Play,
    campaign: &Campaign,
    catalog: &Catalog,
    fight: &Fight,
    camera: Option<&Transform>,
) -> Option<Target> {
    let me = &fight.battle.fighters[fight.player?];
    let stage = &campaign.0.host.stage;
    let field = &stage.field;
    // Nobody can choose what is before them while scripts show something else.
    if !me.is_up() || field.camera.is_manual() {
        return None;
    }
    let reach = |place: Vec3, limit: f32| {
        let way = place - me.feet;
        let ahead = way.with_y(0.0).normalize_or(me.forward()).dot(me.forward());
        (way.length() < limit && ahead > 0.3).then_some(way.length())
    };
    let people = (fight.battle.fighters.iter().enumerate())
        .filter(|(i, f)| Some(*i) != fight.player && f.is_up() && !f.is_horse())
        .filter(|(_, f)| !field.silent && !field.are_enemies(me.team, f.team))
        .filter_map(|(i, f)| Some((reach(f.feet, REACH)?, Target::Person(i))));
    let doors = (play.passages.iter()).filter_map(|passage| {
        let way = passage.place - me.feet;
        let distance = way.with_y(0.0).length();
        let is_near = distance < DOOR[0] && way.y.abs() < DOOR[1];
        // Those who have just come in have the door behind them, where nobody
        // looks for it. An estimate.
        let ahead = way.with_y(0.0).normalize_or(me.forward()).dot(me.forward());
        (is_near && ahead > 0.0).then_some((distance, Target::Door(*passage)))
    });
    let place = |target: &Target| match target {
        Target::Person(at) => fight.battle.fighters[*at].feet,
        Target::Door(passage) => passage.place,
        Target::Prop(at) | Target::Thing(at) | Target::Named(at) => {
            warhorn_render::to_bevy_vec(stage.props[*at].position.origin)
        }
        Target::Saddle(_) => me.feet,
    };
    // Guards stand at doors, so what the player looks at counts most.
    let nearest = |found: &mut dyn Iterator<Item = (f32, Target)>| {
        found
            .map(|(distance, target)| {
                let way = (place(&target) - me.feet).with_y(0.0);
                let aside = 1.0 - way.normalize_or(me.forward()).dot(me.forward());
                (distance + aside * ASIDE, target)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, target)| target)
    };
    if let Some(found) = nearest(&mut people.chain(doors)) {
        return Some(found);
    }
    let usable = |prop: &warhorn_world::stage::Prop| {
        let kind = usize::try_from(prop.kind).ok();
        let kind = kind.and_then(|k| catalog.module.scene_props.get(k));
        prop.visible && kind.is_some_and(props::usable)
    };
    let props = (stage.props.iter().enumerate())
        .filter(|(_, p)| usable(p))
        .filter_map(|(i, p)| {
            let place = warhorn_render::to_bevy_vec(p.position.origin);
            Some((reach(place, REACH)?, Target::Prop(i)))
        });
    let prop = nearest(&mut props.into_iter());
    let seen = camera.and_then(|camera| {
        let (from, toward) = (camera.translation, *camera.forward());
        fight.thing_seen(campaign, &catalog.module, fight.player?, from, toward)
    });
    let thing = seen.and_then(|(number, near)| near.then_some(Target::Thing(number)));
    // Horses come after that: a rider gets off only where there is nothing to
    // use or to take. A name that cannot be acted on comes last.
    prop.or(thing)
        .or_else(|| saddle_for(&fight.battle, fight.player?).map(Target::Saddle))
        .or_else(|| seen.map(|(number, _)| Target::Named(number)))
}

/// The name of the item of a thing that lies in the scene.
fn thing_name(campaign: &Campaign, catalog: &Catalog, number: usize) -> String {
    let thing = campaign
        .0
        .host
        .stage
        .props
        .get(number)
        .and_then(|p| p.thing);
    thing.map_or_else(String::new, |t| item_name(catalog, t.item))
}

fn item_name(catalog: &Catalog, item: i64) -> String {
    let item = usize::try_from(item).ok();
    let item = item.and_then(|i| catalog.module.items.get(i));
    item.map_or_else(String::new, |i| i.name.replace('_', " "))
}

/// The words about what is before the player: what it is called and, if it is
/// near enough, what F does. The original writes them on two lines.
fn offer(
    campaign: &mut Campaign,
    catalog: &Catalog,
    fight: &Fight,
    target: Target,
    near: bool,
) -> Offer {
    let module = &catalog.module;
    let horse = |index: Option<usize>| {
        let steed = index.and_then(|i| fight.battle.fighters.get(i)?.steed.as_ref());
        steed.map_or_else(String::new, |steed| item_name(catalog, steed.item))
    };
    let (name, key, usual) = match target {
        Target::Person(at) => {
            let troop = campaign.0.host.troop(fight.battle.fighters[at].troop);
            let name = troop.map_or_else(|_| String::new(), |t| t.name.clone());
            (name, "ui_talk", "Talk")
        }
        Target::Door(door) => {
            let name = catalog.door_name(campaign, &door);
            (name.unwrap_or_default(), "ui_go", "Go")
        }
        Target::Prop(index) => {
            // A module that names the use of its props says all of it.
            if let Some(action) = props::use_words(campaign, index) {
                let name = String::new();
                return Offer { name, action };
            }
            (String::new(), "ui_use", "Use")
        }
        Target::Thing(number) => (thing_name(campaign, catalog, number), "ui_equip", "Equip"),
        Target::Named(number) => (thing_name(campaign, catalog, number), "", ""),
        Target::Saddle(Saddle::On(index)) => (horse(Some(index)), "ui_mount", "Mount"),
        Target::Saddle(Saddle::Off) => {
            let own = fight.player.and_then(|p| fight.battle.fighters[p].partner);
            (horse(own), "ui_dismount", "Dismount")
        }
    };
    let action = if near && !key.is_empty() {
        words(module, key, usual)
    } else {
        String::new()
    };
    Offer { name, action }
}

/// Someone or a door in the distance that the player looks at: only the name
/// shows. In battles people have none.
fn sight(
    play: &Play,
    campaign: &Campaign,
    fight: &Fight,
    solid: &Solid,
    camera: &Transform,
) -> Option<Target> {
    let player = fight.player?;
    let me = &fight.battle.fighters[player];
    let field = &campaign.0.host.stage.field;
    if !me.is_up() || field.camera.is_manual() {
        return None;
    }
    let eyes = me.feet + Vec3::Y * EYES;
    let quiet = field.silent || !field.peaceful;
    let people = (fight.battle.fighters.iter().enumerate())
        .filter(|(i, f)| !quiet && *i != player && f.is_up() && !f.is_horse())
        .map(|(i, f)| (f.feet, PEOPLE_SIGHT, 1.0, Target::Person(i)));
    // The place itself may be inside the door.
    let doors = (play.passages.iter()).map(|p| (p.place, SIGHT, DOOR[0], Target::Door(*p)));
    (people.chain(doors))
        .filter_map(|(place, limit, inside, target)| {
            let way = place + Vec3::Y - eyes;
            let far = way.length();
            let ahead = (way.with_y(0.0).normalize_or_zero())
                .dot(camera.forward().with_y(0.0).normalize_or_zero());
            (far < limit && ahead > SIGHT_ANGLE).then_some((far, place, inside, target))
        })
        .filter(|(far, place, inside, _)| {
            let hit = solid.hit(eyes, *place + Vec3::Y);
            hit.is_none_or(|hit| hit > far - inside)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(.., target)| target)
}

/// F talks and opens doors, Tab leaves, I opens the inventory.
#[allow(clippy::too_many_arguments)]
fn interact(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    catalog: Res<Catalog>,
    mut play: ResMut<Play>,
    mut ui: ResMut<WindowUi>,
    mut campaign: ResMut<Campaign>,
    fight: Option<ResMut<Fight>>,
    solid: Solid,
    camera: Query<&Transform, With<SceneCamera>>,
    mut message: ResMut<Message>,
    mut offered: ResMut<Offered>,
) {
    let Some(mut fight) = fight.filter(|_| controls.active && play.lent) else {
        offered.set_if_neq(Offered::default());
        return;
    };
    let found = target(&play, &campaign, &catalog, &fight, camera.iter().next());
    let far = (camera.iter().next().filter(|_| found.is_none()))
        .and_then(|camera| sight(&play, &campaign, &fight, &solid, camera));
    let field = &campaign.0.host.stage.field;
    let silent = field.no_details || field.camera.is_manual();
    let offer = match found.or(far) {
        Some(target) if !silent => offer(&mut campaign, &catalog, &fight, target, far.is_none()),
        _ => Offer::default(),
    };
    offered.set_if_neq(Offered(offer));
    let pressed = |k| keys.just_pressed(k) && campaign.0.host.heeds(keys::code(k));
    let [tab, bag, act] = [KeyCode::Tab, KeyCode::KeyI, KeyCode::KeyF].map(pressed);
    if tab {
        fight.mission.leave(&mut campaign);
    } else if bag {
        if fight.mission.opens_bag(&mut campaign) {
            play.take_back(&mut ui, &mut campaign);
            ui.session.act(Action::Look(Panel::Bags(PLAYER)));
            // The same key closes the window.
            keys.clear_just_pressed(KeyCode::KeyI);
        }
    } else if act {
        match found {
            Some(Target::Person(at)) => {
                let troop = fight.battle.fighters[at].troop;
                play.take_back(&mut ui, &mut campaign);
                ui.session.talk_in_scene(troop, at as i64);
            }
            Some(Target::Door(door)) => {
                match doors::pass(&mut campaign.0, door.entry, door.option) {
                    Ok(arrival) => {
                        play.take_back(&mut ui, &mut campaign);
                        ui.session.go_through(arrival);
                    }
                    Err(why) => message.say(why),
                }
            }
            Some(Target::Prop(index)) => {
                let player = fight.player.map_or(-1, |p| p as i64);
                props::use_prop(&mut campaign, &catalog, index, player);
            }
            Some(Target::Thing(number)) => {
                if let Some(player) = fight.player {
                    fight.battle.fighters[player].wish.take = Some(number);
                }
            }
            Some(Target::Saddle(saddle)) => {
                if let Some(player) = fight.player {
                    fight.battle.fighters[player].wish.saddle = Some(saddle);
                }
            }
            Some(Target::Named(_)) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::testing;
    use warhorn_ui::{Content, Screen};
    use warhorn_world::MAIN_PARTY;
    use warhorn_world::overlays::Kind;
    use warhorn_world::travel::Order;
    use warhorn_world::windows;

    #[test]
    fn module_ini_chooses_the_buttons_of_the_start_menu() {
        let shown = |ini: &str, menu: bool| {
            let mut module = Module {
                ini: warhorn_formats::ini::ModuleIni::parse(ini),
                ..Module::default()
            };
            if menu {
                module.menus.push(warhorn_formats::text::Menu {
                    id: TUTORIAL.to_owned(),
                    flags: 0,
                    text: String::new(),
                    mesh: "none".to_owned(),
                    on_enter: Default::default(),
                    options: Vec::new(),
                });
            }
            let lines = start_lines(&module, true).into_iter();
            let lines = lines.filter(|(.., can)| *can);
            lines.map(|(text, ..)| text).collect::<Vec<_>>()
        };
        let usual = ["New", "Load", "Options", "Quit"];
        assert_eq!(shown("", true), usual);
        assert_eq!(shown("has_tutorial = 1", false), usual);
        let taught = ["New", "Load", "Tutorial", "Options", "Quit"];
        assert_eq!(shown("has_tutorial = 1", true), taught);
        let none = shown("has_single_player = 0", false);
        assert_eq!(none, ["Options", "Quit"]);
    }

    /// Plays the game by a list of commands, one in a line.
    struct Bot {
        app: App,
        game: GameDir,
        saved: Vec<(usize, u64)>,
        /// Steps of a sixtieth of a second.
        steps: u64,
    }

    impl Bot {
        fn new(folder: &str, seed: u64) -> Self {
            let (mut app, game, _) = testing::without_window();
            let options = Options {
                module: None,
                language: "en".into(),
                new: true,
                load: None,
                saves: Some(std::env::temp_dir().join("warhorn_tests").join(folder)),
                size: None,
                seed: Some(seed),
                journey: Journey::default(),
                window: None,
            };
            let prepared = prepare(&game, "Native", &options).unwrap();
            let module = &prepared.catalog.module;
            let data = warhorn_data::Resources::load(&game, "Native").unwrap();
            crate::effects::add(&mut app, &game, &data, module, Some(0.5));
            app.init_asset::<ColorMaterial>()
                .insert_resource(ClearColor::default())
                .insert_resource(prepared.window)
                .insert_resource(prepared.play)
                .insert_resource(prepared.campaign)
                .insert_resource(prepared.catalog)
                .add_plugins(PlayPlugin { free_mouse: true });
            testing::begin(&mut app);
            app.update();
            Self {
                app,
                game,
                saved: Vec::new(),
                steps: 0,
            }
        }

        fn session(&mut self) -> &mut Session {
            &mut (self.app.world_mut())
                .resource_mut::<WindowUi>()
                .into_inner()
                .session
        }

        /// The campaign, wherever it is.
        fn world(&mut self) -> &mut World {
            if self.app.world().resource::<Play>().lent {
                &mut (self.app.world_mut())
                    .resource_mut::<Campaign>()
                    .into_inner()
                    .0
                    .host
            } else {
                &mut self.session().machine.host
            }
        }

        /// What is on the screen, and what can be chosen there.
        fn screen(&mut self) -> (String, Vec<String>) {
            let session = self.session();
            if let Some(question) = session.questions.front() {
                return (format!("box {}", question.text), vec!["ok".to_owned()]);
            }
            let module = session.machine.host.module.clone();
            match &session.screen {
                Screen::Menu(menu) => (
                    format!("{} {}", module.menus[menu.index].id, menu.text),
                    menu.options.iter().map(|o| o.text.clone()).collect(),
                ),
                Screen::Talk(talk) => (
                    format!("talk {}", talk.text),
                    talk.replies.iter().map(|r| r.text.clone()).collect(),
                ),
                Screen::Presentation => {
                    let shown = session.machine.host.ui.presentation.as_ref();
                    let found = shown.and_then(|p| module.presentations.get(p.id as usize));
                    let id = found.map_or("", |p| p.id.as_str());
                    (format!("presentation:{id}"), Vec::new())
                }
                Screen::Map(_) => ("map".to_owned(), Vec::new()),
                Screen::Window(desk) => (
                    format!("window {:?} {:?}", desk.window, desk.board.words),
                    (desk.board.buttons.iter().map(|b| b.text.clone())).collect(),
                ),
                Screen::System(choices) => (
                    "system".to_owned(),
                    choices.lines.iter().map(|l| l.0.clone()).collect(),
                ),
                Screen::Scene => ("scene".to_owned(), Vec::new()),
                Screen::Closed(why) => (format!("closed {why}"), Vec::new()),
            }
        }

        /// Plays without a plan for so many seconds.
        fn roam(&mut self, seconds: f32, seed: u64) {
            let mut random = warhorn_script::Random::new(seed);
            let begin = self.steps;
            let mut opened = HashMap::<String, u32>::new();
            let mut fights = 0;
            while (self.steps - begin) as f32 / 60.0 < seconds {
                let (screen, choices) = self.screen();
                let name = screen
                    .split(['(', ' '])
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                *opened.entry(name.clone()).or_default() += 1;
                if name.starts_with("menu_") {
                    let hours = self.session().machine.hours();
                    let world = self.world();
                    let met = world.travel.encounter.as_ref().map(|e| format!("{e:?}"));
                    println!("    {hours:.2} {name} {met:?} {screen:.60}");
                }
                let missing = std::mem::take(&mut self.world().ui.missing);
                assert_eq!(missing, None);
                match name.split(':').next().unwrap_or_default() {
                    "map" => {
                        let world = self.world();
                        // Mostly to places and enemies near by.
                        let place = world.party(MAIN_PARTY).unwrap().place();
                        let mut near: Vec<_> = (1..world.parties.len() as i64)
                            .filter_map(|id| Some((id, world.party(id).ok()?.place())))
                            .map(|(id, at)| (warhorn_world::distance(at, place), id))
                            .collect();
                        near.sort_by(|a, b| a.0.total_cmp(&b.0));
                        near.truncate(12);
                        let goal = near[random.range(0, near.len() as i64) as usize].1;
                        world.order(Order::Party(goal));
                        self.wait(20.0, |bot| bot.screen().0 != "map");
                    }
                    "scene" => {
                        self.wait(2.0, |bot| bot.screen().0 != "scene");
                        let Some(mut fight) = self.app.world_mut().get_resource_mut::<Fight>()
                        else {
                            continue;
                        };
                        if let Some(player) = fight.player {
                            fight.battle.fighters[player].mind = Some(default());
                        }
                        let fighters = &fight.battle.fighters;
                        let team = fight.player.map(|p| fighters[p].team);
                        let hostile = fighters.iter().any(|f| {
                            f.is_up() && team.is_some_and(|t| fight.battle.are_enemies(t, f.team))
                        });
                        let people: Vec<i64> = (fighters.iter())
                            .filter(|f| f.troop > 0 && !f.is_horse())
                            .map(|f| f.troop)
                            .collect();
                        if hostile {
                            fights += 1;
                            self.wait(120.0, |bot| bot.screen().0 != "scene");
                        } else if !people.is_empty() && random.unit() < 0.7 {
                            let at = random.range(0, people.len() as i64) as usize;
                            let id = self.world().module.troops[people[at] as usize].id.clone();
                            self.run(&format!("talk {}", id.trim_start_matches("trp_")));
                            continue;
                        }
                        if self.screen().0 == "scene" {
                            self.press(KeyCode::Tab);
                        }
                    }
                    "presentation" => {
                        let shown = self.world().ui.presentation.as_ref();
                        let buttons: Vec<usize> = (shown.into_iter())
                            .flat_map(|p| p.overlays.iter().enumerate())
                            .filter(|(_, o)| matches!(o.kind, Kind::Button | Kind::ImageButton(..)))
                            .map(|(id, _)| id)
                            .collect();
                        if buttons.is_empty() || random.unit() < 0.2 {
                            self.press(KeyCode::Escape);
                        } else {
                            let at = random.range(0, buttons.len() as i64) as usize;
                            self.session().act(Action::Overlay(buttons[at], 0));
                        }
                        self.wait(0.2, |_| false);
                    }
                    "closed" => {
                        println!("    {screen}");
                        self.run("open 1");
                    }
                    _ => {
                        let count = choices.len().max(1) as i64;
                        let at = random.range(0, count) as usize;
                        // Quitting and loading are not a part of this.
                        if name == "system" {
                            self.run("pick Continue");
                        } else if self.session().questions.is_empty() {
                            self.session().pick(at);
                        } else {
                            self.session().act(Action::Answer(random.unit() < 0.5));
                        }
                        self.wait(0.05, |_| false);
                    }
                }
            }
            let mut opened: Vec<_> = opened.into_iter().collect();
            opened.sort_by_key(|o| std::cmp::Reverse(o.1));
            println!("    fights: {fights}, screens: {opened:?}");
            println!("    days: {}", self.session().machine.hours() / 24.0);
        }

        fn wait(&mut self, seconds: f32, until: impl Fn(&mut Self) -> bool) -> bool {
            for _ in 0..(seconds * 60.0) as u32 {
                self.app.update();
                self.steps += 1;
                if until(self) {
                    return true;
                }
            }
            false
        }

        /// Reads what is offered for something in front of the player.
        fn look_at(&mut self, place: Vec3, distance: f32) -> Offer {
            let mut fight = self.app.world_mut().resource_mut::<Fight>();
            let player = fight.player.unwrap();
            let me = &mut fight.battle.fighters[player];
            me.feet = place + Vec3::Z * distance;
            me.yaw = 0.0;
            let mut camera =
                (self.app.world_mut()).query_filtered::<&mut Transform, With<SceneCamera>>();
            for mut camera in camera.iter_mut(self.app.world_mut()) {
                camera.rotation = Quat::IDENTITY;
            }
            let interact = self.app.register_system(interact);
            self.app.world_mut().run_system(interact).unwrap();
            self.app.world().resource::<Offered>().0.clone()
        }

        fn press(&mut self, key: KeyCode) {
            let world = self.app.world_mut();
            world.resource_mut::<ButtonInput<KeyCode>>().press(key);
            self.app.update();
            let world = self.app.world_mut();
            world.resource_mut::<ButtonInput<KeyCode>>().release(key);
            world.resource_mut::<ButtonInput<KeyCode>>().clear();
            self.app.update();
        }

        fn party(&mut self, id: &str) -> i64 {
            let world = self.world();
            let full = format!("p_{id}");
            if let Some(at) = world.module.parties.iter().position(|p| p.id == full) {
                return at as i64;
            }
            // The nearest one of a template.
            let full = format!("pt_{id}");
            let template = (world.module.party_templates.iter())
                .position(|t| t.id == full)
                .unwrap_or_else(|| panic!("there is no party {id}"))
                as i64;
            let place = world.party(MAIN_PARTY).unwrap().place();
            let far = |world: &World, id: i64| {
                warhorn_world::distance(world.party(id).unwrap().place(), place)
            };
            (0..world.parties.len() as i64)
                .filter(|&id| world.party(id).is_ok_and(|p| p.template == template))
                .min_by(|&a, &b| far(world, a).total_cmp(&far(world, b)))
                .unwrap_or_else(|| panic!("no party of {id} is on the map"))
        }

        fn troop(&mut self, id: &str) -> i64 {
            let full = format!("trp_{id}");
            let troops = &self.world().module.troops;
            let found = troops.iter().position(|t| t.id == full);
            found.unwrap_or_else(|| panic!("there is no troop {id}")) as i64
        }

        fn run(&mut self, line: &str) {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            let number = || rest.parse::<f32>().unwrap();
            match word {
                // Takes the first choice with these words, or goes on.
                "pick" => {
                    let (screen, choices) = self.screen();
                    let at = choices.iter().position(|c| c.contains(rest));
                    let at = at.unwrap_or_else(|| {
                        assert!(rest.is_empty(), "no {rest:?} on {screen}: {choices:?}");
                        0
                    });
                    // Windows have other buttons before the one that ends them.
                    let ends = |c: &String| c == "Done" || c == "Return";
                    let done = choices.iter().position(ends);
                    let at = done.filter(|_| rest.is_empty()).unwrap_or(at);
                    let session = self.session();
                    if session.questions.is_empty() {
                        session.pick(at);
                    } else {
                        session.act(Action::Answer(true));
                    }
                    self.app.update();
                }
                // Goes on with the first choices until this screen opens.
                "until" => {
                    for _ in 0..60 {
                        let (screen, choices) = self.screen();
                        if screen.starts_with(rest) {
                            return;
                        }
                        println!("    {screen:.150} {choices:?}");
                        if screen.starts_with("presentation") {
                            self.session().act(Action::Overlay(4, 0));
                            self.app.update();
                        } else if screen == "scene" {
                            let ends = self.wait(20.0, |bot| bot.screen().0 != "scene");
                            assert!(ends, "nothing happens in the scene");
                        } else {
                            self.run("pick");
                        }
                    }
                    panic!("{rest} does not open");
                }
                "see" => {
                    let (screen, choices) = self.screen();
                    assert!(
                        screen.contains(rest),
                        "{rest:?} is not on {screen}: {choices:?}"
                    );
                }
                "go" => {
                    let party = self.party(rest);
                    self.world().order(Order::Party(party));
                    // Hints of the module are read on the way.
                    let mut screen = "box".to_owned();
                    while screen.starts_with("box") {
                        self.session().act(Action::Answer(true));
                        let arrives = self.wait(400.0, |bot| bot.screen().0 != "map");
                        assert!(arrives, "does not come to {rest}");
                        screen = self.screen().0;
                    }
                }
                // Appears next to a party.
                "near" => {
                    let party = self.party(rest);
                    self.world().put_near(MAIN_PARTY, party, 1.0).unwrap();
                }
                // The music fits this situation.
                "music" => {
                    use warhorn_audio::situation::*;
                    let situation = match rest {
                        "title" => TITLE,
                        "travel" => TRAVEL,
                        "town" => TOWN,
                        "tavern" => TAVERN,
                        "fight" => FIGHT,
                        "ambush" => AMBUSH,
                        "victory" => VICTORY,
                        _ => panic!("what is {rest}?"),
                    };
                    self.wait(0.1, |_| false);
                    let music = self.app.world().resource::<warhorn_audio::Music>();
                    let voices = self.app.world().resource::<warhorn_audio::Voices>();
                    let (playing, sounds) = (music.playing(), voices.played);
                    println!("    {playing:?}, {:?}, {sounds} sounds", music.mood);
                    // Scripts choose the music of a victory themselves.
                    let is_wanted = music.mood.situation & situation != 0 && music.suits();
                    assert!(is_wanted || music.is_for(situation), "not {rest}");
                }
                "roam" => {
                    let (seconds, seed) = rest.split_once(' ').unwrap();
                    self.roam(seconds.parse().unwrap(), seed.parse().unwrap());
                }
                "wait" => {
                    self.wait(number(), |_| false);
                }
                "leave" => {
                    self.press(KeyCode::Tab);
                }
                // Fights until another screen opens or the scene ends.
                "fight" => {
                    self.wait(3.0, |_| false);
                    {
                        let mut fight = self.app.world_mut().resource_mut::<Fight>();
                        let player = fight.player.expect("a player");
                        fight.battle.fighters[player].mind = Some(default());
                    }
                    let limit = if rest.is_empty() { 600.0 } else { number() };
                    let ends = self.wait(limit, |bot| bot.screen().0 != "scene");
                    assert!(ends || !rest.is_empty(), "the fight does not end");
                }
                // Looks into the inventory. Old messages must not come back.
                "bag" => {
                    self.world().realm.say(rest.to_owned(), None, false);
                    self.wait(8.0, |_| false);
                    self.press(KeyCode::KeyI);
                    assert!(self.screen().0.starts_with("window"), "it stays closed");
                    self.run("pick Return");
                    for _ in 0..30 {
                        self.app.update();
                        let shown = self.app.world().resource::<Message>().shown();
                        assert!(!shown.contains(rest), "{shown:?} is told again");
                    }
                    assert_eq!(self.screen().0, "scene");
                }
                // Stands before every door and reads what it is called.
                "doors" => {
                    self.wait(1.0, |_| false);
                    let doors = self.app.world().resource::<Play>().passages.clone();
                    assert!(!doors.is_empty(), "there are no doors");
                    for door in doors {
                        for distance in [3.0, 12.0] {
                            let offer = self.look_at(door.place, distance);
                            println!("    {distance} m: {offer:?}");
                            let is_near = distance < DOOR[0];
                            let acts = !offer.action.is_empty() && !offer.name.is_empty();
                            assert!(!is_near || acts, "{door:?}: {offer:?}");
                        }
                    }
                }
                // Stands before someone and talks.
                "talk" => {
                    let troop = self.troop(rest);
                    let fight = self.app.world().resource::<Fight>();
                    let at = (fight.battle.fighters.iter())
                        .position(|f| f.troop == troop && !f.is_horse())
                        .unwrap_or_else(|| panic!("{rest} is not here"));
                    self.session();
                    let world = self.app.world_mut();
                    world.resource_scope(|world, mut play: Mut<Play>| {
                        world.resource_scope(|world, mut campaign: Mut<Campaign>| {
                            let ui = &mut *world.resource_mut::<WindowUi>();
                            play.take_back(ui, &mut campaign);
                            ui.session.talk_in_scene(troop, at as i64);
                        });
                    });
                    self.app.update();
                }
                "people" if self.app.world().contains_resource::<Fight>() => {
                    let module = self.world().module.clone();
                    let fight = self.app.world().resource::<Fight>();
                    let names = (fight.battle.fighters.iter())
                        .filter_map(|f| module.troops.get(usize::try_from(f.troop).ok()?))
                        .map(|t| t.id.as_str());
                    println!("    {:?}", names.collect::<Vec<_>>());
                    for f in fight.battle.fighters.iter().take(6) {
                        println!(
                            "    {} team {} at {:.1} {:?} {:?} held {:?} health {}",
                            f.troop, f.team, f.feet, f.fate, f.act, f.held, f.health
                        );
                    }
                }
                // Presses the n-th thing in a column of a window.
                "take" => {
                    let (column, at) = rest.split_once(' ').unwrap();
                    let column = usize::from(column == "right");
                    let Screen::Window(desk) = &self.session().screen else {
                        panic!("no window is open");
                    };
                    // Items go to the other side at once, talents get better.
                    let actions: Vec<_> = match &desk.board.lists[column].as_ref().unwrap().content
                    {
                        Content::Cells(cells) => {
                            (cells.iter()).map(|c| Action::Swift(c.press)).collect()
                        }
                        Content::Rows(rows) => (rows.iter())
                            .filter_map(|r| Some(Action::Press(r.more.or(r.press)?)))
                            .collect(),
                    };
                    let action = actions[at.parse::<usize>().unwrap()];
                    self.session().act(action);
                    self.app.update();
                }
                // The same by a part of its text.
                "press" => {
                    let Screen::Window(desk) = &self.session().screen else {
                        panic!("no window is open");
                    };
                    let columns = desk.board.lists.iter().flatten();
                    let press = columns
                        .flat_map(|column| match &column.content {
                            Content::Cells(cells) => (cells.iter())
                                .map(|c| (format!("{:?}", c.mesh), Some(c.press)))
                                .collect::<Vec<_>>(),
                            Content::Rows(rows) => (rows.iter())
                                .map(|r| (r.text.clone(), r.press.or(r.more)))
                                .collect(),
                        })
                        .find(|(text, _)| text.contains(rest))
                        .unwrap_or_else(|| panic!("no {rest} in the window"));
                    self.session().act(Action::Press(press.1.unwrap()));
                    self.app.update();
                }
                "type" => {
                    for letter in rest.chars() {
                        self.session().write(Some(letter));
                    }
                    self.app.update();
                }
                "window" => {
                    let window = match rest {
                        "party" => windows::Window::Party,
                        "items" => windows::Window::Bags(PLAYER),
                        "notes" => windows::Window::Notes(None),
                        _ => windows::Window::Character(PLAYER),
                    };
                    self.session().act(Action::Look(window));
                    self.app.update();
                }
                // So many things are in the bag of the player.
                "owns" => {
                    let player = self.world().troop(PLAYER).unwrap();
                    let count = player.bag.iter().flatten().count();
                    assert_eq!(count, rest.parse::<usize>().unwrap());
                }
                "gold" => {
                    self.world().troop_mut(PLAYER).unwrap().gold = number() as i64;
                }
                "quests" => {
                    let world = self.world();
                    let quests = (world.realm.quests.iter()).zip(&world.module.quests);
                    for (quest, about) in quests.filter(|(q, _)| q.active) {
                        println!("    {} {:?}", about.id, quest);
                    }
                }
                "board" => {
                    let Screen::Window(desk) = &self.session().screen else {
                        panic!("no window is open");
                    };
                    for column in desk.board.lists.iter().flatten() {
                        let lines: Vec<String> = match &column.content {
                            Content::Cells(cells) => (cells.iter())
                                .map(|c| format!("{:?} {}", c.mesh, c.note))
                                .collect(),
                            Content::Rows(rows) => (rows.iter())
                                .map(|r| format!("{} {}", r.text, r.note))
                                .collect(),
                        };
                        println!("    {}: {:.900}", column.title, format!("{lines:?}"));
                    }
                }
                "open" => {
                    let machine = &self.app.world().resource::<WindowUi>().session.machine;
                    let folder = std::env::temp_dir().join("warhorn_tests/first_days");
                    let saves = Saves::open(&self.game, "Native", Some(&folder)).unwrap();
                    let machine = saves.read(rest.parse().unwrap(), machine).unwrap();
                    self.session().resume(machine);
                }
                "give" => {
                    let (troop, count) = rest.split_once(' ').unwrap();
                    let troop = self.troop(troop);
                    let world = self.world();
                    let party = world.parties[0].as_mut().unwrap();
                    party.members.push(warhorn_world::Stack {
                        troop,
                        count: count.parse().unwrap(),
                        wounded: 0,
                        experience: 0,
                    });
                }
                "status" => {
                    let world = self.world();
                    let player = world.troop(PLAYER).unwrap();
                    let party = world.party(MAIN_PARTY).unwrap();
                    println!(
                        "    level {} experience {} gold {} health {} items {} members {:?} \
                         captives {:?} quests {}",
                        player.level,
                        player.experience,
                        player.gold,
                        player.health,
                        player.bag.iter().flatten().count(),
                        party.members,
                        party.prisoners,
                        world.realm.quests.iter().filter(|q| q.active).count(),
                    );
                    for said in world.realm.messages.iter().rev().take(6).rev() {
                        println!("    > {}", said.text);
                    }
                }
                "save" => {
                    self.session().act(Action::System);
                    self.app.update();
                    let hash = self.session().machine.hash();
                    self.run("pick Save as");
                    self.run(&format!("pick Save {rest}"));
                    // There may be a game of an earlier run.
                    if !self.session().questions.is_empty() {
                        self.run("pick");
                    }
                    let said = &self.world().realm.messages;
                    assert_eq!(said.last().unwrap().text.trim(), "Game saved...");
                    self.saved.push((rest.parse().unwrap(), hash));
                }
                "load" => {
                    // Only the main menu loads games.
                    self.session().act(Action::System);
                    self.app.update();
                    self.run("pick Quit");
                    self.run("pick Load");
                    self.run(&format!("pick Load {rest}"));
                    let slot: usize = rest.parse().unwrap();
                    let hash = self.session().machine.hash();
                    assert!(self.saved.iter().rev().find(|s| s.0 == slot).unwrap().1 == hash);
                }
                "people" => {}
                "console" => {
                    let said = crate::console::answer(self.app.world_mut(), rest);
                    println!("{}", said.unwrap_or_else(|e| panic!("{rest}: {e}")));
                    self.app.update();
                }
                _ => panic!("what is {word:?}?"),
            }
        }

        fn play(&mut self, script: &str) {
            for line in script.lines().map(str::trim).filter(|l| !l.is_empty()) {
                println!("{line}");
                self.run(line);
                let (screen, choices) = self.screen();
                println!("    = {screen:.300} {choices:?}");
                if let Some(note) = self.session().note.take() {
                    println!("    ! {note}");
                }
                let missing = std::mem::take(&mut self.world().ui.missing);
                assert_eq!(missing, None);
            }
        }
    }

    /// From a new game to the rescue of the merchant's brother. The soldiers are
    /// a gift: collecting them would take too long.
    const STORY: &str = "
        music title
        until window Character
        take left 1
        type Ada
        pick
        until scene
        wait 1
        music ambush
        fight
        until menu_start_phase_4
        until scene
        wait 2
        music town
        talk swadian_merchant
        until scene
        wait 3
        pick
        leave
        see map
        save 1
        near village_38
        go village_38
        music travel
        pick Recruit
        pick
        status
        pick Leave
        give swadian_footman 25
        go town_6
        pick market
        pick goods
        gold 2000
        owns 1
        take left 0
        owns 2
        pick Return
        pick Head back
        pick tavern
        wait 1
        music tavern
        talk swadian_merchant
        pick Very well
        leave
        pick Leave
        go leaded_looters
        until scene
        wait 2
        music fight
        fight
        until window Exchange
        music victory
        pick Done
        see window Loot
        take left 0
        owns 3
        pick Return
        see map
        window party
        pick Done
        window notes
        pick Return
        save 2
        go looter_lair
        pick Attack
        fight
        pick
        until menu_bandit_lair
        pick
        see window Loot
        take left 0
        pick Return
        load 2
        load 1
        status
    ";

    /// The check of stage 12.
    #[test]
    #[ignore = "needs the game"]
    fn plays_the_first_days() {
        let given = std::env::var("WARHORN_STORY").ok();
        let story = given.map(|path| std::fs::read_to_string(path).unwrap());
        let folder = std::env::var("WARHORN_STORY_SAVES");
        let seed = std::env::var("WARHORN_STORY_SEED").ok();
        let mut bot = Bot::new(
            folder.as_deref().unwrap_or("first_days"),
            // With this one the first fight leaves a prisoner, whom the story
            // needs. A change of how people fight may ask for another.
            seed.map_or(1, |s| s.parse().unwrap()),
        );
        bot.play(story.as_deref().unwrap_or(STORY));
    }

    /// Every command that looks at the campaign, and some that change it.
    const LOOKING: &str = "
        console campaign
        console parties looters
        console party
        console party town_6
        console troop
        console troop trp_knight_1_1
        console factions
        console factions kingdom_1
        console quests
        console messages
        console saves
        console saves check
        console module
        console find looter
        console find $g_talk
        console show trp_looter
        console show itm_long_axe
        console code script_game_start
        console code =menu_town
        console resource sword_medieval_a
        console missing
        console report
        console report unknown
        console report partial
        console report faults
        console profile on
        console watch party_count_fit_regulars
        console call script_party_count_fit_regulars p_main_party
        console profile
        console calls
        console profile off
        console op assign reg1 7
        console reg 1
        console reg 1 $g_talk_troop
        console str
        console pos
        console global $g_talk
        console slot party town_6
        console slot faction kingdom_1 1
        console hash
        console screen
        console areas
        console set
        console set music 50
        console perf
        console sounds
        console music
        console gold 500
        console xp 300
        console give itm_sword_medieval_a 2
        console join trp_swadian_knight 3
        see map
        console goto town_8
        console place
        console hours 2
        console menu menu_camp
        console press 0
        console screen
    ";

    #[test]
    #[ignore = "needs the game"]
    fn the_console_looks_into_a_campaign() {
        let mut bot = Bot::new("console", 5);
        bot.session().open_map();
        bot.play(LOOKING);
        let world = bot.world();
        assert_eq!(world.troop(PLAYER).unwrap().gold % 500, 0);
        let members = &world.party(MAIN_PARTY).unwrap().members;
        assert_eq!(members.iter().map(|s| s.count).sum::<i64>(), 4);
        // An order for tests only: what looks at things leaves them alone.
        let before = bot.session().machine.hash();
        bot.play(
            "console campaign\nconsole party\nconsole troop\nconsole saves check\nconsole hash",
        );
        assert_eq!(bot.session().machine.hash(), before);
    }

    #[test]
    #[ignore = "needs the game"]
    fn towns_tell_where_the_doors_lead() {
        let mut bot = Bot::new("doors", 5);
        bot.play(
            "
            until window Character
            pick
            until scene
            fight
            until menu_start_phase_4
            until scene
            wait 6
            bag Battle won
            talk swadian_merchant
            until scene
            wait 3
            pick
            leave
            see map
            near town_6
            go town_6
            pick walk
            see scene
            bag Battle won
            doors
            ",
        );
    }

    /// G lets the weapon go, the words at the foot of the screen offer to take
    /// it up again, F does, and E kicks.
    #[test]
    #[ignore = "needs the game"]
    fn the_keys_of_the_hands_work_in_a_campaign() {
        let mut bot = Bot::new("hands", 5);
        bot.play(
            "
            until window Character
            pick
            until scene
            wait 3
            ",
        );
        bot.app.world_mut().resource_mut::<Fight>().battle.still = true;
        let held = |bot: &mut Bot| {
            let fight = bot.app.world().resource::<Fight>();
            let me = &fight.battle.fighters[fight.player.unwrap()];
            me.holds_weapon().then(|| me.weapon().item)
        };
        let lying = |bot: &mut Bot| {
            let campaign = bot.app.world().resource::<Campaign>();
            campaign.0.host.stage.things().count()
        };
        let offered = |bot: &mut Bot| bot.app.world().resource::<Offered>().0.clone();
        if held(&mut bot).is_none() {
            let mut fight = bot.app.world_mut().resource_mut::<Fight>();
            let player = fight.player.unwrap();
            fight.battle.fighters[player].held = Some(0);
        }
        let (weapon, before) = (held(&mut bot), lying(&mut bot));
        assert!(weapon.is_some());
        bot.press(KeyCode::KeyG);
        bot.wait(0.3, |_| false);
        assert_eq!((held(&mut bot), lying(&mut bot)), (None, before + 1));
        // What lies under the feet is offered to whoever looks down at it.
        let offer = offered(&mut bot);
        assert_ne!(offer.action, "Equip", "{offer:?}");
        bot.app
            .world_mut()
            .resource_mut::<crate::battle::Look>()
            .pitch = -1.4;
        bot.wait(0.3, |_| false);
        let offer = offered(&mut bot);
        assert_eq!(offer.action, "Equip", "{offer:?}");
        assert!(!offer.name.is_empty());
        bot.press(KeyCode::KeyF);
        bot.wait(1.5, |_| false);
        assert_eq!((held(&mut bot), lying(&mut bot)), (weapon, before));
        bot.press(KeyCode::KeyE);
        bot.wait(0.1, |_| false);
        let fight = bot.app.world().resource::<Fight>();
        let act = fight.battle.fighters[fight.player.unwrap()].act;
        assert!(
            matches!(act, warhorn_mission::battle::Act::Kick { .. }),
            "{act:?}"
        );
    }

    /// The camera of the wedding shows places, and the animations bring people
    /// there: down the stairs and to the altar, where they stay.
    #[test]
    #[ignore = "needs the game"]
    fn a_wedding_goes_as_its_camera_expects() {
        let mut bot = Bot::new("wedding", 5);
        bot.session().open_map();
        bot.play(
            "
            console menu menu_camp
            console call start_wedding_cutscene trp_player trp_kingdom_1_lady_6
            until scene
            wait 2
            ",
        );
        // Where the hips of someone are, in the axes of the original, and how
        // far the chest is turned away from them.
        let hips = |bot: &mut Bot, index: usize| {
            let world = bot.app.world();
            let figure = world.resource::<Fight>().figure(index).unwrap();
            let animator = world.get::<warhorn_render::rig::Animator>(figure).unwrap();
            assert_eq!(animator.lean, Vec2::ZERO);
            let place = world.get::<GlobalTransform>(animator.joints[0]).unwrap();
            let place = place.translation();
            Vec2::new(place.x, -place.z)
        };
        let seconds = |bot: &mut Bot| bot.world().stage.field.seconds;
        let until = |bot: &mut Bot, moment: f32| {
            let left = moment - seconds(bot);
            bot.wait(left.max(0.0), |_| false);
        };
        let altar = Vec2::new(-5.5, -6.2);
        let (groom, bride) = (0, 1);

        assert!(bot.world().stage.field.no_details);
        until(&mut bot, 15.0);
        // Down the stairs, before the camera at 1.75 9.5.
        let on_stairs = hips(&mut bot, bride);
        assert!(on_stairs.distance(Vec2::new(2.8, 9.0)) < 0.8, "{on_stairs}");
        // The groom waits longer than his animation lasts.
        assert!(hips(&mut bot, groom).distance(altar) < 0.8);
        until(&mut bot, 38.0);
        for index in [groom, bride] {
            let place = hips(&mut bot, index);
            assert!(place.distance(altar) < 0.8, "{index}: {place}");
        }
    }

    /// Ten minutes of doing this and that. Longer games are played by hand:
    /// `WARHORN_STORY` names a file with `roam 7200 1` in it.
    #[test]
    #[ignore = "needs the game"]
    fn nothing_stops_a_random_game() {
        let mut bot = Bot::new("random_game", 3);
        bot.play(
            "
            until window Character
            pick
            until scene
            fight
            until menu_start_phase_4
            until scene
            give swadian_footman 25
            gold 3000
            roam 600 3
            ",
        );
    }
}

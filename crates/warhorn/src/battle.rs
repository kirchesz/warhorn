//! `battle`: two sides fight in a scene, with the player among them or
//! watching.

// Systems take what they need.
#![allow(clippy::too_many_arguments)]

use std::error::Error;

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow, WindowResolution};
use clap::ValueEnum;
use warhorn_data::Module;
use warhorn_mission::battle::moves::{Style, Way};
use warhorn_mission::battle::rules::RUN;
use warhorn_mission::battle::{Act, Battle, Event, Fate, Fighter, REDIRECT, Saddle, Wish};
use warhorn_mission::fight::{Fight, FightPlugin};
use warhorn_mission::gait::{self, FiguresShown, GaitPlugin, Rides};
use warhorn_mission::inspect::Sight;
use warhorn_mission::mission::{Muster, find_template};
use warhorn_mission::outfit::{find_troop, mesh};
use warhorn_mission::props::{self, Campaign, from_bevy};
use warhorn_mission::sky::{self, TimeOfDay};
use warhorn_mission::walker::{Build, Solid, Walker, WalkerPlugin, Walking, angle_between};
use warhorn_mission::{Catalog, EYES, LoadedScene, MissionPlugin, SceneEntity, solid};
use warhorn_render::camera::FreeCamera;
use warhorn_render::rig::RigPlugin;
use warhorn_script::{Kind, Position};
use warhorn_ui::{Hud, Offer, fill};
use warhorn_world::agents::order;
use warhorn_world::keys::{LEFT_BUTTON, RIGHT_BUTTON, WHEEL_DOWN, WHEEL_UP};

use crate::keys::{self, Listening};
use crate::scene_mouse::{self, SceneMouse};
use warhorn_world::cues::{Fall, Weather};
use warhorn_world::realm::FORGOTTEN;
use warhorn_world::stage::shows_bar;
use warhorn_world::{links, listing, overlays};

use crate::settings::{Id, Settings, SettingsPlugin};
use crate::stage::{Stage, WeatherOptions};

const MOUSE: f32 = 0.0025;
const STEEPEST_LOOK: f32 = 1.4;
const RIDER_EYES: f32 = 2.35;
/// How far from the camera a prop with a bar is looked for.
const PROP_BAR_SIGHT: f32 = 15.0;
/// Meters above the middle of the battle to look for the ground.
const HILL: f32 = 60.0;
/// How far the camera stays behind, on foot and on a horse.
const ARM: [f32; 2] = [2.8, 4.5];
const OVER_HEAD: f32 = 0.35;
/// How fast the eyes of a rider follow the turns of the horse, per second.
const FOLLOWING: f32 = 10.0;
/// How fast the camera comes nearer when something is in its way, and how fast it
/// goes back, per second.
const DRAWN_IN: f32 = 25.0;
const LET_OUT: f32 = 4.0;
const CAMERA_SIZE: f32 = 0.2;
/// Nearer than this, the head of the player would be in the way.
const NEAREST: f32 = 1.1;
/// A horse goes at least this fast unless it stands.
const SLOWEST: f32 = 0.8;
const BACKING: f32 = 1.0;
/// Pixels of mouse movement that choose the direction of a blow.
const GESTURE: f32 = 6.0;
/// Hands move a mouse less far up and down than to the sides, and turning around
/// to an enemy moves it to the side as well.
const UPRIGHT: f32 = 1.6;
const MESSAGE_SECONDS: f32 = 7.0;
const MESSAGES: usize = 8;
/// The colors of messages, as in the original.
const PALE: [f32; 4] = [0.88, 0.88, 0.88, 1.0];
const GREY: [f32; 4] = [0.58, 0.58, 0.58, 1.0];
/// The meters of an easy shot, and how much each meter per second of the target
/// adds. Estimates; the original does not say how it counts.
const EASY_SHOT: f32 = 20.0;
const MOVING_TARGET: f32 = 0.1;
/// The camera is higher than the hands that shoot. Aims this much (radians)
/// higher, so that shots meet the middle of the screen at a usual distance.
const RAISED: f32 = 0.018;
/// Parties for the troops of the two sides.
const PARTIES: [&str; 2] = ["p_main_party", "p_collective_enemy"];
/// The morale of a party at which its men are neither brave nor afraid.
const CALM: i64 = 70;
/// Groups of soldiers: everyone, infantry, archers, cavalry.
const EVERYONE: i64 = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Side {
    A,
    B,
}

#[derive(clap::Args, Debug, Clone)]
pub struct Options {
    /// Such as quick_battle_scene_1, random_scene_plain or castle_1_exterior
    pub scene: String,
    /// Troops of the first side, such as swadian_knight:10. In a siege it
    /// holds the walls. Repeat it for more kinds
    #[arg(long, value_name = "TROOP:COUNT", required = true)]
    pub a: Vec<String>,
    /// Troops of the second side
    #[arg(long, value_name = "TROOP:COUNT", required = true)]
    pub b: Vec<String>,
    /// The side of the player, who is the first of its troops
    #[arg(long, default_value = "a")]
    pub player: Side,
    /// Only watch. WASD and the right mouse button move the camera
    #[arg(long)]
    pub watch: bool,
    /// The mission template with the rules, such as lead_charge
    #[arg(long)]
    pub mission: Option<String>,
    /// Both sides are armies of lords from the kingdoms of their first troops.
    /// Tactics and formations of a module are often for them alone
    #[arg(long)]
    pub lords: bool,
    /// How many fight at the same time
    #[arg(long, default_value_t = 200)]
    pub size: usize,
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// Fight at night
    #[arg(long)]
    pub night: bool,
    #[command(flatten)]
    pub weather: WeatherOptions,
    /// Watch in a window of 1920x1080 as fast as possible, print how long the
    /// frames took, and exit after the battle
    #[arg(long)]
    pub measure: bool,
}

/// A battle that was asked for.
#[derive(Resource, Clone)]
pub struct BattlePlugin {
    pub scene: String,
    pub muster: Muster,
    pub free_mouse: bool,
    pub measure: bool,
    pub lords: bool,
    pub night: bool,
    pub weather: Weather,
}

/// Reads `troop:count`.
fn stack(catalog: &Catalog, text: &str) -> Result<(i64, u32), String> {
    let (name, count) = text.rsplit_once(':').unwrap_or((text, "1"));
    let count = (count.parse())
        .map_err(|_| format!("{text:?} is not a troop and a number, such as swadian_knight:10"))?;
    let troop = find_troop(&catalog.module, name)
        .ok_or_else(|| format!("{} has no troop {name:?}", catalog.module.name))?;
    Ok((troop as i64, count))
}

/// The template that fits a scene.
fn usual_mission(loaded: &LoadedScene) -> &'static str {
    let entries = loaded.entry_points();
    // Those who hold the walls and those who shoot from them.
    let walls = [10, 11, 40]
        .iter()
        .all(|n| entries.iter().any(|(e, _)| e == n));
    // The belfry drives from the first of its places to the last.
    let road = (50..=55).all(|n| entries.iter().any(|(e, _)| *e == n));
    match walls {
        true if road && loaded.has_prop("belfry_a") => "castle_attack_walls_belfry",
        true => "castle_attack_walls_ladder",
        false => "lead_charge",
    }
}

pub fn prepare(
    catalog: &Catalog,
    game: &warhorn_vfs::GameDir,
    options: &Options,
    free_mouse: bool,
) -> Result<BattlePlugin, Box<dyn Error>> {
    let loaded = catalog.load(game, &options.scene)?;
    let mission = (options.mission.as_deref()).unwrap_or_else(|| usual_mission(&loaded));
    let template = find_template(catalog, mission)
        .ok_or_else(|| format!("{} has no mission {mission:?}", catalog.module.name))?;
    let side = |texts: &[String]| {
        (texts.iter())
            .map(|text| stack(catalog, text))
            .collect::<Result<Vec<_>, _>>()
    };
    let watch = options.watch || options.measure;
    Ok(BattlePlugin {
        scene: options.scene.clone(),
        muster: Muster {
            cast: None,
            template,
            sides: [side(&options.a)?, side(&options.b)?],
            parties: PARTIES.map(|name| {
                let parties = &catalog.module.parties;
                parties
                    .iter()
                    .position(|p| p.id == name)
                    .map_or(-1, |p| p as i64)
            }),
            player: (!watch).then_some(options.player as usize),
            size: options.size.max(2),
            seed: options.seed,
        },
        free_mouse: free_mouse || watch,
        measure: options.measure,
        lords: options.lords,
        night: options.night,
        weather: options.weather.weather(),
    })
}

/// Whether the keys and the mouse move the fighter of the player.
#[derive(Resource, Default)]
pub struct Controls {
    pub active: bool,
    /// The mouse is caught while the controls are active, and not by a click.
    pub follows_mouse: bool,
    pub free_mouse: bool,
}

/// The camera in a scene.
#[derive(Component)]
pub struct SceneCamera;

#[derive(Resource, Default)]
pub struct Look {
    pub yaw: f32,
    /// Whether it has turned to where the player looks at the start.
    faces: bool,
    pub(crate) pitch: f32,
    first_person: bool,
    /// Where the mouse went lately.
    gesture: Vec2,
    /// The blow that is held back, and the guard.
    attack: Option<Way>,
    guard: Option<Way>,
    /// Seconds in which a movement of the mouse may still choose the blow.
    open: f32,
    /// The speed that the rider asks for, and where the horse looked before.
    asked: f32,
    faced: f32,
    /// How far the horse has turned without the eyes having followed yet.
    behind: f32,
    /// How far the camera is behind the eyes, if it was there before.
    arm: Option<f32>,
    /// The group that gets orders, the menu with them, and the seconds until
    /// that closes.
    group: i64,
    menu: OrderMenu,
    menu_open: f32,
}

/// What the player reads over a scene.
#[derive(Resource, Default)]
pub struct Message {
    /// The text, its color and the seconds that are left for it.
    lines: Vec<(String, [f32; 4], f32)>,
    /// How many messages of the campaign have been shown.
    heard: usize,
    /// How many are shown at once, where the module says.
    most: Option<usize>,
}

/// What the player stands before or looks at.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct Offered(pub Offer);

impl Message {
    /// Has nothing to say about what came before a new scene.
    fn begin(campaign: &Campaign) -> Self {
        let world = &campaign.0.host;
        let most = (world.module.ini).number("maximum_number_of_notification_messages");
        Self {
            heard: world.realm.messages.len(),
            most: most.map(|v| (v as usize).clamp(1, 100)),
            ..default()
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.tell(text, PALE, MESSAGE_SECONDS);
    }

    fn tell(&mut self, text: impl Into<String>, color: [f32; 4], seconds: f32) {
        let text = links::plain(&text.into());
        if self.lines.len() >= self.most.unwrap_or(MESSAGES) {
            self.lines.remove(0);
        }
        self.lines.push((text, color, seconds));
    }

    /// What the player reads now.
    #[cfg(test)]
    pub fn shown(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|l| l.0.as_str()).collect();
        lines.join("\n")
    }

    /// Shows what the campaign has told since the last time.
    fn follow(&mut self, messages: &[warhorn_world::realm::Message]) {
        // A window over the scene takes the campaign with it, and then there
        // is an empty one here, which says nothing about what was heard.
        if messages.is_empty() {
            return;
        }
        if messages.len() < self.heard {
            self.heard = self.heard.saturating_sub(FORGOTTEN).min(messages.len());
        }
        for message in &messages[self.heard..] {
            let color = message.color.map_or(PALE, |color| {
                let [r, g, b] = [16, 8, 0].map(|s| ((color >> s) & 0xff) as f32 / 255.0);
                [r, g, b, 1.0]
            });
            self.tell(message.text.clone(), color, MESSAGE_SECONDS);
        }
        self.heard = messages.len();
    }
}

/// Seconds that each frame took.
#[derive(Resource, Default)]
struct Frames(Vec<f32>);

/// What has happened so far, for the end of the battle.
#[derive(Resource, Debug, Default)]
pub struct Tally {
    /// Whether the end of the battle was told.
    told: bool,
    blows: u32,
    blow_damage: f32,
    stopped: u32,
    shots: u32,
    shot_hits: u32,
    shot_damage: f32,
    fled: u32,
}

impl Tally {
    fn count(&mut self, event: &Event) {
        match event {
            Event::Hit {
                damage,
                missile: true,
                ..
            } => {
                self.shot_hits += 1;
                self.shot_damage += damage;
            }
            Event::Hit { damage, .. } => {
                self.blows += 1;
                self.blow_damage += damage;
            }
            Event::Blocked { .. } => self.stopped += 1,
            Event::Shot(_) => self.shots += 1,
            Event::Fled(_) => self.fled += 1,
            Event::ShieldBroken(_)
            | Event::Down { .. }
            | Event::Mounted { .. }
            | Event::Dismounted { .. }
            | Event::PropHit { .. }
            | Event::Arrived { .. }
            | Event::ShieldHit { .. }
            | Event::Handled { .. }
            | Event::Landed { .. } => {}
        }
    }

    fn text(&self) -> String {
        let average = |sum: f32, count: u32| sum / count.max(1) as f32;
        format!(
            "{} blows hit for {:.0} damage on average, {} were stopped. {} of {} shots hit for \
             {:.0}. {} fled.",
            self.blows,
            average(self.blow_damage, self.blows),
            self.stopped,
            self.shot_hits,
            self.shots,
            average(self.shot_damage, self.shot_hits),
            self.fled
        )
    }
}

impl Plugin for BattlePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone())
            .init_resource::<Frames>()
            .insert_resource(Controls {
                active: true,
                follows_mouse: false,
                free_mouse: self.free_mouse,
            })
            .add_plugins((RigPlugin, ControlPlugin))
            .add_systems(Startup, open)
            .add_systems(Update, measure);
    }
}

/// Runs a fight in a scene and lets the player take part in it. Needs
/// [`Controls`].
pub struct ControlPlugin;

impl Plugin for ControlPlugin {
    fn build(&self, app: &mut App) {
        keys::hear(app);
        app.init_resource::<Look>()
            .init_resource::<Message>()
            .init_resource::<Tally>()
            .init_resource::<Hud>()
            .init_resource::<Offered>()
            .add_plugins((
                MissionPlugin,
                WalkerPlugin,
                GaitPlugin,
                FightPlugin,
                SettingsPlugin,
            ))
            .init_resource::<SceneMouse>()
            .add_systems(
                PreUpdate,
                (
                    scene_mouse::answer,
                    grab,
                    look,
                    command,
                    act,
                    // A campaign has more things for the key, see play.
                    saddle_key.run_if(not(resource_exists::<crate::play::Play>)),
                )
                    .chain()
                    .after(Listening),
            )
            .add_systems(
                Update,
                (view, oversee, scripted_camera, news, tell)
                    .chain()
                    .after(FiguresShown),
            )
            // After the triggers of the step, which must see a press that the
            // presentation closes on: they would open it again otherwise.
            .add_systems(FixedUpdate, over_the_scene.after(Walking));
    }
}

/// Puts a scene and those who are in it on the stage. The scene must have been
/// entered.
pub fn enact(
    stage: &mut Stage,
    catalog: &Catalog,
    campaign: &mut Campaign,
    loaded: &LoadedScene,
    muster: Muster,
    time: TimeOfDay,
    weather: Weather,
) {
    let news = Message::begin(campaign);
    let lens = stage.open(catalog, loaded, time, weather);
    let library = &stage.library;
    let solids = solid::spawn(&mut stage.commands, catalog, &library.data, loaded);
    for missing in &solids.missing {
        println!("  not solid: {missing}");
    }
    let mut fight = Fight::new(campaign, catalog, &stage.library, loaded, muster);
    let rains = matches!(weather.falls, Some((Fall::Rain, _)));
    fight.battle.rain = rains && !loaded.indoors;
    let paths = loaded.paths();
    let mesh = loaded.scene.ai_mesh.as_ref();
    if paths.is_empty() && mesh.is_some_and(|mesh| !mesh.faces.is_empty()) {
        println!("  the AI mesh belongs to another ground, people go straight");
    }
    // From behind the first side, for those who watch.
    let start = loaded.entry(0);
    let ahead = start.forward();
    let eyes = start.translation - ahead * 18.0 + Vec3::Y * 14.0;
    let projection = Projection::from(PerspectiveProjection {
        far: sky::far_plane(&catalog.module),
        near: 0.05,
        ..default()
    });
    let commands = &mut stage.commands;
    commands.insert_resource(fight);
    commands.insert_resource(paths);
    commands.insert_resource(loaded.limits());
    commands.insert_resource(Tally::default());
    commands.insert_resource(news);
    commands.insert_resource(Look {
        yaw: (-ahead.x).atan2(-ahead.z),
        group: EVERYONE,
        ..default()
    });
    let mut camera = commands.spawn((
        SceneEntity,
        SceneCamera,
        Camera3d::default(),
        projection,
        Transform::from_translation(eyes).looking_at(start.translation + ahead * 25.0, Vec3::Y),
    ));
    lens.put_on(&mut camera);
}

/// Makes lords of the parties that fight.
fn swear_in(campaign: &mut Campaign, muster: &Muster) {
    /// The slot with the kind of a party, and the kind of those that lords
    /// lead. Native and the modules made from it agree on that.
    const KIND: i64 = 0;
    const LORD: i64 = 13;
    let machine = &mut campaign.0;
    for (party, troops) in muster.parties.into_iter().zip(&muster.sides) {
        let faction = troops
            .first()
            .and_then(|(t, _)| machine.host.troop(*t).ok());
        let Some(faction) = faction.map(|t| t.faction) else {
            continue;
        };
        let known = usize::try_from(party).ok();
        if let Some(Some(party)) = known.and_then(|p| machine.host.parties.get_mut(p)) {
            party.faction = faction;
        }
        machine.host.enable(party);
        machine.state.slots.set(Kind::Party, party, KIND, LORD);
    }
    // The party that the player has met on the map.
    let enemy = muster.parties[1 - muster.player.unwrap_or(0)];
    let met = listing::global(&machine.host.module, "g_enemy_party");
    if let Some(met) = met.and_then(|g| machine.state.globals.get_mut(g)) {
        *met = enemy;
    }
}

fn open(
    mut stage: Stage,
    options: Res<BattlePlugin>,
    catalog: Res<Catalog>,
    mut campaign: ResMut<Campaign>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let loaded = match catalog.load(&stage.library.game, &options.scene) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("error: {error}");
            exit.write(AppExit::error());
            return;
        }
    };
    props::enter(&mut campaign, &catalog, &loaded, options.night);
    for party in options.muster.parties {
        let parties = &mut campaign.0.host.parties;
        let party = usize::try_from(party).ok().and_then(|p| parties.get_mut(p));
        if let Some(Some(party)) = party {
            party.morale = CALM;
        }
    }
    if options.lords {
        swear_in(&mut campaign, &options.muster);
    }
    let muster = options.muster.clone();
    let time = if options.night {
        TimeOfDay::Night
    } else {
        TimeOfDay::Day
    };
    let weather = options.weather;
    enact(
        &mut stage,
        &catalog,
        &mut campaign,
        &loaded,
        muster,
        time,
        weather,
    );
    window.title = format!("{} — {}", warhorn_vfs::ENGINE_NAME, loaded.id);
    if options.measure {
        window.resolution = WindowResolution::new(1920, 1080).with_scale_factor_override(1.0);
        window.present_mode = PresentMode::AutoNoVsync;
        window.position = WindowPosition::At(IVec2::ZERO);
    }
}

/// A click catches the mouse, Escape lets it go.
fn grab(
    controls: Res<Controls>,
    mouse: Res<SceneMouse>,
    fight: Option<Res<Fight>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut begun: Local<bool>,
) {
    // A presentation has the mouse, and it stays free.
    if mouse.is_taken() {
        return;
    }
    if controls.follows_mouse {
        let mode = if controls.active && !controls.free_mouse {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        if cursor.grab_mode != mode {
            (cursor.grab_mode, cursor.visible) = (mode, mode == CursorGrabMode::None);
        }
        return;
    }
    let begins = !*begun && !controls.free_mouse;
    *begun = true;
    let plays = fight.is_some_and(|f| f.player.is_some());
    let clicks = buttons.just_pressed(MouseButton::Left) && plays && !mouse.is_busy();
    if begins || clicks {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    } else if keys.just_pressed(KeyCode::Escape) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

fn look(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    controls: Res<Controls>,
    settings: Res<Settings>,
    campaign: Option<Res<Campaign>>,
    mouse: Res<SceneMouse>,
    mut look: ResMut<Look>,
) {
    if !controls.active {
        return;
    }
    // Nothing is seen out of the eyes while scripts hold the camera.
    let heeded = campaign.is_none_or(|c| {
        !c.0.host.stage.field.camera.is_manual() && c.0.host.heeds(keys::code(KeyCode::KeyR))
    });
    if keys.just_pressed(KeyCode::KeyR) && heeded {
        look.first_person = !look.first_person;
    }
    // What the mouse did a moment ago counts less and less.
    look.gesture *= (-8.0 * time.delta_secs()).exp();
    if mouse.holds_view() {
        look.gesture = Vec2::ZERO;
    } else if cursor.grab_mode != CursorGrabMode::None {
        look.gesture += motion.delta;
        let turn = motion.delta * MOUSE * settings.mouse();
        look.yaw -= turn.x;
        look.pitch = (look.pitch - turn.y).clamp(-STEEPEST_LOOK, STEEPEST_LOOK);
    }
}

/// The way that a movement of the mouse stands for.
fn gesture(motion: Vec2) -> Option<Way> {
    let motion = motion * Vec2::new(1.0, UPRIGHT);
    if motion.length() < GESTURE {
        return None;
    }
    Some(match motion.x.abs() > motion.y.abs() {
        true if motion.x > 0.0 => Way::Right,
        true => Way::Left,
        false if motion.y > 0.0 => Way::Thrust,
        false => Way::Over,
    })
}

/// The way that the keys for walking stand for.
fn by_keys(way: Vec2) -> Option<Way> {
    match (way.x, way.y) {
        (x, _) if x > 0.0 => Some(Way::Right),
        (x, _) if x < 0.0 => Some(Way::Left),
        (_, y) if y > 0.0 => Some(Way::Over),
        (_, y) if y < 0.0 => Some(Way::Thrust),
        _ => None,
    }
}

/// A blow from the side where the nearest enemy stands. The angle is an
/// estimate.
fn by_enemy(battle: &Battle, me: &Fighter, yaw: f32) -> Option<Way> {
    const NEAR: f32 = 6.0;
    const AHEAD: f32 = 0.12;
    let enemies = (battle.fighters.iter())
        .filter(|f| f.is_up() && !f.is_horse() && battle.are_enemies(me.team, f.team));
    let (_, way) = enemies
        .map(|f| (f.feet.distance(me.feet), f.feet - me.feet))
        .filter(|(far, _)| *far < NEAR)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let side = (Quat::from_rotation_y(-yaw) * way).normalize_or_zero().x;
    Some(match side {
        s if s > AHEAD => Way::Right,
        s if s < -AHEAD => Way::Left,
        _ => Way::Over,
    })
}

/// An order: its number, the key of its words in the menu, the usual words, and
/// the key of what the player calls.
type Command = (i64, &'static str, &'static str, &'static str);

/// The menus with the orders.
const MENUS: [(&str, &str, &[Command]); 3] = [
    (
        "ui_order_button_movement_orders",
        "Movement orders",
        &[
            (
                order::HOLD,
                "ui_order_button_hold_this_position",
                "Hold this position",
                "ui_hold_this_position_e_",
            ),
            (
                order::FOLLOW,
                "ui_order_button_follow_me",
                "Follow me",
                "ui_follow_me_e_",
            ),
            (
                order::CHARGE,
                "ui_order_button_charge",
                "Charge",
                "ui_charge_e_",
            ),
            (
                order::STAND_GROUND,
                "ui_order_button_stand_ground",
                "Stand ground",
                "",
            ),
            (
                order::RETREAT,
                "ui_order_button_retreat",
                "Retreat",
                "ui_retreat_e_",
            ),
            (
                order::ADVANCE,
                "ui_order_button_advance",
                "Advance ten paces",
                "",
            ),
            (
                order::FALL_BACK,
                "ui_order_button_fall_back",
                "Fall back ten paces",
                "",
            ),
        ],
    ),
    (
        "ui_order_button_formation_orders",
        "Formation orders",
        &[
            (
                order::SPREAD_OUT,
                "ui_order_button_spread_out",
                "Spread out",
                "",
            ),
            (
                order::STAND_CLOSER,
                "ui_order_button_stand_closer",
                "Stand closer",
                "",
            ),
            (
                order::MOUNT,
                "ui_order_button_mount_horses",
                "Mount horses",
                "",
            ),
            (order::DISMOUNT, "ui_order_button_dismount", "Dismount", ""),
        ],
    ),
    (
        "ui_order_button_fire_orders",
        "Fire orders",
        &[
            (
                order::HOLD_FIRE,
                "ui_order_button_hold_fire",
                "Hold your fire",
                "ui_hold_fire_e_",
            ),
            (
                order::FIRE_AT_WILL,
                "ui_order_button_fire_at_will",
                "Fire at will",
                "ui_fire_at_will_e_",
            ),
            (
                order::USE_BLUNT,
                "ui_order_button_use_blunt_weapons",
                "Use only blunt weapons",
                "",
            ),
            (
                order::USE_ANY,
                "ui_order_button_use_any_weapon",
                "Use weapons at will",
                "",
            ),
        ],
    ),
];

/// The keys that choose a line of an open menu.
const LINES: [KeyCode; 7] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
];
/// Seconds until a menu closes that nobody uses.
const MENU_SECONDS: f32 = 10.0;

/// Which menu with orders is open.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum OrderMenu {
    #[default]
    Closed,
    All,
    /// One of [`MENUS`].
    One(usize),
}

const GROUPS: [(KeyCode, i64, &str, &str); 4] = [
    (KeyCode::Digit0, EVERYONE, "ui_everyone", "Everyone"),
    (KeyCode::Digit1, 0, "ui_infantry", "Infantry"),
    (KeyCode::Digit2, 1, "ui_archers", "Archers"),
    (KeyCode::Digit3, 2, "ui_cavalry", "Cavalry"),
];

/// The words of the original for a key.
pub(crate) fn words(module: &Module, key: &str, usual: &str) -> String {
    let found = module.interface.get(key).map(|t| t.trim().to_owned());
    found.unwrap_or_else(|| usual.to_owned())
}

/// The lines of the menu that is open.
fn order_lines(module: &Module, menu: OrderMenu) -> Vec<(String, bool)> {
    let lines: Vec<(String, bool)> = match menu {
        OrderMenu::Closed => Vec::new(),
        OrderMenu::All => (MENUS.iter())
            .map(|(key, usual, _)| (words(module, key, usual), true))
            .collect(),
        OrderMenu::One(at) => (MENUS[at].2.iter())
            .map(|(_, key, usual, _)| (words(module, key, usual), true))
            .collect(),
    };
    let lines = lines.into_iter().enumerate();
    lines
        .map(|(at, (text, can))| (format!("F{} - {text}", at + 1), can))
        .collect()
}

/// Number keys choose a group and open the menu with the orders, whose lines are
/// chosen with F1 to F7. Backspace opens and closes it too.
fn command(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    catalog: Res<Catalog>,
    fight: Option<Res<Fight>>,
    mut campaign: ResMut<Campaign>,
    controls: Res<Controls>,
    mut look: ResMut<Look>,
    mut message: ResMut<Message>,
    mut mapped: Local<bool>,
) {
    look.menu_open -= time.delta_secs();
    let asked = std::mem::take(&mut campaign.0.host.ui.close_order_menu);
    // What the map of a battle chooses is what the keys then give orders to.
    if let Some(group) = campaign.0.host.ui.order_listener.take()
        && GROUPS.iter().any(|g| g.1 == group)
    {
        look.group = group;
    }
    if asked || look.menu_open <= 0.0 {
        look.menu = OrderMenu::Closed;
    }
    // The map of a battle that the scripts bring up for Backspace comes and
    // goes with the menu.
    let ui = &campaign.0.host.ui;
    let shown = (ui.presentation.as_ref()).is_some_and(|p| Some(p.id) == ui.over_scene);
    if std::mem::replace(&mut *mapped, shown) != shown {
        (look.menu, look.menu_open) = match shown {
            true => (OrderMenu::All, MENU_SECONDS),
            false => (OrderMenu::Closed, 0.0),
        };
    }
    let Some(fight) = fight.filter(|_| controls.active) else {
        return;
    };
    let player = fight.player.map(|p| &fight.battle.fighters[p]);
    let Some(player) = player.filter(|p| p.is_up()) else {
        look.menu = OrderMenu::Closed;
        return;
    };
    let module = &catalog.module;
    let heeded = |key: KeyCode| campaign.0.host.heeds(keys::code(key));
    let chosen = |g: &&(KeyCode, i64, &str, &str)| keys.just_pressed(g.0) && heeded(g.0);
    if let Some((_, group, key, usual)) = GROUPS.iter().find(chosen) {
        look.group = *group;
        (look.menu, look.menu_open) = (OrderMenu::All, MENU_SECONDS);
        let call = words(module, "ui_str_hear_me", "%s, hear me!");
        message.say(fill(&call, &[&words(module, key, usual)]));
    }
    if keys.just_pressed(KeyCode::Backspace) && heeded(KeyCode::Backspace) {
        look.menu = if look.menu == OrderMenu::Closed {
            OrderMenu::All
        } else {
            OrderMenu::Closed
        };
        look.menu_open = MENU_SECONDS;
    }
    let line = LINES
        .iter()
        .position(|k| keys.just_pressed(*k) && heeded(*k));
    let Some(line) = line else {
        return;
    };
    let OrderMenu::One(menu) = look.menu else {
        if line < MENUS.len() {
            (look.menu, look.menu_open) = (OrderMenu::One(line), MENU_SECONDS);
        } else {
            // A key without a line closes it: Diplomacy draws menus of its
            // own at the same place for F4 and up. An estimate.
            look.menu = OrderMenu::Closed;
        }
        return;
    };
    let chosen = MENUS[menu].2.get(line);
    let Some(&(what, key, usual, call)) = chosen else {
        return;
    };
    look.menu = OrderMenu::Closed;
    let field = &mut campaign.0.host.stage.field;
    field.order(player.team, look.group, what);
    if what == order::HOLD {
        let place = props::standing(player.feet, look.yaw);
        field.place(player.team, look.group, place);
    }
    let group = GROUPS.iter().find(|g| g.1 == look.group);
    let group = group.map_or_else(String::new, |g| words(module, g.2, g.3));
    let usual = format!("%s, {}!", words(module, key, usual).to_lowercase());
    message.say(fill(&words(module, call, &usual), &[&group]));
}
/// What the action key does about horses now: get off the own one, or on one
/// that stands next to the player.
pub(crate) fn saddle_for(battle: &Battle, player: usize) -> Option<Saddle> {
    let me = battle.fighters.get(player).filter(|f| f.is_up())?;
    if me.is_rider() {
        battle.can_dismount(player).then_some(Saddle::Off)
    } else {
        battle.horse_in_reach(player).map(Saddle::On)
    }
}

/// F takes up what the player looks at, or gets on a horse and off it.
fn saddle_key(
    keys: Res<ButtonInput<KeyCode>>,
    catalog: Res<Catalog>,
    fight: Option<ResMut<Fight>>,
    controls: Res<Controls>,
    campaign: Option<Res<Campaign>>,
    camera: Query<&Transform, With<SceneCamera>>,
) {
    let heeded = campaign
        .as_ref()
        .is_none_or(|c| c.0.host.heeds(keys::code(KeyCode::KeyF)));
    if !controls.active || !keys.just_pressed(KeyCode::KeyF) || !heeded {
        return;
    }
    let Some(mut fight) = fight else { return };
    let Some(index) = fight.player else { return };
    let lying = campaign
        .as_ref()
        .zip(camera.iter().next())
        .and_then(|(c, camera)| {
            let (from, toward) = (camera.translation, *camera.forward());
            fight.thing_seen(c, &catalog.module, index, from, toward)
        });
    if let Some((thing, true)) = lying {
        fight.battle.fighters[index].wish.take = Some(thing);
        return;
    }
    let wanted = saddle_for(&fight.battle, index);
    if wanted.is_some() {
        fight.battle.fighters[index].wish.saddle = wanted;
    }
}

/// Turns keys and the mouse into what the fighter of the player wants.
fn act(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mouse: Res<SceneMouse>,
    scroll: Res<AccumulatedMouseScroll>,
    fight: Option<ResMut<Fight>>,
    controls: Res<Controls>,
    campaign: Option<Res<Campaign>>,
    catalog: Res<Catalog>,
    steeds: Query<&Walker>,
    settings: Res<Settings>,
    mut look: ResMut<Look>,
    mut message: ResMut<Message>,
) {
    let Some(mut fight) = fight.filter(|_| controls.active) else {
        return;
    };
    let Some(index) = fight.player else { return };
    // Fighters know where their horse looked a tick ago. To steer by that would
    // turn it back and forth for ever.
    let course = (fight.battle.fighters[index].partner)
        .and_then(|horse| steeds.get(fight.body(horse)?).ok())
        .map(|walker| walker.yaw);
    let turned = std::mem::take(&mut fight.turned);
    let battle = &mut fight.battle;
    if !std::mem::replace(&mut look.faces, true) || turned {
        look.yaw = battle.fighters[index].yaw;
        look.faced = look.yaw;
    }
    // Keys that scripts have omitted or taken do nothing here.
    let world = campaign.as_ref().map(|c| &c.0.host);
    let heeds = |code| world.is_none_or(|w| w.heeds(code));
    let held = |a: KeyCode, b: KeyCode| {
        let down = |k| keys.pressed(k) && heeds(keys::code(k));
        f32::from(down(a) || down(b))
    };
    let way = Vec2::new(
        held(KeyCode::KeyD, KeyCode::ArrowRight) - held(KeyCode::KeyA, KeyCode::ArrowLeft),
        held(KeyCode::KeyW, KeyCode::ArrowUp) - held(KeyCode::KeyS, KeyCode::ArrowDown),
    );

    let me = &battle.fighters[index];
    if me.pinned {
        // Whom scripts hold in place for a show, the keys do not disturb.
        battle.fighters[index].wish = Wish {
            yaw: me.yaw,
            ..Wish::default()
        };
        return;
    }
    let mut wish = me.wish;
    // The keys for kicking, the other form of a weapon and letting it go.
    let pressed = |key: KeyCode| keys.just_pressed(key) && heeds(keys::code(key));
    wish.kick |= pressed(KeyCode::KeyE);
    wish.switch |= pressed(KeyCode::KeyX);
    wish.drop |= pressed(KeyCode::KeyG);
    let guards = buttons.just_pressed(MouseButton::Right) && heeds(RIGHT_BUTTON);
    if guards && !mouse.is_busy() && me.weapon().says_no_block && !me.has_shield() {
        let said = "Can't be used to block";
        message.say(words(&catalog.module, "ui_cant_be_used_to_block", said));
    }
    if buttons.pressed(MouseButton::Right) && heeds(RIGHT_BUTTON) && !mouse.is_busy() {
        // Without a gesture, the guard goes where the blow comes from.
        let threat = (battle.fighters.iter())
            .filter(|f| f.is_up() && battle.are_enemies(me.team, f.team))
            .filter_map(|f| match f.act {
                Act::Ready(way) | Act::Release { way, spent: false } => Some((f, way)),
                _ => None,
            })
            .map(|(f, way)| (f.feet.distance(me.feet), way))
            .filter(|(distance, _)| *distance < 4.0)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let first = look.guard.is_none();
        let wanted = match settings.get(Id::Block) {
            0 => gesture(look.gesture).or(threat.map(|(_, way)| way.answer())),
            1 => gesture(look.gesture),
            2 => gesture(-look.gesture),
            _ => by_keys(way),
        };
        look.guard = match (first, wanted) {
            (_, Some(way)) => Some(way),
            (true, None) => Some(Way::Over),
            (false, None) => look.guard,
        };
        look.attack = None;
    } else {
        look.guard = None;
    }
    let aimed = |look: &Look| match settings.get(Id::Attack) {
        0 => by_enemy(battle, me, look.yaw),
        1 => gesture(look.gesture),
        2 => gesture(-look.gesture),
        _ => by_keys(way),
    };
    // While a presentation has the mouse, its buttons are not for the fight.
    let strikes = heeds(LEFT_BUTTON) && !mouse.is_busy();
    if strikes && buttons.just_pressed(MouseButton::Left) && look.guard.is_none() {
        let way = aimed(&look);
        look.open = if way.is_some() { 0.0 } else { REDIRECT };
        look.attack = way.or(Some(Way::Right));
    } else if strikes && buttons.pressed(MouseButton::Left) {
        look.open -= time.delta_secs();
        // The mouse may move only after the click.
        if look.open > 0.0
            && look.attack.is_some()
            && let Some(way) = aimed(&look)
        {
            (look.attack, look.open) = (Some(way), 0.0);
        }
    } else {
        look.attack = None;
    }
    (wish.attack, wish.guard) = (look.attack, look.guard);

    // The wheel goes through the weapons, unless a script has omitted it.
    let turned = if scroll.delta.y > 0.0 {
        WHEEL_UP
    } else {
        WHEEL_DOWN
    };
    let turns = scroll.delta.y != 0.0 && heeds(turned) && !mouse.is_busy();
    let step = scroll.delta.y.signum() * f32::from(turns);
    let count = me.gear.weapons.len();
    if step != 0.0 && count > 0 {
        let now = me.held.unwrap_or(0) as i64;
        wish.weapon = Some((now + step as i64).rem_euclid(count as i64) as usize);
    } else if wish.weapon == me.held {
        wish.weapon = None;
    }

    let raised = if me.weapon().shot.is_some() && !look.first_person {
        RAISED
    } else {
        0.0
    };
    wish.pitch = look.pitch + raised;
    wish.yaw = look.yaw;
    wish.jump = keys.pressed(KeyCode::Space) && heeds(keys::code(KeyCode::Space));
    if let Some(horse) = me.partner {
        let (horse, seconds) = (&battle.fighters[horse], time.delta_secs());
        let speed = horse.velocity.dot(horse.forward());
        look.asked = look.asked.clamp(speed - 1.5, speed + 1.5);
        look.asked += way.y * Build::HORSE.acceleration * seconds;
        let backs = way.y < 0.0 && speed < 0.3;
        look.asked = look.asked.max(if backs { -BACKING } else { 0.0 });
        if way.y == 0.0 && look.asked < SLOWEST {
            look.asked = 0.0;
        }
        (wish.ride, wish.heading) = (look.asked, course.unwrap_or(horse.yaw) - way.x);
        wish.jump &= speed > 1.0;
    } else {
        // Backwards they are slower by as much as their steps are.
        let speed = RUN * gait::pace(way, true) / gait::pace(Vec2::Y, true);
        let way = way.normalize_or_zero() * speed;
        wish.velocity = Quat::from_rotation_y(look.yaw) * Vec3::new(way.x, 0.0, -way.y);
    }
    battle.fighters[index].wish = wish;
}

/// The camera while nobody flies it.
type Eye<'w, 's> =
    Query<'w, 's, (Entity, &'static mut Transform), (With<SceneCamera>, Without<FreeCamera>)>;
type Bodies<'w, 's> = Query<
    'w,
    's,
    (&'static Transform, &'static mut Visibility, Has<Rides>),
    (With<Walker>, Without<SceneCamera>),
>;

/// Keeps the battle in sight of those who watch, until they take the camera.
fn oversee(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    solid: Solid,
    fight: Option<Res<Fight>>,
    mut camera: Eye,
    mut seen: Local<Option<(Vec3, f32)>>,
) {
    let Some(fight) = fight.filter(|f| f.player.is_none() && f.has_begun()) else {
        return;
    };
    let Ok((entity, mut camera)) = camera.single_mut() else {
        return;
    };
    let moves = [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD];
    if buttons.pressed(MouseButton::Right) || keys.any_pressed(moves) {
        commands.entity(entity).insert(FreeCamera { speed: 12.0 });
        return;
    }
    let up = (fight.battle.fighters.iter()).filter(|f| f.is_up() && !f.is_horse());
    let places: Vec<Vec3> = up.map(|f| f.feet).collect();
    if places.is_empty() {
        return;
    }
    let middle = places.iter().sum::<Vec3>() / places.len() as f32;
    let spread = places.iter().map(|p| p.distance(middle)).sum::<f32>() / places.len() as f32;
    let far = (spread * 1.6).clamp(7.0, 45.0);
    let (at, distance) = seen.get_or_insert((middle, far));
    let slowly = 1.0 - (-0.8 * time.delta_secs()).exp();
    *at = at.lerp(middle, slowly);
    *distance += (far - *distance) * slowly;
    // A hill may lie between the armies.
    let above = solid
        .hit(at.with_y(at.y + HILL), *at)
        .map_or(0.0, |d| HILL - d);
    let from = *at + Vec3::Y * (above + 1.5);
    let arm = Quat::from_rotation_y(0.9) * Vec3::new(0.0, 0.45, 1.0).normalize() * *distance;
    let room = solid.between(from, from + arm, CAMERA_SIZE);
    let length = room.unwrap_or(arm.length()).max(3.0);
    camera.translation = from + arm.normalize() * length;
    camera.look_at(from - Vec3::Y * 0.5, Vec3::Y);
}

/// How many meters farther than usual the camera is after the presses of this
/// frame: plus moves it away and minus back, where the module allows it with
/// `can_adjust_camera_distance`. The steps and the limits are estimates, and
/// which key moves which way in the original is not known.
fn moved(
    distance: f32,
    module: Option<&Module>,
    keys: &ButtonInput<KeyCode>,
    heeds: impl Fn(i64) -> bool,
) -> f32 {
    const STEP: f32 = 0.5;
    const LIMITS: [f32; 2] = [-1.5, 4.0];
    let allowed = module.and_then(|m| m.ini.flag("can_adjust_camera_distance"));
    if !allowed.unwrap_or(false) {
        return 0.0;
    }
    let mut out = distance;
    let pressed =
        |all: [KeyCode; 2]| (all.into_iter()).any(|k| keys.just_pressed(k) && heeds(keys::code(k)));
    if pressed([KeyCode::Equal, KeyCode::NumpadAdd]) {
        out += STEP;
    }
    if pressed([KeyCode::Minus, KeyCode::NumpadSubtract]) {
        out -= STEP;
    }
    out.clamp(LIMITS[0], LIMITS[1])
}

/// The color that a script lays over the picture.
#[derive(Component)]
struct Veil;

/// The camera as scripts have it: a place of the scene in the axes of the
/// original, right, forward and up.
fn as_position(camera: &Transform) -> Position {
    let (right, up, back) = (camera.right(), camera.up(), camera.back());
    Position {
        axes: [from_bevy(*right), from_bevy(-*back), from_bevy(*up)],
        origin: from_bevy(camera.translation),
        ..Position::default()
    }
}

fn seen_from(place: &Position) -> Transform {
    let [right, forward, up] = place.axes.map(warhorn_render::to_bevy_vec);
    let turn = Mat3::from_cols(right, up, -forward);
    Transform::from_translation(warhorn_render::to_bevy_vec(place.origin))
        .with_rotation(Quat::from_mat3(&turn))
}

type ScriptedEye<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        &'static Projection,
        Has<FreeCamera>,
    ),
    With<SceneCamera>,
>;

/// Lets the scripts have the camera while they want it, tells them where the
/// usual one is while they do not, and lays their color over the picture.
fn scripted_camera(
    mut commands: Commands,
    fight: Option<Res<Fight>>,
    campaign: Option<ResMut<Campaign>>,
    look: Res<Look>,
    motion: Res<AccumulatedMouseMotion>,
    mouse: Res<SceneMouse>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut camera: ScriptedEye,
    mut bodies: Query<&mut Visibility, With<Walker>>,
    mut veil: Query<(Entity, &mut BackgroundColor), With<Veil>>,
) {
    let (Some(fight), Some(mut campaign)) = (fight.filter(|f| !f.paused), campaign) else {
        return;
    };
    let Ok((entity, mut transform, projection, flies)) = camera.single_mut() else {
        return;
    };
    // In a scene the mouse is held in the middle of the screen, and scripts
    // see how far it has been moved from there in this frame.
    let width = window.single().map_or(1.0, |w| w.width().max(1.0));
    let moved = motion.delta / width;
    // While a presentation has the mouse, it is where the cursor is.
    if !mouse.is_taken() {
        campaign.0.host.ui.mouse = [0.5 + moved.x, 0.375 - moved.y];
    }
    let field = &mut campaign.0.host.stage.field;
    let now = field.seconds;
    field.camera.first_person = look.first_person;
    if let Projection::Perspective(lens) = projection {
        let high = (lens.fov / 2.0).tan();
        field.camera.view = [high * lens.aspect_ratio, high];
    }
    if field.camera.is_manual() {
        *transform = seen_from(&field.camera.place(now));
        if flies {
            commands.entity(entity).remove::<FreeCamera>();
        }
        // The fighter of the player is seen, also with the eyes as the usual view.
        if let Some(mut body) =
            (fight.player.and_then(|p| fight.body(p))).and_then(|body| bodies.get_mut(body).ok())
        {
            body.set_if_neq(Visibility::Inherited);
        }
    } else {
        field.camera.follows(as_position(&transform));
    }
    let [red, green, blue, alpha] = field.camera.color(now);
    let color = Color::srgba(red, green, blue, alpha);
    match veil.single_mut() {
        Ok((_, mut shown)) => {
            shown.set_if_neq(BackgroundColor(color));
        }
        Err(_) if alpha > 0.0 => {
            commands.spawn((
                SceneEntity,
                Veil,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..Node::default()
                },
                // Words and windows stay above it.
                GlobalZIndex(-1),
                BackgroundColor(color),
            ));
        }
        Err(_) => {}
    }
}

/// The camera looks over the shoulder of the player, or out of the eyes.
pub fn view(
    mut commands: Commands,
    time: Res<Time>,
    solid: Solid,
    fight: Option<Res<Fight>>,
    settings: Res<Settings>,
    mut look: ResMut<Look>,
    mut bodies: Bodies,
    mut camera: Eye,
    catalog: Option<Res<Catalog>>,
    campaign: Option<Res<Campaign>>,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut distance: Local<f32>,
) {
    let Some(fight) = fight else { return };
    if controls.active {
        let module = catalog.as_ref().map(|c| &*c.module);
        let world = campaign.as_ref().map(|c| &c.0.host);
        let heeds = |code| world.is_none_or(|w| w.heeds(code));
        *distance = moved(*distance, module, &keys, heeds);
    }
    let (Some(player), Ok((entity, mut camera))) = (fight.player, camera.single_mut()) else {
        return;
    };
    let Some((place, mut visibility, rides)) =
        fight.body(player).and_then(|b| bodies.get_mut(b).ok())
    else {
        return;
    };
    if !fight.battle.fighters[player].is_up() {
        // Those who have fallen may watch the rest.
        *visibility = Visibility::Inherited;
        commands.entity(entity).insert(FreeCamera { speed: 8.0 });
        return;
    }
    // The eyes turn with the horse as it is seen in this frame. Its fighter
    // turns only when time passes for the battle, which would shake the view.
    let faces = place.rotation.to_euler(EulerRot::YXZ).0;
    if rides {
        // A horse begins and ends a turn at once, which the eyes soften.
        let turned = look.behind + angle_between(look.faced, faces);
        look.behind = turned * (-FOLLOWING * time.delta_secs()).exp();
        let shoots = fight.battle.fighters[player].weapon().shot.is_some();
        let follows = match settings.get(Id::TurnWithHorse) {
            0 => false,
            1 => shoots,
            2 => !shoots,
            _ => true,
        };
        if follows || !look.first_person {
            look.yaw += turned - look.behind;
        }
    }
    look.faced = faces;
    let turn = Quat::from_euler(EulerRot::YXZ, look.yaw, look.pitch, 0.0);
    let height = if rides { RIDER_EYES } else { EYES };
    let eyes = place.translation + Vec3::Y * height;
    camera.rotation = turn;
    let shown = if look.first_person {
        camera.translation = eyes;
        Visibility::Hidden
    } else {
        let over = solid.between(eyes, eyes + Vec3::Y * OVER_HEAD, CAMERA_SIZE);
        let pivot = eyes + Vec3::Y * over.unwrap_or(OVER_HEAD);
        let arm = turn * Vec3::Z * (ARM[usize::from(rides)] + *distance);
        let room = solid.between(pivot, pivot + arm, CAMERA_SIZE);
        let room = room.unwrap_or(arm.length());
        // Trees that pass between them must not throw the camera about.
        let before = look.arm.unwrap_or(room);
        let speed = if room < before { DRAWN_IN } else { LET_OUT };
        let length = room + (before - room) * (-speed * time.delta_secs()).exp();
        look.arm = Some(length);
        camera.translation = pivot + arm.normalize() * length;
        if length < NEAREST {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    };
    visibility.set_if_neq(shown);
}

/// Tells what happened to the player and to the battle.
pub fn news(
    catalog: Res<Catalog>,
    fight: Option<ResMut<Fight>>,
    campaign: Res<Campaign>,
    settings: Res<Settings>,
    mut message: ResMut<Message>,
    mut tally: ResMut<Tally>,
) {
    let Some(mut fight) = fight else { return };
    let events = std::mem::take(&mut fight.news);
    let battle = &fight.battle;
    let name = |index: usize| {
        let fighter = &battle.fighters[index];
        let troop = usize::try_from(fighter.troop).ok();
        match troop.and_then(|t| catalog.module.troops.get(t)) {
            _ if fighter.is_horse() => "a horse".to_owned(),
            Some(troop) => troop.name.replace('_', " "),
            None => "someone".to_owned(),
        }
    };
    let module = &catalog.module;
    let say = |key: &str, usual: &str, value: &dyn std::fmt::Display| {
        fill(&words(module, key, usual), &[value])
    };
    let me = fight.player;
    let my_horse = me.and_then(|m| battle.fighters[m].partner);
    let reports = settings.has(Id::ReportDamage);
    for event in events {
        tally.count(&event);
        match event {
            Event::Hit {
                attacker,
                victim,
                damage,
                missile,
                place,
                ..
            } if Some(attacker) == me => {
                let target = &battle.fighters[victim];
                let shooter = &battle.fighters[attacker];
                let damage = damage.round() as i64;
                let text = if target.is_horse() {
                    say(
                        "ui_delivered_number_damage_to_horse",
                        "Delivered %d damage to horse.",
                        &damage,
                    )
                } else {
                    say(
                        "ui_delivered_number_damage",
                        "Delivered %d damage.",
                        &damage,
                    )
                };
                if reports {
                    message.say(text);
                }
                if missile && settings.has(Id::ReportShots) {
                    let far = (shooter.feet.distance(place) / EASY_SHOT).max(1.0);
                    let difficulty = far + target.velocity.length() * MOVING_TARGET;
                    let text = say("ui_shot_difficulty", "Shot difficulty: %2.1f", &difficulty);
                    message.tell(text, GREY, MESSAGE_SECONDS);
                }
                if target.team == shooter.team && !target.is_horse() {
                    message.say(words(
                        module,
                        "ui_you_hit_a_friendly_troop",
                        "You hit a friendly troop!",
                    ));
                }
            }
            Event::Hit { victim, damage, .. } if reports && Some(victim) == me => {
                let damage = damage.round() as i64;
                message.say(say(
                    "ui_received_number_damage",
                    "Received %d damage.",
                    &damage,
                ));
            }
            Event::Hit { victim, damage, .. } if reports && Some(victim) == my_horse => {
                let damage = damage.round() as i64;
                message.say(say(
                    "ui_horse_received_number_damage",
                    "Horse received %d damage.",
                    &damage,
                ));
            }
            Event::ShieldBroken(owner) if Some(owner) == me => {
                message.say("Your shield breaks.");
            }
            Event::Handled {
                fighter,
                dropped,
                taken,
            } if Some(fighter) == me => {
                let item = |number: Option<i64>| {
                    let number = usize::try_from(number?).ok()?;
                    let item = catalog.module.items.get(number)?;
                    Some(item.name.replace('_', " "))
                };
                let (key, usual, named) = match (item(dropped), item(taken)) {
                    (Some(a), Some(b)) => (
                        "ui_dropping_picking_up",
                        "Dropping %s; picking up %s.",
                        vec![a, b],
                    ),
                    (Some(a), None) => ("ui_dropping", "Dropping %s.", vec![a]),
                    (None, Some(b)) => ("ui_picking_up", "Picking up %s.", vec![b]),
                    (None, None) => continue,
                };
                let named: Vec<&dyn std::fmt::Display> =
                    named.iter().map(|n| n as &dyn std::fmt::Display).collect();
                message.say(fill(&words(module, key, usual), &named));
            }
            Event::Down { victim, .. } if Some(victim) == my_horse => {
                message.say(words(module, "ui_horse_fell_dead", "Horse fell dead..."));
            }
            Event::Down {
                victim,
                killer: Some(killer),
                fate,
            } if !battle.fighters[victim].is_horse() => {
                // A horse kills for its rider.
                let rider = (battle.fighters[killer].partner)
                    .filter(|_| battle.fighters[killer].is_horse())
                    .unwrap_or(killer);
                let (key, usual) = if fate == Fate::Wounded {
                    (
                        "ui_value_knocked_unconscious_by_value",
                        "%s knocked unconscious by %s.",
                    )
                } else {
                    ("ui_value_killed_by_value", "%s killed by %s.")
                };
                let text = words(module, key, usual);
                message.say(fill(&text, &[&name(victim), &name(rider)]));
            }
            _ => {}
        }
    }
    let messages = &campaign.0.host.realm.messages;
    if !fight.paused {
        message.follow(messages);
    }
    if let Some(outcome) = &fight.mission.outcome
        && !fight.mission.is_of_campaign()
        && !std::mem::replace(&mut tally.told, true)
    {
        let losses = |side: i64| {
            let people = battle.fighters.iter().filter(|f| !f.is_horse());
            let mine = people.filter(|f| f.team % 2 == side);
            let (all, fallen) = mine.fold((0, 0), |(all, fallen), f| {
                (all + 1, fallen + u32::from(!f.is_up()))
            });
            format!("{fallen} of {all}")
        };
        let winner = match outcome.winner {
            Some(0) => "Side A wins",
            Some(_) => "Side B wins",
            None => "Nobody wins",
        };
        let text = format!(
            "{winner} after {:.0} seconds. Out of the fight: {} of A, {} of B.",
            outcome.seconds,
            losses(0),
            losses(1)
        );
        println!("{text}\n{}", tally.text());
        message.tell(text, PALE, f32::MAX);
    }
}

/// Shows how the player is, and what is told.
fn tell(
    time: Res<Time>,
    catalog: Res<Catalog>,
    look: Res<Look>,
    campaign: Res<Campaign>,
    settings: Res<Settings>,
    fight: Option<Res<Fight>>,
    camera: Query<&Transform, With<SceneCamera>>,
    sight: Sight,
    mouse: Res<SceneMouse>,
    offered: Res<Offered>,
    mut message: ResMut<Message>,
    mut hud: ResMut<Hud>,
) {
    let Some(fight) = fight.filter(|f| !f.paused) else {
        // Nothing is written over other screens.
        hud.set_if_neq(Hud::default());
        return;
    };
    let battle = &fight.battle;
    let mut now = Hud {
        offer: offered.0.clone(),
        ..Hud::default()
    };
    if let Some(hint) = &campaign.0.host.ui.hint {
        now.hint.clone_from(hint);
    } else if !fight.mission.is_of_campaign() {
        now.hint = format!("A {}   B {}", battle.standing(0), battle.standing(1));
    }
    // The bars are about the player, and a camera of the scripts is not. That is
    // an estimate.
    let field = &campaign.0.host.stage.field;
    let own = fight.player.filter(|_| !field.camera.is_manual());
    if let Some(me) = own.map(|p| &battle.fighters[p]) {
        let part = |health: f32, full: f32| (health / full.max(1.0)).clamp(0.0, 1.0);
        now.health = Some(part(me.health, me.full));
        if let Some(horse) = me.partner {
            let horse = &battle.fighters[horse];
            now.horse = Some(part(horse.health, horse.full));
        }
        let shield = me.gear.shield.as_ref();
        now.shield = shield.map(|s| part(s.hit_points, s.full));
        let feed = me.held.and_then(|h| me.gear.ammunition.get(h)?.as_ref());
        now.shots = feed.map(|f| f.left);
        if let Some(shot) = me.weapon().shot.filter(|_| me.is_up()) {
            now.empty = shot.reloads && !me.loaded;
            // Arrows are too thin for a picture.
            let item = feed.filter(|_| me.weapon().shooting != Style::Bow);
            let item = item.and_then(|f| catalog.module.items.get(usize::try_from(f.item).ok()?));
            now.missile = item.and_then(mesh).map(str::to_owned);
            let spread = (me.spread() * 200.0).round() / 200.0;
            now.aim = settings.has(Id::ShowReticle).then_some(spread);
        } else if settings.has(Id::ShowAttack) {
            now.way = look.attack.or(look.guard).map(|way| match way {
                Way::Right => [1, 0],
                Way::Left => [-1, 0],
                Way::Over => [0, 1],
                Way::Thrust => [0, -1],
            });
        }
    }
    // The bar of what the player stands before and looks at.
    let player = own.map(|m| &battle.fighters[m]);
    now.prop = player.filter(|me| me.is_up()).and_then(|me| {
        let eyes = camera.single().ok()?;
        let found = sight.first(eyes.translation, eyes.forward(), PROP_BAR_SIGHT)?;
        prop_bar(&campaign, found.known.prop?, me.feet)
    });
    for line in &mut message.lines {
        line.2 -= time.delta_secs();
    }
    message.lines.retain(|line| line.2 > 0.0);
    let lines = message.lines.iter();
    now.said = lines
        .map(|(text, color, _)| (text.clone(), *color))
        .collect();
    let shown = campaign.0.host.ui.presentation.as_ref();
    now.presentation = shown.filter(|p| p.over_scene).cloned();
    now.pointer = mouse.point;
    // The map of a battle has its own buttons where the lines with the groups
    // of orders stand, so those are not drawn under it; the lines of one group
    // are, once a key has asked for them. An estimate.
    let menu = match look.menu {
        OrderMenu::All if mouse.is_taken() => OrderMenu::Closed,
        menu => menu,
    };
    now.orders = order_lines(&catalog.module, menu);
    hud.set_if_neq(now);
}
/// Runs the presentations that only show something, while the scene goes on.
fn over_the_scene(
    time: Res<Time>,
    mut campaign: ResMut<Campaign>,
    fight: Option<Res<Fight>>,
    // Hundredths of a second that have not been handed on yet.
    mut left: Local<f32>,
) {
    // Otherwise the campaign is with the screens.
    if !fight.is_some_and(|f| !f.paused) {
        return;
    }
    *left += time.delta_secs() * 100.0;
    let hundredths = left.floor();
    *left -= hundredths;
    overlays::over_the_scene(&mut campaign.0, hundredths as i64);
}
/// What the bar of a scene prop shows to a player who stands at `feet` and
/// looks at it, if it has one, and the words below it, which are the same for
/// every prop.
fn prop_bar(campaign: &Campaign, prop: usize, feet: Vec3) -> Option<(f32, String)> {
    let world = &campaign.0.host;
    let prop = world.stage.props.get(prop)?;
    let kind = world
        .module
        .scene_props
        .get(usize::try_from(prop.kind).ok()?)?;
    let place = warhorn_render::to_bevy_vec(prop.position.origin);
    let distance = (place - feet).with_y(0.0).length();
    let shows = shows_bar(kind, distance) && prop.full > 0;
    let below = words(
        &world.module,
        "ui_destructible_target",
        "Destructible target",
    );
    shows.then(|| (prop.hit_points as f32 / prop.full as f32, below))
}

/// Counts frames from the first blow to the last, and then tells about them.
fn measure(
    options: Res<BattlePlugin>,
    time: Res<Time<Real>>,
    fight: Option<Res<Fight>>,
    mut frames: ResMut<Frames>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(fight) = fight.filter(|_| options.measure) else {
        return;
    };
    // The first seconds go into shaders and textures.
    if fight.battle.seconds > 2.0 {
        frames.0.push(time.delta_secs());
    }
    if fight.mission.outcome.is_none() {
        return;
    }
    let mut sorted = frames.0.clone();
    sorted.sort_by(f32::total_cmp);
    let total: f32 = sorted.iter().sum();
    let at = |part: f32| sorted[((sorted.len() - 1) as f32 * part) as usize] * 1000.0;
    println!(
        "{} frames, {:.0} fps on average; milliseconds: {:.1} usually, {:.1} for the slowest \
         hundredth, {:.1} at most",
        sorted.len(),
        sorted.len() as f32 / total,
        at(0.5),
        at(0.99),
        at(1.0)
    );
    exit.write(AppExit::Success);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use bevy::time::TimeUpdateStrategy;
    use warhorn_ui::Action;
    use warhorn_world::agents::riding;

    #[test]
    fn module_ini_lets_plus_and_minus_move_the_camera() {
        let module = |text: &str| Module {
            ini: warhorn_formats::ini::ModuleIni::parse(text),
            ..Module::default()
        };
        let pressed = |key| {
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(key);
            keys
        };
        let allows = module("can_adjust_camera_distance = 1");
        let (plus, minus) = (pressed(KeyCode::Equal), pressed(KeyCode::NumpadSubtract));
        assert_eq!(moved(0.0, Some(&allows), &plus, |_| true), 0.5);
        assert_eq!(moved(0.0, Some(&allows), &minus, |_| true), -0.5);
        assert_eq!(moved(4.0, Some(&allows), &plus, |_| true), 4.0);
        assert_eq!(moved(0.0, Some(&module("")), &plus, |_| true), 0.0);
        assert_eq!(moved(0.0, None, &plus, |_| true), 0.0);
    }

    #[test]
    fn module_ini_says_how_many_messages_are_shown() {
        let filled = |most| {
            let mut message = Message { most, ..default() };
            for at in 0..20 {
                message.say(format!("{at}"));
            }
            message.shown().lines().count()
        };
        assert_eq!(filled(Some(4)), 4);
        assert_eq!(filled(None), MESSAGES);
    }

    fn battle(scene: &str, a: &str, b: &str, change: impl FnOnce(&mut Options)) -> App {
        battle_of("Native", scene, a, b, change)
    }

    fn battle_of(
        module: &str,
        scene: &str,
        a: &str,
        b: &str,
        change: impl FnOnce(&mut Options),
    ) -> App {
        let (mut app, game, catalog) = testing::with_module(module);
        let mut options = Options {
            scene: scene.into(),
            a: a.split(' ').map(str::to_owned).collect(),
            b: b.split(' ').map(str::to_owned).collect(),
            player: Side::A,
            watch: true,
            mission: None,
            size: 200,
            seed: 1,
            measure: false,
            lords: false,
            night: false,
            weather: WeatherOptions::default(),
        };
        change(&mut options);
        let plugin = prepare(&catalog, &game, &options, true).unwrap();
        app.insert_resource(catalog).add_plugins(plugin);
        testing::begin(&mut app);
        app
    }

    /// Runs until somebody has won or the seconds are over. Returns who.
    fn fight(app: &mut App, seconds: f32) -> Option<i64> {
        for _ in 0..(seconds * 60.0) as u32 {
            app.update();
            if app.world().resource::<Fight>().mission.outcome.is_some() {
                break;
            }
        }
        let fight = app.world().resource::<Fight>();
        fight.mission.outcome.as_ref().and_then(|o| o.winner)
    }

    #[test]
    #[ignore = "needs the game"]
    fn the_console_looks_into_a_battle() {
        let (a, b) = ("swadian_knight:3 swadian_crossbowman:4", "nord_warrior:8");
        let mut app = battle("random_scene_plain", a, b, |o| o.watch = false);
        for _ in 0..60 {
            app.update();
        }
        let ask = |app: &mut App, line: &str| {
            let said = crate::console::answer(app.world_mut(), line);
            said.unwrap_or_else(|e| panic!("{line}: {e}"))
        };
        for line in [
            "scene",
            "battle",
            "agents nord",
            "agent",
            "agent 5",
            "gauge",
            "gauge 7",
            "gauge 12",
            "props",
            "draw minds agents",
            "draw off",
            "entities",
            "pause",
            "step",
            "resume",
            "speed 2",
            "speed 1",
            "report",
            "find knight",
            "costs on",
            "riders",
            "riders 2",
            "tactics",
            "archers",
            "detail",
            "detail 2",
            "detail 1",
        ] {
            println!("> {line}\n{}", ask(&mut app, line));
        }
        // A frame is measured from one update to the next, so it takes two.
        app.update();
        app.update();
        assert!(ask(&mut app, "costs").contains("fight"));
        ask(&mut app, "costs off");
        assert!(ask(&mut app, "riders").contains("3 ride"));
        assert!(ask(&mut app, "ahead").contains(" m away"));
        // Javelins do not make archers, as in the original.
        let sides = ask(&mut app, "battle");
        for group in ["3 cavalry", "4 archers", "8 infantry"] {
            assert!(sides.contains(group), "{sides}");
        }

        let place = ask(&mut app, "place");
        assert!(place.starts_with("scn_random_scene_plain  "), "{place}");
        assert_eq!(place.split_whitespace().count(), 4, "{place}");
        assert_eq!(ask(&mut app, "place"), "hidden");
        // What the console offers comes from the module and from the fight.
        let offered = |line: &str| crate::console::offered(app.world(), line);
        assert_eq!(offered("give practice_sw")[0], "itm_practice_sword");
        assert!(offered("dialog harlaus").contains(&"trp_kingdom_1_lord".to_owned()));
        assert_eq!(offered("agents nord")[0], "trp_nord_warrior");
        assert!(offered("kill ").len() > 11 && offered("kill ")[0] == "enemies");
        assert_eq!(offered("slot troop trp_play")[0], "trp_player");
        assert_eq!(offered("call game_st")[0], "script_game_start");
        assert_eq!(offered("code =menu_tow")[0], "=menu_town");
        assert!(offered("op party_add_mem")[0].starts_with("party_add_members"));
        assert!(offered("global $g_").len() > 20);
        assert!(ask(&mut app, "fps").contains(" fps, "));
        assert_eq!(ask(&mut app, "fps"), "hidden");

        // What scripts do to the arms.
        let value = |app: &mut App, line: &str| {
            let (name, rest) = line.split_once(" ").unwrap();
            let said = ask(app, &format!("op {name} reg5 {rest}"));
            assert!(said.contains("succeeded"), "{line}: {said}");
            let said = ask(app, "reg 5");
            said.rsplit(" = ").next().unwrap().parse::<i64>().unwrap()
        };
        let fists = |app: &App| {
            let fighters = &app.world().resource::<Fight>().battle.fighters;
            fighters
                .iter()
                .position(|f| f.weapon().item < 0 && !f.is_horse())
        };
        assert_eq!(fists(&app), None);
        // The last one is a warrior of the enemy.
        let last = app.world().resource::<Fight>().battle.fighters.len() - 1;
        let armed = value(&mut app, &format!("agent_get_item_slot {last} 0"));
        assert!(armed > 0);
        for slot in 0..4 {
            let item = value(&mut app, &format!("agent_get_item_slot {last} {slot}"));
            if item > 0 {
                ask(&mut app, &format!("op agent_unequip_item {last} {item}"));
            }
        }
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(fists(&app), Some(last));
        ask(&mut app, &format!("op agent_equip_item {last} {armed}"));
        ask(
            &mut app,
            &format!("op agent_set_wielded_item {last} {armed}"),
        );
        ask(
            &mut app,
            &format!("op agent_set_defend_action {last} 3 60000"),
        );
        for _ in 0..90 {
            app.update();
        }
        assert_eq!(fists(&app), None);
        let wielded = value(&mut app, &format!("agent_get_wielded_item {last} 0"));
        assert_eq!(wielded, armed);
        let guards = value(&mut app, &format!("agent_get_defend_action {last}"));
        assert!(guards > 0, "{guards}");
        assert_eq!(value(&mut app, &format!("agent_get_action_dir {last}")), 3);
        ask(&mut app, &format!("op agent_set_defend_action {last} -2 1"));

        // Nobody moves.
        ask(&mut app, "still");
        for _ in 0..120 {
            app.update();
        }
        let places = |app: &App| -> Vec<Vec3> {
            let fighters = &app.world().resource::<Fight>().battle.fighters;
            fighters.iter().map(|f| f.feet).collect()
        };
        let before = places(&app);
        for _ in 0..60 {
            app.update();
        }
        let moved = places(&app).into_iter().zip(before);
        assert!(moved.clone().all(|(a, b)| a.distance(b) < 0.2), "{moved:?}");
        ask(&mut app, "still");

        // The player goes where the console says.
        let player = app.world().resource::<Fight>().player.unwrap();
        let to = places(&app)[player] + Vec3::X * 10.0;
        ask(&mut app, &format!("teleport {} {} {}", to.x, -to.z, to.y));
        for _ in 0..10 {
            app.update();
        }
        let now = places(&app)[player];
        assert!(now.with_y(0.0).distance(to.with_y(0.0)) < 1.0, "{now} {to}");

        assert_eq!(ask(&mut app, "kill enemies"), "8 struck down");
        assert_eq!(fight(&mut app, 20.0), Some(0));
    }

    /// The tactics are scripts of the module. They are only for armies of lords.
    #[test]
    #[ignore = "needs the game"]
    fn armies_of_lords_form_a_wall_of_shields() {
        // The ranks of those who hold their shields up and of those who do
        // not, and how far everyone is from their middle on average.
        let formed = |lords: bool| {
            let a = "swadian_knight:1 swadian_crossbowman:12";
            let module = "Diplomacy 4.litdum";
            let scene = "random_scene_plain";
            let mut app = battle_of(module, scene, a, "nord_veteran:16", |o| {
                (o.watch, o.lords) = (false, lords);
            });
            for _ in 0..18 * 60 {
                app.update();
            }
            let campaign = app.world().resource::<Campaign>();
            let faults = &campaign.0.report.faults;
            assert!(faults.is_empty(), "{faults:?}");
            let fight = app.world().resource::<Fight>();
            let men: Vec<(usize, &Fighter)> = (fight.battle.fighters.iter().enumerate())
                .filter(|(_, f)| f.team == 1 && f.is_up())
                .collect();
            let mut ranks = [Vec::new(), Vec::new()];
            for (index, fighter) in &men {
                // The scripts of the module keep the rank in this slot.
                let slots = &campaign.0.state.slots;
                let rank = slots.get(Kind::Agent, *index as i64, 110);
                let guards = matches!(fighter.act, Act::Guard(_));
                // Soldiers take throwing weapons into battle, and whoever has
                // one in the hand may be throwing it and not guarding.
                let held = fighter.held.and_then(|at| fighter.gear.weapons.get(at));
                if !guards && held.is_some_and(|weapon| weapon.shot.is_some()) {
                    continue;
                }
                ranks[usize::from(!guards)].push(rank);
            }
            let middle = men.iter().map(|(_, f)| f.feet).sum::<Vec3>() / men.len() as f32;
            let away = men.iter().map(|(_, f)| f.feet.distance(middle));
            (ranks, away.sum::<f32>() / men.len() as f32)
        };
        let ([shields, others], away) = formed(true);
        println!("{shields:?} guard, {others:?} do not, {away} m");
        assert!(shields.len() > 4, "{shields:?}");
        // Only the first rank does.
        assert!(shields.iter().all(|rank| *rank == 1), "{shields:?}");
        assert!(others.iter().all(|rank| *rank != 1), "{others:?}");
        assert!(away < 6.0, "{away} m");
        let ([alone, _], loose) = formed(false);
        println!("{alone:?} guard without tactics, {loose} m");
        assert!(alone.len() < shields.len(), "{alone:?}");
    }

    /// Rides over hills and around corners. Returns the greatest change of the
    /// camera's velocity from one frame to the next, along and up, and of its
    /// turning, in units per second.
    fn shaking(scene: &str, first_person: bool) -> [f32; 3] {
        let mut app = battle(scene, "swadian_knight:1", "swadian_recruit:1", |o| {
            o.watch = false;
        });
        let frame = 1.0 / 144.0_f32;
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f32(frame),
        ));
        for _ in 0..200 {
            app.update();
        }
        app.world_mut().resource_mut::<Look>().first_person = first_person;
        let mut worst = [0.0_f32; 3];
        let (mut before, mut speed) = (None::<(Vec3, f32)>, None::<(Vec3, f32)>);
        for step in 0..1700 {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::KeyW);
            if (step / 300) % 2 == 1 {
                keys.press(KeyCode::KeyA);
            } else {
                keys.release(KeyCode::KeyA);
            }
            app.update();
            let mut camera = (app.world_mut()).query_filtered::<&Transform, With<SceneCamera>>();
            let camera = *camera.single(app.world()).unwrap();
            let yaw = camera.rotation.to_euler(EulerRot::YXZ).0;
            if let Some((place, turned)) = before {
                let now = (
                    (camera.translation - place) / frame,
                    angle_between(turned, yaw) / frame,
                );
                if let Some((velocity, turning)) = speed {
                    let change = now.0 - velocity;
                    let new = [
                        change.xz().length(),
                        change.y.abs(),
                        (now.1 - turning).abs(),
                    ];
                    for (most, new) in worst.iter_mut().zip(new) {
                        *most = most.max(new);
                    }
                }
                speed = Some(now);
            }
            before = Some((camera.translation, yaw));
        }
        worst
    }

    #[test]
    #[ignore = "needs the game"]
    fn the_camera_does_not_shake_on_a_horse() {
        for first_person in [true, false] {
            let worst = shaking("quick_battle_scene_1", first_person);
            // Along the ground, something in the way may stop the horse or the
            // camera. Steps and turns are smooth.
            let smooth = worst[1] < 3.0 && worst[2] < 0.4;
            assert!(smooth, "first person {first_person}: {worst:.2?}");
        }
    }

    #[test]
    fn the_mouse_chooses_where_a_blow_comes_from() {
        assert_eq!(gesture(Vec2::new(2.0, -2.0)), None);
        assert_eq!(gesture(Vec2::new(30.0, 5.0)), Some(Way::Right));
        assert_eq!(gesture(Vec2::new(-30.0, 5.0)), Some(Way::Left));
        // Up and down count more, as they come with a turn to the side.
        assert_eq!(gesture(Vec2::new(12.0, -10.0)), Some(Way::Over));
        assert_eq!(gesture(Vec2::new(-12.0, 10.0)), Some(Way::Thrust));
    }

    /// Clicks and then moves the mouse, as many do.
    #[test]
    #[ignore = "needs the game"]
    fn a_click_before_the_gesture_works_too() {
        for (motion, way) in [
            (Vec2::new(3.0, -12.0), Way::Over),
            (Vec2::new(3.0, 12.0), Way::Thrust),
        ] {
            let (a, b) = ("swadian_footman:1", "swadian_recruit:1");
            let mut app = battle("quick_battle_scene_1", a, b, |o| o.watch = false);
            for _ in 0..120 {
                app.update();
            }
            let player = |app: &App| {
                let fight = app.world().resource::<Fight>();
                fight.battle.fighters[fight.player.unwrap()].clone()
            };
            let allowed = player(&app).ways().any(|w| w == way);
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.press(MouseButton::Left);
            app.update();
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.clear();
            app.update();
            assert_eq!(player(&app).act, Act::Ready(Way::Right));
            let mut mouse = app.world_mut().resource_mut::<AccumulatedMouseMotion>();
            mouse.delta = motion;
            for _ in 0..3 {
                app.update();
            }
            let act = player(&app).act;
            assert!(!allowed || act == Act::Ready(way), "{way:?}: {act:?}");
        }
    }

    /// Frames of the test with one key or button down, and then up again.
    fn tap<T: Copy + Eq + std::hash::Hash + Send + Sync + 'static>(app: &mut App, what: T) {
        app.world_mut().resource_mut::<ButtonInput<T>>().press(what);
        app.update();
        let mut input = app.world_mut().resource_mut::<ButtonInput<T>>();
        input.clear();
        input.release(what);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<T>>().clear();
    }

    /// Puts the cursor on the words of the map of a battle: a line of one of its
    /// lists, or whatever it writes, or a point of the screen.
    fn point_at(app: &mut App, words: &str) {
        let world = app.world_mut();
        let campaign = world.resource::<Campaign>();
        let shown = campaign.0.host.ui.presentation.as_ref().unwrap();
        let canvas = &world.resource::<SceneMouse>().canvas;
        let middle = |min: [f32; 2], max: [f32; 2]| [0, 1].map(|i| (min[i] + max[i]) / 2.0);
        let line = shown.overlays.iter().enumerate().find_map(|(id, overlay)| {
            let at = overlay.items.iter().position(|item| item == words)?;
            let wanted = Action::Overlay(id, at as i64);
            canvas.areas.iter().find(|area| area.action == wanted)
        });
        let point = match line {
            Some(area) => middle(area.min, area.max),
            None => {
                let id = (shown.overlays.iter())
                    .position(|o| o.text.trim() == words)
                    .unwrap_or_else(|| panic!("nothing says {words:?}"));
                let drawn = canvas.hovers.iter().find(|(found, ..)| *found == id);
                let (_, min, max) = drawn.unwrap_or_else(|| panic!("{words:?} is not seen"));
                middle(*min, *max)
            }
        };
        cursor(app, point);
    }

    fn cursor(app: &mut App, point: [f32; 2]) {
        let mut windows = app.world_mut().query::<&mut Window>();
        let mut window = windows.single_mut(app.world_mut()).unwrap();
        let pixel = warhorn_ui::to_window(&window, point);
        window.set_cursor_position(Some(pixel));
    }

    fn press_on(app: &mut App, words: &str) {
        point_at(app, words);
        app.update();
        tap(app, MouseButton::Left);
    }

    /// The ways that the files give for the random fields with a forest belong
    /// to another ground. Whoever followed them never met the enemy.
    #[test]
    #[ignore = "needs the game"]
    fn sides_meet_where_the_files_have_ways_of_another_ground() {
        let game = warhorn_vfs::GameDir::discover(None).unwrap();
        for module in ["Native", "Diplomacy 4.litdum"] {
            let (_, _, catalog) = testing::with_module(module);
            let mut strange: Vec<&str> = Vec::new();
            for scene in &catalog.module.scenes {
                let Ok(loaded) = catalog.load(&game, &scene.id) else {
                    continue;
                };
                // Some files have a mesh without any faces.
                let mesh = loaded.scene.ai_mesh.as_ref();
                let some = mesh.is_some_and(|mesh| !mesh.faces.is_empty());
                if some && loaded.paths().is_empty() {
                    strange.push(&scene.id);
                }
            }
            let fields = ["steppe", "plain", "snow", "desert"];
            let fields = fields.map(|f| format!("scn_random_scene_{f}_forest"));
            assert_eq!(strange, fields, "{module}");
        }
        for scene in ["random_scene_plain_forest", "random_scene_plain"] {
            let mut app = battle_of("Native", scene, "swadian_militia:12", "looter:12", |_| {});
            let mut seconds = 0;
            let hurt = |app: &App| {
                let fighters = &app.world().resource::<Fight>().battle.fighters;
                fighters.iter().filter(|f| f.health < f.full).count()
            };
            loop {
                for _ in 0..60 {
                    app.update();
                }
                if hurt(&app) >= 6 {
                    break;
                }
                seconds += 1;
                assert!(seconds < 60, "{scene}: nobody meets");
            }
        }
    }

    /// Weapons are let go, lie there and are taken up again, a javelin turns
    /// into a spear, things are offered as far as in the original, the dead let
    /// go of theirs a while after they fall, and the blow with a shield of
    /// Diplomacy is seen over the raised shield.
    #[test]
    #[ignore = "needs the game"]
    fn weapons_leave_and_come_back_to_the_hands() {
        use warhorn_mission::battle::{Act, Forced};
        use warhorn_mission::props::PropPart;
        use warhorn_world::stage::Lay;

        for module in ["Native", "Diplomacy 4.litdum"] {
            let (a, b) = ("swadian_sergeant:1", "looter:3");
            let mut app = battle_of(module, "random_scene_plain", a, b, |o| {
                o.watch = false;
            });
            let steps = |app: &mut App, seconds: f32| {
                for _ in 0..(seconds * 60.0) as u32 {
                    app.update();
                }
            };
            let ask = |app: &mut App, line: &str| {
                let said = crate::console::answer(app.world_mut(), line);
                said.unwrap_or_else(|e| panic!("{module}: {line}: {e}"))
            };
            let player = |app: &App| {
                let fight = app.world().resource::<Fight>();
                fight.battle.fighters[fight.player.unwrap()].clone()
            };
            let lying = |app: &App| -> Vec<(usize, i64, Lay)> {
                let campaign = app.world().resource::<Campaign>();
                let things = campaign.0.host.stage.things();
                things.map(|(n, _, t)| (n, t.item, t.lay)).collect()
            };
            let seen = |app: &mut App, number: usize| {
                let mut parts = app.world_mut().query::<&PropPart>();
                parts.iter(app.world()).filter(|p| p.prop == number).count()
            };
            steps(&mut app, 1.0);
            // The looters stay where they are.
            app.world_mut().resource_mut::<Fight>().battle.still = true;
            let number = |app: &App, id: &str| {
                let catalog = app.world().resource::<Catalog>();
                let at = catalog.module.items.iter().position(|i| i.id == id);
                at.unwrap_or_else(|| panic!("{module}: there is no {id}")) as i64
            };

            // Let go of the weapon, see it lie, and take it up.
            let held = player(&app).weapon().item;
            let before = lying(&app).len();
            ask(&mut app, "drop");
            steps(&mut app, 0.2);
            let things = lying(&app);
            assert_eq!(things.len(), before + 1, "{module}: {things:?}");
            let &(thing, item, lay) = things.last().unwrap();
            assert_eq!((item, lay), (held, Lay::Dropped), "{module}");
            assert!(seen(&mut app, thing) > 0, "{module}: it is not seen");
            assert!(!player(&app).holds_weapon(), "{module}");
            assert!(
                app.world()
                    .resource::<Message>()
                    .shown()
                    .contains("Dropping")
            );
            ask(&mut app, "things");
            ask(&mut app, "pickup");
            steps(&mut app, 1.5);
            assert_eq!(player(&app).weapon().item, held, "{module}");
            assert_eq!(lying(&app).len(), before, "{module}");
            assert_eq!(seen(&mut app, thing), 0, "{module}: it is still seen");

            // Javelins are a spear, too.
            let javelin = number(&app, "itm_javelin");
            {
                let fight = app.world().resource::<Fight>();
                let at = fight.player.unwrap();
                let mut campaign = app.world_mut().resource_mut::<Campaign>();
                let agent = &mut campaign.0.host.stage.agents[at];
                (agent.slots[2], agent.rearmed) = (javelin, true);
                agent.draws = Some(javelin);
            }
            steps(&mut app, 1.5);
            assert_eq!(player(&app).weapon().item, javelin, "{module}");
            ask(&mut app, "mode");
            steps(&mut app, 1.5);
            let spear = player(&app);
            assert_eq!(spear.weapon().item, javelin + 1, "{module}");
            assert!(spear.weapon().is_melee(), "{module}");
            // Javelins cannot be let go.
            let before = lying(&app).len();
            assert!(crate::console::answer(app.world_mut(), "drop").is_err());
            steps(&mut app, 0.2);
            assert_eq!(lying(&app).len(), before, "{module}");

            // A kick is seen.
            ask(&mut app, "kick");
            steps(&mut app, 0.2);
            assert!(matches!(player(&app).act, Act::Kick { .. }), "{module}");
            steps(&mut app, 1.0);
            assert_eq!(player(&app).act, Act::Free, "{module}");

            // The blow with the shield is shown while the shield is up.
            let bash = {
                let catalog = app.world().resource::<Catalog>();
                let actions = &catalog.module.actions;
                actions.iter().position(|a| a.name == "shield_bash")
            };
            if let Some(bash) = bash {
                let at = app.world().resource::<Fight>().player.unwrap();
                let mut fight = app.world_mut().resource_mut::<Fight>();
                let way = Way::Over;
                fight.battle.fighters[at].forced = Some(Forced::Guard { way, left: 5.0 });
                steps(&mut app, 0.5);
                let mut campaign = app.world_mut().resource_mut::<Campaign>();
                campaign.0.host.stage.agents[at].animation = Some(bash as i64);
                steps(&mut app, 0.1);
                let campaign = app.world().resource::<Campaign>();
                let plays = campaign.0.host.stage.agents[at].plays;
                assert_eq!(plays, bash as i64, "{module}");
                assert!(matches!(player(&app).act, Act::Guard(_)), "{module}");
            } else {
                assert_eq!(module, "Native");
            }

            // A computer fighter with empty hands leaves what lies there.
            let armed = |app: &App, at: usize| {
                let fight = app.world().resource::<Fight>();
                let weapons = &fight.battle.fighters[at].gear.weapons;
                weapons.len()
            };
            while armed(&app, 1) > 0 {
                let mut fight = app.world_mut().resource_mut::<Fight>();
                fight.battle.fighters[1].held = Some(0);
                ask(&mut app, "drop 1");
            }
            steps(&mut app, 3.0);
            assert_eq!(armed(&app, 1), 0, "{module}: something is taken up");

            // What a script lays down is offered up to 2.5 m along the ground,
            // and its name shows from 5 m to whoever looks at it.
            let set_slots = |app: &mut App, change: &dyn Fn(&mut [i64])| {
                let at = app.world().resource::<Fight>().player.unwrap();
                let mut campaign = app.world_mut().resource_mut::<Campaign>();
                let agent = &mut campaign.0.host.stage.agents[at];
                change(&mut agent.slots[..4]);
                agent.rearmed = true;
                steps(app, 0.2);
            };
            // With all four slots taken nothing is offered.
            let club = number(&app, "itm_club");
            set_slots(&mut app, &|slots| slots.fill(club));
            let lay = |app: &mut App, item: i64, ahead: i64| {
                ask(app, "op agent_get_position pos1 0");
                ask(app, &format!("op position_move_y pos1 {ahead}"));
                ask(app, "op set_spawn_position pos1");
                ask(app, &format!("op spawn_item {item} 0"));
                steps(app, 0.2);
                lying(app).iter().rfind(|t| t.2 == Lay::Script).unwrap().0
            };
            let offered = |app: &App, thing: usize| {
                let world = app.world();
                let fight = world.resource::<Fight>();
                let (campaign, catalog) =
                    (world.resource::<Campaign>(), world.resource::<Catalog>());
                let player = fight.player.unwrap();
                let eyes = fight.battle.fighters[player].feet + Vec3::Y * 2.0;
                let place = campaign.0.host.stage.props[thing].position.origin;
                let toward = warhorn_render::to_bevy_vec(place) - eyes;
                fight.thing_seen(campaign, &catalog.module, player, eyes, toward)
            };
            let near = lay(&mut app, club, 240);
            assert_eq!(offered(&app, near), None, "{module}: all slots are full");
            set_slots(&mut app, &|slots| slots[3] = -1);
            assert_eq!(offered(&app, near), Some((near, true)), "{module}");
            let far = lay(&mut app, club, 300);
            assert_eq!(offered(&app, far), Some((far, false)), "{module}");
            let farther = lay(&mut app, club, 600);
            assert_eq!(offered(&app, farther), None, "{module}");

            // A second shield goes to the arm, the first one stays.
            let [first, shield] =
                ["itm_wooden_shield", "itm_nordic_shield"].map(|id| number(&app, id));
            set_slots(&mut app, &|slots| {
                slots.copy_from_slice(&[club, first, -1, -1])
            });
            let thing = lay(&mut app, shield, 100);
            ask(&mut app, &format!("pickup 0 {thing}"));
            steps(&mut app, 0.5);
            let both = player(&app).gear;
            assert_eq!(both.shield.map(|s| s.item), Some(shield), "{module}");
            assert_eq!(both.spare.first().map(|s| s.item), Some(first), "{module}");

            // Two quivers fall with a bow, a step apart from it.
            let [bow, arrows] = ["itm_short_bow", "itm_arrows"].map(|id| number(&app, id));
            set_slots(&mut app, &|slots| {
                slots.copy_from_slice(&[bow, arrows, arrows, -1])
            });
            {
                let mut fight = app.world_mut().resource_mut::<Fight>();
                let at = fight.player.unwrap();
                fight.battle.fighters[at].held = Some(0);
            }
            steps(&mut app, 0.2);
            let before = lying(&app).len();
            ask(&mut app, "drop");
            steps(&mut app, 0.2);
            let new: Vec<i64> = lying(&app)[before..].iter().map(|t| t.1).collect();
            assert_eq!(new, [bow, arrows, arrows], "{module}");

            // What a script lays down can be taken up and stays; what has been
            // dropped goes after a while.
            set_slots(&mut app, &|slots| slots.fill(-1));
            let before = lying(&app).len();
            ask(&mut app, "op agent_get_position pos1 0");
            ask(&mut app, "op set_spawn_position pos1");
            ask(&mut app, &format!("op spawn_item {club} 0"));
            ask(&mut app, &format!("op spawn_item {club} 0"));
            steps(&mut app, 0.2);
            let things = lying(&app);
            assert_eq!(things.len(), before + 2, "{module}: {things:?}");
            let spawned = things.iter().filter(|t| t.2 == Lay::Script);
            let spawned: Vec<usize> = spawned.map(|t| t.0).collect();
            assert!(seen(&mut app, spawned[1]) > 0, "{module}");
            ask(&mut app, &format!("pickup 0 {}", spawned[0]));
            steps(&mut app, 1.5);
            assert_eq!(player(&app).weapon().item, club, "{module}");
            {
                let mut campaign = app.world_mut().resource_mut::<Campaign>();
                for prop in &mut campaign.0.host.stage.props {
                    if let Some(thing) = &mut prop.thing {
                        thing.since = -10_000.0;
                    }
                }
            }
            steps(&mut app, 2.0);
            let things = lying(&app);
            assert!(things.iter().all(|t| !t.2.goes()), "{module}: {things:?}");
            assert!(things.iter().any(|t| t.0 == spawned[1]), "{module}");

            // What the dead had in their hands lies where they fell.
            let before = lying(&app).len();
            ask(&mut app, "kill enemies");
            steps(&mut app, 2.5);
            assert_eq!(lying(&app).len(), before, "{module}: too soon");
            steps(&mut app, 1.5);
            let things = lying(&app);
            let fallen = things.iter().filter(|t| t.2 == Lay::Body).count();
            assert!(things.len() > before && fallen >= 2, "{module}: {things:?}");
            // Where the hands of the fallen are.
            let places: Vec<Vec3> = {
                let fight = app.world().resource::<Fight>();
                let enemies = fight.battle.fighters.iter().skip(1);
                enemies.map(|f| f.feet).collect()
            };
            let campaign = app.world().resource::<Campaign>();
            for (number, ..) in things.iter().filter(|t| t.2 == Lay::Body) {
                let place = campaign.0.host.stage.props[*number].position.origin;
                let place = warhorn_render::to_bevy_vec(place);
                let near = places.iter().map(|feet| feet.distance(place));
                let near = near.fold(f32::MAX, f32::min);
                assert!(near < 2.5, "{module}: {near}");
            }
        }
    }

    /// The map that Backspace brings up takes the mouse: its buttons give orders
    /// that the groups follow, and the fight is left in peace meanwhile.
    #[test]
    #[ignore = "needs the game"]
    fn the_map_of_a_battle_is_answered_with_the_mouse() {
        for module in ["Native", "Diplomacy 4.litdum"] {
            // The player is the recruit of the campaign, so that the groups of
            // the others are in the party.
            let a = "player:1 swadian_sergeant:6 swadian_crossbowman:6 swadian_knight:6";
            let mut app = battle_of(module, "random_scene_plain", a, "looter:12", |o| {
                o.watch = false;
            });
            for troop in ["sergeant", "crossbowman", "knight"] {
                let line = format!("join trp_swadian_{troop} 6");
                crate::console::answer(app.world_mut(), &line).unwrap();
            }
            let name = app.world().resource::<Catalog>().module.name.clone();
            let game = warhorn_vfs::GameDir::discover(None).unwrap();
            let style = warhorn_ui::Style::new(
                &app.world().resource::<Catalog>().module,
                warhorn_data::Font::load(&game, &name).unwrap(),
            );
            app.insert_resource(style);
            for _ in 0..90 {
                app.update();
            }
            let orders = |app: &App, group: i64| {
                let campaign = app.world().resource::<Campaign>();
                let field = &campaign.0.host.stage.field;
                field.orders(0, group).cloned().unwrap_or_default()
            };
            let taken = |app: &App| app.world().resource::<SceneMouse>().is_taken();
            let yaw = |app: &App| app.world().resource::<Look>().yaw;
            let player = |app: &App| {
                let fight = app.world().resource::<Fight>();
                fight.battle.fighters[fight.player.unwrap()].clone()
            };
            let turn = |app: &mut App| {
                let mut moved = app.world_mut().resource_mut::<AccumulatedMouseMotion>();
                moved.delta = Vec2::new(90.0, 0.0);
                app.update();
                app.world_mut()
                    .resource_mut::<AccumulatedMouseMotion>()
                    .delta = Vec2::ZERO;
            };

            // Caught, as a click in the window catches it.
            let grab = |app: &mut App| {
                let mut cursors = app.world_mut().query::<&mut CursorOptions>();
                cursors.single_mut(app.world_mut()).unwrap().grab_mode
            };
            let mut cursors = app.world_mut().query::<&mut CursorOptions>();
            cursors.single_mut(app.world_mut()).unwrap().grab_mode = CursorGrabMode::Locked;
            let before = yaw(&app);
            turn(&mut app);
            assert!(yaw(&app) < before - 0.1, "{module}");

            assert!(!taken(&app), "{module}");
            tap(&mut app, KeyCode::Backspace);
            for _ in 0..30 {
                app.update();
            }
            assert!(taken(&app), "{module}");
            assert_eq!(grab(&mut app), CursorGrabMode::None, "{module}");
            // The mouse neither turns the view nor strikes.
            let before = yaw(&app);
            turn(&mut app);
            assert_eq!(yaw(&app), before, "{module}");

            // A row chooses its group alone.
            let row = |app: &App, class: &str| {
                let shown = app.world().resource::<Campaign>();
                let shown = shown.0.host.ui.presentation.as_ref().unwrap();
                let found = shown.overlays.iter().find(|o| o.text.starts_with(class));
                found.unwrap().text.clone()
            };
            let cavalry = row(&app, "Cavalry");
            press_on(&mut app, &cavalry);
            assert_eq!(player(&app).act, Act::Free, "{module}");
            press_on(&mut app, "Follow Me");
            let followed = [0, 1, 2].map(|g| orders(&app, g).movement);
            assert_eq!(
                followed,
                [order::CHARGE, order::CHARGE, order::FOLLOW],
                "{module}"
            );

            // The keys give their orders to the group that the map has chosen.
            assert_eq!(app.world().resource::<Look>().group, 2, "{module}");
            press_on(&mut app, "Dismount");
            assert_eq!(orders(&app, 2).riding, riding::DISMOUNT, "{module}");
            press_on(&mut app, "Mount");
            assert_eq!(orders(&app, 2).riding, riding::MOUNT, "{module}");
            let infantry = row(&app, "Infantry");
            press_on(&mut app, &infantry);
            press_on(&mut app, "Hold This Position");
            assert_eq!(orders(&app, 0).movement, order::HOLD, "{module}");
            let spacing = orders(&app, 0).spacing;
            press_on(&mut app, "Spread Out");
            assert_eq!(orders(&app, 0).spacing, spacing + 1, "{module}");
            press_on(&mut app, "Stand Closer");
            assert_eq!(orders(&app, 0).spacing, spacing, "{module}");
            press_on(&mut app, "Advance");
            assert_eq!(orders(&app, 0).movement, order::ADVANCE, "{module}");
            press_on(&mut app, "Fall Back");
            assert_eq!(orders(&app, 0).movement, order::FALL_BACK, "{module}");
            press_on(&mut app, "Stand Ground");
            assert_eq!(orders(&app, 0).movement, order::STAND_GROUND, "{module}");
            press_on(&mut app, "Hold Your Fire");
            assert!(orders(&app, 0).hold_fire, "{module}");
            press_on(&mut app, "Fire At Will");
            assert!(!orders(&app, 0).hold_fire, "{module}");
            press_on(&mut app, "Use Blunt Weapons");
            assert!(orders(&app, 0).blunt, "{module}");
            press_on(&mut app, "Use Any Weapon");
            assert!(!orders(&app, 0).blunt, "{module}");
            press_on(&mut app, "Charge");
            assert_eq!(orders(&app, 0).movement, order::CHARGE, "{module}");
            // Nothing of it reached the other groups.
            assert_eq!(orders(&app, 2).movement, order::FOLLOW, "{module}");

            // The box before a row adds its group to the chosen ones, and takes
            // it away again.
            let tick = |app: &mut App, class: &str| {
                let shown = app.world().resource::<Campaign>();
                let shown = shown.0.host.ui.presentation.as_ref().unwrap();
                let words = (shown.overlays.iter()).find(|o| o.text.starts_with(class));
                let y = words.unwrap().position[1];
                let box_of_row = shown.overlays.iter().position(|o| {
                    matches!(o.kind, warhorn_world::overlays::Kind::CheckBox(..))
                        && (o.position[1] - y).abs() < 0.01
                });
                let at = shown.overlays[box_of_row.unwrap()].position;
                cursor(app, [at[0] + 0.005, at[1] + 0.005]);
                app.update();
                tap(app, MouseButton::Left);
            };
            tick(&mut app, "Cavalry");
            press_on(&mut app, "Stand Ground");
            let both = [0, 1, 2].map(|g| orders(&app, g).movement);
            let wanted = [order::STAND_GROUND, order::CHARGE, order::STAND_GROUND];
            assert_eq!(both, wanted, "{module}");
            tick(&mut app, "Cavalry");
            press_on(&mut app, "Charge");
            assert_eq!(orders(&app, 2).movement, order::STAND_GROUND, "{module}");

            // A press on the plan of the field sends the chosen group there.
            cursor(&mut app, [0.70, 0.46]);
            app.update();
            tap(&mut app, MouseButton::Left);
            let told = orders(&app, 0);
            assert_eq!(told.movement, order::HOLD, "{module}");
            let place = warhorn_render::to_bevy_vec(told.place.unwrap().origin);
            let off = |app: &App| {
                let fight = app.world().resource::<Fight>();
                let of_group: Vec<Vec3> = (fight.battle.fighters.iter())
                    .filter(|f| f.team == 0 && f.division == 0 && f.is_up())
                    .filter(|f| f.mind.is_some())
                    .map(|f| f.feet)
                    .collect();
                let middle = of_group.iter().sum::<Vec3>() / of_group.len() as f32;
                (middle - place).with_y(0.0).length()
            };
            let far = off(&app);
            for _ in 0..10 * 60 {
                app.update();
            }
            let near = off(&app);
            assert!(
                near < far - 10.0 || near < 5.0,
                "{module}: {far} m, then {near} m"
            );

            // Backspace puts it away, with the button still down: no blow and no
            // turn come from that.
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
            tap(&mut app, KeyCode::Backspace);
            for _ in 0..30 {
                app.update();
            }
            assert!(!taken(&app), "{module}");
            assert_eq!(grab(&mut app), CursorGrabMode::Locked, "{module}");
            assert_eq!(player(&app).act, Act::Free, "{module}");
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.release(MouseButton::Left);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
            app.update();
            // What the module chooses for a moment does not take the keys' group
            // away from the player.
            tap(&mut app, KeyCode::Digit2);
            for _ in 0..12 * 60 {
                app.update();
            }
            assert_eq!(app.world().resource::<Look>().group, 1, "{module}");
            // And then the fight has the mouse again.
            let before = yaw(&app);
            turn(&mut app);
            assert!(yaw(&app) < before - 0.1, "{module}");
            tap(&mut app, MouseButton::Left);
            assert!(
                matches!(player(&app).act, Act::Ready(_) | Act::Release { .. }),
                "{module}"
            );
            let campaign = app.world().resource::<Campaign>();
            let faults = &campaign.0.report.faults;
            assert!(faults.is_empty(), "{module}: {faults:?}");
        }
    }

    fn siege(scene: &str, mission: &str) {
        let (a, b) = (
            "swadian_militia:30 swadian_crossbowman:20",
            "nord_warrior:60 nord_archer:20",
        );
        let mut app = battle(scene, a, b, |o| o.mission = Some(mission.into()));
        assert!(fight(&mut app, 900.0).is_some(), "nobody wins {scene}");
    }

    /// Fights a siege to its end and tells every 20 seconds how it goes.
    /// `WARHORN_BATTLE` names another battle, however large: scene; mission;
    /// troops; troops; module; seconds; questions for the console with | in
    /// between. `WARHORN_SEED` gives it other luck.
    #[test]
    #[ignore = "needs the game"]
    fn a_siege_with_ladders_ends() {
        let usual = "castle_20_exterior;castle_attack_walls_ladder;\
                     swadian_infantry:70 swadian_crossbowman:30;\
                     nord_warrior:70 nord_archer:30;Native;600;archers";
        let battle = std::env::var("WARHORN_BATTLE").unwrap_or_else(|_| usual.to_owned());
        let words: Vec<&str> = battle.split(';').collect();
        let [scene, mission, a, b, module, seconds, questions] = words[..] else {
            panic!("{words:?}");
        };
        let mut app = battle_of(module, scene, a, b, |o| {
            o.mission = Some(mission.to_owned()).filter(|m| !m.is_empty());
            o.size = 2000;
            if let Ok(seed) = std::env::var("WARHORN_SEED") {
                o.seed = seed.parse().unwrap();
            }
        });
        for round in 1..=seconds.parse::<usize>().unwrap() / 20 {
            let begun = std::time::Instant::now();
            let over = fight(&mut app, 20.0).is_some();
            let took = begun.elapsed().as_secs_f32();
            let fighters = &app.world().resource::<Fight>().battle.fighters;
            let up = |team: i64| {
                let is_up = |f: &&Fighter| f.team == team && f.is_up() && !f.is_horse();
                fighters.iter().filter(is_up).count()
            };
            println!(
                "{} s: {} against {}, took {took:.1} s",
                round * 20,
                up(0),
                up(1)
            );
            for line in questions.split('|').filter(|q| !q.is_empty()) {
                println!("{}", crate::console::answer(app.world_mut(), line).unwrap());
            }
            if over {
                break;
            }
        }
        let fight = app.world().resource::<Fight>();
        if let Some(outcome) = &fight.mission.outcome {
            println!("won by {:?} in {:.0} s", outcome.winner, outcome.seconds);
        }
        assert!(fight.mission.outcome.is_some(), "nobody wins {scene}");
        // Arrows are for the enemy.
        for (team, v) in &fight.battle.volleys {
            assert!(v.friends * 2 <= v.enemies.max(10), "team {team}: {v:?}");
        }
    }

    #[test]
    #[ignore = "needs the game"]
    fn knights_beat_peasants_in_a_field() {
        let (a, b) = ("swadian_knight:10", "swadian_recruit:10");
        let mut app = battle("quick_battle_scene_1", a, b, |_| {});
        assert_eq!(fight(&mut app, 240.0), Some(0));
    }

    /// Riders gallop and do not spend their time turning around or stepping
    /// back, also on a steep hill.
    #[test]
    #[ignore = "needs the game"]
    fn riders_ride_ahead() {
        for scene in ["random_scene_plain", "random_scene_steppe"] {
            let mut app = battle(scene, "swadian_knight:12", "nord_warrior:20", |_| {});
            for _ in 0..25 * 60 {
                app.update();
                // Riders who have nobody left to ride at are not asked about.
                let fighters = &app.world().resource::<Fight>().battle.fighters;
                // They join at the first tick, so none at all is not yet the end.
                let enemies = || fighters.iter().filter(|f| f.team == 1);
                if enemies().next().is_some() && !enemies().any(|f| f.is_up()) {
                    break;
                }
            }
            let fighters = &app.world().resource::<Fight>().battle.fighters;
            let mut sum = [0.0; 3];
            for ridden in fighters.iter().map(|f| f.ridden) {
                sum[0] += ridden.ahead;
                sum[1] += ridden.back;
                sum[2] += ridden.slow;
            }
            let whole: f32 = sum.iter().sum();
            let [ahead, back, slow] = sum.map(|part| part / whole);
            println!("{scene}: {ahead:.2} ahead, {back:.2} back, {slow:.2} slow");
            assert!(whole > 100.0, "{whole}");
            assert!(ahead > 0.7 && back < 0.05, "{scene}: {sum:?}");
        }
    }

    /// Nothing breaks when a thousand meet a thousand.
    #[test]
    #[ignore = "needs the game"]
    fn a_thousand_meet_a_thousand() {
        let (a, b) = ("swadian_infantry:1000", "nord_warrior:1000");
        let mut app = battle("quick_battle_scene_1", a, b, |o| o.size = 2000);
        for _ in 0..12 * 60 {
            app.update();
        }
        let report = &app.world().resource::<Campaign>().0.report;
        assert!(report.stopped.is_empty(), "{:?}", report.stopped);
        let fighters = &app.world().resource::<Fight>().battle.fighters;
        assert!(fighters.len() >= 2000, "{}", fighters.len());
        let down = fighters.iter().filter(|f| !f.is_up()).count();
        assert!((20..1500).contains(&down), "{down}");
    }

    #[test]
    #[ignore = "needs the game"]
    fn a_hundred_against_a_hundred_ends() {
        let a = "swadian_footman:60 swadian_crossbowman:25 swadian_knight:15";
        let b = "nord_veteran:60 vaegir_archer:25 khergit_lancer:15";
        let mut app = battle("quick_battle_scene_4", a, b, |_| {});
        assert!(fight(&mut app, 600.0).is_some());
    }

    #[test]
    #[ignore = "needs the game"]
    fn a_siege_with_a_tower_ends() {
        siege("castle_1_exterior", "castle_attack_walls_belfry");
    }
}

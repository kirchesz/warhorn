//! `walk`: a character in a scene, on foot or on a horse, with doors to go
//! through.

// Systems take what they need.
#![allow(clippy::too_many_arguments)]

use bevy::input::InputSystems;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use warhorn_formats::text::Item;
use warhorn_mission::agent::AgentSpawner;
use warhorn_mission::battle::gear::Steed;
use warhorn_mission::gait::{self, Figure, FiguresShown, GaitPlugin, Rides};
use warhorn_mission::outfit::{self, Outfit};
use warhorn_mission::props::{self, Campaign};
use warhorn_mission::sky::{self, TimeOfDay};
use warhorn_mission::solid;
use warhorn_mission::walker::{
    Build, Intent, Solid, Walker, WalkerPlugin, WalkersShown, angle_between,
};
use warhorn_mission::{Catalog, EYES, MissionPlugin, Passage, SceneEntity};
use warhorn_render::rig::RigPlugin;
use warhorn_render::to_bevy_vec;
use warhorn_world::cues::Weather;
use warhorn_world::doors::{self, Arrival};

use crate::stage::Stage;

/// Turning per pixel of mouse movement.
const MOUSE: f32 = 0.0025;
const STEEPEST_LOOK: f32 = 1.4;
/// Eyes of a rider above the ground.
const RIDER_EYES: f32 = 2.35;
/// How far the camera stays behind, on foot and on a horse.
const ARM: [f32; 2] = [2.8, 4.5];
/// How far above the eyes the camera turns, to see past the head.
const OVER_HEAD: f32 = 0.35;
/// Distance the camera keeps from walls.
const CAMERA_SIZE: f32 = 0.2;
/// How far a hand reaches for a door, a winch or a horse.
const REACH: f32 = 2.2;
/// How far up and down it reaches.
const REACH_UP: f32 = 2.0;
/// Riders get off a horse that is slower than this.
const SLOW: f32 = 2.0;
/// A horse goes at least this fast unless it backs or stands.
const SLOWEST: f32 = 0.8;
const BACKING: f32 = 1.0;
/// Physics needs a few ticks before it knows a new scene.
const SETTLING: u32 = 4;
const MESSAGE_SECONDS: f32 = 4.0;
/// The horse of those who have none.
const COMMON_HORSE: &str = "saddle_horse";

/// What was asked for on the command line.
#[derive(Resource, Clone)]
pub struct WalkPlugin {
    pub scene: usize,
    pub entry: Option<u32>,
    pub troop: usize,
    pub seed: u32,
    pub mounted: bool,
    pub night: bool,
    pub first_person: bool,
    /// Keep going forward without a key.
    pub forward: bool,
    /// Leave the mouse alone.
    pub free_mouse: bool,
    pub weather: Weather,
}

/// Where the player looks.
#[derive(Resource, Default)]
struct Look {
    yaw: f32,
    pitch: f32,
    first_person: bool,
    walks: bool,
}

/// The scene to open next.
#[derive(Resource)]
struct Next(Option<Arrival>);

#[derive(Resource)]
struct Current {
    passages: Vec<Passage>,
    /// Ticks until the horse can be placed.
    settling: Option<u32>,
}

/// What F does.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
enum Target {
    #[default]
    Nothing,
    Door(usize),
    Prop(usize),
    Horse,
}

#[derive(Resource, Default)]
struct Message {
    text: String,
    seconds: f32,
}

impl Message {
    fn say(&mut self, text: impl Into<String>) {
        (self.text, self.seconds) = (text.into(), MESSAGE_SECONDS);
    }
}

#[derive(Component)]
struct Player;

#[derive(Component)]
struct Horse {
    /// Meters per second.
    top: f32,
    /// Radians per second.
    turning: f32,
    /// The speed the rider asks for.
    asked: f32,
    /// Where it faced in the last frame.
    faced: f32,
}

impl Horse {
    fn new(item: &Item) -> Self {
        let steed = Steed::new(0, item);
        Self {
            top: steed.top,
            turning: steed.turning,
            asked: 0.0,
            faced: 0.0,
        }
    }
}

#[derive(Component)]
struct Hint;

#[derive(Component)]
struct Said;

type OnFoot = (With<Player>, Without<Horse>);
type OnlyCamera = (With<Camera3d>, Without<Player>, Without<Horse>);

impl Plugin for WalkPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone())
            .insert_resource(Look {
                first_person: self.first_person,
                ..default()
            })
            .insert_resource(Next(Some(Arrival {
                scene: self.scene,
                entry: self.entry.unwrap_or(0),
            })))
            .init_resource::<Target>()
            .init_resource::<Message>()
            .add_plugins((MissionPlugin, WalkerPlugin, GaitPlugin, RigPlugin))
            .add_systems(Startup, (start, words))
            .add_systems(PreUpdate, (grab, look, go).chain().after(InputSystems))
            .add_systems(
                Update,
                (
                    open.run_if(|next: Res<Next>| next.0.is_some()),
                    // The camera turns with the horse once it has been seen.
                    place_horse.before(WalkersShown),
                    (aim, act, tell).chain(),
                    view.after(FiguresShown),
                ),
            );
    }
}

/// Spawns the player and the horse. They stay when the scene changes.
fn start(
    mut spawner: AgentSpawner,
    options: Res<WalkPlugin>,
    catalog: Res<Catalog>,
    mut exit: MessageWriter<AppExit>,
) {
    let module = &catalog.module;
    let troop = &module.troops[options.troop];
    let result = (|| {
        let mut outfit = Outfit::choose(module, troop, options.seed)
            .ok_or_else(|| format!("{} has no skins", module.name))?;
        let horse = (outfit.horse.take()).or_else(|| outfit::find_horse(module, COMMON_HORSE));
        outfit.disarm();
        let player = spawner.spawn(&outfit, Transform::default())?;
        spawner.commands.entity(player.root).insert((
            Player,
            Walker::new(Build::HUMAN, Vec3::ZERO, 0.0),
            Figure::human(player.body),
        ));
        let Some((item, mesh)) = horse.and_then(|h| Some((h, outfit::mesh(h)?))) else {
            return Ok(());
        };
        let horse = Horse::new(item);
        let build = Build {
            turning: horse.turning,
            ..Build::HORSE
        };
        let mut walker = Walker::new(build, Vec3::ZERO, 0.0);
        walker.active = false;
        let root = (spawner.commands)
            .spawn((horse, walker, Visibility::Hidden))
            .id();
        let body = spawner.horse(mesh, root)?;
        spawner.commands.entity(root).insert(Figure::horse(body));
        Ok::<(), String>(())
    })();
    if let Err(error) = result {
        eprintln!("error: {error}");
        exit.write(AppExit::error());
    }
    let lens = Projection::from(PerspectiveProjection {
        far: sky::FAR_PLANE,
        near: 0.05,
        ..default()
    });
    spawner.commands.spawn((Camera3d::default(), lens));
}

fn words(mut commands: Commands) {
    let line = |bottom: f32, size: f32| {
        (
            Text::default(),
            TextFont::from_font_size(size),
            TextLayout::justify(Justify::Center),
            TextShadow::default(),
            Node {
                position_type: PositionType::Absolute,
                bottom: percent(bottom),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
        )
    };
    commands.spawn((Hint, line(12.0, 24.0)));
    commands.spawn((Said, line(20.0, 20.0)));
}

/// Goes to another scene.
fn open(
    mut stage: Stage,
    options: Res<WalkPlugin>,
    catalog: Res<Catalog>,
    mut campaign: ResMut<Campaign>,
    mut next: ResMut<Next>,
    mut look: ResMut<Look>,
    old: Query<Entity, With<SceneEntity>>,
    mut player: Single<&mut Walker, OnFoot>,
    mut horse: Query<(&mut Walker, &mut Visibility), With<Horse>>,
    camera: Single<Entity, With<Camera3d>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut message: ResMut<Message>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(arrival) = next.0.take() else { return };
    let id = &catalog.module.scenes[arrival.scene].id;
    let loaded = match catalog.load(&stage.library.game, id) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("error: {error}");
            message.say(error);
            if old.is_empty() {
                exit.write(AppExit::error());
            }
            return;
        }
    };
    old.iter().for_each(|e| stage.commands.entity(e).despawn());
    let time = if options.night {
        TimeOfDay::Night
    } else {
        TimeOfDay::Day
    };
    let lens = stage.open(&catalog, &loaded, time, options.weather);
    lens.put_on(&mut stage.commands.entity(*camera));
    let library = &stage.library;
    let solids = solid::spawn(&mut stage.commands, &catalog, &library.data, &loaded);
    for missing in &solids.missing {
        println!("  not solid: {missing}");
    }

    let start = loaded.entry(arrival.entry);
    let forward = start.forward();
    look.yaw = (-forward.x).atan2(-forward.z);
    look.pitch = 0.0;
    player.teleport(start.translation, look.yaw);
    if let Ok((mut horse, mut visibility)) = horse.single_mut() {
        horse.active = false;
        *visibility = Visibility::Hidden;
    }

    props::enter(&mut campaign, &catalog, &loaded, options.night);
    let position = props::standing(player.feet, player.yaw);
    let agent = campaign.join(0, position, true);
    campaign.0.host.stage.player = Some(agent);

    window.title = format!("{} — {}", warhorn_vfs::ENGINE_NAME, loaded.id);
    stage.commands.insert_resource(loaded.limits());
    stage.commands.insert_resource(Current {
        passages: loaded.passages(),
        settling: loaded.outdoors.is_some().then_some(SETTLING),
    });
}

/// Outdoors, the horse waits next to the player.
fn place_horse(
    mut commands: Commands,
    options: Res<WalkPlugin>,
    current: Option<ResMut<Current>>,
    solid: Solid,
    fixed: Res<Time<Fixed>>,
    player: Single<(Entity, &Walker), OnFoot>,
    mut horse: Query<(Entity, &mut Walker, &mut Visibility, &mut Horse)>,
    mut ticks: Local<f32>,
    mut mounted: Local<bool>,
) {
    let Some(mut current) = current else { return };
    let Some(wait) = current.settling else { return };
    let ticked = fixed.elapsed_secs() != *ticks;
    *ticks = fixed.elapsed_secs();
    if wait > 0 {
        current.settling = Some(wait - u32::from(ticked));
        return;
    }
    current.settling = None;
    let Ok((entity, mut walker, mut visibility, mut memory)) = horse.single_mut() else {
        return;
    };
    let (rider, player) = *player;
    let yaw = player.yaw;
    if let Some(place) = solid.place_near(&Build::HORSE, player.feet, yaw) {
        walker.teleport(place, yaw);
        (walker.active, walker.rider) = (true, false);
        memory.faced = yaw;
        *visibility = Visibility::Inherited;
        if options.mounted && !*mounted {
            *mounted = true;
            walker.rider = true;
            commands.entity(rider).insert(Rides(entity));
        }
    }
}

/// A click catches the mouse, Escape lets it go.
fn grab(
    options: Res<WalkPlugin>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut begun: Local<bool>,
) {
    let begins = !*begun && !options.free_mouse;
    *begun = true;
    if begins || buttons.just_pressed(MouseButton::Left) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    } else if keys.just_pressed(KeyCode::Escape) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

fn look(
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    mut look: ResMut<Look>,
) {
    if keys.just_pressed(KeyCode::KeyR) {
        look.first_person = !look.first_person;
    }
    if keys.just_pressed(KeyCode::CapsLock) {
        look.walks = !look.walks;
    }
    if cursor.grab_mode != CursorGrabMode::None {
        look.yaw -= motion.delta.x * MOUSE;
        look.pitch = (look.pitch - motion.delta.y * MOUSE).clamp(-STEEPEST_LOOK, STEEPEST_LOOK);
    }
}

/// Turns the keys into what the player or the horse wants to do.
fn go(
    time: Res<Time>,
    options: Res<WalkPlugin>,
    keys: Res<ButtonInput<KeyCode>>,
    look: Res<Look>,
    mut player: Single<(&mut Intent, Option<&Rides>), OnFoot>,
    mut horse: Query<(&mut Intent, &mut Horse, &Walker)>,
) {
    let held = |a, b| f32::from(keys.any_pressed([a, b]));
    let forward = held(KeyCode::KeyW, KeyCode::ArrowUp).max(f32::from(options.forward));
    let way = Vec2::new(
        held(KeyCode::KeyD, KeyCode::ArrowRight) - held(KeyCode::KeyA, KeyCode::ArrowLeft),
        forward - held(KeyCode::KeyS, KeyCode::ArrowDown),
    );
    let jump = keys.just_pressed(KeyCode::Space);
    let turned = |yaw: f32, way: Vec2| Quat::from_rotation_y(yaw) * Vec3::new(way.x, 0.0, -way.y);

    let (intent, rides) = &mut *player;
    let riding = rides.is_some();
    if !riding {
        let speed = gait::pace(way, !look.walks);
        intent.velocity = turned(look.yaw, way.normalize_or_zero() * speed);
        intent.yaw = look.yaw;
        intent.jump |= jump;
    }
    for (mut intent, mut horse, walker) in &mut horse {
        if !riding {
            // Left alone, it stops and stands.
            (intent.velocity, horse.asked) = (Vec3::ZERO, 0.0);
            continue;
        }
        let seconds = time.delta_secs();
        // It slows down at walls whatever the rider asks for.
        let speed = walker.local_velocity().y;
        horse.asked = horse.asked.clamp(speed - 1.5, speed + 1.5);
        horse.asked += way.y * Build::HORSE.acceleration * seconds;
        let backs = way.y < 0.0 && speed < 0.3;
        horse.asked = (horse.asked).clamp(if backs { -BACKING } else { 0.0 }, horse.top);
        if way.y == 0.0 && horse.asked < SLOWEST {
            horse.asked = 0.0;
        }
        let turn = if walker.grounded() { -way.x } else { 0.0 };
        // How fast it gets there is up to the horse.
        intent.yaw = walker.yaw + turn;
        intent.velocity = turned(walker.yaw, Vec2::Y * horse.asked);
        intent.jump |= jump && speed > 1.0;
    }
}
/// Finds what the player can reach.
fn aim(
    catalog: Res<Catalog>,
    campaign: Res<Campaign>,
    current: Option<Res<Current>>,
    look: Res<Look>,
    player: Single<(&Walker, Has<Rides>), OnFoot>,
    horse: Query<&Walker, With<Horse>>,
    mut target: ResMut<Target>,
) {
    let (player, rides) = *player;
    let Some(current) = current.filter(|_| !rides) else {
        *target = Target::Nothing;
        return;
    };
    let doors = (current.passages.iter().enumerate())
        .map(|(index, passage)| (Target::Door(index), passage.place));
    let props = (campaign.0.host.stage.props.iter().enumerate())
        .filter(|(_, prop)| {
            let kind = usize::try_from(prop.kind).ok();
            (kind.and_then(|k| catalog.module.scene_props.get(k))).is_some_and(props::usable)
        })
        .map(|(index, prop)| (Target::Prop(index), to_bevy_vec(prop.position.origin)));
    let horses = (horse.iter().filter(|h| h.active)).map(|h| (Target::Horse, h.feet));
    let facing = Quat::from_rotation_y(look.yaw) * Vec3::NEG_Z;
    let nearest = (doors.chain(props).chain(horses))
        .filter_map(|(target, place)| {
            let way = place - player.feet;
            let distance = way.with_y(0.0).length();
            let reached = distance < REACH && way.y.abs() < REACH_UP;
            // What the player looks at comes first.
            let aside = 1.0 - way.with_y(0.0).normalize_or_zero().dot(facing);
            reached.then_some((target, distance + aside))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    *target = nearest.map_or(Target::Nothing, |(target, _)| target);
}

/// F opens doors, uses winches, and gets on and off the horse.
fn act(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    target: Res<Target>,
    catalog: Res<Catalog>,
    solid: Solid,
    current: Option<Res<Current>>,
    mut campaign: ResMut<Campaign>,
    mut next: ResMut<Next>,
    mut message: ResMut<Message>,
    mut look: ResMut<Look>,
    mut player: Single<(Entity, &mut Walker, Has<Rides>), OnFoot>,
    mut horse: Query<(Entity, &mut Walker), With<Horse>>,
) {
    let Some(current) = current.filter(|_| keys.just_pressed(KeyCode::KeyF)) else {
        return;
    };
    let (entity, walker, rides) = &mut *player;
    if *rides {
        let Ok((_, mut horse)) = horse.single_mut() else {
            return;
        };
        if horse.velocity.length() > SLOW {
            message.say("The horse is too fast to get off.");
        } else if let Some(place) = solid.place_near(&walker.build, horse.feet, horse.yaw) {
            horse.rider = false;
            look.yaw = horse.yaw;
            walker.teleport(place, look.yaw);
            commands.entity(*entity).remove::<Rides>();
        } else {
            message.say("There is no room to get off.");
        }
        return;
    }
    match *target {
        Target::Nothing => {}
        Target::Horse => {
            if let Ok((horse, mut animal)) = horse.single_mut() {
                animal.rider = true;
                look.yaw = animal.yaw;
                commands.entity(*entity).insert(Rides(horse));
            }
        }
        Target::Prop(index) => {
            let stage = &mut campaign.0.host.stage;
            let player = stage.player.unwrap_or(0);
            if let Some(agent) = stage.agents.get_mut(player as usize) {
                agent.position = props::standing(walker.feet, walker.yaw);
            }
            if stage.props.get(index).is_some_and(|p| p.busy > 0.0) {
                return;
            }
            props::use_prop(&mut campaign, &catalog, index, player);
        }
        Target::Door(index) => {
            let door = current.passages[index];
            match doors::pass(&mut campaign.0, door.entry, door.option) {
                Ok(arrival) => next.0 = Some(arrival),
                Err(said) => message.say(said),
            }
        }
    }
}

/// Shows what F would do, and messages.
fn tell(
    time: Res<Time>,
    catalog: Res<Catalog>,
    campaign: Res<Campaign>,
    current: Option<Res<Current>>,
    target: Res<Target>,
    mut message: ResMut<Message>,
    walkers: Query<&Walker>,
    mut hint: Single<&mut Text, (With<Hint>, Without<Said>)>,
    mut said: Single<&mut Text, (With<Said>, Without<Hint>)>,
) {
    let door = |index: usize| {
        let passage = current.as_ref()?.passages.get(index)?;
        catalog.door_name(&campaign, passage)
    };
    let text = match *target {
        Target::Nothing => String::new(),
        Target::Door(index) => format!("F: {}", door(index).unwrap_or_else(|| "door".into())),
        Target::Prop(_) => "F: use".into(),
        Target::Horse => "F: mount".into(),
    };
    hint.set_if_neq(Text(text));
    if walkers.iter().any(|w| w.at_exit) {
        message.say("The scene ends here. There is no map to go to yet.");
    }
    message.seconds -= time.delta_secs();
    let text = if message.seconds > 0.0 {
        message.text.clone()
    } else {
        String::new()
    };
    said.set_if_neq(Text(text));
}

/// The camera looks over the shoulder, or out of the eyes.
fn view(
    solid: Solid,
    mut look: ResMut<Look>,
    player: Single<(&Transform, &mut Visibility, Has<Rides>), OnFoot>,
    mut horse: Query<(&Transform, &mut Horse), Without<Player>>,
    mut camera: Single<&mut Transform, OnlyCamera>,
) {
    let (place, mut visibility, rides) = player.into_inner();
    if let Ok((horse, mut memory)) = horse.single_mut() {
        let faces = horse.rotation.to_euler(EulerRot::YXZ).0;
        if rides {
            look.yaw += angle_between(memory.faced, faces);
        }
        memory.faced = faces;
    }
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
        let arm = turn * Vec3::Z * ARM[usize::from(rides)];
        let room = solid.between(pivot, pivot + arm, CAMERA_SIZE);
        let length = room.unwrap_or(arm.length());
        camera.translation = pivot + arm.normalize() * length;
        // Too close to see more than the inside of the head.
        if length < 0.6 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    };
    visibility.set_if_neq(shown);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    fn game(scene: &str, entry: u32, mounted: bool) -> App {
        let (mut app, _, catalog) = testing::without_window();
        let plugin = WalkPlugin {
            scene: catalog.scene(scene).unwrap(),
            entry: Some(entry),
            troop: outfit::find_troop(&catalog.module, "swadian_militia").unwrap(),
            seed: 1,
            mounted,
            night: false,
            first_person: false,
            forward: false,
            free_mouse: true,
            weather: Weather::FAIR,
        };
        app.insert_resource(catalog).add_plugins(plugin);
        testing::begin(&mut app);
        wait(&mut app, 0.5);
        app
    }

    fn wait(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            app.update();
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
        }
    }

    fn hold(app: &mut App, key: KeyCode, seconds: f32) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        wait(app, seconds);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(key);
        wait(app, 0.1);
    }

    fn title(app: &mut App) -> String {
        let mut windows = app.world_mut().query::<&Window>();
        windows.single(app.world()).unwrap().title.clone()
    }

    fn player(app: &mut App) -> Walker {
        let mut players = app.world_mut().query_filtered::<&Walker, OnFoot>();
        players.single(app.world()).unwrap().clone()
    }

    fn animal(app: &mut App) -> Walker {
        let mut horses = app.world_mut().query_filtered::<&Walker, With<Horse>>();
        horses.single(app.world()).unwrap().clone()
    }

    fn hint(app: &mut App) -> String {
        let mut hints = app.world_mut().query_filtered::<&Text, With<Hint>>();
        hints.single(app.world()).unwrap().0.clone()
    }

    #[test]
    #[ignore = "needs the game"]
    fn enters_the_tavern_and_leaves_it() {
        let mut app = game("town_1_center", 4, false);
        let outside = player(&mut app);
        let current = app.world().resource::<Current>();
        let door = (current.passages.iter())
            .find(|p| p.option == 4)
            .unwrap()
            .place;
        // Walks up to the door.
        let way = door - outside.feet;
        app.world_mut().resource_mut::<Look>().yaw = (-way.x).atan2(-way.z);
        hold(&mut app, KeyCode::KeyW, 1.5);
        assert!(hint(&mut app).contains("avern"), "{}", hint(&mut app));
        hold(&mut app, KeyCode::KeyF, 0.5);
        assert!(title(&mut app).contains("town_1_tavern"));
        assert!(player(&mut app).grounded() && !animal(&mut app).active);

        // Goes for a walk in the room and comes back to the door.
        let inside = player(&mut app).feet;
        hold(&mut app, KeyCode::KeyW, 1.0);
        assert!(player(&mut app).feet.distance(inside) > 1.0);
        hold(&mut app, KeyCode::KeyS, 4.0);
        assert!(hint(&mut app).contains("town center"), "{}", hint(&mut app));
        hold(&mut app, KeyCode::KeyF, 0.5);
        assert!(title(&mut app).contains("town_1_center"));
        let back = player(&mut app);
        assert!(back.grounded());
        assert!(back.feet.distance(outside.feet) < 0.5);
        assert!(animal(&mut app).active);
    }

    #[test]
    #[ignore = "needs the game"]
    fn starts_in_the_saddle() {
        let mut app = game("castle_1_exterior", 0, true);
        let horse = animal(&mut app);
        assert!(horse.rider && horse.yaw.abs() > 0.1);
        let look = app.world().resource::<Look>().yaw;
        assert!(
            angle_between(look, horse.yaw).abs() < 0.01,
            "{look} {}",
            horse.yaw
        );
    }

    #[test]
    #[ignore = "needs the game"]
    fn rides_a_horse() {
        let mut app = game("town_1_center", 0, false);
        let start = player(&mut app).feet;
        let horse = animal(&mut app);
        assert!(horse.active && horse.grounded());
        assert_eq!(hint(&mut app), "F: mount");
        hold(&mut app, KeyCode::KeyF, 0.2);
        assert!(animal(&mut app).rider);
        hold(&mut app, KeyCode::KeyW, 1.5);
        assert!(animal(&mut app).velocity.length() > 3.0);
        // Nobody jumps off at a gallop.
        hold(&mut app, KeyCode::KeyF, 0.1);
        assert!(animal(&mut app).rider);
        let before = animal(&mut app).yaw;
        hold(&mut app, KeyCode::KeyA, 0.4);
        assert!(angle_between(before, animal(&mut app).yaw) > 0.2);
        hold(&mut app, KeyCode::KeyS, 3.0);
        wait(&mut app, 1.0);
        assert!(animal(&mut app).velocity.length() < 0.5);
        assert!(player(&mut app).feet.distance(animal(&mut app).feet) < 0.1);
        assert!(player(&mut app).feet.distance(start) > 3.0);
        hold(&mut app, KeyCode::KeyF, 0.5);
        assert!(!animal(&mut app).rider);
        let distance = player(&mut app).feet.distance(animal(&mut app).feet);
        assert!((0.6..4.5).contains(&distance), "{distance}");
        assert!(player(&mut app).grounded());
    }
}

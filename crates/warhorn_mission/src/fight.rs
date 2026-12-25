//! Puts a battle on the stage: gives fighters bodies, moves them, shows what
//! they do, and tells the scripts about it.

// Systems take what they need.
#![allow(clippy::too_many_arguments)]

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_formats::text::Item;
use warhorn_render::pose::Clip;
use warhorn_render::rig::{Animator, Overlay};
use warhorn_render::{Library, costs, to_bevy_vec};
use warhorn_script::Position;
use warhorn_world::NOBODY;
use warhorn_world::agents::{ARMS, Agent, Demand, Motion, SLOTS, class};
use warhorn_world::modifiers::{self, modified};
use warhorn_world::spawns::Newcomer;
use warhorn_world::tableaux::{self, ITEM_INIT};

use crate::agent::{AgentSpawner, DRAW_STEPS, Holders, Hung, Shapes, clips};
use crate::battle::gear::{Ammunition, Gear, Steed, Talent, Weapon};
use crate::battle::moves::{self, Moves, Style, Way};
use crate::battle::rules::{Part, Rules};
use crate::battle::{
    Act, Battle, DISMOUNTING, Event, FALLEN, Fate, Fighter, Forced, MOUNTING, REELS, Scenery, Side,
    Struck, Verdict,
};
use crate::gait::{Figure, FiguresShown, Rides, Stance};
use crate::mission::{Attire, Mission, Muster, Recruit, Scripted};
use crate::nav::Paths;
use crate::outfit::{self, Outfit, kind};
use crate::props;
use crate::props::{Campaign, PropPart, from_bevy, standing};
use crate::things::Things;
use crate::walker::{Build, Intent, Limits, Solid, Walker, Walking, angle_between};
use crate::{Catalog, LoadedScene, SceneEntity};
use warhorn_render::detail::Levels;

/// Physics needs a few ticks before it knows a new scene.
const SETTLING: u32 = 4;
/// Seconds to change weapons, see [`crate::battle`].
const DRAWING: f32 = 0.7;
/// Seconds in which a weapon or shield is up, at most.
const RAISING: f32 = 0.12;
/// Seconds of preparing a kick, as the actions of both modules say.
/// Meters per second for each kilometer per hour.
const KILOMETERS: f32 = 1.0 / 3.6;
/// Arrows that stay in bodies. The oldest ones vanish first.
const STUCK: usize = 300;
/// Seconds in which someone keeps a weapon that a script has chosen. The
/// tactics of modules choose about once a second. An estimate.
pub(crate) const CHOSEN: f32 = 2.0;
/// Seconds in which someone tries to strike as a script wants it.
const PATIENCE: f32 = 2.0;
/// Fighters who flee are gone when they are this near to where they came from.
const HOME: f32 = 4.0;

/// What answers the battle when somebody is about to be hurt.
type Judge<'a> = dyn FnMut(&Battle, &Struck) -> Verdict + Send + 'a;

/// A judge that the battle can ask while it goes on. By itself it is a scene
/// with nothing in it, for damage that is dealt outside of a step.
struct Asked<'a, 'b>(Option<Mutex<&'a mut Judge<'b>>>);

impl Scenery for Asked<'_, '_> {
    fn hit(&self, battle: &Battle, struck: &Struck) -> Option<Verdict> {
        let mut judge = self.0.as_ref()?.lock().ok()?;
        Some((*judge)(battle, struck))
    }

    fn obstacle(&self, _: Vec3, _: Vec3) -> Option<f32> {
        None
    }

    fn route(&self, _: Vec3, _: Vec3) -> Option<Vec<Vec3>> {
        None
    }

    fn edge(&self, _: Vec3) -> f32 {
        f32::MAX
    }
}

/// Meters from a place to the edge of the scene.
fn edge(limits: &Limits, at: Vec3) -> f32 {
    let area = limits.area;
    let (low, high) = (at.xz() - area.min, area.max - at.xz());
    low.min(high).min_element()
}

/// The solid scene and the ways through it.
struct Land<'a, 'b, 'w, 's> {
    asked: Asked<'a, 'b>,
    solid: &'a Solid<'w, 's>,
    paths: &'a Paths,
    limits: &'a Limits,
    /// Which scene props blows and missiles do something to, by their number.
    targets: Vec<bool>,
}

impl Scenery for Land<'_, '_, '_, '_> {
    fn hit(&self, battle: &Battle, struck: &Struck) -> Option<Verdict> {
        self.asked.hit(battle, struck)
    }

    fn has_targets(&self) -> bool {
        !self.targets.is_empty()
    }

    fn target(&self, from: Vec3, to: Vec3) -> Option<usize> {
        let prop = self.solid.prop_hit(from, to)?;
        self.targets.get(prop).copied()?.then_some(prop)
    }

    fn obstacle(&self, from: Vec3, to: Vec3) -> Option<f32> {
        self.solid.hit(from, to)
    }

    fn route(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let up = Vec3::Y * 0.6;
        let clear = |a: Vec3, b: Vec3| !self.solid.blocked(a + up, b + up);
        self.paths.route(from, to, &clear)
    }

    fn gallops(&self, from: Vec3, way: Vec3) -> bool {
        /// Meters between looks at the ground.
        const STRIDE: f32 = 2.0;
        /// How far the ground may rise or fall on a stride.
        const STEEP: f32 = 3.0;
        /// Where the breast of a horse is.
        const BREAST: Vec3 = Vec3::new(0.0, 0.9, 0.0);
        let strides = (way.length() / STRIDE).ceil().max(1.0);
        let stride = way / strides;
        let mut at = from;
        (0..strides as usize).all(|_| {
            let top = at + stride + Vec3::Y * STEEP;
            let Some(depth) = self.solid.hit(top, top - Vec3::Y * 2.0 * STEEP) else {
                return false;
            };
            let next = top - Vec3::Y * depth;
            let free = !self.solid.blocked(at + BREAST, next + BREAST);
            at = next;
            free && self.edge(next) > 1.0
        })
    }

    fn edge(&self, at: Vec3) -> f32 {
        edge(self.limits, at)
    }
}

/// What a body shows, so that it changes only when that does.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    act: Act,
    style: Style,
    /// Counts things that start over.
    held: Option<usize>,
    couched: bool,
    rears: bool,
}

/// An animation over the steps, and how its time is counted.
struct Performance {
    clip: Clip,
    /// Its number in the module.
    action: i64,
    whole: bool,
    /// Seconds of the animation per second of the act.
    rate: f32,
    /// Its last frame stays when it is over.
    holds: bool,
}

/// Master flag of an action: it keeps the last frame. In the files, just the
/// actions have it that must not end by themselves: falls, drawn weapons, held
/// blocks and those who wait at a wedding.
const KEEPS_LAST_FRAME: i64 = 0x0400_0000;

impl Performance {
    /// Whether it makes room for something else after so many seconds.
    fn is_over(&self, played: f32) -> bool {
        !self.clip.cyclic && !self.holds && played > self.clip.duration
    }
}

/// What an item that hangs on a fighter is to them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    Weapon(usize),
    Shield,
    /// Arrows or bolts of an item.
    Ammunition(i64),
}

/// An item that hangs on a fighter.
struct Carried {
    role: Role,
    hung: Hung,
    /// Whether it is seen and which shape it has, once that is set.
    now: Option<(bool, usize)>,
}

/// The shapes of a bow or a crossbow in the hand.
struct Strung {
    weapon: usize,
    shapes: Shapes,
    now: usize,
}

/// Which of the shapes from empty to full says how much is left.
fn filled(left: i64, full: i64, count: usize) -> usize {
    let most = count.saturating_sub(1) as i64;
    let full = full.max(1);
    ((left.clamp(0, full) * most + full - 1) / full) as usize
}

/// Whether an item that hangs on a fighter is seen, and with which shape.
fn carried_look(fighter: &Fighter, carried: &Carried) -> (bool, usize) {
    let amount = |feed: Option<&Ammunition>| {
        let count = carried.hung.empties.as_ref().map_or(0, Shapes::count);
        feed.map_or(count.saturating_sub(1), |f| filled(f.left, f.full, count))
    };
    let feeds = &fighter.gear.ammunition;
    match carried.role {
        // With the arms put away the shield is on the back too.
        Role::Shield => (fighter.gear.shield.is_some() && !fighter.shield_on_arm(), 0),
        Role::Ammunition(item) => {
            let feed = feeds.iter().flatten().find(|f| f.item == item);
            (true, amount(feed))
        }
        Role::Weapon(weapon) => {
            let held = fighter.held == Some(weapon);
            if carried.hung.empties.is_some() {
                (true, amount(feeds.get(weapon).and_then(Option::as_ref)))
            } else {
                (!held || carried.hung.holster, usize::from(held))
            }
        }
    }
}

/// Whether an item is seen on one who carries these arms: arrows and bolts need
/// their bow or crossbow, a shield a weapon that leaves a hand for it, thrown
/// ones such as javelins too.
fn seen(item: &Item, arms: &[&Item]) -> bool {
    let any = |wanted: &dyn Fn(&Item) -> bool| arms.iter().any(|i| wanted(i));
    match kind(item) {
        outfit::ARROWS => any(&|i| kind(i) == outfit::BOW),
        outfit::BOLTS => any(&|i| kind(i) == outfit::CROSSBOW),
        outfit::SHIELD => any(&|i| Weapon::new(0, i).is_some_and(|w| !w.both_hands)),
        _ => true,
    }
}

/// Hangs the arms of a fighter on them, and gets the shapes of their bows.
fn hang_arms(
    spawner: &mut AgentSpawner,
    holders: &Holders,
    module: &Module,
    arms: &[&Item],
) -> (Vec<Carried>, Vec<Strung>) {
    let (mut carried, mut strung) = (Vec::new(), Vec::new());
    let (mut weapons, mut has_shield) = (0, false);
    for &item in arms {
        let role = if Weapon::new(0, item).is_some() {
            if let Some(shapes) = spawner.strings(item) {
                let weapon = weapons;
                let now = 0;
                strung.push(Strung {
                    weapon,
                    shapes,
                    now,
                });
            }
            weapons += 1;
            Role::Weapon(weapons - 1)
        } else if kind(item) == outfit::SHIELD && !has_shield {
            has_shield = true;
            Role::Shield
        } else if matches!(kind(item), outfit::ARROWS | outfit::BOLTS) {
            let number = module.items.iter().position(|i| std::ptr::eq(i, item));
            Role::Ammunition(number.map_or(NOBODY, |n| n as i64))
        } else {
            continue;
        };
        // A quiver or a shield is seen only on those who have a weapon for it.
        let hung = seen(item, arms).then(|| spawner.hang(item, holders));
        if let Some(hung) = hung.flatten() {
            let now = None;
            carried.push(Carried { role, hung, now });
        }
    }
    (carried, strung)
}

/// The entities of a fighter.
struct Body {
    root: Entity,
    animator: Entity,
    /// The meshes of each weapon, and those of the shield, with their items.
    weapons: Vec<(i64, Vec<Entity>)>,
    shield: (i64, Vec<Entity>),
    carried: Vec<Carried>,
    strung: Vec<Strung>,
    /// Only people have them.
    holders: Option<Holders>,
    in_hand: (Option<usize>, bool),
    /// The horse it sits on.
    horse: Option<Entity>,
    shown: Option<Shown>,
    performance: Option<Performance>,
    /// An animation that a script asked for, and how long it has been played.
    asked: Option<(Performance, f32)>,
    /// What is asked for is new and is to be gone over to.
    fresh: bool,
    down: bool,
    /// What the scripts were told last.
    told: Option<(Position, i64)>,
}

impl Body {
    /// Bare: nothing in the hands and nothing told yet.
    fn new(root: Entity, animator: Entity) -> Self {
        Self {
            root,
            animator,
            weapons: Vec::new(),
            shield: (NOBODY, Vec::new()),
            carried: Vec::new(),
            strung: Vec::new(),
            holders: None,
            in_hand: (None, false),
            horse: None,
            shown: None,
            performance: None,
            asked: None,
            fresh: false,
            down: false,
            told: None,
        }
    }
}

/// A missile that has hit something.
struct Landed {
    id: u32,
    item: i64,
    place: Vec3,
    velocity: Vec3,
    victim: Option<usize>,
    /// Its number among the props if it can be taken up.
    thing: Option<usize>,
}

/// A battle that is being fought in the scene.
#[derive(Resource)]
pub struct Fight {
    pub battle: Battle,
    pub mission: Mission,
    /// The fighter whom the player controls.
    pub player: Option<usize>,
    /// What happened since the last frame, for messages and sounds.
    pub news: Vec<Event>,
    /// What is kept of the things on the ground, and the fighters whose arms
    /// have changed and are not shown so yet.
    pub(crate) things: Things,
    pub(crate) stale: BTreeSet<usize>,
    /// Nobody moves while the player talks or looks at a window.
    pub paused: bool,
    /// A script has turned the fighter of the player, so the view has to follow.
    pub turned: bool,
    /// Ticks until the physics knows the scene.
    settling: u32,
    bodies: Vec<Body>,
    /// Animations by the names of their actions, with the numbers of these.
    clips: HashMap<String, Option<(Clip, i64)>>,
    landed: Vec<Landed>,
    flying: HashMap<u32, Entity>,
    /// The missiles that stick in bodies.
    stuck: VecDeque<Entity>,
}

impl Fight {
    /// Prepares a battle in a scene that has been entered.
    pub fn new(
        campaign: &mut Campaign,
        catalog: &Catalog,
        library: &Library,
        loaded: &LoadedScene,
        muster: Muster,
    ) -> Self {
        let module = &catalog.module;
        let rules = Rules::new(module);
        let moves = Moves::new(module, &library.data);
        Self {
            battle: Battle::new(rules, moves, muster.seed),
            mission: Mission::new(campaign, catalog, loaded, &loaded.limits(), muster),
            player: None,
            news: Vec::new(),
            things: Things::default(),
            stale: BTreeSet::new(),
            paused: false,
            turned: false,
            settling: SETTLING,
            bodies: Vec::new(),
            clips: HashMap::new(),
            landed: Vec::new(),
            flying: HashMap::new(),
            stuck: VecDeque::new(),
        }
    }

    /// The entity of a fighter.
    pub fn body(&self, index: usize) -> Option<Entity> {
        self.bodies.get(index).map(|b| b.root)
    }

    /// The entity of a fighter that has the bones.
    pub fn figure(&self, index: usize) -> Option<Entity> {
        self.bodies.get(index).map(|b| b.animator)
    }

    /// Whether everyone who is there at the start has appeared.
    /// The items that hang on the body of a fighter: whether each is seen and
    /// which of its shapes it has.
    pub fn hanging(&self, index: usize) -> Vec<(i64, bool, usize)> {
        let fighter = &self.battle.fighters[index];
        let carried = self.bodies.get(index).map(|b| &b.carried);
        let one = |carried: &Carried| {
            let (seen, shape) = carried.now?;
            let item = match carried.role {
                Role::Weapon(at) => fighter.gear.weapons.get(at)?.item,
                Role::Shield => fighter.gear.shield.as_ref()?.item,
                Role::Ammunition(item) => item,
            };
            Some((item, seen, shape))
        };
        carried.into_iter().flatten().filter_map(one).collect()
    }

    pub fn has_begun(&self) -> bool {
        !self.bodies.is_empty()
    }
}

/// Brings new fighters into the scene.
fn enlist(
    mut spawner: AgentSpawner,
    catalog: Option<Res<Catalog>>,
    campaign: Option<ResMut<Campaign>>,
    fight: Option<ResMut<Fight>>,
    paths: Option<Res<Paths>>,
    solid: Solid,
    props: Query<(Entity, &PropPart), With<Mesh3d>>,
) {
    let (Some(catalog), Some(mut campaign), Some(mut fight), Some(paths)) =
        (catalog, campaign, fight, paths)
    else {
        return;
    };
    if fight.settling > 0 || fight.paused {
        return;
    }
    let fight = &mut *fight;
    let first = fight.bodies.len();
    // Whom scripts have spawned have their numbers already.
    let newcomers = std::mem::take(&mut campaign.0.host.stage.field.newcomers);
    for newcomer in newcomers {
        let came = fight.welcome(&mut spawner, &catalog.module, &mut campaign, newcomer);
        if let Err(error) = came {
            spawner.library.missing.insert(error);
        }
    }
    let recruits = fight.mission.recruits(&mut campaign, &solid, &paths);
    for recruit in recruits {
        if let Err(error) = fight.enlist(&mut spawner, &catalog.module, &mut campaign, &recruit) {
            spawner.library.missing.insert(error);
        }
    }
    for agent in first..fight.bodies.len() {
        fight.mission.appeared(&mut campaign, agent);
    }
    campaign.0.host.stage.field.mustered |= fight.has_begun();
    fight.rearm(&mut campaign, &catalog.module);
    for index in std::mem::take(&mut fight.stale) {
        fight.redress(&mut spawner, &catalog.module, &mut campaign, index);
    }
    Fight::paint_props(&mut spawner, &catalog.module, &mut campaign, &props);
}

impl Fight {
    /// Gives a body to whom a script has spawned.
    fn welcome(
        &mut self,
        spawner: &mut AgentSpawner,
        module: &Module,
        campaign: &mut Campaign,
        newcomer: Newcomer,
    ) -> Result<(), String> {
        let (number, horse) = match newcomer {
            Newcomer::Person { agent, horse } => (agent, horse),
            Newcomer::Horse { agent, item } => (agent, Some(item)),
        };
        if number != self.battle.fighters.len() {
            return Err(format!("a body for the spawned agent {number}"));
        }
        let stage = &campaign.0.host.stage;
        let Some(record) = stage.agents.get(number) else {
            return Err(format!("the spawned agent {number}"));
        };
        let feet = to_bevy_vec(record.position.origin);
        let ahead = record.position.axes[1];
        let yaw = (-ahead[0]).atan2(ahead[1]);
        if let Newcomer::Horse { item, .. } = newcomer {
            let (steed, body) = self.steed(spawner, module, item, None, feet, yaw, false)?;
            self.battle
                .join(Fighter::horse(steed, record.team, feet, yaw), None);
            self.bodies.push(body);
            return Ok(());
        }
        let recruit = Recruit {
            troop: record.troop,
            team: record.team,
            party: record.party,
            entry: record.entry,
            on_foot: horse.is_none(),
            is_player: stage.player == Some(number as i64),
            feet,
            yaw,
            seed: self.mission.seed(number),
            attire: self.mission.is_of_campaign().then(Attire::default),
            scripted: Some(Scripted {
                agent: number,
                horse,
            }),
        };
        self.enlist(spawner, module, campaign, &recruit)
    }

    /// A horse with its body, ridden or not. The state is that of the copy of
    /// the item that its rider has.
    #[allow(clippy::too_many_arguments)]
    fn steed(
        &self,
        spawner: &mut AgentSpawner,
        module: &Module,
        item: i64,
        state: Option<i64>,
        feet: Vec3,
        yaw: f32,
        ridden: bool,
    ) -> Result<(Steed, Body), String> {
        let found = usize::try_from(item).ok().and_then(|i| module.items.get(i));
        let (found, mesh) = found
            .and_then(|found| Some((found, outfit::mesh(found)?)))
            .ok_or_else(|| format!("there is no horse {item}"))?;
        let kind = Steed::new(item, &modified(module, found, state.unwrap_or(0)));
        let build = Build {
            turning: kind.turning,
            ..Build::HORSE
        };
        let mut walker = Walker::new(build, feet, yaw);
        walker.rider = ridden;
        let place = Transform::from_translation(feet).with_rotation(Quat::from_rotation_y(yaw));
        let root = (spawner.commands)
            .spawn((SceneEntity, walker, place, Visibility::default()))
            .id();
        let animator = spawner.horse(mesh, root)?;
        (spawner.commands.entity(root)).insert(Figure::horse(animator));
        Ok((kind, Body::new(root, animator)))
    }

    fn enlist(
        &mut self,
        spawner: &mut AgentSpawner,
        module: &Module,
        campaign: &mut Campaign,
        recruit: &Recruit,
    ) -> Result<(), String> {
        let troop = usize::try_from(recruit.troop)
            .ok()
            .and_then(|t| module.troops.get(t))
            .ok_or_else(|| format!("there is no troop {}", recruit.troop))?;
        let world = &mut campaign.0.host;
        let person = (world.troop(recruit.troop)).map_err(|e| format!("{}: {e:?}", troop.id))?;
        let seed = recruit.seed;
        let mut outfit = match &recruit.attire {
            Some(attire) => {
                let chosen = world.player_dresses(recruit.troop);
                Outfit::worn(
                    module,
                    troop,
                    person,
                    chosen,
                    seed,
                    attire.flags,
                    &attire.items,
                )
            }
            None => Outfit::choose(module, troop, seed),
        }
        .ok_or_else(|| format!("{} has no skins", module.name))?;
        let horse = match recruit.scripted {
            // The world has chosen it.
            Some(scripted) => scripted.horse.and_then(|item| {
                outfit.horse = None;
                usize::try_from(item).ok().and_then(|i| module.items.get(i))
            }),
            None => outfit.horse.take().filter(|_| !recruit.on_foot),
        };
        let is_hero = person.is_hero();
        // Heroes bring their wounds along.
        let hurts = recruit.attire.is_some() && is_hero && !self.mission.is_practice;
        let health = if hurts {
            person.health as f32 / 100.0
        } else {
            1.0
        };
        let flags = person.flags;
        let talent = Talent::new(module, person);
        // Each fights with the copy of an item that they have.
        let gear = Gear::new(module, &outfit, &|item| modifiers::state_of(person, item));
        let number = |item: &Item| {
            let at = module.items.iter().position(|i| std::ptr::eq(i, item));
            at.map_or(NOBODY, |id| id as i64)
        };
        let mut slots = [NOBODY; SLOTS];
        for (slot, item) in slots[..ARMS].iter_mut().zip(&outfit.arms) {
            *slot = number(item);
        }
        let armor = [outfit.head, outfit.body, outfit.legs, outfit.hands];
        for (slot, item) in slots[ARMS..].iter_mut().zip(armor) {
            *slot = item.map_or(NOBODY, number);
        }
        let place = Transform::from_translation(recruit.feet)
            .with_rotation(Quat::from_rotation_y(recruit.yaw));

        let (agent, arms, holders) = spawner.spawn_armed(module, &outfit, place)?;
        let (carried, strung) = hang_arms(spawner, &holders, module, &outfit.arms);
        let mut weapons = Vec::new();
        let mut shield = (NOBODY, Vec::new());
        // Those of the items that may carry arms of a lord.
        let mut painted: Vec<(&Item, Vec<Entity>)> = (outfit.arms.iter().copied())
            .zip(arms.iter().cloned())
            .chain(outfit.body.map(|body| (body, agent.torso.clone())))
            .collect();
        // A shield on the back shows the same arms.
        let on_back = carried.iter().find(|c| c.role == Role::Shield);
        let shield_item = outfit.arms.iter().find(|i| kind(i) == outfit::SHIELD);
        painted.extend(
            shield_item
                .zip(on_back)
                .map(|(&item, c)| (item, c.hung.parts.clone())),
        );
        painted.retain(|(item, _)| item.triggers.iter().any(|t| t.interval == ITEM_INIT));
        for (item, parts) in outfit.arms.iter().zip(arms) {
            if Weapon::new(0, item).is_some() {
                weapons.push((number(item), parts));
            } else if kind(item) == outfit::SHIELD && shield.1.is_empty() {
                shield = (number(item), parts);
            }
        }
        spawner.commands.entity(agent.root).insert((
            SceneEntity,
            Walker::new(Build::HUMAN, recruit.feet, recruit.yaw),
            Figure::human(agent.body),
        ));

        let mut fighter = Fighter::new(talent, gear, recruit.team, recruit.feet, recruit.yaw);
        fighter.troop = recruit.troop;
        fighter.division = class::of_troop(flags);
        fighter.on_foot = class::on_foot(flags);
        fighter.is_hero = is_hero;
        fighter.health = (fighter.full * health).max(1.0);
        if campaign.0.host.stage.field.peaceful {
            fighter.held = None;
        }
        if recruit.is_player {
            fighter.mind = None;
        }
        let mut rider = Body {
            weapons,
            shield,
            carried,
            strung,
            holders: Some(holders),
            ..Body::new(agent.root, agent.body)
        };
        let mut steed = None;
        let mut mount = None;
        if let Some(item) = horse {
            let number = module.items.iter().position(|i| std::ptr::eq(i, item));
            let number = number.map_or(-1, |n| n as i64);
            let person = campaign.0.host.troop(recruit.troop).ok();
            let state = person.map(|p| modifiers::state_of(p, number));
            let (kind, body) = self.steed(
                spawner,
                module,
                number,
                state,
                recruit.feet,
                recruit.yaw,
                true,
            )?;
            spawner.commands.entity(agent.root).insert(Rides(body.root));
            rider.horse = Some(body.root);
            mount = Some(body);
            steed = Some(kind);
        }

        let index = self.battle.join(fighter, steed);
        if recruit.is_player {
            self.player = Some(index);
        }
        let position = standing(recruit.feet, recruit.yaw);
        let is_new = recruit.scripted.is_none();
        if is_new {
            campaign.join(recruit.troop, position, true);
        }
        self.bodies.push(rider);
        if let Some(mount) = mount {
            let horse = self.battle.fighters[index + 1].steed.as_ref();
            if is_new {
                campaign.join(horse.map_or(-1, |h| h.item), position, false);
            }
            self.bodies.push(mount);
        }
        let stage = &mut campaign.0.host.stage;
        for number in index..self.battle.fighters.len() {
            let (agent, fighter) = (&mut stage.agents[number], &self.battle.fighters[number]);
            (agent.team, agent.entry) = (recruit.team, recruit.entry);
            agent.party = recruit.party;
            (agent.class, agent.division) = (fighter.class(), fighter.division);
            agent.partner = fighter.partner.map(|p| p as i64);
            agent.full_hit_points = fighter.full as i64;
            // What a script has asked for before there was a body.
            if let Some((points, absolute)) = agent.asked_health.take().filter(|_| !is_new) {
                let full = fighter.full as i64;
                let points = if absolute {
                    points
                } else {
                    points * full / 100
                };
                self.battle.fighters[number].health = points.clamp(1, full.max(1)) as f32;
            }
            agent.hit_points = self.battle.fighters[number].health as i64;
        }
        // A script may have changed them already.
        if is_new || stage.agents[index].slots.iter().all(|s| *s < 0) {
            stage.agents[index].slots = slots;
        }
        // From now on, what scripts change is noticed: also what they change
        // at once, when they hear that the agent has appeared.
        for number in index..self.battle.fighters.len() {
            let agent = &stage.agents[number];
            self.bodies[number].told = Some((agent.position, agent.hit_points));
        }
        if recruit.is_player {
            stage.player = Some(index as i64);
            if let Some(team) = stage.field.teams.get_mut(recruit.team as usize) {
                team.leader = Some(index as i64);
            }
        }
        // The scripts ask whom the agent follows, so it is done last.
        for (item, parts) in painted {
            let number = index as i64;
            let picture = tableaux::heraldry(&mut campaign.0, item, number, recruit.troop);
            if let Some(picture) = picture {
                spawner.adorn(module, &parts, &picture);
            }
            let added = tableaux::added(&mut campaign.0);
            self.add_meshes(spawner, module, index, item, &added);
        }
        Ok(())
    }

    /// Adds to a weapon what its trigger has asked for.
    fn add_meshes(
        &mut self,
        spawner: &mut AgentSpawner,
        module: &Module,
        index: usize,
        item: &Item,
        meshes: &[String],
    ) {
        let weapons = &self.battle.fighters[index].gear.weapons;
        let held = (weapons.iter()).position(|w| {
            let number = usize::try_from(w.item).ok();
            number
                .and_then(|n| module.items.get(n))
                .is_some_and(|i| std::ptr::eq(i, item))
        });
        let body = &mut self.bodies[index];
        let (Some(held), Some(holders)) = (held, &body.holders) else {
            return;
        };
        for mesh in meshes {
            if let Some((_, parts)) = body.weapons.get_mut(held) {
                parts.extend(spawner.arm_with(mesh, item, holders));
            }
        }
    }

    /// Puts pictures on the scene props that have asked for one.
    fn paint_props(
        spawner: &mut AgentSpawner,
        module: &Module,
        campaign: &mut Campaign,
        parts: &Query<(Entity, &PropPart), With<Mesh3d>>,
    ) {
        let wanted = std::mem::take(&mut campaign.0.host.stage.field.painted);
        for (prop, tableau, parameter) in wanted {
            let found: Vec<Entity> = (parts.iter())
                .filter(|(_, part)| part.prop == prop)
                .map(|(entity, _)| entity)
                .collect();
            if let Some(picture) = tableaux::paint(&mut campaign.0, tableau, parameter) {
                spawner.adorn(module, &found, &picture);
            }
        }
    }

    /// Gives fighters the arms and the armor that scripts have changed.
    fn rearm(&mut self, campaign: &mut Campaign, module: &Module) {
        let changed: Vec<usize> = (campaign.0.host.stage.agents.iter().enumerate())
            .filter_map(|(index, agent)| agent.rearmed.then_some(index))
            .collect();
        for index in changed {
            let agent = &mut campaign.0.host.stage.agents[index];
            agent.rearmed = false;
            let (slots, troop) = (agent.slots, agent.troop);
            let Some(fighter) = self.battle.fighters.get_mut(index) else {
                continue;
            };
            let item = |slot: &i64| module.items.get(usize::try_from(*slot).ok()?);
            let arms: Vec<&Item> = slots[..ARMS].iter().filter_map(item).collect();
            let armor = slots[ARMS..].iter().filter_map(item);
            let person = campaign.0.host.troop(troop).ok();
            // What they have taken from the ground keeps its modifier.
            let taken = &self.things.modifiers;
            let state = |item| {
                let found = (taken.iter().rev()).find(|t| t.0 == index && t.1 == item);
                let own = || person.map_or(0, |p| modifiers::state_of(p, item));
                found.map_or_else(own, |t| t.2)
            };
            let mut gear = Gear::made_of(module, armor, &arms, &state);

            let in_hand = fighter.held.map(|_| fighter.weapon().base_item());
            let mut old = std::mem::take(&mut fighter.gear);
            // What they had before stays as it was: the piece, the form in use
            // and how much is left.
            for (weapon, feed) in gear.weapons.iter_mut().zip(&mut gear.ammunition) {
                let known = (old.weapons.iter()).position(|w| w.base_item() == weapon.base_item());
                let Some(known) = known else { continue };
                *weapon = old.weapons.remove(known);
                let before = old.ammunition.remove(known);
                if let (Some(feed), Some(before)) = (feed, before)
                    && feed.item == before.item
                {
                    (feed.left, feed.full) = (before.left, before.full);
                }
            }
            for quiver in &mut gear.loose {
                if let Some(before) = old.loose.iter().find(|q| q.item == quiver.item) {
                    (quiver.left, quiver.full) = (before.left, before.full);
                }
            }
            gear.keep_shields(&mut old);
            fighter.held =
                in_hand.and_then(|i| (gear.weapons.iter()).position(|w| w.base_item() == i));
            if matches!(fighter.act, Act::Draw(_)) {
                // The numbers of the weapons are others now.
                (fighter.act, fighter.time) = (Act::Free, 0.0);
            }
            fighter.gear = gear;
            self.stale.insert(index);
        }
    }

    /// Shows the arms that a fighter has now.
    fn redress(
        &mut self,
        spawner: &mut AgentSpawner,
        module: &Module,
        campaign: &mut Campaign,
        index: usize,
    ) {
        let (Some(fighter), Some(body)) =
            (self.battle.fighters.get(index), self.bodies.get_mut(index))
        else {
            return;
        };
        let Some(holders) = body.holders else {
            return;
        };
        let Some(agent) = campaign.0.host.stage.agents.get(index) else {
            return;
        };
        let (slots, troop) = (agent.slots, agent.troop);
        let item = |number: i64| module.items.get(usize::try_from(number).ok()?);
        let mut left = Vec::new();
        let mut had = std::mem::take(&mut body.weapons);
        for weapon in &fighter.gear.weapons {
            let known = had.iter().position(|(number, _)| *number == weapon.item);
            let parts = match known {
                Some(known) => had.remove(known).1,
                None => item(weapon.item)
                    .map(|item| spawner.arm(module, item, &holders))
                    .unwrap_or_default(),
            };
            body.weapons.push((weapon.item, parts));
        }
        left.extend(had.into_iter().flat_map(|(_, parts)| parts));
        let shield = fighter.gear.shield.as_ref().map_or(NOBODY, |s| s.item);
        if body.shield.0 != shield {
            left.append(&mut body.shield.1);
            body.shield.0 = shield;
            if let Some(shield) = item(shield) {
                body.shield.1 = spawner.arm(module, shield, &holders);
                let picture = tableaux::heraldry(&mut campaign.0, shield, index as i64, troop);
                if let Some(picture) = picture {
                    spawner.adorn(module, &body.shield.1, &picture);
                }
            }
        }
        // What hangs on them is hung anew, the weapons in the order in which
        // the fighter has them.
        let weapons = fighter.gear.weapons.iter().map(|w| w.base_item());
        let quivers = (slots[..ARMS].iter().copied()).filter(|s| {
            item(*s).is_some_and(|i| matches!(kind(i), outfit::ARROWS | outfit::BOLTS))
        });
        let arms: Vec<&Item> = (weapons.chain([shield]).chain(quivers))
            .filter_map(item)
            .collect();
        let (carried, strung) = hang_arms(spawner, &holders, module, &arms);
        if let Some(on_back) = carried.iter().find(|c| c.role == Role::Shield)
            && let Some(shield) = item(shield)
        {
            let picture = tableaux::heraldry(&mut campaign.0, shield, index as i64, troop);
            if let Some(picture) = picture {
                spawner.adorn(module, &on_back.hung.parts, &picture);
            }
        }
        left.extend(body.carried.drain(..).flat_map(|c| c.hung.parts));
        (body.carried, body.strung) = (carried, strung);
        for part in left {
            spawner.commands.entity(part).try_despawn();
        }
        (body.shown, body.in_hand) = (None, (Some(usize::MAX), false));
    }

    /// Does what scripts have asked for since the last tick.
    fn listen(&mut self, campaign: &mut Campaign, walkers: &mut Query<(&mut Walker, &mut Intent)>) {
        let mut gone = Vec::new();
        let stage = &mut campaign.0.host.stage;
        for (index, agent) in stage.agents.iter_mut().enumerate() {
            let (Some(fighter), Some(body)) =
                (self.battle.fighters.get_mut(index), self.bodies.get(index))
            else {
                break;
            };
            if !fighter.is_up() {
                continue;
            }
            if std::mem::take(&mut agent.vanishes) {
                gone.push(index);
                continue;
            }
            // New weapons have to be there first.
            if !agent.rearmed
                && let Some(item) = agent.draws.take()
            {
                let weapons = &fighter.gear.weapons;
                let drawn = weapons.iter().position(|w| w.item == item);
                // The other form of a weapon is drawn in that form.
                let turned =
                    (weapons.iter()).position(|w| w.other.as_ref().is_some_and(|o| o.item == item));
                let weapon = drawn.or_else(|| turned.filter(|at| fighter.switch_form(*at)));
                // A shield comes with a weapon.
                if weapon.is_some() || item < 0 {
                    (fighter.held, fighter.bare) = (weapon, false);
                    fighter.chosen = weapon.map_or(0.0, |_| CHOSEN);
                }
            }
            if let Some(demand) = agent.demand.take() {
                fighter.relax();
                fighter.forced = match demand {
                    Demand::Cancel => None,
                    Demand::Guard { direction, seconds } => {
                        Way::from_number(direction).map(|way| Forced::Guard { way, left: seconds })
                    }
                    Demand::Strike { direction, holds } => {
                        Way::from_number(direction).map(|way| Forced::Strike {
                            way,
                            holds,
                            left: PATIENCE,
                        })
                    }
                };
            }
            fighter.haste = agent.quickness as f32 / 100.0;
            fighter.spared = agent.immortal;
            fighter.pinned = agent.stays;
            fighter.power = agent.damage_percent as f32 / 100.0;
            fighter.faces = agent.look_at.map(|at| {
                let way = to_bevy_vec(at) - fighter.feet;
                (-way.x).atan2(-way.z)
            });
            if let Some(alarm) = agent.alarm.take() {
                fighter.held = (0..fighter.gear.weapons.len()).next().filter(|_| alarm);
                fighter.chosen = fighter.held.map_or(0.0, |_| CHOSEN);
            }
            if let Some((points, absolute)) = agent.asked_full.take() {
                let full = if absolute {
                    points as f32
                } else {
                    fighter.full * points as f32 / 100.0
                };
                fighter.full = full.max(1.0);
                fighter.health = fighter.health.min(fighter.full);
            }
            if std::mem::take(&mut agent.refill_shield)
                && let Some(shield) = &mut fighter.gear.shield
            {
                shield.hit_points = shield.full;
            }
            fighter.horse_haste = agent.horse_quickness as f32 / 100.0;
            (fighter.team, fighter.division) = (agent.team, agent.division);
            fighter.always_attacks = agent.always_attacks;
            fighter.fleeing = agent.fleeing;
            fighter.kick_allowed = agent.kick_allowed;
            fighter.speed_limit = agent.speed_limit.map(|l| l as f32 * KILOMETERS);
            fighter.errand =
                (agent.destination).map(|(place, fights)| (to_bevy_vec(place.origin), fights));
            if std::mem::take(&mut agent.refill) {
                for feed in fighter.gear.ammunition.iter_mut().flatten() {
                    if !feed.used_up {
                        feed.left = feed.full;
                    }
                }
            }
            for (item, left) in agent.loads.drain(..) {
                let feeds = fighter.gear.ammunition.iter_mut().flatten();
                for feed in feeds.filter(|feed| feed.item == item) {
                    feed.left = left.clamp(0, feed.full);
                }
            }
            let Some((position, hit_points)) = body.told else {
                continue;
            };
            if agent.hit_points != hit_points {
                fighter.health = (agent.hit_points as f32).clamp(1.0, fighter.full);
            }
            if agent.position != position
                && let Ok((mut walker, _)) = walkers.get_mut(body.horse.unwrap_or(body.root))
            {
                // A script that turns it says which way it looks.
                let yaw = if agent.position.axes == position.axes {
                    walker.yaw
                } else {
                    let ahead = agent.position.axes[1];
                    let yaw = (-ahead[0]).atan2(ahead[1]);
                    // They look there, too, or the chest would stay behind.
                    (fighter.yaw, fighter.wish.yaw) = (yaw, yaw);
                    self.turned |= Some(index) == self.player;
                    yaw
                };
                walker.teleport(to_bevy_vec(agent.position.origin), yaw);
            }
        }
        let grudges = &stage.field.grudges;
        if !grudges.is_empty() || !self.battle.grudges.is_empty() {
            self.battle.grudges = (grudges.iter())
                .filter_map(|(&(a, b), &relation)| {
                    let pair = (usize::try_from(a).ok()?, usize::try_from(b).ok()?);
                    Some((pair, relation < 0))
                })
                .collect();
        }
        gone.into_iter().for_each(|index| self.battle.leave(index));
        for blow in std::mem::take(&mut stage.field.blows) {
            let known = |id: i64| {
                let id = usize::try_from(id).ok()?;
                (id < self.battle.fighters.len()).then_some(id)
            };
            let Some(victim) = known(blow.victim) else {
                continue;
            };
            let attacker = known(blow.attacker);
            let harm = attacker.and_then(|a| self.battle.harm(a, Way::Over));
            let usual = harm.map_or(0.0, |h| h.amount);
            let damage = blow.damage.map_or(usual, |d| d as f32);
            let weapon = blow.item;
            let mission = &mut self.mission;
            let hears = mission.hears_hits();
            let mut judge =
                |battle: &Battle, struck: &Struck| mission.judge(campaign, battle, struck);
            let asked = Asked(hears.then(|| Mutex::new(&mut judge as &mut Judge)));
            (self.battle).deal(&asked, victim, attacker, damage, weapon);
        }
    }

    /// Tells the scripts how everyone is.
    fn tell(&mut self, campaign: &mut Campaign) {
        // Who has taken what out of a hand.
        let mut put_away: Vec<(usize, i64)> = Vec::new();
        let stage = &mut campaign.0.host.stage;
        let now = stage.field.seconds;
        let fighters = self.battle.fighters.iter().zip(&mut self.bodies);
        for (body_index, ((fighter, body), agent)) in fighters.zip(&mut stage.agents).enumerate() {
            note(agent, fighter);
            if fighter.is_up() {
                agent.class = fighter.class();
            } else {
                agent.removed.get_or_insert(now);
            }
            agent.kills = i64::from(fighter.kills);
            let shield = fighter
                .gear
                .shield
                .as_ref()
                .filter(|_| fighter.has_shield());
            if !agent.rearmed {
                let wielded = [fighter.weapon().item, shield.map_or(-1, |s| s.item)];
                let gone = left_hands(fighter, agent.wielded, wielded);
                put_away.extend(gone.map(|item| (body_index, item)));
                agent.wielded = wielded;
            }
            let velocity = Vec3::from(from_bevy(fighter.velocity));
            agent.speed = (agent.position.axes).map(|axis| Vec3::from(axis).dot(velocity));
            let feeds = fighter.gear.ammunition.iter().flatten();
            agent.ammunition = feeds.map(|f| f.left).sum();
            body.told = Some((agent.position, agent.hit_points));
        }
        for (agent, item) in put_away {
            self.mission.put_away(campaign, agent, item);
        }
    }
}

/// Tells the scripts where someone is, how they are and what they do.
pub(crate) fn note(agent: &mut Agent, fighter: &Fighter) {
    agent.position = standing(fighter.feet, fighter.yaw);
    agent.look = agent.position;
    agent.look.rotate(0, fighter.pitch.to_degrees());
    agent.hit_points = fighter.health.round() as i64;
    agent.parried = matches!(fighter.act, Act::Stopped { parried: true, .. });
    agent.behavior_target = fighter.target.map_or(NOBODY, |t| t as i64);
    agent.alive = matches!(fighter.fate, Fate::Fighting | Fate::Routed);
    agent.wounded = fighter.fate == Fate::Wounded;
    agent.routed = fighter.fate == Fate::Routed;
    agent.partner = fighter.partner.map(|p| p as i64);
    agent.motion = motion(&fighter.act);
}

/// What has been put away, going by what was in the hands before and now. What
/// is dropped, broken or taken away by a script is not put away.
fn left_hands(fighter: &Fighter, before: [i64; 2], now: [i64; 2]) -> impl Iterator<Item = i64> {
    let kept = |item: i64| {
        let is_weapon = fighter.gear.weapons.iter().any(|w| w.item == item);
        let shield = fighter.gear.shield.as_ref();
        is_weapon || shield.is_some_and(|s| s.item == item)
    };
    (before.into_iter().zip(now))
        .filter(move |&(before, now)| before >= 0 && before != now && kept(before))
        .map(|(before, _)| before)
        .filter(|_| fighter.is_up())
}

/// What the arms do, for the scripts.
fn motion(act: &Act) -> Motion {
    let (attack, defend, way) = match *act {
        Act::Ready(way) => (1, 0, Some(way)),
        Act::Release { way, spent } => (if spent { 3 } else { 2 }, 0, Some(way)),
        Act::Stopped { way, .. } => (4, 0, Some(way)),
        Act::Reload => (5, 0, None),
        Act::Parry(way) => (0, 1, Some(way)),
        Act::Guard(way) => (0, 2, Some(way)),
        _ => return Motion::default(),
    };
    Motion {
        attack,
        defend,
        direction: way.map_or(NOBODY, Way::number),
    }
}

/// One step of the battle, before the bodies move.
fn fight(
    time: Res<Time>,
    campaign: Option<ResMut<Campaign>>,
    fight: Option<ResMut<Fight>>,
    paths: Option<Res<Paths>>,
    limits: Option<Res<Limits>>,
    solid: Solid,
    mut walkers: Query<(&mut Walker, &mut Intent)>,
    globals: Query<&GlobalTransform>,
) {
    let (Some(mut campaign), Some(mut fight), Some(paths), Some(limits)) =
        (campaign, fight, paths, limits)
    else {
        return;
    };
    let fight = &mut *fight;
    if fight.settling > 0 {
        fight.settling -= 1;
        return;
    }
    if !fight.has_begun() {
        return;
    }
    if fight.paused {
        for (mut walker, mut intent) in &mut walkers {
            (intent.velocity, intent.jump, walker.push) = (Vec3::ZERO, false, Vec3::ZERO);
        }
        return;
    }
    let _whole = costs::span("fight");
    let seconds = time.delta_secs();
    for (fighter, body) in fight.battle.fighters.iter_mut().zip(&fight.bodies) {
        if let Ok((walker, _)) = walkers.get(body.root)
            && fighter.is_up()
            && body.horse.is_none()
        {
            (fighter.feet, fighter.velocity) = (walker.feet, walker.velocity);
            if fighter.is_horse() {
                fighter.yaw = walker.yaw;
            } else {
                fighter.airborne = !walker.grounded();
            }
        }
    }
    for index in 0..fight.battle.fighters.len() {
        let fighter = &fight.battle.fighters[index];
        if fighter.is_rider()
            && let Some(horse) = fighter.partner
        {
            let horse = &fight.battle.fighters[horse];
            let (feet, velocity) = (horse.feet, horse.velocity);
            let fighter = &mut fight.battle.fighters[index];
            (fighter.feet, fighter.velocity) = (feet, velocity);
        }
    }

    let orders = costs::span("fight/orders");
    fight.listen(&mut campaign, &mut walkers);
    (fight.mission).arrange(&campaign, &mut fight.battle, &paths, seconds);
    drop(orders);
    let targets = props::targets(&campaign);
    let mission = &mut fight.mission;
    let hears = mission.hears_hits();
    let campaigning = &mut *campaign;
    let mut judge = |battle: &Battle, struck: &Struck| mission.judge(campaigning, battle, struck);
    let land = Land {
        asked: Asked(hears.then(|| Mutex::new(&mut judge as &mut Judge))),
        solid: &solid,
        paths: &paths,
        limits: &limits,
        targets,
    };
    fight.battle.tick(seconds, &land);
    let items = costs::span("fight/items");
    fight.mission.use_items(&mut campaign, &mut fight.battle);
    drop(items);
    for index in 0..fight.battle.fighters.len() {
        let fighter = &fight.battle.fighters[index];
        let home = fighter.post.filter(|_| fighter.fleeing && fighter.is_up());
        if home.is_some_and(|(place, _)| place.distance(fighter.feet) < HOME) {
            fight.battle.leave(index);
        }
    }
    // What the player does with things, which the battle has taken note of.
    let module = Arc::clone(&campaign.0.host.module);
    if let Some(player) = fight.player {
        let wish = &mut fight.battle.fighters[player].wish;
        let (drop, take) = (std::mem::take(&mut wish.drop), wish.take.take());
        if drop {
            fight.drop_held(&mut campaign, &module, player);
        }
        if let Some(number) = take {
            fight.take_up(&mut campaign, &module, player, number);
        }
    }
    let stopped: Vec<_> = (fight.battle.missiles.iter())
        .filter_map(|m| Some((m.id, m.item, m.place, m.velocity, m.stopped?)))
        .collect();
    for (id, item, place, velocity, victim) in stopped {
        let thing = match victim {
            None => fight.stick(&mut campaign, &module, item, place),
            Some(_) => None,
        };
        fight.landed.push(Landed {
            id,
            item,
            place,
            velocity,
            victim,
            thing,
        });
    }

    let events = std::mem::take(&mut fight.battle.events);
    let scripts = costs::span("fight/scripts");
    fight.tell(&mut campaign);
    fight.mission.report(&mut campaign, &fight.battle, &events);
    fight.mission.pass(&mut campaign, &fight.battle, seconds);
    // What the fallen had in their hands goes down a while after them, where
    // the hands are then.
    fight.note_fallen(&campaign, &events);
    fight.let_fall(&mut campaign, &module, |fight, victim| {
        fight.bodies.get(victim)?.holders?.places(&globals)
    });
    fight.tidy(&mut campaign, &module, seconds);
    drop(scripts);
    fight.news.extend(events);
    if let Some(player) = fight.player.map(|p| &fight.battle.fighters[p])
        && player.is_up()
    {
        let distance = edge(&limits, player.feet);
        fight.mission.watch_edge(&mut campaign, distance);
    }

    for (index, body) in fight.bodies.iter().enumerate() {
        let Ok((mut walker, mut intent)) = walkers.get_mut(body.root) else {
            continue;
        };
        let drive = fight.battle.drive(index);
        let fighter = &fight.battle.fighters[index];
        let rider = (fighter.partner.filter(|_| fighter.is_horse())).unwrap_or(index);
        let rescue = fight.battle.fighters[rider].wish.rescue.take();
        let fighter = &mut fight.battle.fighters[index];
        if let Some(place) = rescue.and_then(|place| solid.floor(&walker.build, place)) {
            let yaw = walker.yaw;
            walker.teleport(place, yaw);
        }
        // Riders go where their horses go, and the dead stay where they are.
        walker.active = drive.is_some();
        walker.frozen = fighter.pinned;
        let Some(drive) = drive else { continue };
        intent.velocity = drive.velocity;
        intent.yaw = drive.yaw;
        intent.jump |= drive.jump;
        (walker.build.turning, walker.build.acceleration) = (drive.turning, drive.acceleration);
        walker.push = fighter.push;
        if let Some(jolt) = fighter.jolt.take() {
            walker.velocity = jolt.with_y(walker.velocity.y);
        }
    }
}

/// Puts fighters on their horses and takes them off, and those who are out of
/// the fight out of the scene.
fn part(
    mut commands: Commands,
    fight: Option<ResMut<Fight>>,
    solid: Solid,
    mut walkers: Query<&mut Walker>,
    mut visibilities: Query<&mut Visibility>,
) {
    let Some(mut fight) = fight else { return };
    let fight = &mut *fight;
    for index in 0..fight.bodies.len() {
        let fighter = &fight.battle.fighters[index];
        let mount =
            (fighter.partner.filter(|_| fighter.is_rider())).map(|horse| fight.bodies[horse].root);
        let body = &mut fight.bodies[index];
        if let Some(horse) = mount.filter(|_| body.horse.is_none()) {
            body.horse = Some(horse);
            commands.entity(body.root).insert(Rides(horse));
            if let Ok(mut walker) = walkers.get_mut(horse) {
                walker.rider = true;
            }
        }
        if !fighter.is_rider()
            && let Some(horse) = body.horse.take()
        {
            commands.entity(body.root).remove::<Rides>();
            let beside = walkers.get_mut(horse).ok().map(|mut walker| {
                walker.rider = false;
                (walker.feet, walker.yaw)
            });
            if let Ok(mut walker) = walkers.get_mut(body.root) {
                // Whoever gets off stays out of walls; who falls, falls where
                // the horse was.
                let room = beside
                    .filter(|_| !matches!(fighter.act, Act::Fallen { .. } | Act::Down))
                    .and_then(|(feet, yaw)| solid.place_near(&walker.build, feet, yaw));
                walker.teleport(room.unwrap_or(fighter.feet), fighter.yaw);
            }
        }
        if fighter.is_up() || body.down {
            continue;
        }
        body.down = true;
        if let Ok(mut walker) = walkers.get_mut(body.root) {
            walker.active = false;
        }
        if fighter.fate == Fate::Routed {
            if let Ok(mut visibility) = visibilities.get_mut(body.root) {
                *visibility = Visibility::Hidden;
            }
        } else {
            commands.entity(body.root).remove::<Figure>();
        }
    }
}

/// The names of the actions that show an act, the best first; whether the
/// legs join in; and the seconds in which it has to be over, if not in those
/// of the action.
struct Script {
    names: Vec<String>,
    whole: bool,
    rate: Rate,
}

enum Rate {
    /// Compared with the animation.
    Times(f32),
    /// Fills this many seconds.
    Fill(f32),
}

fn fall(fighter: &Fighter, index: usize, rode: bool) -> Script {
    let speed = fighter.velocity.length();
    let names: &[&str] = match (fighter.is_horse(), rode) {
        (true, _) if speed > 6.0 => &["horse_fall_roll", "horse_fall_in_place"],
        (true, _) => &["horse_fall_in_place", "horse_fall_right"],
        (_, true) if speed > 6.0 => &["fall_rider_right_forward", "fall_rider_right"],
        (_, true) => &["fall_rider_left", "fall_rider_right"],
        _ => &[
            "fall_chest_front",
            "fall_body_back",
            "fall_right_front",
            "fall_face_hold",
            "fall_abdomen_hold_front",
            "fall_head_front",
        ],
    };
    let choice = index % names.len();
    Script {
        names: vec![names[choice].into(), names[0].into()],
        whole: true,
        rate: Rate::Times(1.0),
    }
}

/// The poses that hold a blow off, the best first. The actions without `_keep`
/// go on into the push of a blow that was stopped and end far away from the
/// guard, so they only stand in for a pose that a module lacks.
fn guard(fighter: &Fighter, style: Style, way: Way) -> Vec<String> {
    let name = guarding(fighter, style, way);
    // Bare fists are raised and stay where they are.
    if style == Style::Fist && !fighter.has_shield() {
        return vec![name];
    }
    vec![format!("{name}_keep"), name]
}

fn guarding(fighter: &Fighter, style: Style, way: Way) -> String {
    if fighter.has_shield() {
        "defend_shield".into()
    } else {
        moves::guard(style, way)
    }
}

fn equipping(style: Style) -> &'static str {
    match style {
        Style::Two => "equip_greatsword",
        Style::Staff | Style::Lance => "equip_spear",
        Style::Bow => "equip_bow_back",
        Style::Crossbow => "equip_crossbow",
        Style::Fist | Style::Stone => "equip_default",
        _ => "equip_sword",
    }
}

/// Lets this much of the animation that was asked for have passed.
fn pass(agent: &mut Agent, body: &mut Body) {
    if let Some((performance, played)) = &mut body.asked
        && let Some(percent) = agent.animation_progress.take()
    {
        *played = performance.clip.duration * percent as f32 / 100.0;
    }
}

/// Finds out how a fighter shows what it is doing.
fn direct(battle: &Battle, index: usize, rode: bool) -> Option<Script> {
    let fighter = &battle.fighters[index];
    let (style, mounted) = (fighter.style(), fighter.is_rider());
    let pace = battle.quickness(index);
    let motion = |way| battle.moves.blow(style, way, mounted).name;
    let arms = |names: Vec<String>, rate| Script {
        names,
        whole: false,
        rate: Rate::Times(rate),
    };
    let body = |names: &[&str], seconds| Script {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        whole: true,
        rate: Rate::Fill(seconds),
    };
    let rears = (fighter.partner.filter(|_| mounted))
        .is_some_and(|horse| battle.fighters[horse].act == Act::Rear);
    Some(match fighter.act {
        Act::Down => fall(fighter, index, rode),
        Act::Mounting(_) => body(&["mount_horse"], MOUNTING),
        Act::Dismounting => body(&["dismount_horse"], DISMOUNTING),
        Act::Rear => Script {
            rate: Rate::Times(1.0),
            ..body(&["horse_rear"], 0.0)
        },
        _ if rears => Script {
            rate: Rate::Times(1.0),
            ..body(&["ride_rear"], 0.0)
        },
        Act::Free if fighter.is_couched() => arms(
            vec!["lancer_ride_4".into(), "lancer_ride_4_no_shield".into()],
            1.0,
        ),
        Act::Free => return None,
        Act::Kick { .. } => Script {
            rate: Rate::Times(1.0),
            ..body(&["kick_right_leg"], 0.0)
        },
        Act::Reels => body(&["strike3_abdomen_front", "strike_chest_front"], REELS),
        Act::Ready(way) => arms(vec![format!("ready_{}", motion(way))], pace),
        Act::Release { way, .. } => arms(vec![format!("release_{}", motion(way))], pace),
        Act::Stopped { way, parried } => {
            let kind = if parried { "parried" } else { "blocked" };
            arms(vec![format!("{kind}_{}", motion(way))], 1.0)
        }
        Act::Guard(way) => arms(guard(fighter, style, way), 1.0),
        Act::Parry(way) => {
            let name = guarding(fighter, style, way);
            let mut names = guard(fighter, style, way);
            names.insert(0, format!("{name}_parry_{}", index % 3 + 1));
            arms(names, 1.0)
        }
        Act::Hurt { part, side } => {
            let part = match part {
                Part::Head => "head",
                Part::Body => "chest",
                Part::Legs => "legs",
            };
            let side = match side {
                Side::Front => "front",
                Side::Back => "back",
                Side::Left => "left",
                Side::Right => "right",
            };
            let name = format!("strike_{part}_{side}");
            Script {
                whole: !mounted,
                ..arms(vec![name], 1.0)
            }
        }
        Act::Fallen { from_horse: true } => {
            body(&["rider_fall_roll", "strike_fall_back_rise"], FALLEN)
        }
        Act::Fallen { .. } => body(&["strike_fall_back_rise"], FALLEN),
        Act::Reload => {
            let name = if mounted {
                "reload_crossbow_horseback"
            } else {
                "reload_crossbow"
            };
            let seconds = battle.moves.reload(mounted) / pace;
            Script {
                whole: false,
                ..body(&[name, "reload_crossbow"], seconds)
            }
        }
        Act::Draw(weapon) => {
            let weapon = fighter.gear.weapons.get(weapon)?;
            let name = equipping(weapon.style(false, mounted));
            Script {
                whole: false,
                ..body(&[name], DRAWING)
            }
        }
    })
}

fn stance(fighter: &Fighter) -> Stance {
    match fighter.style() {
        _ if fighter.is_rider() => Stance::Empty,
        Style::One | Style::Javelin | Style::Knife | Style::Axe | Style::Stone => Stance::OneHanded,
        Style::Two => Stance::TwoHanded,
        Style::Staff | Style::Crossbow => Stance::Staff,
        Style::Lance => Stance::OneHanded,
        Style::Fist | Style::Bow => Stance::Empty,
    }
}

/// Where a fighter turns the upper body: to the enemy, and up or down. The
/// second number is how much farther the arms turn than the chest.
fn lean(battle: &Battle, fighter: &Fighter, walker: &Walker) -> (Vec2, f32) {
    let aims = matches!(
        fighter.act,
        Act::Ready(_) | Act::Release { .. } | Act::Guard(_) | Act::Stopped { .. }
    );
    if !fighter.is_up() || matches!(fighter.act, Act::Fallen { .. }) {
        return (Vec2::ZERO, 0.0);
    }
    let couched = fighter.is_couched();
    let pitch = if aims || couched { fighter.pitch } else { 0.0 };
    // A rider turns from the horse, within the limits of what they do.
    let (turned, arms) = match battle.horse_yaw(fighter) {
        Some(faces) => fighter.turn().map_or((0.0, 0.0), |turn| {
            let limited = turn.limit(angle_between(faces, fighter.yaw));
            (limited * turn.chest, limited * turn.arms)
        }),
        None => (angle_between(walker.yaw, fighter.yaw).clamp(-2.0, 2.0), 0.0),
    };
    (Vec2::new(turned, pitch), arms)
}

fn perform(
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    catalog: Option<Res<Catalog>>,
    library: Option<Res<Library>>,
    campaign: Option<ResMut<Campaign>>,
    fight: Option<ResMut<Fight>>,
    mut figures: Query<(&Walker, Option<&mut Figure>)>,
    mut animators: Query<&mut Animator>,
    mut visibilities: Query<&mut Visibility>,
    mut meshes: Query<(&mut Mesh3d, Option<&mut Levels>)>,
) {
    let (Some(catalog), Some(library), Some(mut fight)) = (catalog, library, fight) else {
        return;
    };
    let _whole = costs::span("update/acts");
    let Fight {
        battle,
        bodies,
        clips: known,
        ..
    } = &mut *fight;
    let mut find = |animator: &Animator, name: &str| {
        let clip = known.entry(name.to_owned()).or_insert_with(|| {
            let found = clips(&catalog.module, &library, name).ok()?;
            let actions = &catalog.module.actions;
            let action = (actions.iter()).position(|a| a.name.eq_ignore_ascii_case(name))?;
            Some((found.into_iter().next()?, action as i64))
        });
        clip.clone().filter(|(clip, _)| animator.fits(clip))
    };
    let mut campaign = campaign;
    if let Some(campaign) = &mut campaign {
        let agents = &mut campaign.bypass_change_detection().0.host.stage.agents;
        for (agent, body) in agents.iter_mut().zip(bodies.iter_mut()) {
            // Whoever only stands plays what a script has set for that.
            let idle = body.asked.is_none() && body.performance.is_none();
            let still = agent.speed.iter().all(|speed| speed.abs() < 0.2);
            let standing = agent.alive && !agent.wounded && still;
            let stands = agent.stand_animation.filter(|_| idle && standing);
            let Some(action) = agent.animation.take().or(stands) else {
                pass(agent, body);
                continue;
            };
            let action = usize::try_from(action).ok();
            if let Some(record) = action.and_then(|a| catalog.module.actions.get(a))
                && let Ok(animator) = animators.get(body.animator)
                && let Some((clip, action)) = find(animator, &record.name)
                // One that is played already goes on.
                && !(body.asked.as_ref()).is_some_and(|(p, _)| p.action == action)
            {
                let performance = Performance {
                    clip,
                    action,
                    whole: true,
                    rate: 1.0,
                    holds: record.master_flags & KEEPS_LAST_FRAME != 0,
                };
                body.asked = Some((performance, 0.0));
                body.fresh = true;
            }
            pass(agent, body);
        }
    }
    let late = fixed.overstep_fraction() * fixed.timestep().as_secs_f32();
    for (index, (fighter, body)) in battle.fighters.iter().zip(bodies).enumerate() {
        // What hangs on them, and the string of a bow in the hand.
        for carried in &mut body.carried {
            let look = carried_look(fighter, carried);
            if carried.now == Some(look) {
                continue;
            }
            let (seen, shape) = look;
            let mut all = true;
            for &part in &carried.hung.parts {
                match visibilities.get_mut(part) {
                    Ok(mut visibility) if seen => *visibility = Visibility::Inherited,
                    Ok(mut visibility) => *visibility = Visibility::Hidden,
                    Err(_) => all = false,
                }
            }
            let shapes = carried.hung.empties.as_ref();
            if let Some(shapes) = shapes.or(carried.hung.drawn.as_ref()) {
                all &= shapes.apply(shape, &carried.hung.parts, &mut meshes);
            }
            if all {
                carried.now = Some(look);
            }
        }
        for strung in &mut body.strung {
            if fighter.held != Some(strung.weapon) {
                continue;
            }
            let draw = (battle.drawn(index) * f32::from(DRAW_STEPS)).round() as usize;
            let parts = body.weapons.get(strung.weapon).map(|(_, parts)| parts);
            if let Some(parts) = parts.filter(|_| draw != strung.now)
                && strung.shapes.apply(draw, parts, &mut meshes)
            {
                strung.now = draw;
            }
        }
        let Ok(mut animator) = animators.get_mut(body.animator) else {
            continue;
        };
        if animator.resting {
            continue;
        }
        let Ok((walker, figure)) = figures.get_mut(body.root) else {
            continue;
        };
        if let Some(mut figure) = figure {
            figure.stance = stance(fighter);
        }
        let act = match fighter.act {
            // Hitting something changes nothing that can be seen.
            Act::Release { way, .. } => Act::Release { way, spent: false },
            Act::Kick { .. } => Act::Kick { landed: false },
            same => same,
        };
        let shown = Shown {
            act,
            style: fighter.style(),
            held: fighter.held,
            couched: fighter.is_couched(),
            rears: (fighter.partner).is_some_and(|p| battle.fighters[p].act == Act::Rear),
        };
        // The same act again, such as a second blow.
        let acts = body.shown != Some(shown);
        let begins = std::mem::take(&mut body.fresh) || acts;
        if acts {
            let rode = body.shown.is_some_and(|_| body.horse.is_some()) || body.horse.is_some();
            body.performance = direct(battle, index, rode).and_then(|script| {
                let (mut clip, action) =
                    script.names.iter().find_map(|name| find(&animator, name))?;
                if matches!(act, Act::Guard(_)) {
                    clip.blend = clip.blend.min(RAISING);
                }
                let rate = match script.rate {
                    Rate::Times(rate) => rate,
                    Rate::Fill(seconds) => clip.duration / seconds.max(0.01),
                };
                Some(Performance {
                    clip,
                    action,
                    whole: script.whole,
                    rate,
                    // The act says how long it is seen.
                    holds: true,
                })
            });
            if body.performance.is_some() {
                body.asked = None;
            }
            body.shown = Some(shown);
        }
        let seconds = match &shown.act {
            Act::Free => battle.seconds + late,
            _ => fighter.time + late,
        };
        let overlay = |p: &Performance, seconds: f32| {
            let seconds = seconds * p.rate;
            let seconds = if p.clip.cyclic {
                seconds
            } else {
                seconds.min(p.clip.duration * 0.999)
            };
            Overlay {
                clip: p.clip.clone(),
                seconds,
                whole: p.whole,
            }
        };
        // What a script asks for goes over what the act shows, such as the blow
        // with a shield of a mod over a raised guard.
        let shows = match &mut body.asked {
            Some((performance, played)) => {
                *played += time.delta_secs();
                let over = performance.is_over(*played);
                // Whoever walks off drops what they only stood there for.
                let moves = body.performance.is_none() && walker.velocity.length() > 0.5;
                let shows = overlay(performance, *played);
                if over || moves {
                    body.asked = None;
                    body.shown = None;
                }
                Some(shows)
            }
            None => body.performance.as_ref().map(|p| overlay(p, seconds)),
        };
        if let Some(campaign) = &mut campaign {
            let stage = &mut campaign.bypass_change_detection().0.host.stage;
            let asked = body.asked.as_ref().map(|(p, _)| p);
            let plays = asked.or(body.performance.as_ref());
            if let Some(agent) = stage.agents.get_mut(index) {
                agent.plays = plays.map_or(NOBODY, |p| p.action);
            }
        }
        // The dead need no more animation once they lie.
        if fighter.act == Act::Down
            && let Some(performance) = &body.performance
            && seconds > performance.clip.duration + 0.5
        {
            animator.resting = true;
        }
        // What a script plays is for the whole body and says itself which way
        // it turns.
        if body.asked.is_some() {
            (animator.lean, animator.arms) = (Vec2::ZERO, 0.0);
        } else if animator.lean != Vec2::ZERO || animator.arms != 0.0 || fighter.is_up() {
            (animator.lean, animator.arms) = lean(battle, fighter, walker);
        }
        animator.show_over(shows, begins);

        let in_hand = (fighter.held, fighter.shield_on_arm());
        if in_hand != body.in_hand {
            body.in_hand = in_hand;
            let mut show = |parts: &[Entity], shown: bool| {
                for part in parts {
                    if let Ok(mut visibility) = visibilities.get_mut(*part) {
                        *visibility = if shown {
                            Visibility::Inherited
                        } else {
                            Visibility::Hidden
                        };
                    }
                }
            };
            for (weapon, (_, parts)) in body.weapons.iter().enumerate() {
                show(parts, Some(weapon) == in_hand.0);
            }
            show(&body.shield.1, in_hand.1);
        }
    }
}

/// Shows arrows in the air and where they have hit.
fn fly(
    fixed: Res<Time<Fixed>>,
    catalog: Option<Res<Catalog>>,
    fight: Option<ResMut<Fight>>,
    mut spawner: AgentSpawner,
    animators: Query<&Animator>,
    mut places: Query<&mut Transform>,
    globals: Query<&GlobalTransform>,
) {
    let (Some(catalog), Some(mut fight)) = (catalog, fight) else {
        return;
    };
    let fight = &mut *fight;
    let toward = |place: Vec3, velocity: Vec3| {
        let up = if velocity.x.abs() + velocity.z.abs() < 0.01 {
            Vec3::X
        } else {
            Vec3::Y
        };
        Transform::from_translation(place).looking_to(velocity.normalize_or(Vec3::NEG_Z), up)
    };
    let mut entity = |spawner: &mut AgentSpawner, id: u32, item: i64, place: Transform| {
        *fight.flying.entry(id).or_insert_with(|| {
            let root = (spawner.commands)
                .spawn((SceneEntity, place, Visibility::default()))
                .id();
            let item = usize::try_from(item).ok();
            let parts = (item.and_then(|i| catalog.module.items.get(i)))
                .map(|item| spawner.flying(item))
                .unwrap_or_default();
            for part in parts {
                spawner.commands.spawn((
                    Mesh3d(part.mesh),
                    MeshMaterial3d(part.material),
                    ChildOf(root),
                ));
            }
            root
        })
    };
    let left = (1.0 - fixed.overstep_fraction()) * fixed.timestep().as_secs_f32();
    for missile in fight.battle.missiles.iter().filter(|m| m.stopped.is_none()) {
        let place = toward(missile.place - missile.velocity * left, missile.velocity);
        let shown = entity(&mut spawner, missile.id, missile.item, place);
        if let Ok(mut transform) = places.get_mut(shown) {
            *transform = place;
        }
    }
    let landed = std::mem::take(&mut fight.landed);
    for hit in landed {
        let place = toward(hit.place, hit.velocity);
        let shown = entity(&mut spawner, hit.id, hit.item, place);
        // It stays in the bone it is nearest to.
        let bone = hit.victim.and_then(|victim| {
            let animator = animators.get(fight.bodies.get(victim)?.animator).ok()?;
            (animator.joints.iter())
                .filter_map(|joint| Some((*joint, globals.get(*joint).ok()?)))
                .min_by(|a, b| {
                    let far = |t: &GlobalTransform| t.translation().distance_squared(hit.place);
                    far(a.1).total_cmp(&far(b.1))
                })
        });
        let mut commands = spawner.commands.entity(shown);
        if let Some((joint, global)) = bone {
            let local = GlobalTransform::from(place).reparented_to(global);
            commands.insert((local, ChildOf(joint)));
        } else {
            commands.insert(place);
        }
        match hit.thing {
            // It goes when its thing is taken or swept away.
            Some(number) => {
                spawner.commands.entity(shown).insert(PropPart::new(number));
            }
            None if hit.victim.is_some() => fight.stuck.push_back(shown),
            None => {}
        }
    }
    let flies = |id: &u32| (fight.battle.missiles.iter()).any(|m| m.id == *id);
    fight.flying.retain(|id, _| flies(id));
    while fight.stuck.len() > STUCK {
        if let Some(old) = fight.stuck.pop_front() {
            spawner.commands.entity(old).try_despawn();
        }
    }
}

/// Runs [`Fight`] if there is one.
pub struct FightPlugin;

impl Plugin for FightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, fight.before(Walking))
            .add_systems(
                Update,
                (
                    (part, enlist).chain().before(FiguresShown),
                    (perform, fly).chain().after(FiguresShown),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::gear::{Shield, Weapon};

    #[test]
    fn some_animations_keep_their_last_frame() {
        let sequence = warhorn_formats::text::Sequence {
            duration: 10.0,
            animation: String::new(),
            begin: 0,
            end: 300,
            flags: 1,
            flags2: 0,
            displacement: [0.0; 3],
            ragdoll: 0.0,
        };
        let animation = std::sync::Arc::new(warhorn_formats::brf::Animation {
            name: String::new(),
            bones: Vec::new(),
            translations: Vec::new(),
        });
        let mut performance = Performance {
            clip: Clip::new(&sequence, animation),
            action: 0,
            whole: true,
            rate: 1.0,
            holds: false,
        };
        assert!(!performance.is_over(9.0));
        assert!(performance.is_over(10.5));
        performance.holds = true;
        assert!(!performance.is_over(100.0));
    }

    /// The table of `docs/specs/items.md`, seen from behind in the original.
    #[test]
    fn things_on_the_back_need_a_weapon_for_them() {
        const BOTH: i64 = 0x20_0000;
        let item = |kind: i64, flags: i64| Item {
            id: String::new(),
            name: String::new(),
            plural: String::new(),
            meshes: Vec::new(),
            flags: kind | flags,
            capabilities: 0,
            value: 0,
            modifiers: 0,
            weight: 1.0,
            abundance: 100,
            stats: [0; 11],
            factions: Vec::new(),
            triggers: Vec::new(),
        };
        let shield = item(outfit::SHIELD, 0);
        let sword = item(outfit::ONE_HANDED, 0);
        let spear = item(outfit::POLEARM, 0);
        let great = item(outfit::TWO_HANDED, BOTH);
        let bow = item(outfit::BOW, BOTH);
        let crossbow = item(outfit::CROSSBOW, BOTH);
        let javelins = item(outfit::THROWN, 0);
        let shows = |thing: &Item, arms: &[&Item]| seen(thing, arms);
        for arm in [&sword, &spear, &javelins] {
            assert!(shows(&shield, &[arm, &shield]));
        }
        for arm in [&great, &bow, &crossbow] {
            assert!(!shows(&shield, &[arm, &shield]));
        }
        assert!(!shows(&shield, &[&shield]));
        let (arrows, bolts) = (item(outfit::ARROWS, 0), item(outfit::BOLTS, 0));
        assert!(shows(&arrows, &[&bow]) && !shows(&arrows, &[&crossbow, &sword]));
        assert!(shows(&bolts, &[&crossbow]) && !shows(&bolts, &[&bow, &sword]));
    }

    #[test]
    fn what_hangs_on_a_fighter_follows_what_they_hold() {
        let shield = Shield {
            item: 8,
            hit_points: 100.0,
            full: 100.0,
            resistance: 0.0,
            size: 0.5,
            weight: 3.0,
            asks: false,
        };
        let gear = Gear {
            weapons: vec![Weapon::fists()],
            shield: Some(shield),
            ..Gear::default()
        };
        let mut fighter = Fighter::new(Talent::default(), gear, 0, Vec3::ZERO, 0.0);
        let look = |fighter: &Fighter, role, holster| {
            let hung = Hung {
                parts: Vec::new(),
                holster,
                empties: None,
                drawn: None,
            };
            let carried = Carried {
                role,
                hung,
                now: None,
            };
            carried_look(fighter, &carried)
        };
        // In the hand: the shield is on the arm, only a scabbard stays.
        fighter.held = Some(0);
        assert!(!look(&fighter, Role::Shield, false).0);
        assert_eq!(look(&fighter, Role::Weapon(0), false), (false, 1));
        assert_eq!(look(&fighter, Role::Weapon(0), true), (true, 1));
        // Put away: everything hangs.
        fighter.held = None;
        assert!(look(&fighter, Role::Shield, false).0);
        assert_eq!(look(&fighter, Role::Weapon(0), false), (true, 0));
    }

    #[test]
    fn a_quiver_is_empty_only_with_nothing_left() {
        let shapes = [0, 1, 7, 29, 30].map(|left| filled(left, 30, 6));
        assert_eq!(shapes, [0, 1, 2, 5, 5]);
        assert_eq!(filled(5, 0, 6), 5);
    }

    #[test]
    fn only_what_is_still_carried_is_put_away() {
        let mut sword = Weapon::fists();
        sword.item = 7;
        let shield = Shield {
            item: 8,
            hit_points: 100.0,
            full: 100.0,
            resistance: 0.0,
            size: 0.5,
            weight: 3.0,
            asks: false,
        };
        let gear = Gear {
            weapons: vec![sword],
            shield: Some(shield),
            ..Gear::default()
        };
        let mut fighter = Fighter::new(Talent::default(), gear, 0, Vec3::ZERO, 0.0);
        let gone =
            |fighter: &Fighter, before, now| left_hands(fighter, before, now).collect::<Vec<_>>();
        // The sword goes into its scabbard, the shield onto the back.
        assert_eq!(gone(&fighter, [7, 8], [-1, -1]), [7, 8]);
        assert_eq!(gone(&fighter, [7, 8], [7, 8]), [] as [i64; 0]);
        // Nothing was there, or a script has taken it away.
        assert_eq!(gone(&fighter, [-1, 9], [7, -1]), [] as [i64; 0]);
        fighter.gear.shield = None;
        assert_eq!(gone(&fighter, [7, 8], [7, -1]), [] as [i64; 0]);
    }

    #[test]
    fn everyone_shows_what_they_do() {
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        let fighter = Fighter::new(Talent::default(), Gear::default(), 0, Vec3::ZERO, 0.0);
        battle.join(fighter, None);
        assert!(direct(&battle, 0, false).is_none());
        let mut name = |act| {
            battle.fighters[0].act = act;
            direct(&battle, 0, false).unwrap().names[0].clone()
        };
        assert_eq!(name(Act::Ready(Way::Over)), "ready_uppercut_fist");
        assert_eq!(name(Act::Guard(Way::Over)), "defend_fist");
        assert_eq!(name(Act::Parry(Way::Over)), "defend_fist_parry_1");
        // Weapons stay in the pose that guards, not in the push after it.
        let sword = guard(&battle.fighters[0], Style::One, Way::Over);
        assert_eq!(sword, ["defend_up_onehanded_keep", "defend_up_onehanded"]);
        let mut name = |act| {
            battle.fighters[0].act = act;
            direct(&battle, 0, false).unwrap().names[0].clone()
        };
        let hurt = Act::Hurt {
            part: Part::Legs,
            side: Side::Left,
        };
        assert_eq!(name(hurt), "strike_legs_left");
    }
}

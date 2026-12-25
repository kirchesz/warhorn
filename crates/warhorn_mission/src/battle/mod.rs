//! A battle: fighters, what they do, and what it does to others. It knows
//! nothing of entities; whoever runs it moves the bodies and shows them.
//!
//! What hurts whom comes from the animations of the weapons (see [`moves`]).
//! Distances and times that are in no file are estimates.

mod blows;
pub mod gear;
mod grid;
mod hands;
pub mod mind;
pub mod moves;
mod riders;
pub mod rules;
mod saddle;
mod shots;

use std::collections::{BTreeMap, HashMap};

use bevy::math::{Quat, Vec3};
use bevy::tasks::{ComputeTaskPool, TaskPool};
use warhorn_render::costs;
use warhorn_script::Random;
use warhorn_world::agents::{Orders, class, order};

use gear::Shield;
use gear::{Gear, Steed, Talent, Weapon};
use grid::Grid;
pub use hands::{BREAKS_OFF, Dropped, KICK_LANDS, KICK_REACH, REELS, UNBALANCED_GUARD};
use mind::Mind;
use moves::{Moves, Style, Way};
pub use riders::Turn;
pub use rules::DamageKind;
use rules::{Grip, Part, Rules, USUAL_SPEED};
pub use saddle::{DISMOUNTING, MOUNT_REACH, MOUNTING, STANDS, Saddle};
pub use shots::Missile;

use crate::walker::{Build, angle_between};

/// Seconds until a raised weapon or shield stops a blow.
const GUARD_RAISED: f32 = 0.08;
/// For so many seconds after a blow has begun, the player may still say where
/// it should come from.
pub const REDIRECT: f32 = 0.25;
/// Seconds to change weapons.
const DRAWING: f32 = 0.7;
/// Seconds from the order to throw until the weapon flies.
const THROW: f32 = 0.23;
/// Seconds after stopping a blow before striking back.
const RIPOSTE: f32 = 0.25;
const HURT: f32 = 0.5;
/// Seconds on the ground after a fall.
pub const FALLEN: f32 = 1.7;
/// Part of the time to draw a bow after which it can be shot.
const HALF_DRAWN: f32 = 0.6;
/// Couching takes this many seconds at this many meters per second.
const COUCHING: [f32; 2] = [0.8, 6.5];
/// Riders sit this much higher than others stand.
pub const SADDLE: f32 = 0.65;
/// Those who hold a bow or a weapon ready are slower.
const SLOW_READY: f32 = 0.75;
const SLOW_BOW: f32 = 0.5;
const SLOW_GUARD: f32 = 0.6;
const SLOW_RELOAD: f32 = 0.3;

/// Does the same with each of many things, on all processors. It must not
/// matter in which order.
fn together<T: Send>(all: &mut [T], work: impl Fn(&mut T) + Sync) {
    /// Fewer are not worth the trouble.
    const FEW: usize = 16;
    if all.len() <= FEW {
        all.iter_mut().for_each(work);
        return;
    }
    let pool = ComputeTaskPool::get_or_init(TaskPool::default);
    let size = all.len().div_ceil(pool.thread_num() * 4).max(FEW);
    let work = &work;
    pool.scope(|scope| {
        for part in all.chunks_mut(size) {
            scope.spawn(async move { part.iter_mut().for_each(work) });
        }
    });
}

/// Someone is about to lose hit points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Struck {
    pub victim: usize,
    /// For a charge it is the horse.
    pub attacker: Option<usize>,
    pub damage: f32,
    /// The item of the weapon, the bow for an arrow; -1 if there is none.
    pub weapon: i64,
    /// The bone that is hit, and the item that flew, or -1.
    pub bone: i64,
    pub missile: i64,
    pub place: Vec3,
}

/// What is to happen instead.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Verdict {
    /// `None` leaves the damage as it is. There is no limit to it.
    pub damage: Option<f32>,
    /// Hit points that someone is to have, before the damage is taken.
    pub health: Vec<(usize, f32)>,
}

/// The scene as the battle needs it.
pub trait Scenery: Sync {
    /// How far a point gets on a straight way before it hits something.
    fn obstacle(&self, from: Vec3, to: Vec3) -> Option<f32>;
    /// The corners of a way that can be walked, without its start. `None` if
    /// nothing is known.
    fn route(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>>;
    /// Meters to the edge of the scene.
    fn edge(&self, at: Vec3) -> f32;
    /// Whether a horse can gallop from a place on the ground along a way.
    fn gallops(&self, _from: Vec3, _way: Vec3) -> bool {
        true
    }
    /// Asked about every hit before its damage is taken.
    fn hit(&self, _battle: &Battle, _struck: &Struck) -> Option<Verdict> {
        None
    }
    /// Whether there is anything that blows and missiles do something to.
    fn has_targets(&self) -> bool {
        false
    }
    /// The number of the scene prop that is the first thing on a straight way,
    /// if it is such a one.
    fn target(&self, _from: Vec3, _to: Vec3) -> Option<usize> {
        None
    }
}

/// Flat land without an end.
pub struct Plain;

impl Scenery for Plain {
    fn obstacle(&self, from: Vec3, to: Vec3) -> Option<f32> {
        (to.y < 0.0 && from.y > to.y).then(|| from.distance(to) * from.y / (from.y - to.y))
    }

    fn route(&self, _: Vec3, _: Vec3) -> Option<Vec<Vec3>> {
        None
    }

    fn edge(&self, at: Vec3) -> f32 {
        120.0 - at.x.abs().max(at.z.abs())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Fighting,
    Wounded,
    Dead,
    Routed,
}

/// The side of the body that was hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Free,
    /// Holds the weapon back until the blow is let go.
    Ready(Way),
    Release {
        way: Way,
        /// Whether it has hit something.
        spent: bool,
    },
    /// The blow met a shield or a weapon.
    Stopped {
        way: Way,
        parried: bool,
    },
    Guard(Way),
    /// Has just stopped a blow.
    Parry(Way),
    Hurt {
        part: Part,
        side: Side,
    },
    /// Lies on the ground and gets up again.
    Fallen {
        from_horse: bool,
    },
    Reload,
    Draw(usize),
    /// Gets on this horse.
    Mounting(usize),
    Dismounting,
    /// Kicks, and whether the kick has met someone already.
    Kick {
        landed: bool,
    },
    /// Reels from a kick.
    Reels,
    /// A horse on its hind legs.
    Rear,
    Down,
}

/// What a fighter wants to do. The player and [`mind`] fill it in.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wish {
    /// Horizontal velocity of someone on foot, as if they were as fast as
    /// [`rules::RUN`] at best.
    pub velocity: Vec3,
    /// Speed of the horse, and where it should go.
    pub ride: f32,
    pub heading: f32,
    /// Where to look.
    pub yaw: f32,
    pub pitch: f32,
    /// Held as long as the weapon is held back.
    pub attack: Option<Way>,
    pub guard: Option<Way>,
    pub weapon: Option<usize>,
    pub jump: bool,
    /// Taken once by the fighter.
    pub saddle: Option<Saddle>,
    /// Kicks, and turns the weapon in the hand into its other form. The fighter
    /// takes both once.
    pub kick: bool,
    pub switch: bool,
    /// What the player does with things on the ground, which whoever runs the
    /// battle heeds: the weapon in the hand is let go, and the thing with this
    /// number among the props is taken up.
    pub drop: bool,
    pub take: Option<usize>,
    /// Where to put someone who cannot get out of a place.
    pub rescue: Option<Vec3>,
}

/// How a horse has spent its time with a rider, in seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ridden {
    pub ahead: f32,
    pub back: f32,
    /// It hardly moves.
    pub slow: f32,
    /// It should go where it does not look yet, whatever else it does.
    pub turns: f32,
}

/// What a script makes the arms do, whatever the fighter wants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Forced {
    Guard {
        way: Way,
        /// Seconds that are left.
        left: f32,
    },
    Strike {
        way: Way,
        /// Holds the blow back.
        holds: bool,
        /// Seconds until it is given up if it cannot begin.
        left: f32,
    },
}

#[derive(Debug, Clone)]
pub struct Fighter {
    pub troop: i64,
    pub team: i64,
    /// The group in which it gets orders. It stays the same without the horse.
    pub division: i64,
    /// What it is without a horse, see [`Fighter::class`].
    pub on_foot: i64,
    pub talent: Talent,
    pub gear: Gear,
    /// Only horses have it.
    pub steed: Option<Steed>,
    /// The horse of a rider, or the rider of a horse.
    pub partner: Option<usize>,
    pub health: f32,
    pub full: f32,
    pub fate: Fate,
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub velocity: Vec3,
    pub act: Act,
    /// Seconds since the act began.
    pub time: f32,
    /// The weapon in the hand.
    pub held: Option<usize>,
    pub loaded: bool,
    /// Seconds for which the last blow was held back after it was ready.
    pub held_back: f32,
    /// Whom a blow that still goes on has hit first, and whoever sat on them
    /// if that was a horse.
    struck: Option<(usize, Option<usize>)>,
    /// Seconds at a speed at which a lance is couched.
    couching: f32,
    /// Seconds until a horse can run over them again.
    trampled: f32,
    pub wish: Wish,
    /// `None` for the player.
    pub mind: Option<Mind>,
    /// Where the group wants them, and where they look there.
    pub post: Option<(Vec3, f32)>,
    /// Where a script sent them, and whether they fight on the way.
    pub errand: Option<(Vec3, bool)>,
    /// Seconds since then.
    sent: f32,
    pub fleeing: bool,
    pub always_attacks: bool,
    /// Heroes are knocked out, but never killed.
    pub is_hero: bool,
    /// Meters per second.
    pub speed_limit: Option<f32>,
    /// How fast scripts let them run and ride, compared with the usual.
    pub haste: f32,
    pub horse_haste: f32,
    pub forced: Option<Forced>,
    /// The enemy that the mind is after.
    pub target: Option<usize>,
    /// Only for horses.
    pub ridden: Ridden,
    /// Seconds in which they keep the weapon that a script has chosen.
    pub chosen: f32,
    /// Moves away from others who stand too close.
    pub push: Vec3,
    /// A change of speed that the body has to follow at once.
    pub jolt: Option<Vec3>,
    pub kills: u32,
    /// The body is off the ground: in a jump or falling.
    pub airborne: bool,
    /// A horse whose rider has gone down.
    pub lost_rider: bool,
    /// A horse that someone is getting on, or was until something stopped
    /// them.
    pub taken: Option<usize>,
    /// It is knocked down where others would die.
    pub spared: bool,
    /// Where to turn while it stands.
    pub faces: Option<f32>,
    /// Nothing moves it.
    pub pinned: bool,
    /// Times the usual damage that it does.
    pub power: f32,
    /// Whether a script lets them kick.
    pub kick_allowed: bool,
    /// Whether their hand is empty because what was in it is gone, so that a
    /// shield stays on the arm; who has put the arms away carries it on the
    /// back.
    pub bare: bool,
    /// Seconds for which a guard has been asked for.
    guard_asked: f32,
    /// Where a kick pushes them while they reel from it, in meters per second.
    shoved: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Hit {
        attacker: usize,
        victim: usize,
        part: Part,
        damage: f32,
        /// What it would have been without armor.
        raw: f32,
        kind: DamageKind,
        /// About where the body was hit.
        place: Vec3,
        missile: bool,
    },
    Blocked {
        attacker: usize,
        victim: usize,
        shield: bool,
    },
    ShieldBroken(usize),
    /// A blow or a missile has met a scene prop.
    PropHit {
        attacker: usize,
        prop: usize,
        damage: f32,
        place: Vec3,
        missile: bool,
    },
    /// A missile has hit someone, a shield or the scene. `stopped`: a shield
    /// has kept it.
    Arrived {
        shooter: usize,
        item: i64,
        victim: Option<usize>,
        stopped: bool,
        place: Vec3,
    },
    /// A shield whose scripts have a say has been hit. Its hit points are
    /// whatever answers this to take, see [`Battle::wear_shield`].
    ShieldHit {
        holder: usize,
        striker: usize,
        /// Before the resistance of the shield and the skill of its holder.
        damage: f32,
        weapon: i64,
        /// -1 for a blow.
        missile: i64,
    },
    /// Someone has got on a horse during the battle.
    Mounted {
        rider: usize,
        horse: usize,
    },
    /// A rider has got off the horse, or has lost it.
    Dismounted {
        rider: usize,
        horse: usize,
    },
    Down {
        victim: usize,
        killer: Option<usize>,
        fate: Fate,
    },
    Shot(usize),
    /// Someone has let go of an item, has taken one from the ground, or both.
    Handled {
        fighter: usize,
        dropped: Option<i64>,
        taken: Option<i64>,
    },
    /// A missile has hit the ground or a wall.
    Landed {
        shooter: usize,
        item: i64,
        place: Vec3,
    },
    Fled(usize),
}

/// What someone with a bow or something like it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Aiming {
    /// Nothing is in the way of the shot.
    Free,
    /// A friend is.
    Hindered,
    /// Something else is.
    Hidden,
    Far,
    NoEnemy,
    HoldsFire,
    /// Another weapon is in the hand.
    Melee,
    /// Nothing is left to shoot with.
    Empty,
}

/// How the missiles of a team have done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Volleys {
    pub shot: u32,
    /// Those that met an enemy or a shield of one.
    pub enemies: u32,
    /// Those that met the own side.
    pub friends: u32,
}

/// The unarmed.
fn fists() -> &'static Weapon {
    static FISTS: std::sync::LazyLock<Weapon> = std::sync::LazyLock::new(Weapon::fists);
    &FISTS
}

impl Fighter {
    pub fn new(talent: Talent, gear: Gear, team: i64, feet: Vec3, yaw: f32) -> Self {
        let full = talent.hit_points();
        let mut out = Self {
            troop: 0,
            team,
            division: class::INFANTRY,
            on_foot: class::INFANTRY,
            talent,
            gear,
            steed: None,
            partner: None,
            health: full,
            full,
            fate: Fate::Fighting,
            feet,
            yaw,
            pitch: 0.0,
            velocity: Vec3::ZERO,
            act: Act::Free,
            time: 0.0,
            held: None,
            loaded: true,
            held_back: 0.0,
            struck: None,
            couching: 0.0,
            trampled: 0.0,
            wish: Wish {
                yaw,
                heading: yaw,
                ..Wish::default()
            },
            mind: Some(Mind::default()),
            post: None,
            errand: None,
            sent: 0.0,
            fleeing: false,
            always_attacks: false,
            is_hero: false,
            speed_limit: None,
            haste: 1.0,
            horse_haste: 1.0,
            forced: None,
            target: None,
            ridden: Ridden::default(),
            chosen: 0.0,
            push: Vec3::ZERO,
            jolt: None,
            kills: 0,
            airborne: false,
            lost_rider: false,
            taken: None,
            spared: false,
            faces: None,
            pinned: false,
            power: 1.0,
            kick_allowed: true,
            guard_asked: 0.0,
            shoved: Vec3::ZERO,
            bare: false,
        };
        out.held = (0..out.gear.weapons.len()).next();
        out
    }

    pub fn horse(steed: Steed, team: i64, feet: Vec3, yaw: f32) -> Self {
        let full = steed.hit_points;
        Self {
            gear: Gear::default(),
            health: full,
            full,
            steed: Some(steed),
            mind: None,
            held: None,
            ..Self::new(Talent::default(), Gear::default(), team, feet, yaw)
        }
    }

    pub fn is_horse(&self) -> bool {
        self.steed.is_some()
    }

    /// What it is now: whoever sits on a horse is cavalry.
    pub fn class(&self) -> i64 {
        if self.is_rider() {
            class::CAVALRY
        } else {
            self.on_foot
        }
    }

    pub fn is_rider(&self) -> bool {
        self.partner.is_some() && !self.is_horse()
    }

    pub fn is_up(&self) -> bool {
        self.fate == Fate::Fighting
    }

    pub fn weapon(&self) -> &Weapon {
        self.held
            .and_then(|i| self.gear.weapons.get(i))
            .unwrap_or_else(|| fists())
    }

    /// Whether the shield is on the arm.
    pub fn has_shield(&self) -> bool {
        self.gear.shield.is_some() && {
            let weapon = self.weapon();
            !weapon.both_hands && weapon.shot.is_none_or(|s| s.thrown)
        }
    }

    /// Whether the shield is seen on the arm and not on the back.
    pub fn shield_on_arm(&self) -> bool {
        let raised = matches!(self.act, Act::Guard(_) | Act::Parry(_));
        self.has_shield() && (self.held.is_some() || self.bare || raised)
    }

    /// The shield if there is one and the hands are full.
    pub fn shield_on_back(&self) -> Option<&Shield> {
        self.gear.shield.as_ref().filter(|_| !self.has_shield())
    }

    /// The grip of a long weapon in one hand.
    pub fn grip(&self) -> Option<Grip> {
        self.weapon().grip(self.has_shield() || self.is_rider())
    }

    /// Kilograms that hinder someone who runs: everything worn, and the weapon
    /// in the hand once more for every 0.4 meters of its length.
    pub fn load(&self) -> f32 {
        let weapon = self.weapon();
        let drawn = if weapon.item < 0 {
            0.0
        } else {
            weapon.weight * weapon.reach / 0.4
        };
        self.gear.weight + drawn
    }

    pub fn style(&self) -> Style {
        self.weapon().style(self.has_shield(), self.is_rider())
    }

    /// Whether anything is left to shoot with a weapon.
    pub fn has_ammunition(&self, weapon: usize) -> bool {
        let feed = self.gear.ammunition.get(weapon);
        feed.is_some_and(|f| f.as_ref().is_some_and(|f| f.left > 0))
    }

    pub fn forward(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::NEG_Z
    }

    /// The middle of the chest.
    pub fn chest(&self) -> Vec3 {
        let height = match (self.is_horse(), self.is_rider()) {
            (true, _) => 1.2,
            (_, true) => 1.25 + SADDLE,
            _ => 1.25,
        };
        self.feet + Vec3::Y * height
    }

    /// Where a part of the body is.
    pub fn part(&self, part: Part) -> Vec3 {
        let height = match part {
            Part::Head => 0.35,
            Part::Body => -0.05,
            Part::Legs => -0.7,
        };
        self.chest() + Vec3::Y * height
    }

    pub fn eyes(&self) -> Vec3 {
        let height = 1.6 + if self.is_rider() { SADDLE } else { 0.0 };
        self.feet + Vec3::Y * height
    }

    /// The angle between where they look and a point.
    fn aside(&self, point: Vec3) -> f32 {
        let way = point - self.feet;
        angle_between(self.yaw, (-way.x).atan2(-way.z))
    }

    pub fn is_couched(&self) -> bool {
        self.couching >= COUCHING[0]
    }

    /// Lowers the weapon or the shield, as a script wants it.
    pub fn relax(&mut self) {
        self.forced = None;
        if matches!(self.act, Act::Ready(_) | Act::Guard(_)) {
            self.start(Act::Free);
        }
    }

    /// Wishes for what a script demands.
    fn obey(&mut self, seconds: f32) {
        let Some(forced) = &mut self.forced else {
            return;
        };
        self.wish.weapon = None;
        let over = match forced {
            Forced::Guard { way, left } => {
                (self.wish.guard, self.wish.attack) = (Some(*way), None);
                *left -= seconds;
                *left <= 0.0
            }
            Forced::Strike { way, holds, left } => {
                let ready = matches!(self.act, Act::Ready(_));
                let begins = matches!(self.act, Act::Free);
                self.wish.guard = None;
                self.wish.attack = (begins || ready && *holds).then_some(*way);
                *left -= seconds;
                matches!(self.act, Act::Release { .. }) || *left <= 0.0 && !ready
            }
        };
        if over {
            self.forced = None;
        }
    }

    fn start(&mut self, act: Act) {
        (self.act, self.time, self.struck) = (act, 0.0, None);
    }

    /// The guard that the fighter asks for and that the arms take up now: that
    /// of an unbalanced weapon comes late.
    fn guard_wished(&self) -> Option<Way> {
        let late = if self.weapon().unbalanced {
            UNBALANCED_GUARD
        } else {
            0.0
        };
        self.wish.guard.filter(|_| self.guard_asked > late)
    }

    /// Ways to hit with the weapon in the hand.
    pub fn ways(&self) -> impl Iterator<Item = Way> {
        let (weapon, style, mounted) = (self.weapon(), self.style(), self.is_rider());
        let shoots = weapon.shot.is_some();
        (Way::ALL.into_iter()).filter(move |way| {
            if shoots {
                *way == Way::Over
            } else {
                weapon.allows(*way, style, mounted)
            }
        })
    }

    /// The nearest way that the weapon allows.
    fn possible(&self, way: Way) -> Option<Way> {
        (self.ways().find(|w| *w == way)).or_else(|| self.ways().next())
    }

    /// How fast they go now, compared with [`rules::RUN`].
    pub fn pace(&self, rules: &Rules) -> f32 {
        let hindered = match self.act {
            Act::Ready(_) if self.weapon().shot.is_some() => SLOW_BOW,
            Act::Ready(_) | Act::Release { .. } => SLOW_READY,
            Act::Guard(_) | Act::Parry(_) | Act::Stopped { .. } => SLOW_GUARD,
            Act::Reload => SLOW_RELOAD,
            Act::Hurt { .. } => 0.3,
            Act::Fallen { .. } | Act::Down | Act::Rear => 0.0,
            Act::Mounting(_) | Act::Dismounting => 0.0,
            Act::Kick { .. } | Act::Reels => 0.0,
            Act::Free | Act::Draw(_) => 1.0,
        };
        hindered * rules.swiftness(&self.talent, self.load())
    }
}

/// How the player has made the battle easier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Favors {
    /// The fighter of the player.
    pub who: Option<usize>,
    /// The part of the damage that the player takes, and that of the friends.
    pub player: f32,
    pub friends: f32,
    /// How well the others fight, compared with what they can do.
    pub skill: f32,
    /// The setting for the speed of combat, from 0 to 4.
    pub combat_speed: i64,
}

impl Default for Favors {
    fn default() -> Self {
        Self {
            who: None,
            player: 1.0,
            friends: 1.0,
            skill: 1.0,
            combat_speed: USUAL_SPEED,
        }
    }
}

pub struct Battle {
    pub favors: Favors,
    /// Nobody but the player does anything, to look at them in peace.
    pub still: bool,
    /// It rains on the bows.
    pub rain: bool,
    pub rules: Rules,
    pub moves: Moves,
    pub fighters: Vec<Fighter>,
    pub missiles: Vec<Missile>,
    pub events: Vec<Event>,
    pub random: Random,
    pub seconds: f32,
    /// How many missiles have been shot.
    shots: u32,
    /// What became of them, by the team of the shooter.
    pub volleys: BTreeMap<i64, Volleys>,
    ticks: u32,
    /// Teams that do not fight each other.
    friends: Vec<(i64, i64)>,
    /// Pairs of fighters, the lower number first, and whether they are
    /// enemies whatever their teams say.
    pub grudges: HashMap<(usize, usize), bool>,
    /// What the groups of the teams were told, for the minds.
    pub orders: Vec<Vec<Orders>>,
    /// Where everyone stands during a tick, and the longest reach of all.
    grid: Grid,
    longest: f32,
}

impl Battle {
    /// How far the string of a bow or a crossbow is drawn, from 0 to 1.
    pub fn drawn(&self, index: usize) -> f32 {
        let fighter = &self.fighters[index];
        let Some(shot) = fighter.weapon().shot.filter(|s| !s.thrown) else {
            return 0.0;
        };
        let pace = self.quickness(index);
        let part = match fighter.act {
            Act::Reload => fighter.time / (self.moves.reload(fighter.is_rider()) / pace),
            // A crossbow stays drawn until it is shot.
            _ if shot.reloads => f32::from(u8::from(fighter.loaded)),
            Act::Ready(way) => {
                let blow = self.moves.blow(fighter.style(), way, fighter.is_rider());
                fighter.time / (blow.ready / pace)
            }
            _ => 0.0,
        };
        part.clamp(0.0, 1.0)
    }

    pub fn new(rules: Rules, moves: Moves, seed: u64) -> Self {
        Self {
            favors: Favors::default(),
            still: false,
            rain: false,
            rules,
            moves,
            fighters: Vec::new(),
            missiles: Vec::new(),
            events: Vec::new(),
            random: Random::new(seed),
            seconds: 0.0,
            shots: 0,
            volleys: BTreeMap::new(),
            ticks: 0,
            friends: Vec::new(),
            grudges: HashMap::new(),
            orders: Vec::new(),
            grid: Grid::default(),
            longest: 0.0,
        }
    }

    pub fn set_friends(&mut self, friends: Vec<(i64, i64)>) {
        self.friends = friends;
    }

    pub fn are_enemies(&self, a: i64, b: i64) -> bool {
        a != b && !self.friends.contains(&(a.min(b), a.max(b)))
    }

    /// The part of the damage that someone takes.
    fn spared(&self, index: usize) -> f32 {
        let Some(who) = self
            .favors
            .who
            .and_then(|w| Some((w, self.fighters.get(w)?)))
        else {
            return 1.0;
        };
        let (number, player) = who;
        if index == number || player.partner == Some(index) {
            self.favors.player
        } else if self.are_enemies(player.team, self.fighters[index].team) {
            1.0
        } else {
            self.favors.friends
        }
    }

    /// Adds a rider and the horse, or someone on foot. Returns their number;
    /// the horse has the next one.
    pub fn join(&mut self, mut fighter: Fighter, steed: Option<Steed>) -> usize {
        let number = self.fighters.len();
        if let Some(mind) = &mut fighter.mind {
            mind.wake(self.random.draw());
        }
        if let Some(steed) = steed {
            let mut horse = Fighter::horse(steed, fighter.team, fighter.feet, fighter.yaw);
            horse.partner = Some(number);
            fighter.partner = Some(number + 1);
            self.fighters.extend([fighter, horse]);
        } else {
            self.fighters.push(fighter);
        }
        number
    }

    /// People who can still fight.
    pub fn standing(&self, team: i64) -> usize {
        (self.fighters.iter())
            .filter(|f| f.team == team && f.is_up() && !f.is_horse())
            .count()
    }

    /// Whether two fighters are enemies: what their teams say, unless a
    /// script has said something else of the two.
    #[inline]
    pub fn foes(&self, a: usize, b: usize) -> bool {
        // Asked for everyone who is near, and there is almost never a grudge.
        if !self.grudges.is_empty()
            && let Some(enemies) = self.grudges.get(&(a.min(b), a.max(b)))
        {
            return *enemies;
        }
        self.are_enemies(self.fighters[a].team, self.fighters[b].team)
    }

    pub(crate) fn order(&self, fighter: &Fighter) -> i64 {
        let team = self.orders.get(fighter.team as usize);
        let orders = team.and_then(|t| t.get(fighter.division as usize));
        orders.map_or(order::CHARGE, |o| o.movement)
    }

    fn holds_fire(&self, fighter: &Fighter) -> bool {
        let team = self.orders.get(fighter.team as usize);
        let orders = team.and_then(|t| t.get(fighter.division as usize));
        orders.is_some_and(|o| o.hold_fire)
    }

    /// One step of the battle. The caller has set where everyone is, and
    /// moves them afterwards as they wish.
    pub fn tick(&mut self, seconds: f32, scenery: &impl Scenery) {
        self.seconds += seconds;
        self.ticks += 1;
        let minds = costs::span("fight/minds");
        self.survey();
        if self.still {
            for fighter in self.fighters.iter_mut().filter(|f| f.mind.is_some()) {
                fighter.wish = Wish {
                    yaw: fighter.yaw,
                    heading: fighter.yaw,
                    ..Wish::default()
                };
            }
        } else {
            self.think(seconds, scenery);
        }
        drop(minds);
        let blows = costs::span("fight/blows");
        for index in 0..self.fighters.len() {
            self.act(index, seconds);
        }
        self.strike(seconds, scenery);
        drop(blows);
        let missiles = costs::span("fight/missiles");
        self.fly(seconds, scenery);
        drop(missiles);
        let _crowd = costs::span("fight/crowd");
        self.trample(scenery);
        self.keep_apart();
        for index in 0..self.fighters.len() {
            let fighter = &self.fighters[index];
            let runs = fighter.fleeing && fighter.is_up() && !fighter.is_horse();
            if runs && scenery.edge(fighter.feet) < 3.0 {
                self.leave(index);
            }
        }
    }

    /// Notes where everyone stands. Nobody moves during a tick.
    fn survey(&mut self) {
        let places: Vec<(usize, Vec3)> = (self.fighters.iter().enumerate())
            .filter(|(_, f)| f.is_up())
            .map(|(i, f)| (i, f.feet))
            .collect();
        self.grid = Grid::new(&places);
        let reaches = self.fighters.iter().filter(|f| f.is_up() && !f.is_horse());
        self.longest = reaches.map(Fighter::range).fold(0.0, f32::max);
    }

    /// Those near a place who can still fight or carry someone.
    fn near(&self, at: Vec3, radius: f32) -> impl Iterator<Item = (usize, &Fighter)> {
        (self.grid.near(at, radius))
            .map(|index| (index, &self.fighters[index]))
            .filter(|(_, fighter)| fighter.is_up())
    }

    /// Everyone makes up their mind at the same time, on all processors. What
    /// comes out does not depend on their number: each has luck of their own
    /// and sees the others as they were before.
    fn think(&mut self, seconds: f32, scenery: &impl Scenery) {
        let mut minds: Vec<(usize, Mind, Wish)> = (self.fighters.iter_mut().enumerate())
            .filter(|(_, f)| f.is_up() && !f.is_horse())
            .filter_map(|(index, f)| Some((index, f.mind.take()?, Wish::default())))
            .collect();
        let battle = &*self;
        together(&mut minds, |(index, mind, wish)| {
            *wish = mind.think(battle, *index, seconds, scenery);
        });
        for (index, mind, wish) in minds {
            let fighter = &mut self.fighters[index];
            (fighter.target, fighter.wish) = (mind.target, wish);
            fighter.mind = Some(mind);
        }
    }

    /// The order in which fighters have their turn. The first of two who
    /// strike at the same time stops the other, so it is not always the same
    /// one.
    fn turns(&self) -> Vec<usize> {
        let all = 0..self.fighters.len();
        if self.ticks.is_multiple_of(2) {
            all.collect()
        } else {
            all.rev().collect()
        }
    }

    /// Runs out of the scene, with the horse.
    pub fn leave(&mut self, index: usize) {
        let fighter = &mut self.fighters[index];
        fighter.fate = Fate::Routed;
        if let Some(horse) = fighter.partner {
            self.fighters[horse].fate = Fate::Routed;
        }
        self.events.push(Event::Fled(index));
    }

    /// How fast someone moves the weapon in the hand, compared with its
    /// animations.
    pub fn quickness(&self, index: usize) -> f32 {
        let fighter = &self.fighters[index];
        let weapon = fighter.weapon();
        // Slower than usual is only for the others.
        let setting = match self.favors.combat_speed {
            _ if !weapon.is_melee() => USUAL_SPEED,
            setting if self.favors.who == Some(index) => setting.max(USUAL_SPEED),
            setting => setting,
        };
        self.rules.quickness(
            weapon.speed,
            fighter.talent.proficiency(weapon),
            fighter.grip(),
            weapon.shooting == Style::Bow,
            setting,
        )
    }

    /// Goes on with what a fighter is doing.
    fn act(&mut self, index: usize, seconds: f32) {
        let pace = self.quickness(index);
        self.take_to_the_saddle(index);
        // Whoever is mounting keeps the horse only while it can be had.
        if let Act::Mounting(horse) = self.fighters[index].act
            && !self.can_ride(index, horse)
        {
            self.fighters[index].start(Act::Free);
        }
        let moves = &self.moves;
        let speed = (self.fighters[index].partner)
            .map_or(0.0, |horse| self.fighters[horse].velocity.length());
        let heading = (self.fighters[index].partner).map(|p| self.fighters[p].wish.heading);
        let mut throws = false;
        let (mut mounts, mut dismounts) = (None, false);
        let no_jumps = self.rules.no_jump_attacks;
        let fighter = &mut self.fighters[index];
        fighter.time += seconds;
        if !fighter.is_up() {
            return;
        }
        fighter.trampled = (fighter.trampled - seconds).max(0.0);
        let time = fighter.time;
        if fighter.is_horse() {
            if let Some(heading) = heading {
                let along = fighter.velocity.dot(fighter.forward());
                let ridden = &mut fighter.ridden;
                let spent = match along {
                    a if a < -0.3 => &mut ridden.back,
                    a if a < 1.5 => &mut ridden.slow,
                    _ => &mut ridden.ahead,
                };
                *spent += seconds;
                if angle_between(fighter.yaw, heading).abs() > 1.0 {
                    ridden.turns += seconds;
                }
            }
            if fighter.act == Act::Rear && time > moves.seconds("horse_rear", 1.7) {
                fighter.start(Act::Free);
            }
            return;
        }
        fighter.chosen = (fighter.chosen - seconds).max(0.0);
        fighter.sent = fighter.errand.map_or(0.0, |_| fighter.sent + seconds);
        fighter.obey(seconds);
        fighter.guard_asked = match fighter.wish.guard {
            Some(_) => fighter.guard_asked + seconds,
            None => 0.0,
        };
        fighter.pitch = fighter.wish.pitch;
        let stands = fighter.wish.velocity == Vec3::ZERO && !fighter.is_rider();
        if fighter.pinned {
            fighter.wish.yaw = fighter.yaw;
        } else if let Some(faces) = fighter.faces
            && stands
            && matches!(fighter.act, Act::Free)
        {
            fighter.wish.yaw = faces;
        }
        fighter.yaw = fighter.wish.yaw;

        let (style, mounted) = (fighter.style(), fighter.is_rider());
        // Riders strike while their horses jump.
        let no_jumps = no_jumps && !mounted;
        let couches = mounted && fighter.weapon().couches && style == Style::Lance;
        let free = matches!(fighter.act, Act::Free);
        fighter.couching = if couches && free && speed >= COUCHING[1] {
            fighter.couching + seconds
        } else {
            0.0
        };

        let wish = fighter.wish;
        if std::mem::take(&mut fighter.wish.switch) {
            fighter.turn_weapon();
        }
        if std::mem::take(&mut fighter.wish.kick) {
            fighter.start_kick();
        }
        // Either may have begun something new just now.
        let time = fighter.time;
        let kicks = moves.seconds("kick_right_leg", hands::KICK);
        match fighter.act {
            Act::Free => fighter.choose(!(fighter.airborne && no_jumps)),
            Act::Ready(way) => {
                let ready = moves.blow(style, way, mounted).ready / pace;
                let shot = fighter.weapon().shot;
                let ready = match shot {
                    Some(shot) if !shot.reloads => ready * HALF_DRAWN,
                    _ => ready,
                };
                let other = (wish.attack)
                    .filter(|_| fighter.mind.is_none() && time < REDIRECT)
                    .and_then(|asked| fighter.possible(asked));
                if fighter.guard_wished().is_some() {
                    fighter.start(Act::Free);
                    fighter.choose(!(fighter.airborne && no_jumps));
                } else if let Some(other) = other.filter(|other| *other != way) {
                    fighter.act = Act::Ready(other);
                } else if wish.guard.is_none() && wish.attack.is_none() && time >= ready {
                    fighter.held_back = time - ready;
                    fighter.start(Act::Release { way, spent: false });
                    if shot.is_some_and(|s| !s.thrown) {
                        self.shoot(index, (time / ready * HALF_DRAWN).min(1.0));
                    }
                }
            }
            Act::Release { way, spent } => {
                let release = moves.blow(style, way, mounted).release;
                let thrown = fighter.weapon().shot.is_some_and(|s| s.thrown);
                // A guard that is asked for early in a blow breaks it off;
                // later it comes after the blow.
                let early = time < release / pace * BREAKS_OFF;
                if early && fighter.weapon().is_melee() && fighter.guard_wished().is_some() {
                    fighter.start(Act::Free);
                    fighter.choose(false);
                } else if thrown && !spent && time >= THROW.min(release) / pace {
                    fighter.act = Act::Release { way, spent: true };
                    throws = true;
                } else if time >= release / pace {
                    // With the last javelin the hand is empty.
                    if thrown && !fighter.held.is_some_and(|h| fighter.has_ammunition(h)) {
                        fighter.empty_hand();
                    }
                    fighter.start(Act::Free);
                }
            }
            Act::Stopped { way, parried } => {
                let motion = moves.blow(style, way, mounted);
                let wait = if parried {
                    motion.parried
                } else {
                    motion.blocked
                };
                if time >= wait {
                    fighter.start(Act::Free);
                }
            }
            Act::Guard(way) => match wish.guard {
                None => fighter.start(Act::Free),
                Some(other) if other != way && !fighter.has_shield() => {
                    fighter.start(Act::Guard(other));
                }
                Some(_) => {}
            },
            Act::Parry(way) => {
                if time >= RIPOSTE {
                    match wish.guard {
                        // The weapon is already up.
                        Some(_) => fighter.act = Act::Guard(way),
                        None => fighter.start(Act::Free),
                    }
                }
            }
            Act::Hurt { .. } if time >= HURT => fighter.start(Act::Free),
            Act::Fallen { .. } if time >= FALLEN => fighter.start(Act::Free),
            Act::Reload => {
                if time >= moves.reload(mounted) / pace {
                    fighter.loaded = true;
                    fighter.start(Act::Free);
                } else if wish.guard.is_some() || wish.weapon.is_some() {
                    fighter.start(Act::Free);
                    fighter.choose(!(fighter.airborne && no_jumps));
                }
            }
            Act::Draw(weapon) => {
                if time >= DRAWING {
                    fighter.held = Some(weapon);
                    fighter.start(Act::Free);
                } else if time >= DRAWING / 2.0 {
                    fighter.held = Some(weapon);
                }
            }
            Act::Mounting(horse) => mounts = (time >= MOUNTING).then_some(horse),
            Act::Dismounting => dismounts = time >= DISMOUNTING,
            Act::Kick { .. } if time >= kicks => fighter.start(Act::Free),
            Act::Reels if time >= REELS => fighter.start(Act::Free),
            Act::Kick { .. }
            | Act::Reels
            | Act::Hurt { .. }
            | Act::Fallen { .. }
            | Act::Rear
            | Act::Down => {}
        }
        if let Some(horse) = mounts {
            self.mount(index, horse);
        } else if dismounts {
            self.dismount(index);
        }
        if throws {
            self.shoot(index, 1.0);
        }
    }

    /// Those who stand in each other step aside.
    fn keep_apart(&mut self) {
        /// How far from the middle of a horse its two halves are.
        const HALF: f32 = 0.55;
        const SPEED: f32 = 5.0;
        const MOST: f32 = 2.5;
        let bodies: Vec<(usize, Vec3, f32)> = (self.fighters.iter().enumerate())
            .filter(|(_, f)| f.is_up() && !f.is_rider())
            .flat_map(|(i, f)| {
                let half = f.forward() * HALF;
                let (count, radius) = if f.is_horse() { (2, 0.45) } else { (1, 0.32) };
                let places = [f.feet + half, f.feet - half];
                (0..count).map(move |n| {
                    let place = if count == 1 { f.feet } else { places[n] };
                    (i, place, radius)
                })
            })
            .collect();
        for fighter in &mut self.fighters {
            fighter.push = Vec3::ZERO;
        }
        let grid = Grid::new(
            &(bodies.iter().enumerate())
                .map(|(n, (_, place, _))| (n, *place))
                .collect::<Vec<_>>(),
        );
        // Each finds out alone who pushes it, so both of a pair do the sum.
        let fighters = &self.fighters;
        let mut pushes: Vec<(usize, Vec3)> = (0..bodies.len()).map(|n| (n, Vec3::ZERO)).collect();
        together(&mut pushes, |(n, sum)| {
            let (i, a, ra) = &bodies[*n];
            for m in grid.near(*a, ra + 0.45) {
                let (j, b, rb) = &bodies[m];
                let way = *a - *b;
                let near = ra + rb;
                if i == j || way.x.abs() > near || way.z.abs() > near || way.y.abs() > 1.6 {
                    continue;
                }
                let flat = way.with_y(0.0);
                let distance = flat.length();
                if distance >= near {
                    continue;
                }
                // Two in the same place go apart, too.
                let aside = if *n < m { Vec3::X } else { Vec3::NEG_X };
                let away = flat.try_normalize().unwrap_or(aside);
                let push = away * (near - distance) * SPEED;
                // A horse is not pushed around by people.
                *sum += push
                    * match (fighters[*i].is_horse(), fighters[*j].is_horse()) {
                        (true, false) => 0.1,
                        (false, true) => 1.9,
                        _ => 1.0,
                    };
            }
        });
        for (n, push) in pushes {
            self.fighters[bodies[n].0].push += push;
        }
        for fighter in &mut self.fighters {
            fighter.push = fighter.push.clamp_length_max(MOST);
        }
    }

    /// Moves everyone as they wish, for battles on a [`Plain`].
    pub fn drift(&mut self, seconds: f32) {
        for index in 0..self.fighters.len() {
            let Some(motion) = self.drive(index) else {
                continue;
            };
            let fighter = &mut self.fighters[index];
            if let Some(jolt) = fighter.jolt.take() {
                fighter.velocity = jolt;
            }
            let most = motion.acceleration * seconds;
            let turn = motion.turning * seconds;
            fighter.yaw += angle_between(fighter.yaw, motion.yaw).clamp(-turn, turn);
            let wish = if fighter.is_horse() {
                fighter.forward() * motion.velocity.length()
            } else {
                motion.velocity
            };
            fighter.velocity += (wish - fighter.velocity).clamp_length_max(most);
            fighter.feet += (fighter.velocity + fighter.push) * seconds;
        }
        for index in 0..self.fighters.len() {
            if let Some(horse) = self.fighters[index].partner
                && self.fighters[index].is_rider()
            {
                let (feet, velocity) = (self.fighters[horse].feet, self.fighters[horse].velocity);
                (self.fighters[index].feet, self.fighters[index].velocity) = (feet, velocity);
            }
        }
    }

    /// The way from the nearest person, for a horse that has lost its rider
    /// and runs away. How near they must be is an estimate.
    fn flight(&self, horse: &Fighter) -> Option<Vec3> {
        const NEAR: f32 = 30.0;
        // Whoever is getting on holds the horse.
        let held = horse.taken.is_some_and(|by| {
            let act = self.fighters[by].act;
            self.fighters[by].is_up() && matches!(act, Act::Mounting(_))
        });
        let lost = horse.lost_rider && horse.partner.is_none() && !held;
        if !lost || !self.rules.horses_flee || horse.act == Act::Rear {
            return None;
        }
        let people = self.fighters.iter().filter(|f| f.is_up() && !f.is_horse());
        let ways = people.map(|f| (horse.feet - f.feet).with_y(0.0));
        let nearest = ways.min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?;
        (nearest.length_squared() < NEAR * NEAR).then_some(nearest)
    }

    /// How a body should move. `None` for riders, whom their horses carry,
    /// and for those who are out of the fight.
    pub fn drive(&self, index: usize) -> Option<Drive> {
        let fighter = &self.fighters[index];
        if !fighter.is_up() || fighter.is_rider() {
            return None;
        }
        if let Some(steed) = &fighter.steed {
            if let Some(away) = self.flight(fighter) {
                return Some(Drive {
                    velocity: fighter.forward() * steed.top * fighter.horse_haste,
                    yaw: (-away.x).atan2(-away.z),
                    turning: steed.turning,
                    acceleration: Build::HORSE.acceleration,
                    jump: false,
                });
            }
            let rider = fighter.partner.map(|r| &self.fighters[r]);
            let wish = rider.map_or(Wish::default(), |r| r.wish);
            let skill = rider.map_or(0.0, |r| r.talent.riding);
            let held = fighter.act == Act::Rear || rider.is_none();
            let haste = fighter.horse_haste * rider.map_or(1.0, |r| r.horse_haste);
            let limit = rider.and_then(|r| r.speed_limit).unwrap_or(f32::MAX);
            let top = (steed.top * (0.9 + 0.02 * skill) * haste).min(limit);
            // Nor does it walk while its rider gets off.
            let leaves = rider.is_some_and(|r| r.act == Act::Dismounting);
            let speed = if held || leaves {
                0.0
            } else {
                wish.ride.min(top)
            };
            let way = if speed < 0.0 { -1.0 } else { 1.0 };
            return Some(Drive {
                velocity: fighter.forward() * speed.abs() * way,
                yaw: if held { fighter.yaw } else { wish.heading },
                turning: steed.turning * (0.9 + 0.03 * skill),
                acceleration: Build::HORSE.acceleration,
                jump: wish.jump,
            });
        }
        /// Those who are pushed follow at once, and stop as fast.
        const SHOVE: f32 = 100.0;
        let wish = fighter.wish;
        let mut velocity = wish.velocity * fighter.pace(&self.rules) * fighter.haste;
        if fighter.errand.is_some() {
            let swiftness = self.rules.swiftness(&fighter.talent, fighter.load());
            let most = self.rules.starting(swiftness, fighter.sent) * fighter.haste;
            velocity = velocity.clamp_length_max(most);
        }
        if let Some(limit) = fighter.speed_limit {
            velocity = velocity.clamp_length_max(limit);
        }
        let turning = match fighter.act {
            Act::Fallen { .. } | Act::Down => 0.0,
            // A blow or a kick goes where it was aimed.
            Act::Release { .. } | Act::Kick { .. } => 3.0,
            Act::Reels => 0.0,
            _ => 20.0,
        };
        let mut acceleration = (self.rules).acceleration(&fighter.talent, fighter.gear.weight);
        // Whoever reels from a kick is pushed for a while, and then stands.
        if fighter.act == Act::Reels {
            let pushed = fighter.time < hands::SHOVED;
            velocity = if pushed { fighter.shoved } else { Vec3::ZERO };
            acceleration = SHOVE;
        }
        Some(Drive {
            velocity,
            yaw: wish.yaw,
            turning,
            acceleration,
            jump: wish.jump && matches!(fighter.act, Act::Free),
        })
    }
}

/// What the body of a fighter should do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drive {
    pub velocity: Vec3,
    pub yaw: f32,
    pub turning: f32,
    /// Meters per second squared.
    pub acceleration: f32,
    pub jump: bool,
}

impl Fighter {
    /// Begins something new, a blow only if one may strike now.
    fn choose(&mut self, strikes: bool) {
        let wish = self.wish;
        // Nobody shoots and hides at the same time.
        if let Some(way) = wish.guard
            && (self.has_shield() || self.weapon().is_melee())
        {
            if self.guard_wished().is_some() {
                self.start(Act::Guard(way));
            }
            return;
        }
        if let Some(weapon) = wish.weapon.filter(|w| Some(*w) != self.held)
            && weapon < self.gear.weapons.len()
        {
            self.start(Act::Draw(weapon));
            return;
        }
        let empty = self.weapon().shot.is_some_and(|s| s.reloads) && !self.loaded;
        let feed = self.held.is_some_and(|h| self.has_ammunition(h));
        if empty {
            if feed {
                self.start(Act::Reload);
            }
            return;
        }
        if let Some(way) = wish.attack.and_then(|way| self.possible(way))
            && strikes
            && (self.weapon().is_melee() || feed)
        {
            self.start(Act::Ready(way));
        }
    }
}

#[cfg(test)]
mod laws;
#[cfg(test)]
mod measured;
#[cfg(test)]
mod tests;

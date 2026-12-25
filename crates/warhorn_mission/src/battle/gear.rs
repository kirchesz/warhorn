//! What fighters carry and how good they are with it.

use warhorn_data::Module;
use warhorn_formats::text::Item;
use warhorn_world::Troop;
use warhorn_world::modifiers::modified;
use warhorn_world::stage;

use super::moves::{Style, Way};
use super::rules::{DamageKind, Grip, Harm};
use crate::outfit::{self, Outfit, kind};

const BOTH_HANDS: i64 = 0x20_0000;
const BONUS_AGAINST_SHIELDS: i64 = 0x400_0000;
const PENALTY_WITH_SHIELD: i64 = 0x800_0000;
const NOT_ON_HORSEBACK: i64 = 0x1000_0000;
const COUCHES: i64 = 0x8000_0000;
const STOPS_HORSES: i64 = 0x4000_0000;
const CRUSHES: i64 = 0x1_0000_0000;
const KNOCKS_DOWN: i64 = 0x40_0000_0000;
const EXTRA_PENETRATION: i64 = 0x1000_0000_0000;
/// Of arrows and bolts.
const PIERCES_SHIELDS: i64 = 0x100_0000;
const CANNOT_BLOCK: i64 = 0x4000;
const UNBALANCED: i64 = 0x8_0000_0000;
/// Ammunition that is not refilled.
const NOT_REFILLED: i64 = 0x4_0000_0000;
/// Of what shoots or is thrown: the next item of the module is its form for
/// fighting hand to hand.
const MELEE_FORM_NEXT: i64 = 0x2000_0000;

/// Capabilities: four ways to hit for each of three ways to hold it.
const ONE_HAND: i64 = 0;
const TWO_HANDS: i64 = 4;
const STAFF: i64 = 8;
const MISSILES: i64 = 0xf_0000;
/// Capabilities on horseback.
const RIDING_THRUST: i64 = 0x10_0000;
const RIDING_RIGHT: i64 = 0x80_0000;
const RIDING_LEFT: i64 = 0x100_0000;
/// Thrusts with one hand on a long shaft, on foot or on a horse.
const LANCE: i64 = 0xc00_0000;

/// A sword of a hundred is a meter long.
const LENGTH: f32 = 0.01;
/// Reach and speed of a fist.
const FIST: [f32; 2] = [0.18, 1.0];
/// With a strength of 10, fists of the original did 4 points from the side and 5
/// from above. This describes it, together with what strength adds.
const FIST_HARM: Harm = Harm {
    amount: 2.5,
    kind: DamageKind::Blunt,
    penetrates: false,
};

/// Proficiencies by number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proficiency {
    OneHanded,
    TwoHanded,
    Polearm,
    Archery,
    Crossbow,
    Throwing,
}

/// A weapon that sends something flying.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// The speed that the item names. Missiles start faster, see
    /// [`Rules::missile_speed`](super::rules::Rules::missile_speed).
    pub rating: f32,
    /// The power draw that a bow needs.
    pub needs: f32,
    /// Harm of the weapon; that of the ammunition is added.
    pub harm: Harm,
    /// Whether it has to be loaded after each shot.
    pub reloads: bool,
    /// Whether the weapon itself flies.
    pub thrown: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weapon {
    /// Its number in the module; -1 for fists.
    pub item: i64,
    pub proficiency: Proficiency,
    pub thrust: Option<Harm>,
    pub swing: Option<Harm>,
    /// Meters from the hand to the tip.
    pub reach: f32,
    /// How fast it is moved, compared with the animations, before the skill,
    /// the grip and the options count.
    pub speed: f32,
    pub weight: f32,
    capabilities: i64,
    pub both_hands: bool,
    /// The property "penalty with shield". It changes neither damage nor speed:
    /// all long weapons are awkward with a shield, see [`Weapon::grip`].
    pub shield_penalty: bool,
    pub breaks_shields: bool,
    pub on_horseback: bool,
    pub couches: bool,
    pub stops_horses: bool,
    pub crushes: bool,
    pub knocks_down: bool,
    /// A blow cannot be called off, and the guard comes late after one.
    pub unbalanced: bool,
    /// The game says of it that it cannot block. Blocking goes by the
    /// capabilities all the same.
    pub says_no_block: bool,
    pub shot: Option<Shot>,
    /// How it is thrown or shot.
    pub shooting: Style,
    /// The other way to use it: the form for fighting hand to hand of
    /// something that flies, or the other way round while that is in use.
    pub other: Option<Box<Weapon>>,
}

impl Weapon {
    pub fn fists() -> Self {
        Self {
            item: -1,
            proficiency: Proficiency::OneHanded,
            thrust: Some(FIST_HARM),
            swing: Some(FIST_HARM),
            reach: FIST[0],
            speed: FIST[1],
            weight: 0.5,
            capabilities: 0,
            both_hands: false,
            shield_penalty: false,
            breaks_shields: false,
            on_horseback: false,
            couches: false,
            stops_horses: false,
            crushes: false,
            knocks_down: false,
            unbalanced: false,
            says_no_block: false,
            shot: None,
            shooting: Style::Fist,
            other: None,
        }
    }

    /// Itself or its other form, whichever is for hand to hand or whichever
    /// shoots.
    pub fn form(&self, melee: bool) -> Option<&Weapon> {
        if self.is_melee() == melee {
            Some(self)
        } else {
            (self.other.as_deref()).filter(|other| other.is_melee() == melee)
        }
    }

    /// The item that it is carried and dropped as: of two forms the first in
    /// the module.
    pub fn base_item(&self) -> i64 {
        let other = self.other.as_ref().map_or(self.item, |other| other.item);
        self.item.min(other)
    }

    #[cfg(test)]
    pub(super) fn with_capabilities(mut self, capabilities: i64) -> Self {
        self.capabilities = capabilities;
        self
    }

    pub fn new(index: i64, item: &Item) -> Option<Self> {
        let proficiency = match kind(item) {
            outfit::ONE_HANDED => Proficiency::OneHanded,
            outfit::TWO_HANDED => Proficiency::TwoHanded,
            outfit::POLEARM => Proficiency::Polearm,
            outfit::BOW => Proficiency::Archery,
            outfit::CROSSBOW => Proficiency::Crossbow,
            outfit::THROWN => Proficiency::Throwing,
            _ => return None,
        };
        let [_, _, _, needs, _, speed, flight, size, _, thrust, swing] = item.stats;
        let has = |flag: i64| item.flags & flag != 0;
        let harm = |code: i64| {
            let penetrates = has(EXTRA_PENETRATION);
            Harm::new(code).map(|harm| Harm { penetrates, ..harm })
        };
        let shooting = match (proficiency, item.capabilities & MISSILES) {
            (Proficiency::Archery, _) => Style::Bow,
            (Proficiency::Crossbow, _) => Style::Crossbow,
            (_, 0x1_0000) => Style::Stone,
            (_, 0x2_0000) => Style::Knife,
            (_, 0x3_0000) => Style::Axe,
            _ => Style::Javelin,
        };
        let shoots = matches!(
            proficiency,
            Proficiency::Archery | Proficiency::Crossbow | Proficiency::Throwing
        );
        let shot = shoots.then(|| {
            Some(Shot {
                rating: flight as f32,
                needs: needs as f32,
                harm: harm(thrust).or(harm(swing))?,
                reloads: proficiency == Proficiency::Crossbow,
                thrown: proficiency == Proficiency::Throwing,
            })
        });
        Some(Self {
            item: index,
            proficiency,
            thrust: harm(thrust).filter(|_| !shoots),
            swing: harm(swing).filter(|_| !shoots),
            reach: size as f32 * LENGTH,
            speed: (speed as f32 / 100.0).max(0.2),
            weight: item.weight,
            capabilities: item.capabilities,
            both_hands: has(BOTH_HANDS),
            shield_penalty: has(PENALTY_WITH_SHIELD),
            breaks_shields: has(BONUS_AGAINST_SHIELDS),
            on_horseback: !has(NOT_ON_HORSEBACK),
            couches: has(COUCHES),
            stops_horses: has(STOPS_HORSES),
            crushes: has(CRUSHES),
            knocks_down: has(KNOCKS_DOWN),
            unbalanced: has(UNBALANCED),
            says_no_block: has(CANNOT_BLOCK),
            shot: shot.flatten(),
            shooting,
            other: None,
        })
    }

    /// How far to the left and to the right of the horse a rider can send
    /// what this weapon shoots, in radians; see "How far riders turn" in
    /// `docs/specs/animations.md`. Only bows, crossbows and javelins were
    /// measured there, and pistols, which the engine does not have. Other
    /// thrown weapons go by the javelin. Blows, blocks and lances have limits
    /// of their own, in `riders.rs`.
    pub fn mounted_arc(&self) -> Option<[f32; 2]> {
        let degrees: [f32; 2] = match (self.shot?, self.proficiency) {
            (_, Proficiency::Archery) => [180.0, 29.0],
            // The table of the guide has 143 to the left; 130 was measured.
            (_, Proficiency::Crossbow) => [130.0, 86.0],
            (_, Proficiency::Throwing) => [160.0, 74.0],
            _ => return None,
        };
        Some(degrees.map(f32::to_radians))
    }

    pub fn is_melee(&self) -> bool {
        self.shot.is_none()
    }

    /// The grip if the other hand holds a shield or the reins, and that makes
    /// it awkward.
    pub fn grip(&self, other_hand_holds: bool) -> Option<Grip> {
        let polearm = self.proficiency == Proficiency::Polearm;
        let long = polearm || self.proficiency == Proficiency::TwoHanded;
        (other_hand_holds && long && self.is_melee()).then_some(Grip {
            polearm,
            both_hands: self.both_hands,
        })
    }

    /// How it is held.
    pub fn style(&self, shield: bool, mounted: bool) -> Style {
        if self.shot.is_some() {
            return self.shooting;
        }
        let holds = |first: i64| self.capabilities >> first & 0xf != 0;
        let has = |capability: i64| self.capabilities & capability != 0;
        if self.item < 0 {
            Style::Fist
        } else if mounted {
            match self.proficiency {
                _ if has(LANCE) && !has(RIDING_RIGHT | RIDING_LEFT) => Style::Lance,
                Proficiency::Polearm => Style::Staff,
                _ => Style::One,
            }
        } else if shield && holds(ONE_HAND) {
            Style::One
        } else if shield && has(LANCE) {
            Style::Lance
        } else if holds(STAFF) {
            Style::Staff
        } else if holds(TWO_HANDS) {
            Style::Two
        } else {
            Style::One
        }
    }

    pub fn harm(&self, way: Way) -> Option<Harm> {
        if way == Way::Thrust {
            self.thrust
        } else {
            self.swing
        }
    }

    /// Whether it can hit this way when it is held like that.
    pub fn allows(&self, way: Way, style: Style, mounted: bool) -> bool {
        let has = |capability: i64| self.capabilities & capability != 0;
        let can = match style {
            Style::Fist => !mounted,
            Style::Lance => way == Way::Thrust,
            _ if mounted => match way {
                Way::Thrust => has(RIDING_THRUST),
                // The same action as on foot, with one hand.
                Way::Over => has(1 << (ONE_HAND + way as i64)),
                Way::Right => has(RIDING_RIGHT),
                Way::Left => has(RIDING_LEFT),
            },
            Style::One => has(1 << (ONE_HAND + way as i64)),
            Style::Two => has(1 << (TWO_HANDS + way as i64)),
            Style::Staff => has(1 << (STAFF + way as i64)),
            _ => false,
        };
        can && self.harm(way).is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shield {
    pub item: i64,
    pub hit_points: f32,
    pub full: f32,
    pub resistance: f32,
    /// Meters.
    pub size: f32,
    pub weight: f32,
    /// The scripts of the item hear of what hits it, and can say how much of
    /// it the shield loses.
    pub asks: bool,
}

/// Arrows, bolts, or the thrown weapons themselves.
#[derive(Debug, Clone, PartialEq)]
pub struct Ammunition {
    pub item: i64,
    pub harm: f32,
    pub left: i64,
    pub full: i64,
    /// Whether it may go through shields.
    pub pierces: bool,
    /// The kind of its item: arrows, bolts or thrown.
    pub kind: i64,
    /// What is gone of it does not come back when ammunition is refilled.
    pub used_up: bool,
    /// Kilograms of the stack, for what arrows weigh that are dropped.
    pub weight: f32,
}

/// What a horse can do.
#[derive(Debug, Clone, PartialEq)]
pub struct Steed {
    pub item: i64,
    pub armor: f32,
    pub hit_points: f32,
    /// Meters per second.
    pub top: f32,
    /// Radians per second.
    pub turning: f32,
    pub charge: f32,
    /// The riding that someone needs to get on it.
    pub difficulty: f32,
}

/// Meters per second per point of the speed of a horse. An estimate.
const SPEED_POINT: f32 = 0.24;
/// Radians per second per point of its maneuver. An estimate.
const MANEUVER_POINT: f32 = 0.04;

impl Steed {
    pub fn new(index: i64, item: &Item) -> Self {
        // The damage of a charge is where weapons have that of a thrust.
        let [
            _,
            armor,
            _,
            difficulty,
            hit_points,
            maneuver,
            speed,
            _,
            _,
            charge,
            ..,
        ] = item.stats;
        Self {
            item: index,
            armor: armor as f32,
            hit_points: hit_points as f32,
            top: speed as f32 * SPEED_POINT,
            turning: maneuver as f32 * MANEUVER_POINT,
            charge: (charge & 0xff) as f32,
            difficulty: difficulty as f32,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gear {
    pub weapons: Vec<Weapon>,
    /// For each weapon that needs any.
    pub ammunition: Vec<Option<Ammunition>>,
    pub shield: Option<Shield>,
    /// Further shields, which are carried but not on the arm.
    pub spare: Vec<Shield>,
    /// By part of the body.
    pub armor: [f32; 3],
    /// Kilograms.
    pub weight: f32,
    /// Arrows and bolts that no weapon at hand takes.
    pub loose: Vec<Ammunition>,
}

/// Which kind of ammunition a weapon takes.
fn feeds_on(proficiency: Proficiency) -> Option<i64> {
    match proficiency {
        Proficiency::Archery => Some(outfit::ARROWS),
        Proficiency::Crossbow => Some(outfit::BOLTS),
        Proficiency::Throwing => Some(outfit::THROWN),
        _ => None,
    }
}

impl Gear {
    /// `state` tells the modifier of the piece of each item.
    pub fn new(module: &Module, outfit: &Outfit, state: &dyn Fn(i64) -> i64) -> Self {
        let armor = [outfit.head, outfit.body, outfit.legs, outfit.hands];
        Self::made_of(module, armor.into_iter().flatten(), &outfit.arms, state)
    }

    pub fn made_of<'a>(
        module: &Module,
        armor: impl Iterator<Item = &'a Item>,
        arms: &[&'a Item],
        state: &dyn Fn(i64) -> i64,
    ) -> Self {
        let number = |item: &Item| {
            let at = module.items.iter().position(|i| std::ptr::eq(i, item));
            at.map_or(-1, |i| i as i64)
        };
        let mut out = Self::default();
        let piece = |item| modified(module, item, state(number(item)));
        for item in armor {
            let item = piece(item);
            for (total, part) in out.armor.iter_mut().zip(item.stats) {
                *total += part as f32;
            }
            out.weight += item.weight;
        }
        let stack = |found: &'a Item| {
            let stats = piece(found).stats;
            let left = stats[8].max(1);
            let thrown = kind(found) == outfit::THROWN;
            let harm = Harm::new(stats[9]).map_or(0.0, |h| h.amount);
            Ammunition {
                item: number(found),
                harm: if thrown { 0.0 } else { harm },
                left,
                full: left,
                pierces: !thrown && found.flags & PIERCES_SHIELDS != 0,
                kind: kind(found),
                used_up: found.flags & NOT_REFILLED != 0,
                weight: found.weight,
            }
        };
        for &item in arms {
            out.weight += item.weight;
            let index = number(item);
            let changed = piece(item);
            if let Some(mut weapon) = Weapon::new(index, &changed) {
                if weapon.shot.is_some() && item.flags & MELEE_FORM_NEXT != 0 {
                    let next = usize::try_from(index + 1).ok();
                    let next = next.and_then(|n| module.items.get(n));
                    let form = next.and_then(|next| {
                        Weapon::new(index + 1, &modified(module, next, state(index)))
                    });
                    weapon.other = form.filter(Weapon::is_melee).map(Box::new);
                }
                let ammunition = feeds_on(weapon.proficiency).and_then(|feed| {
                    if feed == outfit::THROWN {
                        return Some(stack(item));
                    }
                    let found: &'a Item = arms.iter().find(|i| kind(i) == feed)?;
                    // Two quivers of the same arrows hold twice as many.
                    let same = arms.iter().filter(|i| std::ptr::eq(**i, found)).count();
                    let mut stack = stack(found);
                    stack.left *= same as i64;
                    stack.full = stack.left;
                    Some(stack)
                });
                out.weapons.push(weapon);
                out.ammunition.push(ammunition);
            } else if kind(item) == outfit::SHIELD {
                let [_, resistance, _, _, hit_points, _, _, size, ..] = changed.stats;
                let shield = Shield {
                    item: index,
                    hit_points: hit_points as f32,
                    full: hit_points as f32,
                    resistance: resistance as f32,
                    size: (size as f32 * LENGTH).max(0.3),
                    weight: item.weight,
                    asks: stage::waits_for(item, stage::ON_SHIELD_HIT),
                };
                if out.shield.is_none() {
                    out.shield = Some(shield);
                } else {
                    out.spare.push(shield);
                }
            }
        }
        // Arrows and bolts without their weapon are carried all the same.
        let quivers = (arms.iter())
            .filter(|i| matches!(kind(i), outfit::ARROWS | outfit::BOLTS))
            .map(|&i| stack(i));
        out.loose = quivers
            .filter(|quiver| {
                let taken = out.ammunition.iter().flatten();
                !taken.into_iter().any(|feed| feed.item == quiver.item)
            })
            .collect();
        out
    }

    /// Adds to a stack of this item what is not full, as much as fits. Returns
    /// how many fitted.
    pub fn refill(&mut self, item: i64, count: i64) -> i64 {
        let feeds = self.ammunition.iter_mut().flatten();
        let mut fits = 0;
        for feed in feeds.chain(&mut self.loose).filter(|f| f.item == item) {
            fits = count.min(feed.full - feed.left).max(fits);
        }
        if fits <= 0 {
            return 0;
        }
        // Two weapons that take the same arrows count them together.
        let feeds = self.ammunition.iter_mut().flatten();
        for feed in feeds.chain(&mut self.loose).filter(|f| f.item == item) {
            feed.left = (feed.left + fits).min(feed.full);
        }
        fits
    }

    /// Takes over what another set holds: one thing that has been taken from
    /// the ground, with `left` arrows or javelins, or hit points of a shield.
    pub fn absorb(&mut self, other: Gear, left: Option<i64>) {
        self.weight += other.weight;
        for (weapon, mut feed) in other.weapons.into_iter().zip(other.ammunition) {
            if let (Some(feed), Some(left)) = (&mut feed, left) {
                feed.left = left.clamp(0, feed.full);
            }
            // A bow takes the arrows that nothing took so far.
            let wanted = feeds_on(weapon.proficiency);
            if feed.is_none() {
                feed = (self.loose.iter())
                    .position(|quiver| Some(quiver.kind) == wanted)
                    .map(|at| self.loose.remove(at));
                if feed.is_none() {
                    let taken = self.ammunition.iter().flatten();
                    feed = (taken.into_iter())
                        .find(|f| Some(f.kind) == wanted)
                        .cloned();
                }
            }
            self.weapons.push(weapon);
            self.ammunition.push(feed);
        }
        for mut quiver in other.loose {
            if let Some(left) = left {
                quiver.left = left.clamp(0, quiver.full);
            }
            // Arrows of a kind that is carried already join them.
            let feeds = self.ammunition.iter_mut().flatten();
            let mut joined = false;
            for feed in feeds
                .chain(&mut self.loose)
                .filter(|f| f.item == quiver.item)
            {
                (feed.left, feed.full) = (feed.left + quiver.left, feed.full + quiver.full);
                joined = true;
            }
            if joined {
                continue;
            }
            let bare = (self.weapons.iter())
                .zip(&self.ammunition)
                .position(|(w, f)| f.is_none() && feeds_on(w.proficiency) == Some(quiver.kind));
            match bare {
                Some(at) => self.ammunition[at] = Some(quiver),
                None => self.loose.push(quiver),
            }
        }
        if let Some(mut shield) = other.shield {
            if let Some(left) = left {
                shield.hit_points = (left as f32).clamp(1.0, shield.full.max(1.0));
            }
            // It goes to the arm, and the one that was there is kept.
            self.spare.extend(self.shield.replace(shield));
        }
    }

    /// Takes over the shields of an earlier set that are still carried, as worn
    /// as they are, the one on the arm first.
    pub fn keep_shields(&mut self, old: &mut Gear) {
        let mut new: Vec<Shield> = (self.shield.take().into_iter())
            .chain(self.spare.drain(..))
            .collect();
        let mut out = Vec::new();
        for before in old.shield.take().into_iter().chain(old.spare.drain(..)) {
            if let Some(at) = new.iter().position(|s| s.item == before.item) {
                new.remove(at);
                out.push(before);
            }
        }
        out.extend(new);
        let mut out = out.into_iter();
        self.shield = out.next();
        self.spare = out.collect();
    }

    /// Takes a weapon away, with what it shoots: a bow or a crossbow that is
    /// let go takes its arrows along. Returns it and those.
    pub fn remove(&mut self, index: usize) -> Option<(Weapon, Vec<Ammunition>)> {
        if index >= self.weapons.len() {
            return None;
        }
        let weapon = self.weapons.remove(index);
        let feed = self.ammunition.remove(index);
        self.weight = (self.weight - weapon.weight).max(0.0);
        let mut gone = Vec::new();
        // Of a javelin that is held as a spear, the javelins go with it.
        let shooting = weapon
            .form(false)
            .map_or(weapon.proficiency, |w| w.proficiency);
        let kind = feeds_on(shooting);
        if kind == Some(outfit::THROWN) {
            gone.extend(feed);
            return Some((weapon, gone));
        }
        // All arrows for it, whatever weapon or bag counted them.
        if let Some(kind) = kind {
            let mut add = |quiver: Ammunition| {
                if !gone.iter().any(|g: &Ammunition| g.item == quiver.item) {
                    gone.push(quiver);
                }
            };
            feed.into_iter().for_each(&mut add);
            for feed in &mut self.ammunition {
                if feed.as_ref().is_some_and(|f| f.kind == kind) {
                    feed.take().into_iter().for_each(&mut add);
                }
            }
            let (away, stay) = std::mem::take(&mut self.loose)
                .into_iter()
                .partition(|q| q.kind == kind);
            self.loose = stay;
            Vec::into_iter(away).for_each(&mut add);
        }
        let weight: f32 = gone.iter().map(|quiver| quiver.weight).sum();
        self.weight = (self.weight - weight).max(0.0);
        Some((weapon, gone))
    }

    /// Takes the shield off the arm; another one that is carried takes its
    /// place, which is an estimate.
    pub fn remove_shield(&mut self) -> Option<Shield> {
        let shield = self.take_off_shield()?;
        self.shield = self.spare.pop();
        Some(shield)
    }

    /// Takes the shield off the arm, and no other goes there.
    pub fn take_off_shield(&mut self) -> Option<Shield> {
        let shield = self.shield.take()?;
        self.weight = (self.weight - shield.weight).max(0.0);
        Some(shield)
    }
}

/// How strong and skilled someone is.
#[derive(Debug, Clone, PartialEq)]
pub struct Talent {
    pub strength: f32,
    pub agility: f32,
    pub level: f32,
    pub ironflesh: f32,
    pub power_strike: f32,
    pub power_draw: f32,
    pub power_throw: f32,
    pub athletics: f32,
    pub riding: f32,
    pub shield: f32,
    pub horse_archery: f32,
    pub proficiencies: [f32; 7],
}

impl Default for Talent {
    fn default() -> Self {
        Self {
            strength: 8.0,
            agility: 8.0,
            level: 5.0,
            ironflesh: 0.0,
            power_strike: 0.0,
            power_draw: 0.0,
            power_throw: 0.0,
            athletics: 0.0,
            riding: 0.0,
            shield: 0.0,
            horse_archery: 0.0,
            proficiencies: [60.0; 7],
        }
    }
}

impl Talent {
    pub fn new(module: &Module, troop: &Troop) -> Self {
        let skill = |name: &str| {
            let index = module.skills.iter().position(|s| s.id == name);
            index.map_or(0.0, |i| troop.skills[i] as f32)
        };
        let [strength, agility, ..] = troop.attributes.map(|a| a as f32);
        Self {
            strength,
            agility,
            level: troop.level as f32,
            ironflesh: skill("skl_ironflesh"),
            power_strike: skill("skl_power_strike"),
            power_draw: skill("skl_power_draw"),
            power_throw: skill("skl_power_throw"),
            athletics: skill("skl_athletics"),
            riding: skill("skl_riding"),
            shield: skill("skl_shield"),
            horse_archery: skill("skl_horse_archery"),
            proficiencies: troop.proficiencies.map(|p| p as f32),
        }
    }

    /// From the handbook of the game: 35, strength, and two for each level of
    /// ironflesh.
    pub fn hit_points(&self) -> f32 {
        35.0 + self.strength + 2.0 * self.ironflesh
    }

    pub fn proficiency(&self, weapon: &Weapon) -> f32 {
        self.proficiencies[weapon.proficiency as usize]
    }
}

#[cfg(test)]
mod tests {
    use warhorn_formats::text::ItemModifier;

    use super::*;

    #[test]
    fn a_rider_strikes_overhead_with_one_hand() {
        let mut sword = Weapon::fists().with_capabilities(1 << (ONE_HAND + Way::Over as i64));
        sword.item = 1;
        assert!(sword.allows(Way::Over, Style::One, true));
        assert!(!sword.allows(Way::Over, Style::Lance, true));
        assert!(!sword.allows(Way::Thrust, Style::One, true));
    }

    /// A sword, a shield and a horse in the states that the fighter has them.
    #[test]
    fn a_fighter_has_the_piece_in_its_state() {
        let item = |id: &str, flags: i64, stats: [i64; 11]| Item {
            id: id.to_owned(),
            name: id.to_owned(),
            plural: id.to_owned(),
            meshes: Vec::new(),
            flags,
            capabilities: 0,
            value: 0,
            modifiers: 0,
            weight: 1.0,
            abundance: 100,
            stats,
            factions: Vec::new(),
            triggers: Vec::new(),
        };
        let plain = ItemModifier {
            id: "imod_plain".to_owned(),
            name: "Plain".to_owned(),
            price_factor: 1.0,
            rarity: 1.0,
        };
        let module = Module {
            items: vec![
                item("itm_sword", 2, [0, 0, 0, 0, 0, 90, 0, 100, 0, 0x114, 30]),
                item("itm_shield", 7, [0, 5, 0, 0, 100, 90, 0, 50, 0, 0, 0]),
                item("itm_horse", 1, [0, 10, 0, 0, 100, 40, 40, 100, 0, 20, 0]),
            ],
            item_modifiers: vec![plain; 37],
            ..Module::default()
        };
        let [sword, shield, horse] = [0, 1, 2].map(|i| &module.items[i]);
        // The sword is balanced, the shield thick.
        let state = |item| [13, 25, 0][item as usize];
        let gear = Gear::made_of(&module, [].into_iter(), &[sword, shield], &state);
        let weapon = &gear.weapons[0];
        assert_eq!(weapon.swing.map(|h| h.amount), Some(33.0));
        assert_eq!(weapon.speed, 0.93);
        let shield = gear.shield.expect("a shield");
        assert_eq!((shield.full, shield.resistance), (147.0, 7.0));
        assert_eq!(Steed::new(2, horse).charge, 20.0);
    }

    /// A module with a javelin and its other form, an axe that cannot block,
    /// a bow and arrows that are not filled up again.
    fn armory() -> Module {
        let item = |id: &str, flags: i64, capabilities: u64, stats: [i64; 11]| Item {
            id: id.to_owned(),
            name: id.to_owned(),
            plural: id.to_owned(),
            meshes: Vec::new(),
            flags,
            capabilities: capabilities as _,
            value: 0,
            modifiers: 0,
            weight: 1.0,
            abundance: 100,
            stats,
            factions: Vec::new(),
            triggers: Vec::new(),
        };
        let javelin = outfit::THROWN | MELEE_FORM_NEXT;
        let axe = outfit::ONE_HANDED | CANNOT_BLOCK | UNBALANCED;
        let arrows = outfit::ARROWS | NOT_REFILLED;
        Module {
            items: vec![
                item(
                    "itm_javelin",
                    javelin,
                    0,
                    [0, 0, 0, 0, 0, 90, 25, 75, 4, 286, 0],
                ),
                item(
                    "itm_javelin_melee",
                    outfit::POLEARM,
                    0x300,
                    [0, 0, 0, 0, 0, 90, 0, 75, 0, 278, 8],
                ),
                item("itm_axe", axe, 0xf, [0, 0, 0, 0, 0, 90, 0, 60, 0, 0, 30]),
                item(
                    "itm_bow",
                    outfit::BOW,
                    0x1_0000,
                    [0, 0, 0, 0, 0, 90, 55, 75, 0, 276, 0],
                ),
                item(
                    "itm_arrows",
                    arrows,
                    0,
                    [0, 0, 0, 0, 0, 90, 0, 95, 30, 1, 0],
                ),
            ],
            ..Module::default()
        }
    }

    #[test]
    fn the_flags_of_weapons_count() {
        let module = armory();
        let [javelin, axe, arrows] = [0, 2, 4].map(|i| &module.items[i]);
        let arms = [javelin, axe, arrows];
        let mut gear = Gear::made_of(&module, [].into_iter(), &arms, &|_| 0);
        let thrown = &gear.weapons[0];
        let form = thrown.other.as_ref().expect("a form for the hand");
        assert_eq!((form.item, form.is_melee()), (1, true));
        assert_eq!(thrown.base_item(), 0);
        assert!(gear.weapons[1].unbalanced && gear.weapons[1].says_no_block);
        // Arrows without a bow are carried all the same, and are used up.
        assert_eq!(gear.loose.len(), 1);
        assert!(gear.loose[0].used_up);
        // Of javelins as many go back as are missing.
        gear.ammunition[0].as_mut().unwrap().left = 1;
        assert_eq!(gear.refill(0, 2), 2);
        assert_eq!(gear.refill(0, 9), 1);
        assert_eq!(gear.refill(0, 9), 0);
    }

    #[test]
    fn two_quivers_hold_twice_as_many() {
        let module = armory();
        let [bow, arrows] = [3, 4].map(|i| &module.items[i]);
        let arms = [bow, arrows, arrows];
        let gear = Gear::made_of(&module, [].into_iter(), &arms, &|_| 0);
        let feed = gear.ammunition[0].as_ref().expect("arrows");
        assert_eq!((feed.left, feed.full), (60, 60));
        assert!(gear.loose.is_empty());
    }

    #[test]
    fn what_is_taken_up_joins_what_is_carried() {
        let module = armory();
        let [bow, arrows] = [3, 4].map(|i| &module.items[i]);
        let mut gear = Gear::made_of(&module, [].into_iter(), &[arrows], &|_| 0);
        let found = Gear::made_of(&module, [].into_iter(), &[bow], &|_| 0);
        gear.absorb(found, None);
        // The bow takes the arrows that nothing took so far.
        assert_eq!(gear.ammunition[0].as_ref().map(|f| f.left), Some(30));
        assert!(gear.loose.is_empty());
        // And gives them away with itself.
        let (weapon, feeds) = gear.remove(0).expect("the bow");
        assert_eq!((weapon.item, feeds.len()), (3, 1));
        assert!(gear.weapons.is_empty() && gear.loose.is_empty());
    }
}

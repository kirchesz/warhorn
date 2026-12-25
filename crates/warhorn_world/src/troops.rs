//! Troops and items.

use warhorn_data::Module;
use warhorn_formats::text::{Item, decode};
use warhorn_script::{Call, Entry, Fault, Kind, OK, Outcome, Random, done, expand, op, partial};

use crate::links::Goal;
use crate::loadout;
use crate::realm::link_to;
use crate::{MAIN_PARTY, PLAYER, World, answer, record};

const SKIN: i64 = 0xf;
const HERO: i64 = 0x10;
const MOUNTED: i64 = 0x400;
const MERCHANT: i64 = 0x1000;
const GUARANTEE_HORSE: i64 = 0x100_0000;
const GUARANTEE_RANGED: i64 = 0x400_0000;

pub(crate) const ITEM_KIND: i64 = 0xff;
pub(crate) const HORSE: i64 = 1;
pub(crate) const ONE_HANDED: i64 = 2;
pub(crate) const TWO_HANDED: i64 = 3;
pub(crate) const POLEARM: i64 = 4;
pub(crate) const ARROWS: i64 = 5;
pub(crate) const BOLTS: i64 = 6;
pub(crate) const SHIELD: i64 = 7;
pub(crate) const BOW: i64 = 8;
pub(crate) const CROSSBOW: i64 = 9;
pub(crate) const THROWN: i64 = 10;
pub(crate) const HEAD: i64 = 12;
pub(crate) const LEGS: i64 = 14;
pub(crate) const HANDS: i64 = 15;
/// The kinds of things that cannot be held or worn.
const GOODS: i64 = 11;
/// Fits no place of the equipment.
const NOWHERE: usize = usize::MAX;
/// Only these items appear in shops.
const MERCHANDISE: i64 = 0x1_0000;

/// Four weapons, head, body, legs, hands, horse and food.
pub const EQUIPMENT: usize = 10;
const FIRST_ARMOR: usize = 4;
const HORSE_SLOT: usize = 8;
/// Slots of a hero without the inventory management skill, and what each
/// level of it adds.
const HERO_BAG: usize = 30;
const BAG_PER_LEVEL: usize = 6;
/// Slots of everyone else. Shops need more than eighty.
const LARGE_BAG: usize = 96;
const INVENTORY_MANAGEMENT: usize = 12;
/// Skills that some items and actions need, by their number in every module.
const SHIELD_SKILL: usize = 26;
const RIDING: usize = 24;
const POWER_DRAW: usize = 33;
const POWER_THROW: usize = 34;
const INTELLIGENCE: usize = 2;

const WEAPON_MASTER: usize = 27;
const IRONFLESH: usize = 36;
const SKILLS: usize = 48;
const MAX_ATTRIBUTE: i64 = 63;
const MAX_SKILL: i64 = 10;

pub(crate) const FULL_HEALTH: i64 = 100;

/// What a new level gives, and how far attributes carry skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Levels {
    /// Points for attributes, skills and proficiencies.
    pub points: [i64; 3],
    /// Points of an attribute that each level of a skill needs.
    pub per_skill: i64,
}

impl Default for Levels {
    /// From player guides.
    fn default() -> Self {
        Self {
            points: [1, 1, 10],
            per_skill: 3,
        }
    }
}

impl Levels {
    /// What `module.ini` says, where it says something. Modules made for
    /// Viking Conquest have these keys.
    pub fn new(module: &Module) -> Self {
        let usual = Self::default();
        let number = |key: &str, usual: i64, least: i64| {
            let value = module.ini.number(key);
            value.map_or(usual, |v| (v as i64).clamp(least, 1000))
        };
        let [attributes, skills, proficiencies] = usual.points;
        Self {
            points: [
                number("attribute_points_per_level", attributes, 0),
                number("skill_points_per_level", skills, 0),
                number("weapon_points_per_level", proficiencies, 0),
            ],
            per_skill: number("attribute_required_per_skill_level", usual.per_skill, 1),
        }
    }
}

/// Experience needed for each level from 1 on. The files do not contain it; it
/// comes from player guides. The original confirms levels 33 and 51.
const LEVELS: [i64; 63] = [
    0,
    600,
    1_360,
    2_296,
    3_426,
    4_768,
    6_345,
    8_179,
    10_297,
    13_010,
    16_161,
    19_806,
    24_007,
    28_832,
    34_362,
    40_682,
    47_892,
    56_103,
    65_441,
    77_233,
    90_809,
    106_425,
    124_371,
    144_981,
    168_636,
    195_769,
    226_879,
    262_533,
    303_381,
    350_164,
    412_091,
    484_440,
    568_947,
    667_638,
    782_877,
    917_424,
    1_074_494,
    1_257_843,
    1_471_851,
    1_721_626,
    2_070_551,
    2_489_361,
    2_992_033,
    3_595_340,
    4_319_408,
    5_188_389,
    6_231_267,
    7_482_821,
    8_984_785,
    11_236_531,
    14_051_314,
    // From here on from a player guide, not measured.
    17_569_892,
    21_968_215,
    27_466_219,
    34_338_823,
    42_929_679,
    53_668_349,
    67_091_786,
    83_871_183,
    160_204_600,
    320_304_600,
    644_046_000,
    2_050_460_000,
];

/// Experience needed for a level. The original keeps the table in 32-bit
/// floats: it answers 160204608 for level 60.
pub(crate) fn level_boundary(level: i64) -> i64 {
    let index = (level - 1).max(0) as usize;
    let experience = LEVELS[index.min(LEVELS.len() - 1)];
    experience as f32 as i64
}

/// What a troop has when a campaign begins: so many points of attributes and
/// of skills, and its level on top. Measured, `docs/specs/troops.md`.
const ATTRIBUTE_POINTS: i64 = 20;
const SKILL_POINTS: i64 = 3;

/// An item in an inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub item: i64,
    pub modifier: i64,
    /// Arrows left in a quiver, food left in a bag.
    pub amount: i64,
}

#[derive(Debug, Clone, Hash)]
pub struct Troop {
    pub name: String,
    pub plural: String,
    pub flags: i64,
    pub faction: i64,
    pub upgrades: [i64; 2],
    pub equipment: [Option<Slot>; EQUIPMENT],
    pub bag: Vec<Option<Slot>>,
    /// Strength, agility, intelligence, charisma.
    pub attributes: [i64; 4],
    pub level: i64,
    pub experience: i64,
    pub proficiencies: [i64; 7],
    pub skills: [i64; SKILLS],
    pub gold: i64,
    pub age: i64,
    /// Percent.
    pub health: i64,
    /// Points for attributes, skills and proficiencies that are not spent yet.
    pub points: [i64; 3],
    /// Whether it changes its equipment by itself.
    pub equips_itself: bool,
}

pub(crate) fn kind(item: &Item) -> i64 {
    item.flags & ITEM_KIND
}

/// How many arrows or bites an item has when it is full.
fn full_amount(item: &Item) -> i64 {
    item.stats[8]
}

/// Whether an item can be in a place of the equipment.
pub fn fits(item: &Item, place: usize) -> bool {
    let first = match kind(item) {
        HORSE => HORSE_SLOT,
        kind @ HEAD..=HANDS => FIRST_ARMOR + (kind - HEAD) as usize,
        ONE_HANDED..=THROWN => return place < FIRST_ARMOR,
        _ => NOWHERE,
    };
    first == place
}

/// What an item asks for: a level of a skill, or else of the strength.
pub fn demand(item: &Item) -> (Option<usize>, i64) {
    let skill = match kind(item) {
        HORSE => Some(RIDING),
        SHIELD => Some(SHIELD_SKILL),
        BOW => Some(POWER_DRAW),
        THROWN => Some(POWER_THROW),
        _ => None,
    };
    (skill, item.stats[3])
}

/// Whether an item is only good for trade.
pub fn is_goods(item: &Item) -> bool {
    kind(item) == GOODS
}

pub(crate) fn is_horse(item: &Item) -> bool {
    kind(item) == HORSE
}

fn holds_a_horse(module: &Module, slot: &Slot) -> bool {
    let item = usize::try_from(slot.item)
        .ok()
        .and_then(|i| module.items.get(i));
    item.is_some_and(is_horse)
}

impl Troop {
    pub fn new(troop: &warhorn_formats::text::Troop, module: &Module) -> Self {
        let [strength, agility, intelligence, charisma, level] = troop.attributes;
        let mut out = Self {
            name: decode(&troop.name),
            plural: decode(&troop.plural),
            flags: troop.flags,
            faction: troop.faction,
            upgrades: troop.upgrades,
            equipment: [None; EQUIPMENT],
            bag: Vec::new(),
            attributes: [strength, agility, intelligence, charisma],
            level: level.max(1),
            experience: level_boundary(level),
            proficiencies: troop.proficiencies,
            // Eight skills of four bits in each word.
            skills: std::array::from_fn(|i| (troop.skills[i / 8] >> (i % 8 * 4)) & 0xf),
            gold: 0,
            age: 0,
            health: FULL_HEALTH,
            points: [0; 3],
            equips_itself: true,
        };
        for &[id, modifier] in troop.inventory.iter().filter(|slot| slot[0] >= 0) {
            let Ok(item) = record(&module.items, id, "item") else {
                continue;
            };
            out.bag.push(Some(Slot {
                item: id,
                modifier,
                amount: full_amount(item),
            }));
        }
        if out.is_hero() && out.flags & MERCHANT == 0 {
            out.dress(module);
        }
        out
    }

    /// Dresses a hero at the start of a campaign: the most valuable of every
    /// kind, and as many weapons as there are places.
    fn dress(&mut self, module: &Module) {
        let owned: Vec<(usize, &Item)> = (self.bag.iter().enumerate())
            .filter_map(|(at, slot)| {
                let item = usize::try_from((*slot)?.item).ok()?;
                Some((at, module.items.get(item)?))
            })
            .collect();
        let items: Vec<&Item> = owned.iter().map(|&(_, item)| item).collect();
        // Nothing is left to chance for heroes.
        let taken = loadout::draw(&items, self.flags, &mut Random::new(0));
        let armor = [taken.head, taken.body, taken.legs, taken.hands];
        let places = (armor.into_iter().zip(FIRST_ARMOR..))
            .chain([(taken.horse, HORSE_SLOT)])
            .chain(taken.arms.into_iter().map(Some).zip(0..));
        for (chosen, place) in places {
            if let Some(at) = chosen {
                self.equipment[place] = self.bag[owned[at].0].take();
            }
        }
        while self.bag.last().is_some_and(Option::is_none) {
            self.bag.pop();
        }
    }

    /// Spends the points that the level of a troop allows and its record
    /// lacks, as the original does when a campaign begins. Each goes to any
    /// attribute, or to any of the `skills` of the module, unused ones
    /// included. Skills may pass a third of their attribute: in the log 8 of a
    /// hundred raised ones do, as points without that limit would.
    ///
    /// Which troop gets what comes from a generator of our own: the original's
    /// is not known. Like its draw, ours is the same in every campaign.
    pub(crate) fn give_missing_points(&mut self, number: i64, skills: usize) {
        let mut random = Random::new(number as u64);
        let attributes = self.attributes.len();
        let missing = ATTRIBUTE_POINTS + self.level - self.attributes.iter().sum::<i64>();
        spend(
            &mut self.attributes,
            attributes,
            MAX_ATTRIBUTE,
            missing,
            &mut random,
        );
        let skills = skills.min(self.skills.len());
        let missing = SKILL_POINTS + self.level - self.skills.iter().sum::<i64>();
        spend(&mut self.skills, skills, MAX_SKILL, missing, &mut random);
    }

    pub fn skin(&self) -> i64 {
        self.flags & SKIN
    }

    pub fn is_hero(&self) -> bool {
        self.flags & HERO != 0
    }

    /// Hit points that are left, and those of someone who is well. The rule was
    /// measured in the original.
    pub fn hit_points(&self) -> [i64; 2] {
        let full = 35 + self.attributes[0] + 2 * self.skills[IRONFLESH];
        [(full * self.health + FULL_HEALTH / 2) / FULL_HEALTH, full]
    }

    /// The experience that the next level needs.
    pub fn next_level(&self) -> i64 {
        level_boundary(self.level + 1)
    }

    /// Whether they ride on the map: soldiers who are mounted by their flag,
    /// heroes if they have a horse, worn or in the bag.
    pub fn rides(&self, module: &Module) -> bool {
        if self.is_hero() {
            self.slots().any(|s| holds_a_horse(module, s))
        } else {
            self.flags & MOUNTED != 0
        }
    }

    pub(crate) fn wears_a_horse(&self, module: &Module) -> bool {
        let worn = self.equipment[HORSE_SLOT].as_ref();
        worn.is_some_and(|s| holds_a_horse(module, s))
    }

    /// Places for items that are not worn.
    pub fn capacity(&self) -> usize {
        if self.is_hero() && self.flags & MERCHANT == 0 {
            HERO_BAG + BAG_PER_LEVEL * self.skills[INVENTORY_MANAGEMENT] as usize
        } else {
            LARGE_BAG
        }
    }

    /// A place of the inventory: equipment first, then the bag.
    pub fn slot(&self, index: i64) -> Result<Option<Slot>, Fault> {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        if index < EQUIPMENT {
            Ok(self.equipment[index])
        } else if index < EQUIPMENT + self.capacity() {
            Ok(self.bag.get(index - EQUIPMENT).copied().flatten())
        } else {
            Err(Fault(format!("there is no inventory slot {index}")))
        }
    }

    pub(crate) fn slot_mut(&mut self, index: i64) -> Result<&mut Option<Slot>, Fault> {
        self.slot(index)?;
        let index = index as usize;
        if index < EQUIPMENT {
            return Ok(&mut self.equipment[index]);
        }
        let index = index - EQUIPMENT;
        if index >= self.bag.len() {
            self.bag.resize(index + 1, None);
        }
        Ok(&mut self.bag[index])
    }

    pub(crate) fn slots(&self) -> impl Iterator<Item = &Slot> {
        self.equipment.iter().chain(&self.bag).flatten()
    }

    /// Everything the troop owns now: what it wears, then what is in its bag.
    /// Soldiers and the heroes of the scenes are dressed out of this.
    pub fn owned(&self) -> impl Iterator<Item = i64> + '_ {
        self.slots().map(|slot| slot.item)
    }

    /// Merchants do not wear what they sell.
    pub fn is_merchant(&self) -> bool {
        self.flags & MERCHANT != 0
    }

    fn count(&self, item: i64) -> i64 {
        self.slots().filter(|s| s.item == item).count() as i64
    }

    pub fn free(&self) -> usize {
        let used = self.bag.iter().flatten().count();
        self.capacity().saturating_sub(used)
    }

    /// Returns whether there was room.
    pub(crate) fn add(&mut self, slot: Slot) -> bool {
        if self.free() == 0 {
            return false;
        }
        match self.bag.iter_mut().find(|s| s.is_none()) {
            Some(empty) => *empty = Some(slot),
            None => self.bag.push(Some(slot)),
        }
        true
    }

    /// Takes away one item of a kind, from the bag if possible.
    fn remove(&mut self, item: i64) -> Option<Slot> {
        let slots = self.bag.iter_mut().chain(&mut self.equipment);
        let mut found = slots.filter(|s| s.is_some_and(|s| s.item == item));
        found.next()?.take()
    }

    /// Wears the most valuable armor and horse, and fills empty hands: a melee
    /// weapon, a shield, something to shoot with and its ammunition.
    pub fn equip(&mut self, module: &Module) {
        let item = |slot: &Slot| module.items.get(slot.item as usize);
        let best = |troop: &Self, kinds: &[i64]| {
            (troop.bag.iter().enumerate())
                .filter_map(|(i, slot)| Some((i, item(slot.as_ref()?)?)))
                .filter(|(_, item)| kinds.contains(&kind(item)))
                .max_by_key(|&(i, item)| (item.value, usize::MAX - i))
                .map(|(i, item)| (i, item.value))
        };
        let armor = (HEAD..=HANDS).zip(FIRST_ARMOR..);
        for (wanted, place) in armor.chain([(HORSE, HORSE_SLOT)]) {
            let worn = self.equipment[place]
                .as_ref()
                .and_then(item)
                .map(|i| i.value);
            if let Some((from, value)) = best(self, &[wanted])
                && worn.is_none_or(|worn| value > worn)
            {
                std::mem::swap(&mut self.equipment[place], &mut self.bag[from]);
            }
        }
        for kinds in [
            &[ONE_HANDED, TWO_HANDED, POLEARM][..],
            &[SHIELD],
            &[BOW, CROSSBOW, THROWN],
            &[ARROWS, BOLTS],
        ] {
            let weapons = &self.equipment[..FIRST_ARMOR];
            let has = |slot: &Slot| item(slot).is_some_and(|i| kinds.contains(&kind(i)));
            if weapons.iter().flatten().any(has) {
                continue;
            }
            let empty = weapons.iter().position(Option::is_none);
            if let (Some(place), Some((from, _))) = (empty, best(self, kinds)) {
                self.equipment[place] = self.bag[from].take();
            }
        }
        while self.bag.last().is_some_and(Option::is_none) {
            self.bag.pop();
        }
    }

    pub(crate) fn gain(&mut self, experience: i64, levels: Levels) {
        self.experience = self.experience.saturating_add(experience).max(0);
        // The table of levels has an end, so the loop has one.
        while self.level < LEVELS.len() as i64 && level_boundary(self.level + 1) <= self.experience
        {
            self.level += 1;
            for (points, more) in self.points.iter_mut().zip(levels.points) {
                *points += more;
            }
        }
    }

    /// The level that a skill can have with these attributes.
    fn skill_limit(&self, attribute: i64, levels: Levels) -> i64 {
        let attribute = usize::try_from(attribute).unwrap_or(INTELLIGENCE);
        let value = self.attributes.get(attribute).copied().unwrap_or(0);
        (value / levels.per_skill.max(1)).min(MAX_SKILL)
    }

    /// Spends a point on an attribute.
    pub fn improve_attribute(&mut self, index: usize) -> bool {
        let Some(value) = self
            .attributes
            .get_mut(index)
            .filter(|v| **v < MAX_ATTRIBUTE)
        else {
            return false;
        };
        if self.points[0] <= 0 {
            return false;
        }
        *value += 1;
        self.points[0] -= 1;
        // A clever hero learns more. From player guides.
        self.points[1] += i64::from(index == INTELLIGENCE);
        true
    }

    /// Whether a point can be spent on a skill that depends on an attribute.
    pub fn can_improve_skill(&self, index: usize, attribute: i64, levels: Levels) -> bool {
        let limit = self.skill_limit(attribute, levels);
        self.points[1] > 0 && (self.skills.get(index)).is_some_and(|v| *v < limit)
    }

    pub fn improve_skill(&mut self, index: usize, attribute: i64, levels: Levels) -> bool {
        if !self.can_improve_skill(index, attribute, levels) {
            return false;
        }
        self.skills[index] += 1;
        self.points[1] -= 1;
        true
    }

    /// Whether a point can be spent on a proficiency. The weapon master skill
    /// limits them. From player guides.
    pub fn can_improve_proficiency(&self, index: usize) -> bool {
        let limit = 60 + 40 * self.skills[WEAPON_MASTER];
        self.points[2] > 0 && (self.proficiencies.get(index)).is_some_and(|v| *v < limit)
    }

    pub fn improve_proficiency(&mut self, index: usize) -> bool {
        if !self.can_improve_proficiency(index) {
            return false;
        }
        self.proficiencies[index] += 1;
        self.points[2] -= 1;
        true
    }

    /// Whether the troop is strong and skilled enough for an item. Pass what
    /// [`modifiers::modified`](crate::modifiers::modified) gives, since some
    /// pieces are harder to use.
    pub fn can_use(&self, item: &Item) -> bool {
        let (skill, needed) = demand(item);
        needed <= skill.map_or(self.attributes[0], |s| self.skills[s])
    }
}

/// Adds points one by one to the first `count` of the values, none of them above
/// `most`. Ends when all of them are there.
fn spend(values: &mut [i64], count: usize, most: i64, points: i64, random: &mut Random) {
    let room: i64 = (values.iter().take(count))
        .map(|&v| (most - v).max(0))
        .sum();
    let mut left = points.min(room);
    while left > 0 {
        let at = random.range(0, count as i64) as usize;
        if values[at] < most {
            values[at] += 1;
            left -= 1;
        }
    }
}

/// Picks a number with the given weights.
fn weighted(random: &mut Random, weights: &[i64]) -> Option<usize> {
    let mut at = random.range(0, weights.iter().sum());
    weights.iter().position(|&weight| {
        at -= weight;
        at < 0
    })
}

impl World {
    pub fn item(&self, id: i64) -> Result<&Item, Fault> {
        record(&self.module.items, id, "item")
    }

    fn full(&self, id: i64, modifier: i64) -> Result<Slot, Fault> {
        Ok(Slot {
            item: id,
            modifier,
            amount: full_amount(self.item(id)?),
        })
    }

    /// A random item of a kind as shops sell it. Items that belong to factions
    /// are sold only by those, if a faction is given.
    fn merchandise(&self, wanted: i64, faction: Option<i64>, random: &mut Random) -> Option<Slot> {
        let items = &self.module.items;
        let weight = |(id, item): (usize, &Item)| {
            let sold = |f| item.factions.is_empty() || item.factions.contains(&f);
            let fits = kind(item) == wanted && faction.is_none_or(sold);
            if fits && item.flags & MERCHANDISE != 0 {
                item.abundance.max(0) * self.realm.probabilities[id].max(0)
            } else {
                0
            }
        };
        let weights: Vec<i64> = items.iter().enumerate().map(weight).collect();
        let id = weighted(random, &weights)?;
        let modifier = self.random_modifier(id, random);
        self.full(id as i64, modifier).ok()
    }

    /// The state in which a random item of a kind is.
    fn random_modifier(&self, id: usize, random: &mut Random) -> i64 {
        let items = &self.module.items;
        let modifiers = &self.module.item_modifiers;
        let rarity = |(bit, m): (usize, &warhorn_formats::text::ItemModifier)| {
            // The first modifier is "plain" and always possible.
            let allowed = bit == 0 || bit < 63 && items[id].modifiers >> bit & 1 != 0;
            if allowed {
                (m.rarity * 100.0) as i64
            } else {
                0
            }
        };
        let weights: Vec<i64> = modifiers.iter().enumerate().map(rarity).collect();
        weighted(random, &weights).unwrap_or(0) as i64
    }

    /// What an item is worth, before anyone trades with it.
    pub fn price(&self, slot: Slot) -> i64 {
        let Ok(item) = self.item(slot.item) else {
            return 0;
        };
        let modifier = self.module.item_modifiers.get(slot.modifier as usize);
        let rate = self.realm.price_rates.get(&slot.item).copied();
        let mut price = item.value as f32 * modifier.map_or(1.0, |m| m.price_factor);
        price *= rate.unwrap_or(100) as f32 / 100.0;
        let full = full_amount(item);
        // Half of the food is worth half of the price.
        if is_goods(item) && full > 0 {
            price *= slot.amount.clamp(0, full) as f32 / full as f32;
        }
        price as i64
    }

    /// Takes some of what a fallen troop had, each item with a chance in a
    /// thousand. That it is a thousand is an estimate: with a hundred, a party
    /// would take all that its enemies had.
    fn loot(&mut self, to: i64, from: i64, chance: i64, random: &mut Random) -> Result<(), Fault> {
        let items: Vec<i64> = self.troop(from)?.slots().map(|s| s.item).collect();
        for id in items {
            if self.item(id)?.flags & MERCHANDISE == 0 || random.range(0, 1000) >= chance {
                continue;
            }
            let modifier = self.random_modifier(id as usize, random);
            let slot = self.full(id, modifier)?;
            if !self.troop_mut(to)?.add(slot) {
                break;
            }
        }
        Ok(())
    }
}

/// Stores something about the troop in the second argument.
fn about(w: &World, c: &mut Call, get: impl FnOnce(&Troop) -> i64) -> Outcome {
    let value = c.int(1).and_then(|id| Ok(get(w.troop(id)?)));
    answer(c, value)
}

/// Like [`about`], for operations that mean the player if no troop is given.
fn about_or_player(w: &World, c: &mut Call, at: usize, get: impl FnOnce(&Troop) -> i64) -> Outcome {
    let value = c.int_or(at, PLAYER).and_then(|id| Ok(get(w.troop(id)?)));
    answer(c, value)
}

/// Checks something about the troop in the first argument.
fn check(w: &World, c: &Call, test: impl FnOnce(&Troop) -> bool) -> Outcome {
    Ok(test(w.troop(c.int(0)?)?))
}

/// Changes the troop in the first argument.
fn change(w: &mut World, c: &Call, change: impl FnOnce(&mut Troop)) -> Outcome {
    change(w.troop_mut(c.int(0)?)?);
    OK
}

fn about_item(w: &World, c: &mut Call, get: impl FnOnce(&Item) -> i64) -> Outcome {
    let value = c.int(1).and_then(|id| Ok(get(w.item(id)?)));
    answer(c, value)
}

/// One of the numbers a script may change, such as an attribute.
fn raise(list: &mut [i64], index: i64, by: i64, max: i64) -> Outcome {
    let value = usize::try_from(index).ok().and_then(|i| list.get_mut(i));
    let value = value.ok_or_else(|| Fault(format!("there is no number {index}")))?;
    *value = (*value + by).clamp(0, max);
    OK
}

fn listed(list: &[i64], index: i64) -> i64 {
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    list.get(index).copied().unwrap_or(0)
}

fn store_name(w: &World, c: &mut Call, name: impl FnOnce(&Troop) -> &str) -> Outcome {
    let text = expand(name(w.troop(c.int(1)?)?), c.state, w);
    c.set_text(0, text)?;
    OK
}

fn store_item_name(w: &World, c: &mut Call, name: impl FnOnce(&Item) -> &str) -> Outcome {
    let text = expand(&decode(name(w.item(c.int(1)?)?)), c.state, w);
    c.set_text(0, text)?;
    OK
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    troops(opcode)
        .or_else(|| inventory(opcode))
        .or_else(|| items(opcode))
}

fn troops(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::troop_get_type => done(|w, c| about(w, c, Troop::skin)),
        op::troop_set_type => done(|w, c| {
            let skin = c.int(1)?;
            change(w, c, |t| t.flags = t.flags & !SKIN | skin & SKIN)
        }),
        // Scenes give the player this troop. Whether the original changes
        // anything else with it is not known.
        op::set_player_troop => partial(|w, c| {
            let troop = c.int(0)?;
            w.troop(troop)?;
            w.player_troop = troop;
            OK
        }),
        op::troop_is_hero => done(|w, c| check(w, c, Troop::is_hero)),
        op::troop_is_mounted => done(|w, c| check(w, c, |t| t.flags & MOUNTED != 0)),
        op::troop_is_guarantee_horse => {
            done(|w, c| check(w, c, |t| t.flags & GUARANTEE_HORSE != 0))
        }
        op::troop_is_guarantee_ranged => {
            done(|w, c| check(w, c, |t| t.flags & GUARANTEE_RANGED != 0))
        }
        // Whether module.ini means percent or points is not known.
        op::troop_is_wounded => partial(|w, c| {
            let troop = c.int(0)?;
            w.troop(troop)?;
            Ok(w.is_wounded(troop))
        }),
        op::troop_set_name => done(|w, c| {
            let name = c.text(w, 1)?;
            change(w, c, |t| t.name = name)
        }),
        op::troop_set_plural_name => done(|w, c| {
            let name = c.text(w, 1)?;
            change(w, c, |t| t.plural = name)
        }),
        op::troop_set_faction => done(|w, c| {
            let faction = c.int(1)?;
            change(w, c, |t| t.faction = faction)
        }),
        op::troop_set_age => done(|w, c| {
            let age = c.int(1)?;
            change(w, c, |t| t.age = age)
        }),
        op::troop_set_health => done(|w, c| {
            let health = c.int(1)?.clamp(0, FULL_HEALTH);
            change(w, c, |t| t.health = health)
        }),
        // Absolute health needs the rules for hit points.
        op::store_troop_health => partial(|w, c| about(w, c, |t| t.health)),
        op::store_troop_faction => done(|w, c| about(w, c, |t| t.faction)),
        op::troop_get_xp => done(|w, c| about(w, c, |t| t.experience)),
        op::troop_get_upgrade_troop => done(|w, c| {
            let path = c.int(2)?;
            about(w, c, |t| match listed(&t.upgrades, path) {
                0 => -1,
                next => next,
            })
        }),
        op::store_character_level => done(|w, c| about_or_player(w, c, 1, |t| t.level)),
        op::store_attribute_level => done(|w, c| {
            let index = c.int(2)?;
            about(w, c, |t| listed(&t.attributes, index))
        }),
        op::store_proficiency_level => done(|w, c| {
            let index = c.int(2)?;
            about(w, c, |t| listed(&t.proficiencies, index))
        }),
        op::store_skill_level => done(|w, c| {
            let index = c.int(1)?;
            about_or_player(w, c, 2, |t| listed(&t.skills, index))
        }),
        op::troop_raise_attribute => done(|w, c| {
            let (index, by) = (c.int(1)?, c.int(2)?);
            raise(
                &mut w.troop_mut(c.int(0)?)?.attributes,
                index,
                by,
                MAX_ATTRIBUTE,
            )
        }),
        op::troop_raise_skill => done(|w, c| {
            let (index, by) = (c.int(1)?, c.int(2)?);
            raise(&mut w.troop_mut(c.int(0)?)?.skills, index, by, MAX_SKILL)
        }),
        // The weapon master skill should limit this.
        op::troop_raise_proficiency | op::troop_raise_proficiency_linear => partial(|w, c| {
            let (index, by) = (c.int(1)?, c.int(2)?);
            raise(
                &mut w.troop_mut(c.int(0)?)?.proficiencies,
                index,
                by,
                i64::MAX,
            )
        }),
        // Not confirmed: the table beyond level 50.
        op::get_level_boundary => partial(|_, c| {
            let level = c.int(1)?;
            answer(c, Ok(level_boundary(level)))
        }),
        op::add_xp_as_reward => done(|w, c| {
            let experience = c.int(0)?;
            let levels = w.rules.levels;
            w.troop_mut(PLAYER)?.gain(experience, levels);
            OK
        }),
        op::add_xp_to_troop => done(|w, c| {
            let (experience, troop) = (c.int(0)?, c.int_or(1, PLAYER)?);
            let levels = w.rules.levels;
            w.troop_mut(troop)?.gain(experience, levels);
            OK
        }),
        op::troop_get_class => {
            done(|w, c| about(w, c, |t| crate::agents::class::of_troop(t.flags)))
        }
        op::str_store_troop_name => done(|w, c| store_name(w, c, |t| &t.name)),
        op::str_store_troop_name_plural => done(|w, c| store_name(w, c, |t| &t.plural)),
        // Links wait for the notes screen.
        op::str_store_troop_name_link => done(|w, c| {
            store_name(w, c, |t| &t.name)?;
            link_to(c, |id| Goal::Note(Kind::Troop, id))
        }),
        op::str_store_troop_name_by_count => done(|w, c| {
            let one = c.int(2)? == 1;
            store_name(w, c, |t| if one { &t.name } else { &t.plural })
        }),
        _ => return None,
    })
}

fn inventory(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::store_troop_gold => done(|w, c| about(w, c, |t| t.gold)),
        op::troop_add_gold => done(|w, c| {
            let gold = c.int(1)?;
            if gold > 0 && c.int(0)? == PLAYER {
                w.signal("snd_money_received");
            }
            change(w, c, |t| t.gold = t.gold.saturating_add(gold))
        }),
        op::troop_remove_gold => done(|w, c| {
            let gold = c.int(1)?;
            if gold > 0 && c.int(0)? == PLAYER {
                w.signal("snd_money_paid");
            }
            change(w, c, |t| t.gold = t.gold.saturating_sub(gold).max(0))
        }),
        op::player_has_item => done(|w, c| Ok(w.troop(PLAYER)?.count(c.int(0)?) > 0)),
        op::troop_has_item_equipped => done(|w, c| {
            let item = c.int(1)?;
            check(w, c, |t| {
                t.equipment.iter().flatten().any(|s| s.item == item)
            })
        }),
        op::store_item_kind_count => done(|w, c| {
            let item = c.int(1)?;
            about_or_player(w, c, 2, |t| t.count(item))
        }),
        // Not confirmed: how large inventories are.
        op::troop_get_inventory_capacity => {
            partial(|w, c| about(w, c, |t| (EQUIPMENT + t.capacity()) as i64))
        }
        op::store_free_inventory_capacity => {
            partial(|w, c| about_or_player(w, c, 1, |t| t.free() as i64))
        }
        op::troop_get_inventory_slot => done(|w, c| slot(w, c, -1, |s| s.item)),
        op::troop_get_inventory_slot_modifier => done(|w, c| slot(w, c, 0, |s| s.modifier)),
        op::troop_inventory_slot_get_item_amount => done(|w, c| slot(w, c, 0, |s| s.amount)),
        op::troop_inventory_slot_get_item_max_amount => done(|w, c| {
            let held = w.troop(c.int(1)?)?.slot(c.int(2)?)?;
            let amount = held.and_then(|s| Some(full_amount(w.item(s.item).ok()?)));
            answer(c, Ok(amount.unwrap_or(0)))
        }),
        op::troop_inventory_slot_set_item_amount => done(|w, c| {
            let (at, amount) = (c.int(1)?, c.int(2)?);
            if let Some(slot) = w.troop_mut(c.int(0)?)?.slot_mut(at)? {
                slot.amount = amount;
            }
            OK
        }),
        op::troop_set_inventory_slot => done(|w, c| {
            let (at, item) = (c.int(1)?, c.int(2)?);
            let new = if item < 0 {
                None
            } else {
                Some(w.full(item, 0)?)
            };
            *w.troop_mut(c.int(0)?)?.slot_mut(at)? = new;
            OK
        }),
        op::troop_set_inventory_slot_modifier => done(|w, c| {
            let (at, modifier) = (c.int(1)?, c.int(2)?);
            if let Some(slot) = w.troop_mut(c.int(0)?)?.slot_mut(at)? {
                slot.modifier = modifier;
            }
            OK
        }),
        op::troop_add_item => done(|w, c| {
            let slot = w.full(c.int(1)?, c.int_or(2, 0)?)?;
            change(w, c, |t| {
                t.add(slot);
            })
        }),
        op::troop_add_items => done(|w, c| {
            let (slot, count) = (w.full(c.int(1)?, 0)?, c.int(2)?);
            change(w, c, |t| {
                (0..count).take_while(|_| t.add(slot)).count();
            })
        }),
        op::troop_remove_item => done(|w, c| {
            let item = c.int(1)?;
            change(w, c, |t| {
                t.remove(item);
            })
        }),
        op::troop_remove_items => done(|w, c| {
            let (troop, item) = (c.int(0)?, c.int(1)?);
            let mut price = 0;
            for _ in 0..c.int(2)? {
                match w.troop_mut(troop)?.remove(item) {
                    Some(slot) => price += w.price(slot),
                    None => break,
                }
            }
            c.state.registers[0] = price;
            OK
        }),
        op::troop_clear_inventory => done(|w, c| change(w, c, |t| t.bag.clear())),
        op::troop_ensure_inventory_space => done(|w, c| {
            let wanted = usize::try_from(c.int(1)?).unwrap_or(0);
            change(w, c, |t| {
                while t.free() < wanted.min(t.capacity()) {
                    t.bag.pop();
                }
            })
        }),
        op::troop_sort_inventory => partial(|w, c| {
            let troop = c.int(0)?;
            let mut bag: Vec<_> = w.troop(troop)?.bag.iter().flatten().copied().collect();
            bag.sort_by_key(|&s| std::cmp::Reverse(w.price(s)));
            w.troop_mut(troop)?.bag = bag.into_iter().map(Some).collect();
            OK
        }),
        op::troop_set_auto_equip => done(|w, c| {
            let itself = c.int(1)? != 0;
            change(w, c, |t| t.equips_itself = itself)
        }),
        // Not confirmed: what the original does with the chance.
        op::troop_loot_troop => partial(|w, c| {
            let (to, from, chance) = (c.int(0)?, c.int(1)?, c.int(2)?);
            w.loot(to, from, chance, &mut c.state.random)?;
            OK
        }),
        // Not confirmed: which weapons the original takes.
        op::troop_equip_items => partial(|w, c| {
            let module = std::sync::Arc::clone(&w.module);
            change(w, c, |t| t.equip(&module))
        }),
        // Not confirmed: how the original draws items and their modifiers.
        op::troop_add_merchandise => partial(|w, c| {
            let (kind, count) = (c.int(1)?, c.int(2)?);
            stock(w, c, kind, None, count)
        }),
        op::troop_add_merchandise_with_faction => partial(|w, c| {
            let (faction, kind, count) = (c.int(1)?, c.int(2)?, c.int(3)?);
            stock(w, c, kind, Some(faction), count)
        }),
        // Not confirmed: how the quality changes the choice of modifiers.
        op::set_merchandise_modifier_quality => partial(|w, c| {
            w.realm.merchandise_quality = c.int(0)?;
            OK
        }),
        op::reset_item_probabilities => done(|w, c| {
            let value = c.int(0)?;
            w.realm.probabilities.fill(value);
            OK
        }),
        op::set_item_probability_in_merchandise => done(|w, c| {
            let (item, value) = (c.int(0)?, c.int(1)?);
            *crate::record_mut(&mut w.realm.probabilities, item, "item")? = value;
            OK
        }),
        op::main_party_has_troop => done(|w, c| {
            let troop = c.int(0)?;
            Ok(w.party(MAIN_PARTY)?
                .members
                .iter()
                .any(|s| s.troop == troop))
        }),
        _ => return None,
    })
}

/// Fills the bag of a troop with random merchandise.
fn stock(w: &mut World, c: &mut Call, kind: i64, faction: Option<i64>, count: i64) -> Outcome {
    let troop = c.int(0)?;
    for _ in 0..count {
        let Some(slot) = w.merchandise(kind, faction, &mut c.state.random) else {
            break;
        };
        if !w.troop_mut(troop)?.add(slot) {
            break;
        }
    }
    OK
}

/// Stores something about an inventory slot, or `empty`.
fn slot(w: &World, c: &mut Call, empty: i64, get: impl FnOnce(Slot) -> i64) -> Outcome {
    let slot = w.troop(c.int(1)?).and_then(|t| t.slot(c.int(2)?));
    answer(c, slot.map(|s| s.map_or(empty, get)))
}

/// Damage numbers hold the kind of damage above the amount.
const DAMAGE: i64 = 0xff;

fn items(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::item_get_type => done(|w, c| about_item(w, c, kind)),
        op::store_item_value => done(|w, c| about_item(w, c, |i| i.value)),
        op::item_get_value => done(|w, c| about_item(w, c, |i| i.value)),
        op::item_get_abundance => done(|w, c| about_item(w, c, |i| i.abundance)),
        op::item_get_weight => done(|w, c| {
            let multiplier = c.state.multiplier as f32;
            about_item(w, c, |i| (i.weight * multiplier) as i64)
        }),
        op::item_get_head_armor => done(|w, c| about_item(w, c, |i| i.stats[0])),
        op::item_get_body_armor => done(|w, c| about_item(w, c, |i| i.stats[1])),
        op::item_get_leg_armor => done(|w, c| about_item(w, c, |i| i.stats[2])),
        op::item_get_difficulty => done(|w, c| about_item(w, c, |i| i.stats[3])),
        op::item_get_hit_points => done(|w, c| about_item(w, c, |i| i.stats[4])),
        op::item_get_speed_rating => done(|w, c| about_item(w, c, |i| i.stats[5])),
        op::item_get_missile_speed => done(|w, c| about_item(w, c, |i| i.stats[6])),
        op::item_get_weapon_length => done(|w, c| about_item(w, c, |i| i.stats[7])),
        op::item_get_max_ammo => done(|w, c| about_item(w, c, |i| i.stats[8])),
        op::item_get_thrust_damage => done(|w, c| about_item(w, c, |i| i.stats[9] & DAMAGE)),
        op::item_get_thrust_damage_type => done(|w, c| about_item(w, c, |i| i.stats[9] >> 8)),
        op::item_get_swing_damage => done(|w, c| about_item(w, c, |i| i.stats[10] & DAMAGE)),
        op::item_get_swing_damage_type => done(|w, c| about_item(w, c, |i| i.stats[10] >> 8)),
        // These share numbers with other kinds of items. Not confirmed.
        op::item_get_accuracy => partial(|w, c| about_item(w, c, |i| i.stats[2])),
        op::item_get_food_quality => partial(|w, c| about_item(w, c, |i| i.stats[0])),
        op::item_get_shield_height => partial(|w, c| about_item(w, c, |i| i.stats[6])),
        op::item_get_horse_scale => partial(|w, c| about_item(w, c, |i| i.stats[7])),
        op::item_get_horse_speed => partial(|w, c| about_item(w, c, |i| i.stats[6])),
        op::item_get_horse_maneuver => partial(|w, c| about_item(w, c, |i| i.stats[5])),
        op::item_get_horse_charge_damage => {
            partial(|w, c| about_item(w, c, |i| i.stats[9] & DAMAGE))
        }
        op::item_has_property => done(|w, c| Ok(w.item(c.int(0)?)?.flags & c.int(1)? != 0)),
        op::item_has_capability => {
            done(|w, c| Ok(w.item(c.int(0)?)?.capabilities & c.int(1)? != 0))
        }
        op::item_has_modifier => done(|w, c| {
            let bit = c.int(1)?;
            Ok((0..64).contains(&bit) && w.item(c.int(0)?)?.modifiers >> bit & 1 != 0)
        }),
        op::item_has_faction => done(|w, c| Ok(w.item(c.int(0)?)?.factions.contains(&c.int(1)?))),
        op::str_store_item_name => done(|w, c| store_item_name(w, c, |i| &i.name)),
        op::str_store_item_name_plural => done(|w, c| store_item_name(w, c, |i| &i.plural)),
        op::str_store_item_name_by_count => done(|w, c| {
            let one = c.int(2)? == 1;
            store_item_name(w, c, |i| if one { &i.name } else { &i.plural })
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_kept_in_floats() {
        assert_eq!(level_boundary(1), 0);
        assert_eq!(level_boundary(33), 568_947);
        assert_eq!(level_boundary(51), 14_051_314);
        assert_eq!(level_boundary(52), 17_569_892);
        // What the original answers: the nearest float.
        assert_eq!(level_boundary(60), 160_204_608);
        assert_eq!(level_boundary(99), level_boundary(63));
    }
}

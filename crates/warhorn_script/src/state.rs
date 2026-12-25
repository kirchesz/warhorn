//! Everything a script machine remembers between scripts, except what belongs
//! to the world.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use crate::position::Position;

/// Registers of each kind: numbers, strings and positions.
pub const REGISTERS: usize = 128;

/// The records that have slots, in the order of the slot operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Troop,
    Party,
    Faction,
    Scene,
    PartyTemplate,
    Agent,
    Quest,
    Item,
    Player,
    Team,
    SceneProp,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::Troop,
        Self::Party,
        Self::Faction,
        Self::Scene,
        Self::PartyTemplate,
        Self::Agent,
        Self::Quest,
        Self::Item,
        Self::Player,
        Self::Team,
        Self::SceneProp,
    ];
}

/// Numbers that scripts attach to records. A slot that was never set is zero.
///
/// Scripts read slots all the time, so records are found by their place in a
/// list. The list of each kind ends with a record that has slots; that way
/// equal slots are stored in the same way.
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct Slots(pub(crate) [Vec<BTreeMap<i64, i64>>; Kind::ALL.len()]);

/// Records have small numbers. This keeps a mistake of a script from filling
/// the memory.
const RECORDS: i64 = 1 << 20;

impl Slots {
    pub fn get(&self, kind: Kind, object: i64, slot: i64) -> i64 {
        let object = usize::try_from(object).ok();
        let slots = object.and_then(|o| self.0[kind as usize].get(o));
        slots.and_then(|s| s.get(&slot)).copied().unwrap_or(0)
    }

    /// The slots of a record that are not zero, with their values.
    pub fn of(&self, kind: Kind, object: i64) -> impl Iterator<Item = (i64, i64)> {
        let object = usize::try_from(object).ok();
        let slots = object.and_then(|o| self.0[kind as usize].get(o));
        slots
            .into_iter()
            .flatten()
            .map(|(slot, value)| (*slot, *value))
    }

    pub fn set(&mut self, kind: Kind, object: i64, slot: i64, value: i64) {
        if !(0..RECORDS).contains(&object) {
            return;
        }
        let (records, object) = (&mut self.0[kind as usize], object as usize);
        if object >= records.len() {
            records.resize_with(object + 1, BTreeMap::new);
        }
        let slots = &mut records[object];
        // A zero is the same as nothing, and must give the same hash.
        if value == 0 {
            slots.remove(&slot);
        } else {
            slots.insert(slot, value);
        }
        Self::trim(records);
    }

    fn trim(records: &mut Vec<BTreeMap<i64, i64>>) {
        while records.last().is_some_and(BTreeMap::is_empty) {
            records.pop();
        }
    }

    /// Forgets the slots of a record that no longer exists.
    pub fn clear(&mut self, kind: Kind, object: i64) {
        let records = &mut self.0[kind as usize];
        let object = usize::try_from(object).ok();
        if let Some(slots) = object.and_then(|o| records.get_mut(o)) {
            slots.clear();
            Self::trim(records);
        }
    }

    /// The number of slots that are not zero.
    pub fn len(&self) -> usize {
        self.0.iter().flatten().map(BTreeMap::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Vec::is_empty)
    }
}

/// Random numbers that depend only on the seed (SplitMix64). The original's
/// sequence is not known, so only the ranges match it.
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct Random(pub(crate) u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// `low` up to, but not including, `high`. An empty range gives `low`.
    pub fn range(&mut self, low: i64, high: i64) -> i64 {
        if high <= low {
            return low;
        }
        let width = high.wrapping_sub(low) as u64;
        let part = (u128::from(self.draw()) * u128::from(width)) >> 64;
        low.wrapping_add(part as i64)
    }

    /// 0 up to, but not including, 1.
    pub fn unit(&mut self) -> f32 {
        (self.draw() >> 40) as f32 / (1u32 << 24) as f32
    }
}

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct State {
    pub registers: Vec<i64>,
    pub strings: Vec<String>,
    pub positions: Vec<Position>,
    pub globals: Vec<i64>,
    pub slots: Slots,
    /// What 1.0 is in numbers that stand for fractions.
    pub multiplier: i64,
    pub random: Random,
    /// The parameters of the trigger that is running.
    pub trigger: Vec<i64>,
    /// What the last trigger or `game_` script answered.
    pub result: Option<i64>,
    pub result_text: Option<String>,
}

impl State {
    pub fn new(globals: usize, seed: u64) -> Self {
        Self {
            registers: vec![0; REGISTERS],
            strings: vec![String::new(); REGISTERS],
            positions: vec![Position::default(); REGISTERS],
            globals: vec![0; globals],
            slots: Slots::default(),
            multiplier: 1,
            random: Random::new(seed),
            trigger: Vec::new(),
            result: None,
            result_text: None,
        }
    }

    /// A fraction as scripts see it.
    pub fn to_fixed(&self, value: f64) -> i64 {
        (value * self.multiplier as f64) as i64
    }

    pub fn from_fixed(&self, value: i64) -> f64 {
        value as f64 / self.multiplier as f64
    }
}

/// A hash that is the same in every run and on every machine (FNV-1a).
pub struct Digest(u64);

impl Default for Digest {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Digest {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_slot_leaves_no_trace() {
        let mut slots = Slots::default();
        slots.set(Kind::Party, 3, 7, 5);
        assert_eq!(slots.get(Kind::Party, 3, 7), 5);
        assert_eq!(slots.get(Kind::Troop, 3, 7), 0);
        slots.set(Kind::Party, 3, 7, 0);
        assert_eq!(slots, Slots::default());
    }

    #[test]
    fn random_numbers_stay_in_range_and_repeat() {
        let draw = |seed| {
            let mut random = Random::new(seed);
            (0..200).map(|_| random.range(-3, 4)).collect::<Vec<_>>()
        };
        let numbers = draw(1);
        assert_eq!(numbers, draw(1));
        assert_ne!(numbers, draw(2));
        assert_eq!(numbers.iter().min(), Some(&-3));
        assert_eq!(numbers.iter().max(), Some(&3));
        assert_eq!(Random::new(1).range(5, 5), 5);
    }
}

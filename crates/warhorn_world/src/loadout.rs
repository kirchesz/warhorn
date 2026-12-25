//! What someone takes out of the things that they own, as measured in version
//! 1.174: `docs/specs/troops.md`, section 4. The things that a soldier carries
//! differ from one to the next, those of a hero do not. The chances below are
//! the shares that the soldiers of the original had; how they come about is not
//! known.
//!
//! Estimates, where nothing was measured: of more than six pieces of one kind
//! only the six dearest are worn, and on top of a sword or quiver count only
//! the five dearest; bolts come on top like arrows; which thrown weapons come on
//! top of a bow or crossbow when there are several bundles or a crossbow; and each kind of equipment is drawn on its own,
//! though in the original they are linked.

use warhorn_formats::text::Item;
use warhorn_script::Random;

use crate::troops::{
    ARROWS, BOLTS, BOW, CROSSBOW, HANDS, HEAD, HORSE, ITEM_KIND, LEGS, ONE_HANDED, POLEARM, SHIELD,
    THROWN, TWO_HANDED,
};

const BODY: i64 = 13;
const PISTOL: i64 = 16;
const MUSKET: i64 = 17;
const BULLETS: i64 = 18;
/// Weapon property: needs both hands.
const BOTH_HANDS: i64 = 0x20_0000;

const HERO: i64 = 0x10;
/// Troop flags that guarantee a kind of equipment.
const GUARANTEE_BOOTS: i64 = 0x10_0000;
const GUARANTEE_ARMOR: i64 = 0x20_0000;
const GUARANTEE_HELMET: i64 = 0x40_0000;
const GUARANTEE_GLOVES: i64 = 0x80_0000;
const GUARANTEE_HORSE: i64 = 0x100_0000;
const GUARANTEE_SHIELD: i64 = 0x200_0000;
const GUARANTEE_RANGED: i64 = 0x400_0000;
const GUARANTEE_POLEARM: i64 = 0x800_0000;

/// Weapons, shields and ammunition that someone carries at most.
pub const ARMS: usize = 4;

/// Percent of the soldiers who wear the dearest, the second dearest and so on
/// of one to six pieces that they own; the last number of a line is those who
/// wear none.
const BY_CHANCE: [&[i64]; 6] = [
    &[41, 59],
    &[36, 24, 40],
    &[28, 26, 25, 22],
    &[23, 24, 25, 22, 6],
    &[19, 23, 21, 20, 5, 12],
    &[21, 16, 19, 19, 5, 5, 15],
];
/// The same for a kind that is guaranteed: nobody goes without.
const GUARANTEED: [&[i64]; 6] = [
    &[100],
    &[87, 13],
    &[56, 28, 16],
    &[42, 25, 26, 7],
    &[34, 25, 26, 15, 1],
    &[27, 27, 25, 19, 2, 0],
];

/// Percent of those who have a first bundle of thrown weapons and take another
/// one on top, if they own two, and if they own more.
const SECOND_OF_TWO: i64 = 27;
const SECOND_OF_MORE: i64 = 22;

/// Percent of those with a bow who also take a bundle of thrown weapons that is
/// not worth more than it. Measured with one bundle: 32% if it was cheaper and
/// 38% if it was of the same value.
const BESIDE_BOW: i64 = 35;

/// What comes on top of a first piece: percent of those who had this first
/// piece, and which others they have, 0 being the dearest.
type OnTop = &'static [(i64, &'static [usize])];

/// What comes on top of the first sword or quiver of so many that are owned.
/// Only cheaper ones do.
fn on_top(owned: usize, first: usize) -> OnTop {
    match (owned.min(5), first) {
        (2, 0) => &[(50, &[]), (50, &[1])],
        (3, 0) => &[(49, &[]), (43, &[1]), (9, &[1, 2])],
        (3, 1) => &[(2, &[]), (98, &[2])],
        (4, 0) => &[(49, &[]), (33, &[1]), (16, &[3]), (2, &[1, 2])],
        (4, 1) => &[(36, &[]), (62, &[2]), (2, &[2, 3])],
        (4, 2) => &[(39, &[]), (61, &[3])],
        (5, 0) => &[
            (8, &[]),
            (54, &[4]),
            (6, &[3]),
            (6, &[1]),
            (15, &[1, 4]),
            (11, &[4, 3]),
        ],
        (5, 1) => &[(65, &[]), (33, &[2]), (2, &[2, 3])],
        (5, 2) => &[(64, &[]), (36, &[3])],
        (5, 3) => &[(97, &[]), (3, &[4])],
        _ => &[],
    }
}

/// Numbers of the items that were taken, in the list of those that are owned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loadout {
    pub head: Option<usize>,
    pub body: Option<usize>,
    pub legs: Option<usize>,
    pub hands: Option<usize>,
    pub horse: Option<usize>,
    /// Weapons, shields and ammunition in the order of the slots.
    pub arms: Vec<usize>,
}

struct Draw<'a, 'r> {
    owned: &'a [&'a Item],
    hero: bool,
    random: &'r mut Random,
}

impl Draw<'_, '_> {
    fn kind(&self, at: usize) -> i64 {
        self.owned[at].flags & ITEM_KIND
    }

    /// The owned items of some kinds, the most valuable first. Of two with the
    /// same value, the one that stands first in the list goes first.
    fn group(&self, kinds: &[i64]) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.owned.len())
            .filter(|&at| kinds.contains(&self.kind(at)))
            .collect();
        out.sort_by_key(|&at| (-self.owned[at].value, at));
        out
    }

    /// The place in a list of weights that chance picks, or their number if all
    /// of them are zero.
    fn pick(&mut self, weights: impl Iterator<Item = i64> + Clone) -> usize {
        let mut roll = self.random.range(0, weights.clone().sum::<i64>().max(1));
        let mut count = 0;
        for weight in weights {
            if roll < weight {
                break;
            }
            roll -= weight;
            count += 1;
        }
        count
    }

    /// One of a group for a place, the group being sorted by value. Heroes take
    /// the most valuable.
    fn one(&mut self, group: &[usize], guaranteed: bool) -> Option<usize> {
        if self.hero {
            return group.first().copied();
        }
        let lines = if guaranteed { &GUARANTEED } else { &BY_CHANCE };
        let dearest = &group[..group.len().min(lines.len())];
        let line = lines.get(dearest.len().checked_sub(1)?)?;
        dearest.get(self.pick(line.iter().copied())).copied()
    }

    /// What comes on top of the first sword or quiver of a group. Heroes take
    /// all.
    fn more(&mut self, group: &[usize], first: Option<usize>, out: &mut Vec<usize>) {
        let found = first.and_then(|first| group.iter().position(|&at| at == first));
        let Some(first) = found else {
            return;
        };
        if self.hero {
            let rest: Vec<usize> = (group.iter().copied())
                .filter(|at| !out.contains(at))
                .collect();
            out.extend(rest);
            return;
        }
        let lines = on_top(group.len(), first);
        let line = self.pick(lines.iter().map(|&(percent, _)| percent));
        if let Some(&(_, others)) = lines.get(line) {
            out.extend(others.iter().filter_map(|&rank| group.get(rank).copied()));
        }
    }

    /// Another bundle of thrown weapons on top of the first one. It may be a
    /// dearer one. Heroes take all.
    fn more_thrown(&mut self, group: &[usize], first: usize, out: &mut Vec<usize>) {
        let others: Vec<usize> = (group.iter().copied()).filter(|&at| at != first).collect();
        if self.hero {
            out.extend(others);
            return;
        }
        let percent = if group.len() == 2 {
            SECOND_OF_TWO
        } else {
            SECOND_OF_MORE
        };
        if !others.is_empty() && self.random.range(0, 100) < percent {
            let at = self.random.range(0, others.len() as i64);
            out.extend(others.get(at as usize));
        }
    }

    /// Thrown weapons that go with a bow or crossbow, each by chance. With more
    /// than one bundle, and with a crossbow, an estimate. Heroes take all.
    fn beside(&mut self, thrown: &[usize], out: &mut Vec<usize>) {
        for &at in thrown {
            if self.hero || self.random.range(0, 100) < BESIDE_BOW {
                out.push(at);
            }
        }
    }

    fn arms(&mut self, flags: i64) -> Vec<usize> {
        let guaranteed = |flag| flags & flag != 0;
        let free = |of: &Self, at: usize| {
            let shield_goes = [ONE_HANDED, TWO_HANDED, POLEARM, BOW, CROSSBOW]
                .contains(&of.kind(at))
                && of.owned[at].flags & BOTH_HANDS == 0;
            shield_goes || of.kind(at) == THROWN
        };
        let mut out = Vec::new();
        // Something to shoot with, guns before everything else, and never a
        // second bow, crossbow or gun.
        let guns = self.group(&[PISTOL, MUSKET]);
        let others = self.group(&[BOW, CROSSBOW, THROWN]);
        let ranged = self
            .one(&guns, guaranteed(GUARANTEE_RANGED))
            .or_else(|| self.one(&others, guaranteed(GUARANTEE_RANGED)));
        out.extend(ranged);
        let feed = match ranged.map(|at| self.kind(at)) {
            Some(BOW) => self.group(&[ARROWS]),
            Some(CROSSBOW) => self.group(&[BOLTS]),
            Some(PISTOL | MUSKET) => self.group(&[BULLETS]),
            _ => Vec::new(),
        };
        let ammunition = self.one(&feed, true);
        out.extend(ammunition);
        // A shield comes as soon as a weapon before it leaves a hand free.
        let shields = self.group(&[SHIELD]);
        let mut shield = self.one(&shields, guaranteed(GUARANTEE_SHIELD));
        let carry = |of: &Self, out: &mut Vec<usize>, shield: &mut Option<usize>| {
            if out.iter().any(|&at| free(of, at)) {
                out.extend(shield.take());
            }
        };
        carry(self, &mut out, &mut shield);
        let polearms = self.group(&[POLEARM]);
        let polearm = self.one(&polearms, guaranteed(GUARANTEE_POLEARM));
        out.extend(polearm);
        carry(self, &mut out, &mut shield);
        // A sword, an axe or the like, always. Who owns none takes a polearm.
        let melee = self.group(&[ONE_HANDED, TWO_HANDED]);
        let main = self.one(&melee, true);
        out.extend(main);
        if melee.is_empty() && polearm.is_none() {
            out.extend(self.one(&polearms, true));
        }
        carry(self, &mut out, &mut shield);
        // What is left, by chance.
        let thrown = self.group(&[THROWN]);
        match ranged {
            Some(first) if thrown.contains(&first) => self.more_thrown(&thrown, first, &mut out),
            Some(bow) => {
                // Only those that are not worth more than the bow.
                let at = others.iter().position(|&at| at == bow);
                let below: Vec<usize> = (at.map_or(&[][..], |i| &others[i + 1..]).iter())
                    .copied()
                    .filter(|at| thrown.contains(at))
                    .collect();
                self.beside(&below, &mut out);
            }
            // Who did not take them first does not take them at all.
            None => {}
        }
        self.more(&melee, main, &mut out);
        self.more(&feed, ammunition, &mut out);
        out.truncate(ARMS);
        out
    }
}

/// Draws what a troop with these flags takes of what it owns. The list is in the
/// order of the troop.
pub fn draw(owned: &[&Item], flags: i64, random: &mut Random) -> Loadout {
    let mut draw = Draw {
        owned,
        hero: flags & HERO != 0,
        random,
    };
    let mut worn = |kind, flag| {
        let group = draw.group(&[kind]);
        draw.one(&group, flags & flag != 0)
    };
    let head = worn(HEAD, GUARANTEE_HELMET);
    let body = worn(BODY, GUARANTEE_ARMOR);
    let legs = worn(LEGS, GUARANTEE_BOOTS);
    let hands = worn(HANDS, GUARANTEE_GLOVES);
    let horse = worn(HORSE, GUARANTEE_HORSE);
    Loadout {
        head,
        body,
        legs,
        hands,
        horse,
        arms: draw.arms(flags),
    }
}

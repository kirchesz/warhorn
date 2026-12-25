//! What the modifier of a piece does to its numbers: `docs/specs/items.md`,
//! section 5. The table is **Source**: nothing of it was measured.
//! `Data/item_modifiers.txt` gives names, prices and rarity only.

use std::borrow::Cow;

use warhorn_data::Module;
use warhorn_formats::text::Item;

use crate::Troop;
use crate::troops::kind;

/// Places in the statistics of an item.
const HEAD: usize = 0;
const BODY: usize = 1;
const LEGS: usize = 2;
const REQUIREMENT: usize = 3;
const HIT_POINTS: usize = 4;
/// Speed rating of a weapon, maneuver of a horse.
const SPEED: usize = 5;
/// Speed of a missile, or of a horse.
const FLIGHT: usize = 6;
const AMOUNT: usize = 8;
/// Thrust damage, damage of missiles, charge of a horse.
const THRUST: usize = 9;
const SWING: usize = 10;

/// Of a large bag more fits in, so many percent, rounded to the nearest with
/// halves down, at least one more: as the original counted it for 1 to 200.
const LARGE_BAG: i64 = 13;

/// The state of the first piece of an item that a troop owns, worn or in the
/// bag; 0, plain, if there is none.
pub fn state_of(troop: &Troop, item: i64) -> i64 {
    let mut slots = troop.slots();
    slots.find(|s| s.item == item).map_or(0, |s| s.modifier)
}

/// An item as a piece in this state is: with its damage, armor, speed,
/// requirement and so on changed.
pub fn modified<'a>(module: &Module, item: &'a Item, modifier: i64) -> Cow<'a, Item> {
    let kind = kind(item);
    let mut stats = item.stats;
    match kind {
        // Horses.
        1 => {
            let setting = |key: &str| {
                let value = module.ini.get(key).and_then(|v| v.parse::<f32>().ok());
                value.unwrap_or(0.0).round() as i64
            };
            // Speed, maneuver, body armor, charge, hit points, requirement.
            let [speed, maneuver, armor, charge, points, needs] = match modifier {
                18 => [0, 0, 3, 4, 10, 0],
                30 => [-10, -5, 0, 0, 0, 0],
                31 => [-4, -2, 0, 0, 0, 0],
                32 => [0, 0, 0, 0, 5, 1],
                33 => [setting("timid_modifier_speed_bonus"), 0, 0, 0, 0, 0],
                34 => [setting("meek_modifier_speed_bonus"), 0, 0, 0, 0, 0],
                35 => [2, 1, 0, 1, 0, 0],
                36 => [4, 2, 0, 2, 0, 2],
                _ => return Cow::Borrowed(item),
            };
            add(&mut stats[FLIGHT], speed);
            add(&mut stats[SPEED], maneuver);
            add(&mut stats[BODY], armor);
            add(&mut stats[THRUST], charge);
            add(&mut stats[HIT_POINTS], points);
            add(&mut stats[REQUIREMENT], needs);
        }
        // Shields.
        7 => {
            // Hit points, resistance.
            let [points, resistance] = match modifier {
                1 => [-56, -4],
                5 => [-26, -2],
                25 => [47, 2],
                27 => [83, 4],
                _ => return Cow::Borrowed(item),
            };
            add(&mut stats[HIT_POINTS], points);
            add(&mut stats[BODY], resistance);
        }
        // Armor. That a part with no armor stays without is an estimate.
        12..=15 => {
            let armor = match modifier {
                1 => -4,
                2 => -3,
                5 => -2,
                7 => -1,
                21 => -3,
                22 => -2,
                24 => 1,
                25 => 2,
                26 => 3,
                27 => 4,
                29 => 6,
                _ => return Cow::Borrowed(item),
            };
            for part in [HEAD, BODY, LEGS] {
                add(&mut stats[part], armor);
            }
        }
        // Goods have no numbers that a modifier changes.
        11 => return Cow::Borrowed(item),
        // Weapons and ammunition.
        _ => {
            if modifier == 42 && matches!(kind, 5 | 6 | 10 | 18) && stats[AMOUNT] > 0 {
                stats[AMOUNT] += ((stats[AMOUNT] * LARGE_BAG + 49) / 100).max(1);
            } else {
                // Damage, speed, requirement.
                let [damage, speed, needs] = match modifier {
                    1 => [-5, 0, 0],
                    2 => [-3, 0, 0],
                    3 => [-3, -3, 0],
                    4 => [-1, 0, 0],
                    10 => [1, 0, 0],
                    13 => [3, 3, 0],
                    14 => [4, 0, 0],
                    17 => [5, 1, 4],
                    18 => [2, -2, 1],
                    19 => [3, -3, 2],
                    _ => return Cow::Borrowed(item),
                };
                // The kind of damage is above its amount. A weapon that can
                // strike stays able to.
                for at in [THRUST, SWING] {
                    let amount = stats[at] & 0xff;
                    if amount > 0 {
                        stats[at] += (amount + damage).clamp(1, 0xff) - amount;
                    }
                }
                // Arrows and bolts have no speed to lose.
                if !matches!(kind, 5 | 6 | 18) {
                    add(&mut stats[SPEED], speed);
                }
                add(&mut stats[REQUIREMENT], needs);
            }
        }
    }
    let mut item = item.clone();
    item.stats = stats;
    Cow::Owned(item)
}

/// Adds to a number that an item has. What it does not have it does not get.
fn add(value: &mut i64, by: i64) {
    if *value > 0 {
        *value = (*value + by).max(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: i64, stats: [i64; 11]) -> Item {
        Item {
            id: "itm_thing".to_owned(),
            name: "Thing".to_owned(),
            plural: "Things".to_owned(),
            meshes: Vec::new(),
            flags: kind,
            capabilities: 0,
            value: 100,
            modifiers: 0,
            weight: 1.0,
            abundance: 100,
            stats,
            factions: Vec::new(),
            triggers: Vec::new(),
        }
    }

    fn after(kind: i64, stats: [i64; 11], modifier: i64) -> [i64; 11] {
        modified(&Module::default(), &item(kind, stats), modifier).stats
    }

    /// The arrows of large bags in the original.
    #[test]
    fn a_large_bag_holds_as_in_the_original() {
        for (plain, large) in [
            (1, 2),
            (3, 4),
            (5, 6),
            (7, 8),
            (9, 10),
            (10, 11),
            (11, 12),
            (12, 14),
            (20, 23),
            (30, 34),
            (40, 45),
            (50, 56),
            (60, 68),
            (100, 113),
            (200, 226),
            (4, 5),
        ] {
            let mut arrows = [0; 11];
            arrows[AMOUNT] = plain;
            assert_eq!(after(5, arrows, 42)[AMOUNT], large, "{plain}");
        }
    }

    #[test]
    fn a_modifier_changes_the_numbers_of_a_piece() {
        // A cut of 30 and a thrust of 20 pierce; a balanced one is better.
        let sword = [0, 0, 0, 9, 0, 95, 0, 100, 0, 0x114, 30];
        let better = after(2, sword, 13);
        assert_eq!((better[THRUST], better[SWING]), (0x117, 33));
        assert_eq!((better[SPEED], better[REQUIREMENT]), (98, 9));
        assert_eq!(after(2, sword, 19)[REQUIREMENT], 11);
        // Plain, and a modifier that says nothing about weapons.
        assert_eq!(after(2, sword, 0), sword);
        assert_eq!(after(2, sword, 27), sword);
        // A helmet has nothing to gain for the body.
        let helmet = [20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(after(12, helmet, 29)[..3], [26, 0, 0]);
        assert_eq!(after(12, helmet, 1)[..3], [16, 0, 0]);
        let shield = [0, 8, 0, 0, 300, 90, 0, 50, 0, 0, 0];
        let thick = after(7, shield, 25);
        assert_eq!((thick[HIT_POINTS], thick[BODY]), (347, 10));
        let horse = [0, 20, 0, 3, 150, 40, 42, 100, 0, 30, 0];
        let champion = after(1, horse, 36);
        assert_eq!((champion[FLIGHT], champion[SPEED]), (46, 42));
        assert_eq!((champion[THRUST], champion[REQUIREMENT]), (32, 5));
        let lame = after(1, horse, 30);
        assert_eq!((lame[FLIGHT], lame[SPEED]), (32, 35));
        let arrows = [0, 0, 0, 0, 0, 95, 0, 0, 30, 0x101, 0];
        assert_eq!(after(5, arrows, 42)[AMOUNT], 34);
        let bent = after(5, arrows, 3);
        assert_eq!((bent[THRUST], bent[SPEED]), (0x101, 95));
    }

    /// The horses of Native charge with what their thrust says.
    #[test]
    #[ignore = "needs the game"]
    fn the_items_of_native_keep_their_kinds_of_numbers() {
        let game = warhorn_vfs::GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let find = |id: &str| module.items.iter().find(|i| i.id == id).unwrap();
        let charger = find("itm_charger");
        assert!(charger.stats[THRUST] > 0 && charger.stats[AMOUNT] == 0);
        let heavy = modified(&module, charger, 18);
        assert_eq!(heavy.stats[THRUST], charger.stats[THRUST] + 4);
    }
}

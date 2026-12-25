//! Compares the damage of blows and missiles with the original game.

use std::collections::BTreeMap;
use std::path::Path;

use warhorn_data::module;
use warhorn_vfs::GameDir;

use super::*;

/// Every hit of the measurement that `script reference --blows` makes:
/// striker, victim, item, damage, bone, way, distance, and the speeds of both.
const LOG: &str = include_str!("../../../../docs/measurements/blows-1.174.log");

/// Weapon, ammunition, strength, power strike or power draw, proficiency; in
/// the order of the module that measures.
const STRIKERS: [(&str, Option<&str>, [f32; 3]); 12] = {
    const SWORD: &str = "itm_sword_medieval_a";
    const BOW: &str = "itm_war_bow";
    const ARROWS: Option<&str> = Some("itm_arrows");
    [
        (SWORD, None, [10.0, 0.0, 100.0]),
        (SWORD, None, [10.0, 0.0, 100.0]),
        (SWORD, None, [10.0, 0.0, 100.0]),
        (SWORD, None, [15.0, 5.0, 100.0]),
        (SWORD, None, [10.0, 0.0, 300.0]),
        (SWORD, None, [30.0, 0.0, 100.0]),
        ("itm_sword_two_handed_a", None, [15.0, 0.0, 100.0]),
        ("itm_winged_mace", None, [10.0, 0.0, 100.0]),
        ("itm_military_pick", None, [10.0, 0.0, 100.0]),
        (BOW, ARROWS, [15.0, 4.0, 100.0]),
        (BOW, ARROWS, [15.0, 4.0, 300.0]),
        ("itm_crossbow", Some("itm_bolts"), [15.0, 0.0, 100.0]),
    ]
};
const ARMORS: [&str; 4] = [
    "itm_shirt",
    "itm_leather_jerkin",
    "itm_mail_hauberk",
    "itm_plate_armor",
];

/// Each measured hit is repeated this often with our rules.
const REPEATS: usize = 40;
/// Seconds for which the blows were held back. The log does not say it; people
/// who fight on their own hardly wait, and this describes them best.
const HELD: f32 = 0.12;
/// When swings from the side landed there, at every distance up to 1.4 m.
const SWINGS: f32 = 350.0;
/// When thrusts and blows from above with a weapon of a meter landed, by the
/// distance in centimeters: the middle of the hits in `speed-1.174.log`, in
/// milliseconds. This log does not say it.
const THRUSTS: [[f32; 2]; 9] = [
    [60.0, 83.0],
    [70.0, 183.0],
    [80.0, 233.0],
    [90.0, 267.0],
    [100.0, 267.0],
    [110.0, 333.0],
    [120.0, 350.0],
    [130.0, 383.0],
    [150.0, 416.0],
];
const CHOPS: [[f32; 2]; 6] = [
    [60.0, 233.0],
    [80.0, 250.0],
    [90.0, 266.0],
    [100.0, 283.0],
    [120.0, 283.0],
    [130.0, 333.0],
];
/// Less damage than this is mostly rounding.
const ENOUGH: f32 = 5.0;
const FEWEST_HITS: usize = 15;
/// How far the averages may be apart. A single one may be farther if chance
/// explains it: three strikers with the same sword and skills differ by 15% in
/// the log itself.
const CLOSE: f32 = 0.1;
const STANDARD_ERRORS: f32 = 2.0;
/// The same for all of them together, where chance matters less.
const CLOSE_TOGETHER: f32 = 0.03;

pub(super) fn part(bone: i64) -> Part {
    match bone {
        9 => Part::Head,
        1..=6 => Part::Legs,
        _ => Part::Body,
    }
}

#[test]
#[ignore = "needs the game"]
fn damage_is_close_to_the_original() {
    let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
    let game = GameDir::discover(Some(Path::new(&dir))).unwrap();
    let module = module::load(&game, "Native").unwrap();
    let item = |id: &str| {
        let index = module.items.iter().position(|i| i.id == id).unwrap();
        (index as i64, &module.items[index])
    };
    let mut battle = Battle::new(Rules::new(&module), Moves::simple(), 1);
    for (weapon, feed, [strength, power, proficiency]) in STRIKERS {
        let (index, weapon) = item(weapon);
        let weapon = Weapon::new(index, weapon).unwrap();
        let ammunition = feed.map(|feed| {
            let (item, feed) = item(feed);
            gear::Ammunition {
                item,
                harm: rules::Harm::new(feed.stats[9]).unwrap().amount,
                left: 1,
                full: 1,
                pierces: false,
                kind: crate::outfit::ARROWS,
                used_up: false,
                weight: 0.0,
            }
        });
        let gear = Gear {
            weapons: vec![weapon],
            ammunition: vec![ammunition],
            ..Gear::default()
        };
        let talent = Talent {
            strength,
            power_strike: power,
            power_draw: power,
            proficiencies: [proficiency; 7],
            ..Talent::default()
        };
        let mut fighter = Fighter::new(talent, gear, 0, Vec3::ZERO, 0.0);
        (fighter.held, fighter.held_back) = (Some(0), HELD);
        battle.join(fighter, None);
    }

    let mut cases = BTreeMap::<(usize, usize), (Vec<f32>, f32)>::new();
    for line in LOG.lines().filter_map(|l| l.strip_prefix("WHBLOW ")) {
        let hit: Vec<i64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
        let [striker, victim, _, damage, bone, way, distance, speed, _] = hit[..] else {
            panic!("{line}");
        };
        let (striker, victim) = (striker as usize - 1, victim as usize - 1 - STRIKERS.len());
        let part = part(bone);
        let armor = item(ARMORS[victim]).1.stats[part as usize] as f32;
        let missile = STRIKERS[striker].1.is_some();
        let mut ours = 0.0;
        for _ in 0..REPEATS {
            let harm = if missile {
                let (mut harm, strength) = battle.missile_harm(striker).unwrap();
                let left = (-battle.rules.friction * distance as f32 / 100.0).exp();
                harm.amount *= battle.rules.slowed(left * 50.0, 50.0);
                harm.amount += strength;
                harm
            } else {
                let way = match way {
                    0 => Way::Thrust,
                    1 => Way::Right,
                    2 => Way::Left,
                    _ => Way::Over,
                };
                // The game names the next blow if this one is over; maces and
                // picks have no thrust.
                let way = match battle.harm(striker, way) {
                    Some(_) => way,
                    None => Way::Right,
                };
                let short = 100.0 * (1.0 - battle.fighters[striker].weapon().reach);
                let at = distance as f32 + short;
                let landing = rules::Landing {
                    moment: match way {
                        Way::Thrust => rules::along(&THRUSTS, at),
                        Way::Over => rules::along(&CHOPS, at),
                        _ => SWINGS,
                    },
                    closing: speed as f32 / 100.0,
                    ..rules::Landing::FULL
                };
                battle.blow(striker, way, landing, true).unwrap()
            };
            ours += battle.damage(harm, armor, part, missile);
        }
        let case = cases.entry((striker, victim)).or_default();
        case.0.push(damage as f32);
        case.1 += ours / REPEATS as f32;
    }

    let (mut differences, mut far, mut wrong) = (Vec::new(), 0, Vec::new());
    for ((striker, victim), (hits, ours)) in cases {
        let count = hits.len() as f32;
        let (theirs, ours) = (hits.iter().sum::<f32>() / count, ours / count);
        if hits.len() < FEWEST_HITS || theirs < ENOUGH {
            continue;
        }
        let difference = ours / theirs - 1.0;
        differences.push(difference);
        if difference.abs() <= CLOSE {
            continue;
        }
        far += 1;
        let spread = hits.iter().map(|hit| (hit - theirs).powi(2)).sum::<f32>();
        let error = (spread / (count - 1.0) / count).sqrt();
        if (ours - theirs).abs() > STANDARD_ERRORS * error {
            let id = (striker + 1, ARMORS[victim]);
            wrong.push(format!("{id:?}: {theirs:.1} {ours:.1} {difference:+.3}"));
        }
    }
    let compared = differences.len();
    assert!(compared >= 30, "{compared}");
    assert!(
        wrong.is_empty() && far <= 1,
        "{far} of {compared}: {wrong:#?}"
    );
    let together = differences.iter().sum::<f32>() / compared as f32;
    assert!(together.abs() < CLOSE_TOGETHER, "{together}");
}

//! Compares speeds and damage of the engine with the experiments that were made
//! in the original, see `docs/specs/combat.md`.
//!
//! Each line `KIND` of a log names an experiment, and the names say what is
//! special about it, so [`Trial`] reads them. The rest is the same for all: a
//! weapon of 100 for blows and of 60 for shots, strength 10, a proficiency of
//! 100 for blows and of 450 for shots, and victims without armor.
//!
//! `docs/measurements/README.md` tells what the numbers of a line `WHFORM`
//! mean. The values of a [`Record`] begin after the number of the experiment.

use std::collections::{BTreeMap, HashMap};

use super::gear::{Ammunition, Proficiency, Shield, Shot};
use super::measured::part;
use super::rules::{Harm, LIMIT, Landing, RUN};
use super::*;

const TICK: f32 = 1.0 / 60.0;
/// The original counts whole frames of this length.
const FRAME: f32 = 1000.0 / 60.0;
/// The armor of the horses in the logs, that of the saddle horse of Native. They
/// have odd numbers there, and their riders the next ones.
const HORSE_ARMOR: f32 = 8.0;
/// Each measured hit is repeated this often.
const REPEATS: usize = 400;

struct Record {
    /// What `melee_damage_speed_power` was, if the log says so.
    power: f32,
    /// And `couched_lance_damage_multiplier`.
    couched: f32,
    /// And `crush_through_treshold`.
    threshold: f32,
    trial: String,
    kind: i64,
    values: Vec<f32>,
}

fn read(log: &str) -> Vec<Record> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/measurements");
    let text = std::fs::read(format!("{folder}/{log}-1.174.log")).unwrap();
    let text = String::from_utf8_lossy(&text);
    let mut names = HashMap::new();
    let (mut power, mut couched, mut threshold) = (2.0, 0.65, 2.4);
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some((number, name)) = line.strip_prefix("KIND ").and_then(|l| l.split_once(' ')) {
            names.insert(number.to_owned(), name.to_owned());
        } else if let Some(now) = line.strip_prefix("POWER ") {
            (power, couched) = (now.parse().unwrap(), 0.65);
        } else if let Some(now) = line.strip_prefix("THRESHOLD ") {
            threshold = now.parse().unwrap();
        } else if let Some(now) = line.strip_prefix("COUCHED ") {
            couched = now.parse().unwrap();
        } else if let Some(line) = line.strip_prefix("WHFORM ") {
            let words: Vec<&str> = line.split(' ').collect();
            if let Some(trial) = names.get(words[1]) {
                out.push(Record {
                    power,
                    couched,
                    threshold,
                    trial: trial.clone(),
                    kind: words[0].parse().unwrap(),
                    values: words[2..].iter().map(|w| w.parse().unwrap()).collect(),
                });
            }
        }
    }
    assert!(!out.is_empty(), "{log}");
    out
}

/// The values of all records of a kind, by experiment.
fn by_trial(records: &[Record], kind: i64) -> BTreeMap<&str, Vec<&[f32]>> {
    let mut out = BTreeMap::<&str, Vec<&[f32]>>::new();
    for record in records.iter().filter(|r| r.kind == kind) {
        let all = out.entry(&record.trial).or_default();
        all.push(&record.values);
    }
    out
}

fn average(values: impl IntoIterator<Item = f32>) -> f32 {
    let (sum, count) = (values.into_iter()).fold((0.0, 0), |(s, n), v| (s + v, n + 1));
    assert!(count > 0);
    sum / count as f32
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// What the name of an experiment says.
struct Trial<'a>(&'a str);

impl Trial<'_> {
    fn has(&self, words: &str) -> bool {
        self.0.contains(words)
    }

    /// The number after some words.
    fn number(&self, words: &str) -> Option<f32> {
        let (_, rest) = self.0.split_once(words)?;
        let rest = rest.trim_start();
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '-');
        rest[..end.unwrap_or(rest.len())].parse().ok()
    }

    /// The number before some words.
    fn before(&self, words: &str) -> Option<f32> {
        let (rest, _) = self.0.split_once(words)?;
        rest.rsplit(' ').next()?.parse().ok()
    }

    fn shoots(&self) -> bool {
        ["bow", "javelin", "arrows"].iter().any(|w| self.has(w))
    }

    fn mounted(&self) -> bool {
        let riders = ["rides", "couches", "moment, rider"];
        self.has("mounted")
            || self.has("on a horse")
            || riders.iter().any(|w| self.0.starts_with(w))
    }

    fn talent(&self) -> Talent {
        let proficiency = if self.shoots() { 450.0 } else { 100.0 };
        let skill = |name| self.number(name).unwrap_or(0.0);
        Talent {
            strength: self.number("strength").unwrap_or(10.0),
            agility: self.number("agility").unwrap_or(3.0),
            power_strike: skill("power strike"),
            power_draw: skill("power draw"),
            power_throw: skill("power throw"),
            athletics: skill("athletics"),
            horse_archery: skill("horse archery"),
            proficiencies: [self.number("proficiency").unwrap_or(proficiency); 7],
            ..Talent::default()
        }
    }

    fn weapon(&self) -> Weapon {
        // Only one way to hold it, and swings from a horse.
        let ways = match () {
            () if self.has("lance") || self.has("couches") => 0xf00,
            () if self.has("polearm") => 0xf00,
            () if self.has("two-handed") => 0xf0,
            () => 0xf,
        };
        let mut weapon = Weapon::fists().with_capabilities(0x180_0000 | ways);
        weapon.item = 1;
        weapon.reach = 1.0;
        // Not the option for the speed of combat.
        let own = self.0.replace("combat speed", "option");
        weapon.speed = Trial(&own).number("speed").unwrap_or(100.0) / 100.0;
        let harm = Harm {
            amount: self.before(" damage").unwrap_or(100.0),
            kind: DamageKind::Cut,
            penetrates: self.has("piercing"),
        };
        (weapon.thrust, weapon.swing) = (Some(harm), Some(harm));
        weapon.both_hands = self.has("for both hands");
        weapon.proficiency = match () {
            () if self.has("crossbow") => Proficiency::Crossbow,
            () if self.has("bow") || self.has("arrows") => Proficiency::Archery,
            () if self.has("javelin") => Proficiency::Throwing,
            () if ways == 0xf00 => Proficiency::Polearm,
            () if self.has("two-handed") => Proficiency::TwoHanded,
            () => Proficiency::OneHanded,
        };
        weapon.shooting = match weapon.proficiency {
            Proficiency::Archery => Style::Bow,
            Proficiency::Crossbow => Style::Crossbow,
            _ => Style::Javelin,
        };
        if self.shoots() {
            weapon.shot = Some(Shot {
                rating: match () {
                    () if self.has("slow bow") => 40.0,
                    () if self.has("javelin") => 30.0,
                    () => self.number("strong bow").unwrap_or(60.0),
                },
                needs: self.number("that needs").unwrap_or(0.0),
                harm: Harm::new(256 + 60).unwrap(),
                reloads: self.has("crossbow"),
                thrown: self.has("javelin"),
            });
            weapon.both_hands = !self.has("javelin");
        }
        weapon
    }

    fn shield(&self, resistance: f32) -> Shield {
        Shield {
            item: 2,
            hit_points: 2500.0,
            full: 2500.0,
            resistance,
            size: 0.5,
            weight: 0.25,
            asks: false,
        }
    }

    fn fighter(&self) -> Fighter {
        let weapon = self.weapon();
        let arrows = Ammunition {
            item: 3,
            harm: 0.0,
            left: 10_000,
            full: 10_000,
            pierces: self.has("piercing"),
            kind: crate::outfit::ARROWS,
            used_up: false,
            weight: 0.0,
        };
        let gear = Gear {
            ammunition: vec![weapon.shot.map(|_| arrows)],
            weapons: vec![weapon],
            shield: self.has(", shield").then(|| self.shield(0.0)),
            ..Gear::default()
        };
        let mut fighter = Fighter::new(self.talent(), gear, 0, Vec3::ZERO, 0.0);
        fighter.mind = None;
        fighter
    }

    /// A battle with the one of whom the experiment is.
    fn battle(&self) -> Battle {
        let mut moves = Moves::simple();
        // As in `actions.txt`.
        for (style, way, mounted, seconds) in [
            (Style::One, Way::Thrust, false, 0.62),
            (Style::One, Way::Left, false, 0.61),
            (Style::One, Way::Right, true, 0.7),
            (Style::Staff, Way::Right, true, 0.7),
        ] {
            moves.last(style, way, mounted, seconds);
        }
        let mut battle = Battle::new(Rules::default(), moves, 1);
        battle.rain = self.has("rain") && !self.has("no rain");
        battle.join(self.fighter(), self.mounted().then(steed));
        if self.has("the player") {
            battle.favors.who = Some(0);
        }
        if let Some(setting) = self.number("combat speed") {
            battle.favors.combat_speed = setting as i64;
        }
        battle
    }

    fn way(&self) -> Way {
        for (words, way) in [
            ("from above", Way::Over),
            ("thrust", Way::Thrust),
            ("lance", Way::Thrust),
            ("slash", Way::Right),
            ("from the right", Way::Right),
            ("from the left", Way::Left),
        ] {
            if self.has(words) {
                return way;
            }
        }
        // Where nothing else is said, blows came from above.
        let way = self.number("way").map_or(3, |way| way as i64);
        if self.mounted() {
            Way::Right
        } else {
            Way::from_number(way).unwrap()
        }
    }
}

fn steed() -> Steed {
    Steed {
        item: 5,
        armor: 10.0,
        hit_points: 1e6,
        top: 10.0,
        turning: 1.7,
        charge: 0.0,
        difficulty: 0.0,
    }
}

#[test]
fn names_of_experiments_can_be_read() {
    let trial = Trial("bow that needs 3, power draw 10, rain");
    let shot = trial.weapon().shot.unwrap();
    assert_eq!((shot.needs, trial.talent().power_draw), (3.0, 10.0));
    let trial = Trial("in the air: polearm of speed 60, shield");
    assert_eq!(trial.weapon().speed, 0.6);
    assert!(trial.fighter().grip().is_some_and(|g| g.polearm));
    let trial = Trial("runs: 60 kg, athletics 10, agility 30");
    assert_eq!(trial.before(" kg"), Some(60.0));
    assert_eq!(trial.talent().agility, 30.0);
}

/// Lets the engine strike, and counts the ticks.
#[test]
fn strikes_take_as_long_as_in_the_original() {
    let mut compared = 0;
    for log in ["formulas", "player", "riders"] {
        let records = read(log);
        for (name, rows) in by_trial(&records, 2) {
            let trial = Trial(name);
            // This setting was not measured for the player.
            let unknown = name == "combat speed 1, the player";
            // Others in this log hit somebody, which ends a strike.
            let hits = log == "riders" && !trial.has("in the air");
            if trial.shoots() || unknown || hits {
                continue;
            }
            let theirs = |phase: f32| {
                let times = rows.iter().filter(|r| r[0] == phase).map(|r| r[2]);
                median(times.collect())
            };
            // The player thrust if the name does not say anything else.
            let way = match (name.contains("way"), trial.has("the player")) {
                (false, true) => Way::Thrust,
                _ => trial.way(),
            };
            let mut battle = trial.battle();
            battle.fighters[0].wish.attack = Some(way);
            battle.tick(TICK, &Plain);
            battle.fighters[0].wish.attack = None;
            let mut ours = [0.0; 2];
            loop {
                match battle.fighters[0].act {
                    Act::Ready(_) => ours[0] += TICK * 1000.0,
                    Act::Release { .. } => ours[1] += TICK * 1000.0,
                    _ => break,
                }
                battle.tick(TICK, &Plain);
            }
            for (ours, theirs) in ours.into_iter().zip([1.0, 2.0].map(theirs)) {
                let off = (ours - theirs).abs();
                assert!(off < FRAME + 1.5, "{name}: {theirs} {ours}");
                compared += 1;
            }
        }
    }
    assert!(compared > 80, "{compared}");
}

#[test]
fn bows_are_drawn_as_fast_as_in_the_original() {
    let mut compared = 0;
    for log in ["formulas", "riders"] {
        let records = read(log);
        for (name, rows) in by_trial(&records, 2) {
            let trial = Trial(name);
            if !trial.shoots() {
                continue;
            }
            let battle = trial.battle();
            let phases = match () {
                () if trial.has("crossbow") => {
                    let raised = Moves::raised_crossbow();
                    vec![(1.0, raised), (5.0, battle.moves.reload(trial.mounted()))]
                }
                () if trial.has("javelin") => vec![(1.0, 0.6), (2.0, THROW)],
                () => vec![(1.0, 1.5)],
            };
            for (phase, seconds) in phases {
                let times = rows.iter().filter(|r| r[0] == phase).map(|r| r[2]);
                let times: Vec<f32> = times.collect();
                // In the other log some wait before they shoot, but not most.
                if times.len() < 5 || phase == 1.0 && log == "riders" {
                    continue;
                }
                let theirs = median(times);
                let ours = seconds * 1000.0 / battle.quickness(0);
                let off = (ours - theirs).abs();
                assert!(off < FRAME, "{log}, {name}, {phase}: {theirs} {ours}");
                compared += 1;
            }
        }
    }
    assert!(compared > 40, "{compared}");
}

/// Lets the engine shoot at somebody. Returns the average damage of hits at
/// the body, and how many missiles did any.
fn shoot(trial: &Trial, meters: f32, rules: Rules, change: impl Fn(&mut Fighter)) -> (f32, usize) {
    const SHOTS: usize = 150;
    let mut battle = trial.battle();
    battle.rules = rules;
    let mut victim = Trial("nothing").fighter();
    (victim.team, victim.feet) = (1, Vec3::NEG_Z * meters);
    victim.health = 1e6;
    change(&mut victim);
    let victim = battle.join(victim, None);
    let speed = battle.missile_speed(0).unwrap();
    let way = battle.fighters[victim].chest() - battle.fighters[0].muzzle();
    let friction = battle.rules.friction;
    let pitch = shots::elevation(way.with_y(0.0).length(), way.y, speed, friction);
    let (mut sum, mut hits) = (0.0, 0);
    let before = battle.fighters[victim].clone();
    for _ in 0..SHOTS {
        let archer = &mut battle.fighters[0];
        (archer.pitch, archer.loaded) = (pitch, true);
        battle.survey();
        battle.shoot(0, 1.0);
        while !battle.missiles.is_empty() {
            battle.fly(TICK, &Plain);
        }
        battle.fighters[victim] = before.clone();
        for event in battle.events.drain(..) {
            if let Event::Hit { part, damage, .. } = event
                && part == Part::Body
            {
                (sum, hits) = (sum + damage, hits + 1);
            }
        }
    }
    (sum / hits.max(1) as f32, hits)
}

/// Hits at the body, where every shot does the same.
fn body(rows: &[&[f32]]) -> Vec<f32> {
    let hits = rows.iter().filter(|r| part(r[0] as i64) == Part::Body);
    hits.map(|r| r[2]).collect()
}

#[test]
fn shots_hurt_as_much_as_in_the_original() {
    let mut compared = 0;
    let mut errors = Vec::new();
    for log in ["formulas", "formulas-changed", "player", "riders"] {
        let records = read(log);
        for (name, rows) in by_trial(&records, 1) {
            let trial = Trial(name);
            let other = ["shield", "width", "strong"].iter().any(|w| trial.has(w));
            let hits = body(&rows);
            if !trial.shoots() || other || hits.len() < 5 {
                continue;
            }
            let mut rules = Rules::default();
            if log == "formulas-changed" {
                rules.missile_power = 1.0;
            }
            let theirs = average(hits);
            let (ours, _) = shoot(&trial, rows[0][7] / 100.0, rules, |_| {});
            let error = ours / theirs - 1.0;
            // Javelins from horses did a little more than the law says.
            assert!(error.abs() < 0.045, "{log}, {name}: {theirs} {ours}");
            errors.push(error.abs());
            compared += 1;
        }
    }
    assert!(compared > 90, "{compared}");
    assert!(average(errors.iter().copied()) < 0.012, "{errors:?}");
}

#[test]
fn missiles_are_as_fast_as_in_the_original() {
    let mut compared = 0;
    for log in [
        "formulas",
        "formulas-changed",
        "formulas-more",
        "player",
        "riders",
    ] {
        let records = read(log);
        for (name, rows) in by_trial(&records, 4) {
            let trial = Trial(name);
            // Those from scripts have no shooter. How the times of javelins are
            // counted is not known, so they come from the specification.
            let known = trial.shoots() && !trial.has("javelin") && !trial.has("raised");
            let arrived = rows.iter().filter(|r| r[0] == 1.0);
            if !known || arrived.clone().next().is_none() {
                continue;
            }
            // An arrow is 0.8 m on its way when the clock begins: only so do
            // those of 8, 15 and 60 m agree.
            let ahead = if trial.has("crossbow") { 0.0 } else { 0.8 };
            let friction = Rules::default().friction;
            let theirs = average(arrived.map(|r| {
                let way = r[2] / 100.0 + ahead;
                ((friction * way).exp() - 1.0) / friction / (r[1] / 1000.0)
            }));
            let ours = trial.battle().missile_speed(0).unwrap();
            let error = ours / theirs - 1.0;
            assert!(error.abs() < 0.015, "{log}, {name}: {theirs} {ours}");
            compared += 1;
        }
    }
    assert!(compared > 90, "{compared}");
    for (name, theirs) in [
        ("javelin, power throw 0", 36.2),
        ("javelin, power throw 5", 44.4),
        ("javelin, power throw 10", 51.2),
    ] {
        let ours = Trial(name).battle().missile_speed(0).unwrap();
        assert!((ours / theirs - 1.0).abs() < 0.015, "{name}: {ours}");
    }
}

/// Horses have a skeleton of their own.
fn horse_part(bone: i64) -> Part {
    match bone {
        7 => Part::Head,
        _ => Part::Body,
    }
}

/// Blows of the log with the damage that ours would do: the experiment, theirs
/// and ours.
fn blows(records: &[Record]) -> Vec<(&Record, f32, f32)> {
    let mut seen = std::collections::HashSet::new();
    let mut last = HashMap::<&str, (f32, f32)>::new();
    let mut battles = HashMap::<&str, Battle>::new();
    let mut out = Vec::new();
    for record in records.iter().filter(|r| r.kind == 1) {
        let (trial, r) = (Trial(&record.trial), &record.values);
        let [bone, item, damage, struck, ordered] = r[..5] else {
            panic!("{r:?}");
        };
        let victim = r.get(8).copied().unwrap_or(0.0);
        // The clock of the first strike of everyone runs differently, and a few
        // clocks were not set back. Later, whoever is hit strikes back with
        // bare hands.
        let is_first = item >= 0.0 && seen.insert((record.power.to_bits(), &record.trial));
        if trial.shoots() || item < 0.0 || is_first || struck > 1000.0 {
            continue;
        }
        let battle = (battles.entry(&record.trial)).or_insert_with(|| trial.battle());
        battle.rules.melee_power = record.power.clamp(1.0, 2.0);
        let (pace, way) = (battle.quickness(0), trial.way());
        // The clock of the player is a frame late: without that, the quickest
        // of their blows with a power strike of 10 and with a polearm would be
        // stronger than those of soldiers in the same moment.
        let late = if trial.has("the player") { FRAME } else { 0.0 };
        let moment = (struck + late) * pace;
        // Hardly anything is known about later blows from above.
        if way == Way::Over && moment > 370.0 {
            continue;
        }
        battle.fighters[0].held_back = (ordered / 1000.0 - 0.35 / pace).max(0.0);
        // The degrees are counted to the right.
        let aside = -trial.number("victim at").unwrap_or(0.0);
        let landing = Landing {
            moment,
            aside,
            closing: 0.0,
            mounted: trial.mounted(),
        };
        // A blow that goes on hits somebody else a few frames later. From a
        // horse, which has an odd number, it may go to its rider in the same.
        let before = last.insert(&record.trial, (struck, victim));
        let goes_on = |(when, whom): (f32, f32)| {
            let later = struck - when;
            whom != victim && later > 0.0 && later < 6.5 * FRAME
        };
        let from_horse = |(when, whom): (f32, f32)| {
            let later = struck - when;
            trial.mounted()
                && whom % 2.0 == 1.0
                && victim == whom + 1.0
                && (0.0..6.5 * FRAME).contains(&later)
        };
        let goes_on = way.is_sideways() && before.is_some_and(goes_on);
        let first = !(goes_on || before.is_some_and(from_horse));
        let harm = battle.blow(0, way, landing, first).unwrap();
        let place = part(bone as i64);
        let is_horse = trial.mounted() && victim % 2.0 == 1.0;
        let (place, armor) = match is_horse {
            true => (horse_part(bone as i64), HORSE_ARMOR),
            false => (place, 0.0),
        };
        let ours = average((0..REPEATS).map(|_| battle.damage(harm, armor, place, false)));
        out.push((record, damage, ours));
    }
    out
}

#[test]
fn blows_hurt_as_much_as_in_the_original() {
    let mut compared = 0;
    for log in ["formulas", "player", "riders"] {
        let records = read(log);
        let mut trials = BTreeMap::<&str, Vec<(f32, f32)>>::new();
        for (record, theirs, ours) in blows(&records) {
            let name = &record.trial;
            // Those have something else in their way.
            let others = [
                "armor",
                "back",
                "limit",
                "wears out",
                "raise",
                "at a shield",
            ];
            if others.iter().any(|w| name.contains(w)) {
                continue;
            }
            let hits = trials.entry(name.as_str()).or_default();
            hits.push((theirs, ours));
        }
        let ratio = |hits: &[(f32, f32)]| {
            average(hits.iter().map(|h| h.0)) / average(hits.iter().map(|h| h.1))
        };
        for (name, hits) in trials {
            let mounted = Trial(name).mounted();
            if hits.len() < 5 {
                continue;
            }
            let theirs = ratio(&hits);
            // Long weapons were weaker on a horse than the law says.
            let most = if mounted { 0.08 } else { 0.05 };
            let count = hits.len();
            assert!((theirs - 1.0).abs() < most, "{name}: {theirs}, {count}");
            compared += 1;
        }
    }
    assert!(compared > 130, "{compared}");
}

/// Five modules that differ in the power of the speed.
#[test]
fn the_moment_of_a_strike_counts_as_in_the_original() {
    let records = read("speed");
    let mut moments = BTreeMap::<(String, i64, i64), Vec<(f32, f32)>>::new();
    for (record, theirs, ours) in blows(&records) {
        let way = Trial(&record.trial).way().number();
        let frame = (record.values[3] / FRAME).round() as i64;
        let moment = (format!("{}", record.power), way, frame);
        moments.entry(moment).or_default().push((theirs, ours));
    }
    let mut errors = Vec::new();
    for ((power, way, frame), hits) in moments {
        if hits.len() < 6 {
            continue;
        }
        let theirs = average(hits.iter().map(|h| h.0));
        let ours = average(hits.iter().map(|h| h.1));
        let error = ours / theirs - 1.0;
        let case = format!("power {power}, way {way}, frame {frame}");
        assert!((ours - theirs).abs() < 6.0, "{case}: {theirs} {ours}");
        errors.push(error.abs());
    }
    assert!(errors.len() > 100, "{}", errors.len());
    let error = average(errors);
    assert!(error < 0.03, "{error}");
}

/// Runs over a plain until nobody gets faster.
#[test]
fn people_run_as_fast_as_in_the_original() {
    let mut compared = 0;
    for (log, runs_faster) in [
        ("formulas", false),
        ("formulas-changed", true),
        ("player", false),
    ] {
        let records = read(log);
        for (name, rows) in by_trial(&records, 5) {
            let trial = Trial(name);
            let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
            battle.rules.runs_faster = runs_faster;
            let mut fighter = trial.fighter();
            let gear = &mut fighter.gear;
            let club = trial.number("club of");
            gear.weight = club.or(trial.before(" kg")).unwrap_or(0.0);
            gear.weapons[0].weight = club.unwrap_or(0.0);
            gear.weapons[0].reach = trial.before(" m").unwrap_or(1.0);
            fighter.held = trial.has("in the hand").then_some(0);
            fighter.wish.velocity = Vec3::NEG_Z * RUN;
            battle.join(fighter, None);
            let mut now = |seconds: f32| {
                for _ in 0..(seconds / TICK).round() as usize {
                    battle.drift(TICK);
                }
                battle.fighters[0].velocity.length()
            };
            let (begins, best) = (now(0.2) / 0.2, now(4.0));
            let theirs = rows.iter().map(|r| r[1]).fold(0.0, f32::max) / 1000.0;
            let off = (best - theirs).abs();
            assert!(off < 0.0015, "{log}, {name}: {theirs} {best}");
            compared += 1;

            // The player was not watched so closely.
            let starts = |r: &&&[f32]| r[1] > 0.0 && r[1] < theirs * 700.0 && r[0] < 1000.0;
            let start: Vec<&&[f32]> = rows.iter().filter(starts).collect();
            let step = |w: &[&&[f32]]| {
                let (time, gain) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                (time > 0.0 && time < 300.0 && gain > 0.0).then_some(gain / time)
            };
            let steps: Vec<f32> = start.windows(2).filter_map(step).collect();
            if log != "player" && !steps.is_empty() {
                let theirs = average(steps);
                let error = begins / theirs - 1.0;
                assert!(error.abs() < 0.03, "{log}, {name}: {theirs} {begins}");
                compared += 1;
            }
        }
    }
    assert!(compared > 45, "{compared}");
}

#[test]
fn shields_wear_out_as_in_the_original() {
    let mut broken = 0;
    for log in ["formulas", "player"] {
        let records = read(log);
        for (name, rows) in by_trial(&records, 13) {
            let trial = Trial(name);
            if !trial.has("wears out") {
                continue;
            }
            let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
            let mut fighter = trial.fighter();
            fighter.talent.shield = trial.number("skill").unwrap();
            fighter.gear.shield = Some(trial.shield(trial.number("resistance").unwrap()));
            battle.join(fighter, None);
            // The log ends with the blow that broke it.
            for (blow, row) in rows.iter().enumerate() {
                assert!(battle.fighters[0].gear.shield.is_some(), "{name}: {blow}");
                battle.batter(0, row[0], 0, None);
            }
            let is_gone = battle.fighters[0].gear.shield.is_none();
            assert!(is_gone, "{name}: {}", rows.len());
            broken += 1;
        }
    }
    assert_eq!(broken, 7);
}

#[test]
fn arrows_go_through_the_same_shields() {
    let records = read("formulas");
    for (name, rows) in by_trial(&records, 1) {
        let trial = Trial(name);
        let Some(resistance) = trial.number("raised shield of") else {
            continue;
        };
        let hits = body(&rows);
        let (ours, through) = shoot(&trial, 14.96, Rules::default(), |victim| {
            let shield = Shield {
                hit_points: 1e9,
                ..trial.shield(resistance)
            };
            victim.gear.shield = Some(shield);
            victim.act = Act::Guard(Way::Over);
            victim.yaw = std::f32::consts::PI;
        });
        // Of 56 arrows one passed a shield without going through it.
        assert_eq!(hits.len() > 5, through > 0, "{name}: {through}");
        if through > 0 {
            let theirs = average(hits);
            let near = (ours / theirs - 1.0).abs() < 0.08;
            assert!(near, "{name}: {theirs} {ours}");
        }
    }
}

#[test]
fn a_shield_on_the_back_protects_from_arrows() {
    let mut all = BTreeMap::<bool, Vec<f32>>::new();
    // Only the first arrow: then they took the shield into the hand.
    let records = read("formulas");
    let mut seen = std::collections::HashSet::new();
    for record in records.iter().filter(|r| r.kind == 1) {
        let trial = Trial(&record.trial);
        let r = &record.values;
        let victim = (trial.has("rain"), r[8] as i64);
        if trial.has("bow, at the back with a shield") && seen.insert(victim) {
            all.entry(trial.has("rain")).or_default().push(r[2]);
        }
    }
    for (rain, theirs) in all {
        assert_eq!(theirs.len(), 8);
        let name = if rain { "bow, rain" } else { "bow" };
        let (ours, _) = shoot(&Trial(name), 14.96, Rules::default(), |victim| {
            victim.gear = Trial("bow").fighter().gear;
            victim.gear.shield = Some(Trial("").shield(40.0));
        });
        let theirs = average(theirs);
        let error = ours / theirs - 1.0;
        assert!(error.abs() < 0.1, "{name}: {theirs} {ours}");
    }
}

#[test]
fn armor_leaves_as_much_as_in_the_original() {
    /// Item, asked damage, victim, damage. The protection of the coats is that
    /// of `item_kinds1.txt`.
    const LOG: &str = include_str!("../../../../docs/measurements/blows-1.174.log");
    const COATS: [f32; 4] = [5.0, 23.0, 40.0, 55.0];
    let mut cases = BTreeMap::<(i64, i64), Vec<f32>>::new();
    for line in LOG.lines().filter_map(|l| l.strip_prefix("WHARMOR ")) {
        let hit: Vec<i64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
        if hit[1] > 0 {
            let case = cases.entry((hit[1], hit[2])).or_default();
            case.push(hit[3] as f32);
        }
    }
    assert_eq!(cases.len(), 12);
    let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
    for ((asked, victim), theirs) in cases {
        let harm = Harm {
            amount: asked as f32,
            kind: DamageKind::Cut,
            penetrates: false,
        };
        let armor = COATS[victim as usize];
        let ours: Vec<f32> = (0..20_000)
            .map(|_| battle.damage(harm, armor, Part::Body, false))
            .collect();
        let case = format!("{asked} against {armor}");
        let means = [&theirs, &ours].map(|all| average(all.iter().copied()));
        assert!((means[0] - means[1]).abs() < 0.7, "{case}: {means:?}");
        let most = |all: &[f32]| all.iter().copied().fold(0.0, f32::max);
        assert!(most(&theirs) <= most(&ours) + 1.0, "{case}");
    }
}

#[test]
fn nothing_does_more_than_the_limit() {
    let trial = Trial("power strike 10, proficiency 450");
    let mut battle = trial.battle();
    battle.fighters[0].gear.weapons[0].swing = Harm::new(255);
    battle.fighters[0].held_back = 0.5;
    let harm = battle.blow(0, Way::Over, Landing::FULL, true).unwrap();
    assert_eq!(harm.amount, LIMIT);
    let hit = battle.damage(harm, 0.0, Part::Head, false);
    assert_eq!(hit, LIMIT);
}

/// The harm that does a damage behind armor with the average luck.
fn before_armor(rules: &Rules, harm: Harm, armor: f32, damage: f32) -> f32 {
    let (mut low, mut high) = (0.0, 1000.0);
    for _ in 0..30 {
        let amount = (low + high) / 2.0;
        let harm = Harm { amount, ..harm };
        match rules.through_armor(harm, armor, [0.5; 3]) < damage {
            true => low = amount,
            false => high = amount,
        }
    }
    low
}

/// Lets someone strike at somebody who stands as in a line of the log, and
/// both move as fast. Returns the experiment, and the speed of the blow with
/// all that moving adds, as the log and as the engine have it.
fn meetings(records: &[Record]) -> Vec<(&Record, f32, f32)> {
    let mut out = Vec::new();
    let records: Vec<&Record> = records.iter().filter(|r| r.kind == 17).collect();
    for &record in &records {
        let (trial, r) = (Trial(&record.trial), &record.values);
        let [
            bone,
            damage,
            struck,
            ordered,
            own,
            other,
            turned,
            right,
            ahead,
            item,
        ] = r[..]
        else {
            panic!("{r:?}");
        };
        // Bare hands strike back.
        if item < 0.0 || trial.has("couches") {
            continue;
        }
        // From 100 on they are bones of horses. If a blow meets horse and
        // rider, the rider gets half: in the same frame, even if his line comes
        // first, or up to 50 ms later. Both were held for the same time.
        let is_horse = bone >= 100.0;
        let with_horse = records.iter().any(|other| {
            other.trial == record.trial
                && other.power == record.power
                && other.values[0] >= 100.0
                && other.values[3] == ordered
                && (-2.0..=51.0).contains(&(struck - other.values[2]))
        });
        let first = is_horse || !with_horse;
        let mut battle = trial.battle();
        battle.rules.melee_power = record.power.clamp(1.0, 2.0);
        let comes = trial.has("a rider comes");
        let mut victim = Trial("nothing").fighter();
        victim.feet = Vec3::new(right, 0.0, -ahead) / 100.0;
        victim.yaw = -turned.to_radians();
        let victim = battle.join(victim, comes.then(steed));
        for (index, speed) in [(0, own), (victim, other)] {
            let velocity = battle.fighters[index].forward() * speed / 100.0;
            battle.fighters[index].velocity = velocity;
            if let Some(horse) = battle.fighters[index].partner {
                battle.fighters[horse].velocity = velocity;
            }
        }
        let pace = battle.quickness(0);
        battle.fighters[0].held_back = (ordered / 1000.0 - 0.35 / pace).max(0.0);
        let landing = battle.landing(0, victim, struck * pace);
        let (place, armor) = match is_horse {
            true => (horse_part(bone as i64 - 100), HORSE_ARMOR),
            false => (part(bone as i64), 0.0),
        };
        // The speed that explains a damage, without the part of the strength
        // and with the average luck.
        let share = if first {
            1.0
        } else {
            battle.rules.tuning.second
        };
        let harm = battle.harm(0, trial.way()).unwrap();
        let plain = (harm.amount - 2.0) * share;
        let held = battle.rules.held(battle.fighters[0].held_back);
        let speed =
            |harm: f32| ((harm - 2.0).max(0.0) / plain / held).powf(1.0 / battle.rules.melee_power);
        let left = damage / battle.rules.part(place, false);
        let theirs = before_armor(&battle.rules, harm, armor, left);
        let ours = battle.blow(0, trial.way(), landing, first).unwrap().amount;
        out.push((record, speed(theirs), speed(ours)));
    }
    out
}

#[test]
fn moving_counts_as_in_the_original() {
    let records = read("riders");
    let mut groups = BTreeMap::<String, Vec<(f32, f32)>>::new();
    for (record, theirs, ours) in meetings(&records) {
        let (trial, r) = (Trial(&record.trial), &record.values);
        let comes = trial.has("a rider comes");
        // Late thrusts at riders fell short of the law, at a gallop by 0.1 to
        // 0.3 from 450 ms on, and two at 533 ms did nothing. They are too few
        // to give a law of their own.
        if comes && trial.way() == Way::Thrust && r[2] > 440.0 {
            continue;
        }
        let speed = r[4].max(r[5]) / 100.0;
        let name = record.trial.split(", lead").next().unwrap();
        let group = format!("power {}, {name}, {speed:.0} m/s", record.power);
        groups.entry(group).or_default().push((theirs, ours));
    }
    let mut compared = 0;
    for (group, hits) in groups {
        if hits.len() < 5 {
            continue;
        }
        let mean = |which: fn(&(f32, f32)) -> f32| average(hits.iter().map(which));
        let (theirs, ours) = (mean(|h| h.0), mean(|h| h.1));
        let count = hits.len();
        // Runners hit at the edge of a swing, where a degree counts for much.
        let most = if group.contains("runs") { 0.19 } else { 0.13 };
        let off = (theirs - ours).abs();
        assert!(off < most, "{group}, {count}: {theirs} {ours}");
        compared += 1;
    }
    assert!(compared > 25, "{compared}");
}

#[test]
fn couched_lances_hurt_as_much_as_in_the_original() {
    let records = read("riders");
    let mut groups = BTreeMap::<String, Vec<f32>>::new();
    for record in records.iter().filter(|r| r.kind == 17) {
        let (trial, r) = (Trial(&record.trial), &record.values);
        let (bone, damage, own, ahead, item) = (r[0], r[1], r[4] / 100.0, r[8], r[9]);
        if !trial.has("couches") || item < 0.0 || bone >= 100.0 {
            continue;
        }
        // Slower ones, and those beside the horse, were not under the arm: they
        // did a tenth of the others.
        if own < 6.4 || ahead < 100.0 {
            assert!(own < 6.4 && damage < 30.0 || ahead < 100.0, "{r:?}");
            continue;
        }
        let mut battle = trial.battle();
        battle.rules.melee_power = record.power.clamp(1.0, 2.0);
        battle.rules.couched = record.couched;
        let harm = battle.couched_harm(0, own).unwrap();
        let place = part(bone as i64);
        let ours = average((0..REPEATS).map(|_| battle.damage(harm, 0.0, place, false)));
        let name = record.trial.split(", lead").next().unwrap();
        let group = format!("{}, {name}", record.couched);
        groups.entry(group).or_default().push(ours / damage);
    }
    let all: Vec<f32> = groups.values().flatten().copied().collect();
    assert!(all.len() > 100, "{}", all.len());
    let middle = median(all);
    assert!((middle - 1.0).abs() < 0.03, "{middle}");
    for (group, hits) in groups {
        let (count, ratio) = (hits.len(), median(hits));
        let most = if count < 5 { 0.15 } else { 0.1 };
        assert!((ratio - 1.0).abs() < most, "{group}, {count}: {ratio}");
    }
}

#[test]
fn fists_hurt_as_much_as_in_the_original() {
    let records = read("riders");
    let mut ways = BTreeMap::<i64, Vec<f32>>::new();
    for record in records.iter().filter(|r| r.kind == 1) {
        let trial = Trial(&record.trial);
        if trial.has("fists") && part(record.values[0] as i64) == Part::Body {
            let hits = ways.entry(trial.way().number()).or_default();
            hits.push(record.values[2]);
        }
    }
    assert_eq!(ways.len(), 3);
    let mut battle = Trial("nothing").battle();
    battle.fighters[0].held = None;
    for (way, theirs) in ways {
        let way = Way::from_number(way).unwrap();
        let harm = battle.blow(0, way, Landing::FULL, true).unwrap();
        let ours = average((0..REPEATS).map(|_| battle.damage(harm, 0.0, Part::Body, false)));
        let theirs = average(theirs);
        assert!((ours - theirs).abs() < 0.3, "{way:?}: {theirs} {ours}");
    }
}

#[test]
fn extra_penetration_helps_as_in_the_original() {
    for (log, factor) in [("formulas", 1.0), ("formulas-changed", 0.5)] {
        let records = read(log);
        for name in ["armor 50", "armor 50, piercing"] {
            let trial = Trial(name);
            let hits = records.iter().filter(|r| r.kind == 1 && r.trial == name);
            let at_body = hits.filter(|r| part(r.values[0] as i64) == Part::Body);
            // In the middle of the strike.
            let theirs = average(
                (at_body.filter(|r| r.values[1] >= 0.0 && (300.0..=355.0).contains(&r.values[3])))
                    .map(|r| r.values[2]),
            );
            let mut battle = trial.battle();
            battle.rules.penetrating = [factor; 2];
            battle.fighters[0].held_back = 0.35;
            let harm = battle.blow(0, trial.way(), Landing::FULL, true).unwrap();
            let ours = average((0..4000).map(|_| battle.damage(harm, 50.0, Part::Body, false)));
            let error = ours / theirs - 1.0;
            assert!(error.abs() < 0.06, "{log}, {name}: {theirs} {ours}");
        }
    }
}

/// People whom a script sends somewhere, and who stop there.
#[test]
fn people_start_and_stop_as_in_the_original() {
    let records = read("riders");
    let mut compared = 0;
    for (name, rows) in by_trial(&records, 5) {
        let trial = Trial(name);
        let mut battle = trial.battle();
        let runner = &mut battle.fighters[0];
        runner.errand = Some((Vec3::NEG_Z * 100.0, true));
        runner.held = None;
        runner.wish.velocity = Vec3::NEG_Z * RUN;
        let mut now = |seconds: f32, stops: bool| {
            if stops {
                battle.fighters[0].wish.velocity = Vec3::ZERO;
            }
            for _ in 0..(seconds / TICK).round() as usize {
                battle.tick(TICK, &Plain);
                battle.drift(TICK);
            }
            battle.fighters[0].velocity.length()
        };
        // The two modules did the same, so the first run is enough.
        let once = rows.iter().skip(1).position(|r| r[0] == 0.0).unwrap() + 1;
        let rows = &rows[..once];
        let at = |ms: f32| rows.iter().find(|r| r[0] >= ms).unwrap()[1] / 1000.0;
        let first = now(1.0, false);
        assert!((first - at(1000.0)).abs() < 0.01, "{name}: {first}");
        let best = now(4.0, false);
        let theirs = rows.iter().map(|r| r[1]).fold(0.0, f32::max) / 1000.0;
        assert!((best - theirs).abs() < 0.01, "{name}: {best} {theirs}");
        // The last step before they stood.
        let last = rows.iter().rposition(|r| r[1] > 0.0).unwrap();
        let steps: Vec<&&[f32]> = rows[last - 10..=last].iter().collect();
        let theirs = (steps[0][1] - steps[10][1]) / (steps[10][0] - steps[0][0]);
        let ours = (best - now(0.1, true)) / 0.1;
        assert!(
            (ours / theirs - 1.0).abs() < 0.03,
            "{name}: {ours} {theirs}"
        );
        compared += 1;
    }
    assert_eq!(compared, 3);
}

/// Blows from above at a shield or a sword, with weapons whose damage goes up
/// step by step: which of them crush through.
#[test]
fn blows_crush_through_blocks_as_in_the_original() {
    let records = read("looks");
    // By run, experiment and damage: blows through, blows at all, and how many
    // the engine lets through.
    let mut steps = BTreeMap::<(u32, &str, u32), (f32, f32, f32)>::new();
    for record in records.iter().filter(|r| r.kind == 1 || r.kind == 13) {
        let Some((name, damage)) =
            (record.trial.strip_prefix("hammer: ladder ")).and_then(|rest| rest.split_once("; "))
        else {
            continue;
        };
        // The engine leaves the speed rating out of damage.
        if name.starts_with("speed") {
            continue;
        }
        let trial = Trial(name);
        let weight = |words: &str| {
            let (rest, _) = words.split_once(" kg")?;
            rest.rsplit(' ').next()?.parse::<f32>().ok()
        };
        let shield = !trial.has("sword");
        // "a sword blocks, 2 kg" and "one hand, blunt, 2 kg" name the weight of
        // the weapon that strikes, "shield of 3 kg" that of what blocks.
        let (block, own) = match (trial.number("shield of"), trial.number("sword of")) {
            (Some(block), _) | (_, Some(block)) => (block, None),
            _ => (if shield { 0.25 } else { 1.5 }, weight(name)),
        };
        let mut weapon =
            Weapon::fists().with_capabilities(if trial.has("one hand") { 0xf } else { 0xf0 });
        weapon.item = 1;
        weapon.reach = 1.0;
        weapon.speed = 1.0;
        weapon.weight = own.unwrap_or(6.0);
        weapon.crushes = true;
        weapon.proficiency = match () {
            () if trial.has("one hand") => Proficiency::OneHanded,
            () if trial.has("polearm") => Proficiency::Polearm,
            () => Proficiency::TwoHanded,
        };
        let kind = match () {
            () if trial.has("blunt") => DamageKind::Blunt,
            () if trial.has("pierces") => DamageKind::Pierce,
            () => DamageKind::Cut,
        };
        let harm = Harm {
            amount: damage.parse().unwrap(),
            kind,
            penetrates: false,
        };
        (weapon.thrust, weapon.swing) = (Some(harm), Some(harm));

        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        battle.rules.crush = record.threshold;
        let limit = battle.crush_limit(&weapon, kind, block);
        let mut fighter = Trial(name).fighter();
        fighter.gear.weapons = vec![weapon];
        battle.join(fighter, None);
        let victim = battle.join(Trial("nothing").fighter(), None);
        battle.fighters[victim].feet = Vec3::NEG_Z;
        let pace = battle.quickness(0);
        // Milliseconds since the order to strike, and for how long the weapon
        // was held back, at the same places of both records.
        let (since, held) = (record.values[3], record.values[4]);
        battle.fighters[0].held_back = (held / 1000.0 - 0.35 / pace).max(0.0);
        let landing = battle.landing(0, victim, since * pace);
        let told = battle.blow(0, Way::Over, landing, true).unwrap().amount;
        let key = (record.threshold.to_bits(), name, damage.parse().unwrap());
        let step = steps.entry(key).or_default();
        step.0 += f32::from(u8::from(record.kind == 1));
        step.1 += 1.0;
        if told > limit {
            step.2 += if shield { 0.84 } else { 1.0 };
        }
    }
    let mut wrong = Vec::new();
    for (&(threshold, name, damage), &(through, all, ours)) in &steps {
        let (theirs, ours) = (through / all, ours / all);
        if (theirs - ours).abs() > 0.3 {
            let threshold = f32::from_bits(threshold);
            wrong.push(format!(
                "{threshold} {name} at {damage}: {theirs:.2}, ours {ours:.2}"
            ));
        }
    }
    assert!(steps.len() > 500, "{}", steps.len());
    // The law is a fit within 3%: six steps next to a limit differ.
    assert!(wrong.len() <= 6, "of {}: {wrong:#?}", steps.len());
}

/// Where the arrows of riders went in the original, by the direction of who
/// they shot at, and where those of the engine go. Positive is left.
#[test]
fn riders_shoot_as_far_aside_as_in_the_original() {
    let records = read("events");
    let mut landed = BTreeMap::<(&str, i32), Vec<f32>>::new();
    for record in records.iter().filter(|r| r.kind == 20) {
        let Some(weapon) = record.trial.strip_prefix("turns: ") else {
            continue;
        };
        // The engine has no firearms.
        if weapon == "pistol" {
            continue;
        }
        let [victim, x, y, ..] = record.values[..] else {
            panic!("{:?}", record.values);
        };
        let victim = (victim.round() as i32 + 179).rem_euclid(360) - 179;
        let way = (-x).atan2(y).to_degrees();
        landed.entry((weapon, victim)).or_default().push(way);
    }
    let apart = |a: f32, b: f32| ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs();
    let (mut far, mut all) = (Vec::new(), 0);
    for (&(weapon, victim), ways) in &landed {
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        let mut rider = Trial(weapon.trim_start_matches("light ")).fighter();
        rider.gear.weapons[0].proficiency = match () {
            () if weapon.contains("crossbow") => Proficiency::Crossbow,
            () if weapon.contains("javelin") => Proficiency::Throwing,
            () => Proficiency::Archery,
        };
        let rider = battle.join(rider, Some(steed()));
        let yaw = battle.within_reach(&battle.fighters[rider], (victim as f32).to_radians());
        // The middle of what flew: some arrows left before the rider turned.
        let theirs = median(ways.clone());
        all += 1;
        if apart(yaw.to_degrees(), theirs) > 15.0 {
            far.push(format!(
                "{weapon} at {victim}: {theirs:.0}, ours {:.0}",
                yaw.to_degrees()
            ));
        }
    }
    assert!(all > 150, "{all}");
    // Next to a limit, and between the two, riders of the original waver.
    assert!(far.len() * 10 < all, "{} of {all}: {far:#?}", far.len());
}

/// The poses of riders who stood still and looked all the way round, from
/// `rest-1.174.log`: where the chest and the weapon of each were turned.
#[test]
fn riders_turn_their_arms_as_far_as_in_the_original() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/measurements");
    let text = std::fs::read(format!("{folder}/rest-1.174.log")).unwrap();
    let text = String::from_utf8_lossy(&text);
    // Only the first run has poses. The heading of an axis of a bone as seen
    // from the horse, in degrees to the left, by experiment, bone and look.
    let mut names = HashMap::new();
    let mut poses = BTreeMap::<(String, i64, i64), Vec<f32>>::new();
    let apart = |a: f32, b: f32| ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs();
    for line in text.lines().map(str::trim).take_while(|l| *l != "RUN 2") {
        if let Some((number, name)) = line.strip_prefix("KIND ").and_then(|l| l.split_once(' ')) {
            names.insert(number.to_owned(), name.to_owned());
        } else if let Some(line) = line.strip_prefix("WHFORM 26 ") {
            let values: Vec<i64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
            let (experiment, bone) = (values[0] / 100, values[0] % 100);
            let name: &String = &names[&experiment.to_string()];
            // The chest along its x axis, the weapon along its y axis.
            let axis = match bone {
                8 => 0,
                19 => 1,
                _ => continue,
            };
            let [x, y] = [0, 1].map(|i| (values[5 + 2 * axis + i] - values[3 + i]) as f32);
            // An axis that points up says little about where it turned.
            if x.hypot(y) < 50.0 {
                continue;
            }
            // Couched lances have a name for each look instead of a field.
            let look = match name.strip_prefix("couches, looks at ") {
                Some(look) => look.parse().unwrap(),
                None => values[1],
            };
            let name = match name.starts_with("couches") {
                true => "couches".to_owned(),
                false => name.clone(),
            };
            let heading = (-x).atan2(y).to_degrees();
            poses.entry((name, bone, look)).or_default().push(heading);
        }
    }
    let mut compared = BTreeMap::<(String, i64), Vec<(i64, f32, f32)>>::new();
    for ((name, bone, look), headings) in &poses {
        let Some(straight) = poses.get(&(name.clone(), *bone, 0)) else {
            continue;
        };
        // What they do, and with what.
        let (weapon, way) = match name.as_str() {
            "couches" => ("sword", None),
            // Nobody swings a glaive on horseback: these riders only looked.
            _ if name.contains("glaive, ready") => continue,
            _ if name.contains("bow, ready") && !name.contains("crossbow") => ("bow", None),
            _ if name.contains("crossbow, ready") => ("crossbow", None),
            _ if name.contains("javelin, ready") => ("javelin", None),
            _ if name.contains("ready, thrust") => ("sword", Some(Way::Thrust)),
            _ if name.contains("ready, above") => ("sword", Some(Way::Over)),
            _ if name.contains("ready") => ("sword", Some(Way::Right)),
            _ if name.contains("blocks") => ("sword", None),
            // Blows that move, and riders who only look.
            _ => continue,
        };
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        let mut rider = Trial(weapon).fighter();
        rider.gear.weapons[0].proficiency = match weapon {
            "crossbow" => Proficiency::Crossbow,
            "javelin" => Proficiency::Throwing,
            "bow" => Proficiency::Archery,
            _ => rider.gear.weapons[0].proficiency,
        };
        rider.yaw = (*look as f32).to_radians();
        rider.act = match way {
            Some(way) => Act::Ready(way),
            None if name.contains("blocks") => Act::Guard(Way::Over),
            None if name.as_str() == "couches" => Act::Free,
            None => Act::Ready(Way::Over),
        };
        if name.as_str() == "couches" {
            rider.couching = COUCHING[0];
        }
        let rider = battle.join(rider, Some(steed()));
        let horse = battle.fighters[rider].partner.unwrap();
        battle.fighters[horse].yaw = 0.0;
        let turn = battle.fighters[rider].turn().unwrap();
        let ours = if *bone == 8 {
            turn.limit((*look as f32).to_radians()).to_degrees() * turn.chest
        } else {
            battle.facing(&battle.fighters[rider]).to_degrees()
        };
        // Each pose has a turn of its own that has nothing to do with the
        // look, which is taken out below.
        let theirs = median(headings.clone()) - median(straight.clone());
        let pose = (name.clone(), *bone);
        compared
            .entry(pose)
            .or_default()
            .push((*look, theirs, ours));
    }
    let wrapped = |a: f32| (a + 540.0).rem_euclid(360.0) - 180.0;
    let (mut far, mut all) = (Vec::new(), 0);
    for ((name, bone), looks) in &compared {
        let offset = median(looks.iter().map(|l| wrapped(l.1 - l.2)).collect());
        for &(look, theirs, ours) in looks {
            all += 1;
            if apart(ours + offset, theirs) > 15.0 {
                let theirs = wrapped(theirs - offset);
                far.push(format!(
                    "{name}, bone {bone}, look {look}: {theirs:.0}, ours {ours:.0}"
                ));
            }
        }
    }
    println!("{} of {all} poses are more than 15 degrees off", far.len());
    assert!(all > 1000, "{all}");
    assert!(far.len() * 20 < all, "{} of {all}: {far:#?}", far.len());
}

/// The same from horseback, and on foot beside it, from `rest-1.174.log`: a
/// hammer of 6 kg against a small shield.
#[test]
fn riders_crush_through_every_block_above_the_limit() {
    let records = read("rest");
    let mut steps = BTreeMap::<&str, (f32, f32, f32)>::new();
    for record in records.iter().filter(|r| r.kind == 17) {
        // At riders, the horse takes part of the blows.
        let (mounted, rest) = match record.trial.strip_prefix("mounted hammer, ") {
            Some(rest) if rest.contains("at somebody on foot") => (true, rest),
            None => match record.trial.strip_prefix("hammer on foot, ") {
                Some(rest) => (false, rest),
                None => continue,
            },
            _ => continue,
        };
        let damage: f32 = rest.rsplit_once("; ").unwrap().1.parse().unwrap();
        let mut weapon =
            Weapon::fists().with_capabilities(if rest.contains("one hand") { 0xf } else { 0xf0 });
        weapon.item = 1;
        (weapon.reach, weapon.speed, weapon.weight) = (1.0, 1.0, 6.0);
        weapon.crushes = true;
        weapon.proficiency = if rest.contains("one hand") {
            Proficiency::OneHanded
        } else {
            Proficiency::TwoHanded
        };
        let harm = Harm {
            amount: damage,
            kind: DamageKind::Blunt,
            penetrates: false,
        };
        (weapon.thrust, weapon.swing) = (Some(harm), Some(harm));

        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        let limit = battle.crush_limit(&weapon, harm.kind, 0.25);
        let mut fighter = Trial("hammer").fighter();
        fighter.gear.weapons = vec![weapon];
        let striker = battle.join(fighter, mounted.then(steed));
        let victim = battle.join(Trial("nothing").fighter(), None);
        battle.fighters[victim].feet = Vec3::NEG_Z;
        let pace = battle.quickness(striker);
        let [bone, _, since, held, ..] = record.values[..] else {
            panic!("{:?}", record.values);
        };
        battle.fighters[striker].held_back = (held / 1000.0 - 0.35 / pace).max(0.0);
        let landing = battle.landing(striker, victim, since * pace);
        let told = battle
            .blow(striker, Way::Over, landing, true)
            .unwrap()
            .amount;
        let step = steps.entry(&record.trial).or_default();
        // What a shield stops is at no bone.
        step.0 += f32::from(u8::from(bone >= 0.0));
        step.1 += 1.0;
        if told > limit {
            step.2 += if mounted { 1.0 } else { 0.84 };
        }
    }
    let wrong: Vec<String> = (steps.iter())
        .filter(|(_, (through, all, ours))| (through / all - ours / all).abs() > 0.3)
        .map(|(name, (through, all, ours))| {
            format!("{name}: {:.2}, ours {:.2}", through / all, ours / all)
        })
        .collect();
    assert_eq!(steps.len(), 40);
    // Steps next to a limit, where a few blows are over it, can differ.
    assert!(wrong.len() <= 3, "{wrong:#?}");
}

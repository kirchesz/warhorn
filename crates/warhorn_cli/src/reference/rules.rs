//! Holds the measurements of [`super::formulas`] against the rules in
//! `docs/specs`.
//!
//! A saved log starts with the names of the kinds, a line `KIND number name`
//! for each, and `CHANGED` if it comes from the module with other settings.
//! `POWER number` starts the rows of a module where damage grows with another
//! power of the speed; several of them can stand in one file.

use std::collections::{BTreeMap, BTreeSet};

use super::formulas::{MARK, WEARS_OUT, about};

/// Lengths of the phases of a blow in `actions.txt`, in milliseconds.
const READY: f64 = 350.0;
const STRIKE: f64 = 600.0;
/// The same for a thrust with one hand and for a blow from the left.
const STRIKE_THRUST: f64 = 620.0;
const STRIKE_LEFT: f64 = 610.0;
/// The original drew 60 frames in a second.
const FRAME: f64 = 16.7;
/// The strike of a rider is another animation.
const STRIKE_MOUNTED: f64 = 700.0;
/// Slows missiles down with the square of their speed (`air_friction_arrow`).
const FRICTION: f64 = 0.002;
/// How many meters a missile starts in front of its shooter.
const HAND: f64 = 0.8;
/// Parties lose this part of every hour of our measurement, whatever they are.
const UNDERWAY: f64 = 0.9735;
/// The middle of the random part of damage, from 0.9 to 1.
const LUCK: f64 = 0.95;

/// How the names of kinds end that are about the player.
const PLAYER: &str = ", the player";

/// A number of the original next to that of the rule.
pub struct Check {
    pub topic: &'static str,
    pub name: String,
    pub measured: f64,
    pub rule: f64,
}

impl Check {
    pub fn error(&self) -> f64 {
        if self.rule == 0.0 {
            return self.measured;
        }
        self.measured / self.rule - 1.0
    }
}

/// The bone that was hit, and the frame of the strike.
type Cell = (i64, i64);
type Kinds<'a> = BTreeMap<&'a str, f64>;
/// A mean and the number of values behind it.
type Cells = BTreeMap<Cell, (f64, f64)>;

#[derive(Default)]
struct Log {
    kinds: BTreeMap<i64, String>,
    rows: BTreeMap<i64, Vec<Vec<i64>>>,
    changed: bool,
    /// Hits by tenths of `melee_damage_speed_power`.
    powers: BTreeMap<i64, Vec<Vec<i64>>>,
}

impl Log {
    fn read(text: &str) -> Self {
        let mut out = Self::default();
        let mut power = None;
        for line in text.lines() {
            if let Some(kind) = line.strip_prefix("KIND ")
                && let Some((number, name)) = kind.split_once(' ')
                && let Ok(number) = number.parse()
            {
                out.kinds.insert(number, name.to_owned());
            } else if let Some(value) = line.strip_prefix("POWER ") {
                power = value.parse().ok().map(|p: f64| (p * 10.0).round() as i64);
            } else if line == "CHANGED" {
                out.changed = true;
            } else if let Some((_, rest)) = line.split_once(MARK) {
                let rest = rest.replace('_', " ");
                let mut numbers = rest.split_whitespace().map_while(|n| n.parse().ok());
                if let Some(about) = numbers.next() {
                    let row: Vec<i64> = numbers.collect();
                    if let Some(power) = power.filter(|_| about == about::HIT) {
                        out.powers.entry(power).or_default().push(row.clone());
                    }
                    out.rows.entry(about).or_default().push(row);
                }
            }
        }
        out
    }

    /// The rows about something, with the names of their kinds.
    fn about(&self, about: i64, fields: usize) -> impl Iterator<Item = (&str, &[i64])> {
        let rows = self.rows.get(&about).into_iter().flatten();
        rows.filter_map(move |row| {
            let kind = self.kinds.get(row.first()?)?;
            Some((kind.as_str(), row.get(1..fields)?))
        })
    }

    /// The names of kinds that start like this, each once and in order.
    fn named(&self, start: &str) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        let names = self.kinds.values().map(String::as_str);
        names
            .filter(|n| n.starts_with(start) && seen.insert(*n))
            .collect()
    }
}

/// The number that follows a word in the name of a kind.
fn number(name: &str, word: &str, otherwise: f64) -> f64 {
    let after = name.split(word).nth(1).map(str::trim_start);
    let digits = after.and_then(|a| a.split([' ', ',']).next());
    digits.and_then(|d| d.parse().ok()).unwrap_or(otherwise)
}

fn mean(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let (mut sum, mut count) = (0.0, 0.0);
    for value in values {
        sum += value;
        count += 1.0;
    }
    (count > 0.0).then(|| sum / count)
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The steepness of the line through points.
fn slope(points: &[(f64, f64)]) -> Option<f64> {
    let x = mean(points.iter().map(|p| p.0))?;
    let y = mean(points.iter().map(|p| p.1))?;
    let across: f64 = points.iter().map(|p| (p.0 - x) * (p.1 - y)).sum();
    let along: f64 = points.iter().map(|p| (p.0 - x).powi(2)).sum();
    (along > 0.0).then(|| across / along)
}

/// The average damage behind armor, with the factors for soak and reduction.
fn left_by_armor(damage: f64, armor: f64, [soak, reduction]: [f64; 2]) -> f64 {
    let part = |i: u32| 0.45 + 0.55 * (f64::from(i) + 0.5) / 50.0;
    let left = (0..2500).map(|i| {
        let (soaked, reduced) = (part(i / 50), part(i % 50));
        let rest = (damage - soaked * armor * soak).max(0.0);
        rest * (-0.014 * reduced * armor * reduction).exp()
    });
    left.sum::<f64>() / 2500.0
}

/// How much more damage the skill with a weapon does.
fn trained(proficiency: f64) -> f64 {
    0.85 + 0.0015 * proficiency
}

/// How fast a weapon of the speed 100 is, or one of the speed in the name.
fn weapon_speed(name: &str) -> f64 {
    let gain = if name.contains(": bow") { 0.11 } else { 0.07 };
    let mut out = number(name, "speed ", 100.0) / 100.0;
    if name.starts_with("combat") {
        let mut setting = number(name, "speed ", 2.0);
        if name.ends_with(PLAYER) {
            setting = setting.max(2.0);
        }
        out = 0.94 + 0.03 * setting;
    }
    out *= 1.0 + gain * (number(name, "proficiency ", 100.0) / 100.0 - 1.0);
    let long = name.contains("polearm") || name.contains("two-handed");
    if long && (name.contains("shield") || name.contains("mounted")) {
        out -= 0.15;
        if name.contains("both hands") {
            out -= 0.05;
        }
    }
    out
}

/// The part of the damage that is left with a grip.
fn grip(name: &str) -> f64 {
    let long = name.contains("polearm") || name.contains("two-handed");
    if !long || !(name.contains("shield") || name.contains("mounted")) {
        return 1.0;
    }
    let mut out = 0.85;
    if name.contains("polearm") {
        out *= 0.85;
    }
    if name.contains("both hands") {
        out *= 0.9;
    }
    out
}

/// What it brings to hold a blow, in milliseconds from the order.
fn held(order: f64) -> f64 {
    let hold = (order - READY).max(0.0) / 1000.0;
    let bonus = match hold {
        h if h < 0.5 => 1.0 + h,
        h if h < 0.6 => 1.5,
        h if h < 1.1 => 1.2 + 0.6 * (1.1 - h),
        _ => 1.2,
    };
    f64::midpoint(1.0, bonus)
}

fn blow(name: &str) -> f64 {
    let strike = 1.0 + 0.08 * number(name, "power strike ", 0.0);
    let damage = 100.0 * strike * trained(number(name, "proficiency ", 100.0));
    let strength = number(name, "strength ", 10.0) / 5.0;
    (damage + strength) * held(number(name, "hold ", 700.0)) * grip(name)
}

/// What skills, horse and rain make of the damage or, with `draw`, of the
/// square of the speed of a missile.
fn shot(name: &str, draw: f64) -> f64 {
    let (rain, horse) = (name.contains("rain"), name.contains("horse"));
    let mut out = 1.0;
    if name.contains("crossbow") {
        return if rain { 0.75 } else { 1.0 };
    }
    if name.contains("pistol") {
        return 1.0;
    }
    if name.contains("bow") {
        let needs = number(name, "needs ", 0.0);
        out += draw * number(name, "power draw ", 0.0).min(needs + 4.0);
        out *= if rain { 0.9 } else { 1.0 };
    } else {
        out += 0.1 * number(name, "power throw ", 0.0);
    }
    if horse {
        out *= 0.8 + 0.019 * number(name, "horse archery ", 0.0);
    }
    out
}

impl Log {
    fn running(&self, out: &mut Vec<Check>) {
        for name in self.named("runs: ") {
            let agility = number(name, "agility ", 3.0);
            let athletics = number(name, "athletics ", 0.0);
            let club = number(name, "club of ", 0.0);
            let worn = club + number(name, "runs: ", 0.0);
            let mut heavy = worn;
            if name.contains("in the hand") {
                heavy += club * number(name, "kg, ", 0.0) * 2.5;
            }
            let factor = if self.changed {
                0.9 + (agility + 6.0 * athletics + 25.0) * 0.3 / (heavy + 30.0)
            } else {
                0.9 + (0.7 * agility + 3.0 * athletics + 25.0) * 0.7 / (heavy + 70.0)
            };
            let rows: Vec<&[i64]> = (self.about(about::RUN, 4))
                .filter_map(|(n, row)| (n == name).then_some(row))
                .collect();
            if let Some(top) = rows.iter().map(|r| r[1]).max() {
                out.push(Check {
                    topic: "speed of people",
                    name: name.to_owned(),
                    measured: top as f64 / 1000.0,
                    rule: 3.0 * factor,
                });
            }
            // The speed after a moment, as long as it still grows evenly. When
            // the player began to run nobody knows.
            let early = rows.iter().find(|r| r[1] > 0 && r[0] < 150);
            let early = early.filter(|_| !name.ends_with(PLAYER));
            if let Some(row) = early {
                let skill = athletics / 6.0 + (agility + 2.0) / 15.0;
                let rule = (skill * 40.0 / (worn + 40.0) + 1.0) * 350.0 / (worn + 70.0);
                out.push(Check {
                    topic: "acceleration of people",
                    name: name.to_owned(),
                    measured: row[1] as f64 / row[0] as f64,
                    rule,
                });
            }
        }
    }

    /// Phases end with a frame, so they are up to two frames longer.
    fn weapon_speeds(&self, out: &mut Vec<Check>) {
        for name in [self.named("in the air: "), self.named("combat speed ")].concat() {
            let shooter = [": bow", ": crossbow", ": javelin"].map(|w| name.contains(w));
            let mounted = name.contains("mounted");
            // The player thrusts at somebody who is far away.
            let strike = match name {
                n if n.contains("way 0") || n.ends_with(PLAYER) => STRIKE_THRUST,
                n if n.contains("way 2") => STRIKE_LEFT,
                _ => STRIKE,
            };
            let phase = |action: i64| -> Vec<f64> {
                let rows = self.about(about::ACTION, 4);
                let rows = rows.filter(|(n, row)| *n == name && row[0] == action && row[2] > 100);
                rows.map(|(_, row)| row[2] as f64).collect()
            };
            // Drawing a bow, loading a crossbow and raising a javelin.
            let phases: &[(i64, &str, f64)] = match shooter {
                [true, ..] => &[(1, "draws", 1500.0)],
                [_, true, _] => &[(5, "loads", 1000.0)],
                [.., true] => &[(1, "raises", 600.0)],
                _ if mounted => &[(1, "raises", READY), (2, "strikes", STRIKE_MOUNTED)],
                _ => &[(1, "raises", READY), (2, "strikes", strike)],
            };
            for &(action, what, length) in phases {
                if let Some(measured) = median(phase(action)) {
                    out.push(Check {
                        topic: "speed of weapons",
                        name: format!("{name}, {what}"),
                        measured,
                        rule: length / weapon_speed(name),
                    });
                }
            }
        }
    }

    /// Ratios of damage. Where and when a blow lands matters as much as the
    /// rules, so all kinds share a factor for each bone and moment.
    fn blows(&self, out: &mut Vec<Check>) {
        let base = "base, way 3";
        let is_one = |name: &str| {
            let start = [
                "base, way 3",
                "power strike",
                "strength",
                "proficiency",
                "hold",
            ];
            !name.ends_with(PLAYER) && start.iter().any(|s| name.starts_with(s))
                || name.ends_with(", alone") && !name.contains("air")
                || name.ends_with(", shield") && !name.contains("air")
        };
        let player = |name: &str| {
            let start = ["base", "power strike", "strength", "proficiency", "polearm"];
            name.ends_with(PLAYER) && start.iter().any(|s| name.starts_with(s))
        };
        self.compare_blows("base, the player", &player, "damage of the player", out);
        let mounted = |name: &str| name.ends_with(", mounted") && !name.contains("air");
        self.compare_blows(base, &is_one, "damage of blows", out);
        let first = "one-handed, mounted";
        self.compare_blows(first, &mounted, "damage of riders", out);
        self.armor(out);
    }

    /// Early and late in a strike the weapon is slow. How slow follows from the
    /// damage with the usual power, and that says what the others must give.
    fn speeds(&self, out: &mut Vec<Check>) {
        const USUAL: i64 = 20;
        /// Strength 10, held for half a second at best, and the middle of luck.
        /// It is added after the speed has been counted.
        const STRENGTH: f64 = 10.0 / 5.0 * 1.175 * LUCK;
        const FULL: f64 = 100.0 * 1.175 * LUCK;
        /// A blow from above hurts more, whatever the power.
        const FROM_ABOVE: f64 = 1.1;
        let moments = |rows: &[Vec<i64>]| {
            let mut sums = BTreeMap::<(String, i64), Vec<f64>>::new();
            for row in rows {
                let [kind, bone, item, damage, since, hold, ..] = row[..] else {
                    continue;
                };
                let name = self.kinds.get(&kind).map_or("", String::as_str);
                let way = name
                    .strip_prefix("reach ")
                    .and_then(|n| n.split(", ").nth(1));
                if let Some(way) = way
                    && item >= 0
                    && bone != 9
                    && hold > 680
                {
                    let moment = (since as f64 / FRAME).round() as i64;
                    let hits = sums.entry((way.to_owned(), moment)).or_default();
                    hits.push(damage as f64 + 0.5);
                }
            }
            // After frame 29 a thrust loses its force within a frame.
            sums.retain(|(_, moment), hits| *moment < 30 && hits.len() >= 8);
            sums
        };
        let Some(usual) = self.powers.get(&USUAL).map(|rows| moments(rows)) else {
            return;
        };
        for (power, rows) in self.powers.iter().filter(|(p, _)| **p != USUAL) {
            let limited = (*power).clamp(10, USUAL) as f64 / USUAL as f64;
            for ((way, moment), hits) in moments(rows) {
                let before = usual.get(&(way.clone(), moment)).cloned();
                if let (Some(before), Some(measured)) = (before.and_then(mean), mean(hits)) {
                    let full = if way == "way 3" {
                        FULL * FROM_ABOVE
                    } else {
                        FULL
                    };
                    let square = (before - STRENGTH).max(0.0) / full;
                    out.push(Check {
                        topic: "damage by speed",
                        name: format!("power {}, {way}, frame {moment}", *power as f64 / 10.0),
                        measured,
                        rule: full * square.powf(limited) + STRENGTH,
                    });
                }
            }
        }
    }

    /// What armor of 50 leaves. The head has a factor of its own.
    fn armor(&self, out: &mut Vec<Check>) {
        let damage = |name: &str| {
            let rows = self.about(about::HIT, 4);
            let rows = rows.filter(|(n, r)| *n == name && r[0] != 9 && r[1] >= 0);
            mean(rows.map(|(_, r)| r[2] as f64 + 0.5))
        };
        let Some(bare) = damage("base, way 3") else {
            return;
        };
        for name in ["armor 50", "armor 50, piercing"] {
            let half = self.changed && name.contains("piercing");
            let factor = if half { 0.5 } else { 1.0 };
            let rule = left_by_armor(bare, 50.0, [0.8 * factor, factor]);
            if let Some(measured) = damage(name) {
                out.push(Check {
                    topic: "what armor leaves",
                    name: name.to_owned(),
                    measured,
                    rule,
                });
            }
        }
    }

    /// A shield of 40 on the back, hit by the first arrow. The next ones find
    /// it in the hand.
    fn back(&self, out: &mut Vec<Check>) {
        let first = |name: &str| {
            let numbers = self.kinds.iter().filter(|(_, n)| *n == name);
            let rows = self.rows.get(&about::HIT)?;
            let damage = numbers.filter_map(|(number, _)| {
                let row = rows.iter().find(|r| r[0] == *number && r[2] >= 0)?;
                (row[1] != 9).then_some(row[3] as f64 + 0.5)
            });
            // The second log has one arrow only.
            let damage: Vec<f64> = damage.collect();
            if damage.len() < 5 { None } else { mean(damage) }
        };
        for more in ["", ", rain"] {
            let bare = first(&format!("bow, at the back{more}"));
            let name = format!("bow, at the back with a shield of 40{more}");
            if let (Some(bare), Some(measured)) = (bare, first(&name)) {
                out.push(Check {
                    topic: "what a shield on the back leaves",
                    rule: left_by_armor(bare, 50.0, [0.65, 0.5]),
                    name,
                    measured,
                });
            }
        }
    }

    fn compare_blows(
        &self,
        base: &str,
        is_one: &dyn Fn(&str) -> bool,
        topic: &'static str,
        out: &mut Vec<Check>,
    ) {
        let (kinds, _) = self.fit_blows(is_one);
        let Some(&first) = kinds.get(base) else {
            return;
        };
        for (name, value) in kinds {
            out.push(Check {
                topic,
                name: name.to_owned(),
                measured: (value - first).exp(),
                rule: blow(name) / blow(base),
            });
        }
    }

    /// The logarithms of the damage that is due to the kind, and of that due to
    /// the bone and the moment, with the number of hits.
    fn fit_blows(&self, is_one: &dyn Fn(&str) -> bool) -> (Kinds<'_>, Cells) {
        let mut hits: Vec<(&str, Cell, f64)> = Vec::new();
        for (name, row) in self.about(about::HIT, 6) {
            let [bone, item, damage, since, hold] = row[..] else {
                continue;
            };
            if is_one(name) && item >= 0 && damage > 0 {
                // Whoever lets go too early still finishes drawing back.
                let early = (READY as i64 - hold).max(0);
                let moment = (since - early) as f64 * weapon_speed(name) / FRAME;
                let cell = (bone, moment.round() as i64);
                let mut damage = (damage as f64 + 0.5).ln();
                if name.ends_with(PLAYER) {
                    // A hand does not hold every blow for the same time.
                    damage -= held(hold as f64).ln();
                }
                hits.push((name, cell, damage));
            }
        }
        let mut kinds = Kinds::new();
        let mut cells = Cells::new();
        for _ in 0..200 {
            let mut sums = Cells::new();
            for (name, cell, damage) in &hits {
                let sum = sums.entry(*cell).or_default();
                sum.0 += damage - kinds.get(name).unwrap_or(&0.0);
                sum.1 += 1.0;
            }
            cells = sums
                .into_iter()
                .map(|(cell, (sum, n))| (cell, (sum / n, n)))
                .collect();
            let mut sums: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
            for (name, cell, damage) in &hits {
                let sum = sums.entry(name).or_default();
                sum.0 += damage - cells[cell].0;
                sum.1 += 1.0;
            }
            kinds = sums
                .into_iter()
                .map(|(name, (sum, n))| (name, sum / n))
                .collect();
        }
        (kinds, cells)
    }
    fn shots(&self, out: &mut Vec<Check>) {
        let starts = [
            "bow",
            "slow bow",
            "strong bow",
            "crossbow",
            "pistol",
            "javelin",
            "a missile",
        ];
        let names: BTreeSet<&str> = starts.iter().flat_map(|s| self.named(s)).collect();
        for name in names {
            // Time and way of every missile, with the brake taken out.
            let rows = self.about(about::IMPACT, 4).filter(|(n, _)| *n == name);
            let from_hand = name.contains("bow") && !name.contains("crossbow");
            let hand = if from_hand || name.starts_with("pistol") {
                HAND
            } else {
                0.0
            };
            let flights: Vec<(f64, f64)> = rows
                .filter(|(_, row)| row[1] > 150)
                .map(|(_, row)| {
                    let way = row[2] as f64 / 100.0 + hand;
                    let free = ((way * FRICTION).exp() - 1.0) / FRICTION;
                    (row[1] as f64 / 1000.0, free)
                })
                .collect();
            let speed = if name.starts_with("javelin") {
                // It leaves the hand a while after the event, so only the
                // difference between near and far says how fast it is.
                slope(&flights)
            } else {
                median(flights.iter().map(|(time, way)| way / time).collect())
            };
            let rating = match name {
                n if n.starts_with("slow") => 40.0,
                n if n.starts_with("strong") => number(n, "strong bow ", 0.0),
                n if n.starts_with("javelin") => 30.0,
                n if n.starts_with("a missile") => number(n, "missile of ", 0.0) / 1.2,
                _ => 60.0,
            };
            if let Some(measured) = speed {
                out.push(Check {
                    topic: "speed of missiles",
                    name: name.to_owned(),
                    measured,
                    rule: 1.2 * rating * shot(name, 0.12).sqrt(),
                });
            }

            let hits = self.about(about::HIT, 4).filter(|(n, _)| *n == name);
            let damage: Vec<f64> = hits
                .filter(|(_, row)| row[1] >= 0 && row[2] > 0)
                .map(|(_, row)| {
                    let place = match row[0] {
                        9 => 1.2 * 1.75,
                        1 | 2 | 4 | 5 => 0.9,
                        _ => 1.0,
                    };
                    (row[2] as f64 + 0.5) / place
                })
                .collect();
            // Too few to say anything, or no weapon behind it. The player had
            // less time, but hits the same place nearly every time.
            let enough = if name.ends_with(PLAYER) { 5 } else { 20 };
            if damage.len() < enough || name.starts_with("a missile") || name.contains(" at ") {
                continue;
            }
            let mut rule = 60.0 * shot(name, 0.14);
            if !name.contains("crossbow") {
                rule *= trained(number(name, "proficiency ", 450.0));
                rule += number(name, "strength ", 10.0) / 5.0;
            }
            let before = name.split_once(" meters").map(|(before, _)| before);
            let word = before.and_then(|b| b.rsplit(' ').next());
            let meters: f64 = word.and_then(|w| w.parse().ok()).unwrap_or(15.0);
            let left = (-FRICTION * (meters - HAND)).exp();
            let power = if self.changed { 1.0 } else { 1.9 };
            out.push(Check {
                topic: "damage of missiles",
                name: name.to_owned(),
                measured: mean(damage).unwrap_or(0.0),
                rule: rule * LUCK * left.powf(power),
            });
        }
    }

    fn practice(&self, out: &mut Vec<Check>) {
        let mut now = BTreeMap::new();
        let (mut values, mut exact) = (0, 0);
        for row in self.rows.get(&about::PRACTICE).into_iter().flatten() {
            // Logs of the game have more fields than are used.
            let Some(&[troop, master, start, step, points, level]) = row.get(..6) else {
                continue;
            };
            let value = now.entry((troop, step)).or_insert(start as f64);
            let limit = 60.0 + 40.0 * master as f64;
            let mut gain = 70.0 / (*value + 70.0);
            if *value > limit {
                gain *= 20.0 / (*value - limit + 20.0);
            }
            gain *= 0.65_f64.powi(((*value / 50.0).ceil() as i32 - 1).max(0));
            *value += 2.0 * gain * step as f64;
            values += 1;
            exact += i32::from(value.floor() == level as f64);
            if points == 40 * step {
                out.push(Check {
                    topic: "proficiencies",
                    name: format!("from {start}, weapon master {master}, {points} points"),
                    measured: level as f64,
                    rule: value.floor(),
                });
            }
        }
        if values > 0 {
            out.push(Check {
                topic: "proficiencies",
                name: "values on the way that are exact".to_owned(),
                measured: f64::from(exact),
                rule: f64::from(values),
            });
        }
    }

    fn experience(&self, out: &mut Vec<Check>) {
        for (name, row) in self.about(about::EXPERIENCE, 3) {
            let base = ((row[0] + 10).pow(2) / 10) as f64;
            let part = if name.contains("arena") { 0.1 } else { 1.0 };
            out.push(Check {
                topic: "experience",
                name: format!("{name}, enemy of level {}", row[0]),
                measured: row[1] as f64,
                rule: (base * part).floor() * 2.0,
            });
        }
    }

    /// How often the most valuable thing is chosen: 1.7 parts of all, and
    /// three more things in the count if it is not guaranteed.
    fn equipment(&self, out: &mut Vec<Check>) {
        for (name, slot, count) in [
            ("one coat", 5, 4.0),
            ("four coats", 5, 7.0),
            ("four coats, guaranteed", 5, 4.0),
            ("two hats", 4, 5.0),
            ("a sword and a bow", 0, 4.0),
            ("a sword and two spears", 0, 5.0),
            ("a sword and two spears, guaranteed", 0, 2.0),
            ("a sword and two shields", 1, 5.0),
            ("a sword and two shields, guaranteed", 1, 2.0),
            ("a bow and dear javelins, guaranteed", 0, 2.0),
        ] {
            let kind = format!("owns: {name}");
            let rows = self.about(about::EQUIPMENT, 7);
            let taken: Vec<i64> = rows
                .filter(|(n, _)| *n == kind)
                .map(|(_, row)| row[slot])
                .collect();
            // Dearer things of a kind come later in the module, and the bow
            // before everything else but the javelins.
            let wanted = if name == "a sword and a bow" {
                taken.iter().max()
            } else {
                taken.iter().filter(|i| **i >= 0).max()
            };
            if let Some(best) = wanted {
                let times = taken.iter().filter(|i| *i == best).count();
                out.push(Check {
                    topic: "choice of equipment",
                    name: name.to_owned(),
                    measured: times as f64 / taken.len() as f64,
                    rule: 1.7 / count,
                });
            }
        }
    }

    /// What the event of a shield is told, and what the shield loses.
    fn shields(&self, out: &mut Vec<Check>) {
        let hits = |name: &str| -> Vec<f64> {
            let rows = self.about(about::SHIELD_HIT, 2);
            rows.filter_map(|(n, row)| (n == name).then_some(row[0] as f64))
                .collect()
        };
        let usual = median(hits("at a shield: resistance 0, skill 0"));
        for name in self.named("at a shield: weapon with bit") {
            let axe = if name.contains("bit 26") { 2.0 } else { 1.0 };
            if let (Some(measured), Some(usual)) = (median(hits(name)), usual) {
                out.push(Check {
                    topic: "damage to shields",
                    name: name.to_owned(),
                    measured,
                    rule: usual * axe,
                });
            }
        }
        for name in self.named("wears out: ") {
            let resistance = number(name, "resistance ", 0.0);
            let skill = 1.0 - 0.08 * number(name, "skill ", 0.0);
            let blows = hits(name);
            // Every blow takes a whole number of hit points.
            let mut left = WEARS_OUT as f64;
            let lasts = blows.iter().take_while(|d| {
                let still_there = left > 0.0;
                left -= ((*d - resistance).max(0.0) * skill).floor();
                still_there
            });
            let rule = lasts.count() as f64;
            // It has to be broken: then the body takes the blows.
            let broken = left <= 0.0 && self.about(about::HIT, 2).any(|(n, _)| n == name);
            if broken {
                out.push(Check {
                    topic: "blows that break a shield",
                    name: name.to_owned(),
                    measured: blows.len() as f64,
                    rule,
                });
            }
        }
    }

    /// What the shield skill adds to the width: nothing that could be seen.
    fn widths(&self, out: &mut Vec<Check>) {
        let widest = |name: &str| {
            let rows = self.about(about::SHIELD_HIT, 3).filter(|(n, _)| *n == name);
            rows.map(|(_, row)| row[1].abs()).max()
        };
        for name in self.named("width of a shield") {
            let who = if name.ends_with(PLAYER) { PLAYER } else { "" };
            let usual = widest(&format!("width of a shield, skill 0{who}"));
            out.extend(usual.zip(widest(name)).map(|(usual, measured)| Check {
                topic: "half the width of shields",
                name: name.to_owned(),
                measured: measured as f64,
                rule: usual as f64,
            }));
        }
    }

    /// Which part of the arrows goes through a raised shield.
    fn pierced(&self, out: &mut Vec<Check>) {
        for name in self.named("piercing arrows at a raised") {
            let stopped = self.about(about::SHIELD_HIT, 2).filter(|(n, _)| *n == name);
            let damage: Vec<f64> = stopped.map(|(_, row)| row[0] as f64).collect();
            let bodies = self
                .about(about::HIT, 2)
                .filter(|(n, _)| *n == name)
                .count();
            let all = damage.len() as f64;
            if let Some(damage) = median(damage) {
                let resistance = number(name, "shield of ", 0.0);
                out.push(Check {
                    topic: "arrows through shields",
                    name: name.to_owned(),
                    measured: bodies as f64 / all,
                    rule: f64::from(damage > 30.0 + 3.0 * resistance),
                });
            }
        }
    }

    /// The times between two runs of a trigger.
    fn clocks(&self, out: &mut Vec<Check>) {
        for name in self.named("clock: ") {
            let rows = self.about(about::TICK, 2);
            let times: Vec<i64> = rows
                .filter_map(|(n, row)| (n == name).then_some(row[0]))
                .collect();
            let gaps = times.windows(2).map(|w| (w[1] - w[0]) as f64 / 1000.0);
            if let Some(measured) = median(gaps.collect()) {
                out.push(Check {
                    topic: "times of triggers",
                    name: name.to_owned(),
                    measured,
                    rule: ["every ", "delay ", "rearm "]
                        .map(|word| number(name, word, 0.0))
                        .iter()
                        .sum(),
                });
            }
        }
    }
    fn travel(&self, out: &mut Vec<Check>) {
        for name in self.named("travels: ") {
            let rows = self.about(about::PARTY, 6);
            let rows = rows.filter(|(n, row)| *n == name && (8..20).contains(&row[1]));
            let ways = rows.map(|(_, r)| (r[2] as f64).hypot(r[3] as f64) / 1000.0);
            if let Some(measured) = median(ways.collect()) {
                out.push(Check {
                    topic: "speed of parties",
                    name: name.to_owned(),
                    measured,
                    rule: party_speed(name) * UNDERWAY,
                });
            }
        }
    }

    /// Whether the most valuable things are worn that somebody may wear, and
    /// whether the same seed gives the same equipment.
    fn guests(&self, out: &mut Vec<Check>) {
        let worn = |name: &str| -> Vec<&[i64]> {
            let rows = self.about(about::EQUIPMENT, 7);
            rows.filter_map(|(n, row)| (n == name).then_some(row))
                .collect()
        };
        for name in self.named("guest: a soldier with the seed") {
            let all = worn(name);
            if all.is_empty() {
                continue;
            }
            let same = all.iter().filter(|w| **w == all[0]).count();
            out.push(Check {
                topic: "equipment by seed",
                name: name.to_owned(),
                measured: same as f64,
                rule: all.len() as f64,
            });
        }
    }
}

/// What a level of athletics or riding adds to the pace on the map. Everybody
/// has 25 levels more than the skill, and heroes a little on top.
const PACE: f64 = 0.2855;
const WALKER: f64 = 25.0;
const HERO: f64 = 1.25;

/// Units of the map in an hour, by day on plain ground.
fn party_speed(name: &str) -> f64 {
    let says = number(name, "script says ", 0.0);
    let script = if says > 0.0 { says / 100.0 } else { 1.0 };
    if name.contains("ship") {
        return 15.0 * script;
    }
    let units = number(name, "travels: ", 0.0);
    let horses = if name.contains(" horse") && !name.contains("without") {
        // One is ridden.
        let count = if name.contains("horses") { units } else { 1.0 };
        Some(count - 1.0)
    } else {
        None
    };
    let skill = match horses {
        _ if name.contains("rider without") => 0.0,
        Some(_) => 5.0 + number(name, "skill ", 0.0),
        None if name.contains("rider") || name.contains("mounted") => {
            5.0 + number(name, "skill ", 0.0)
        }
        None => number(name, "athletics ", 0.0),
    };
    let weight = if name.contains("units of goods") {
        units * 50.0
    } else if name.contains("horses, ") {
        number(name, "horses, ", 0.0)
    } else if name.contains("kg of goods") {
        units
    } else {
        0.0
    };
    let hero = if name.contains("soldier,") { 0.0 } else { HERO };
    let hero = PACE * (WALKER + hero + skill);
    // Swadian footmen have athletics 3 once they got their missing points.
    let footman = PACE * (WALKER + 3.0);
    let crowd = ["morale", "script says", "units of goods"];
    let (first, soldiers) = if crowd.iter().any(|c| name.contains(c)) {
        (footman, 10.0)
    } else if name.ends_with("10 soldiers") {
        (hero, 10.0)
    } else {
        (hero, 0.0)
    };
    let members: f64 = soldiers + 1.0;
    let slowest = if soldiers > 0.0 {
        footman.min(first)
    } else {
        first
    };
    let average = (first + footman * soldiers) / members;
    let pace = 0.8 * average + 0.2 * slowest;
    let spare = horses.unwrap_or(0.0);
    let size = (members + (spare / 2.0).floor() + 16.0).ln();
    let load = 1.0 + 0.007 * weight / (members + 4.0 * spare + 3.0);
    // Everybody has a morale of 70 unless told otherwise.
    let morale = 1.0 + 0.05 * (number(name, "morale ", 70.0) / 100.0 - 0.5);
    2.6 * pace / size / load * morale * script
}

pub fn checks(text: &str) -> Vec<Check> {
    let log = Log::read(text);
    let mut out = Vec::new();
    log.blows(&mut out);
    log.speeds(&mut out);
    log.weapon_speeds(&mut out);
    log.shields(&mut out);
    log.widths(&mut out);
    log.pierced(&mut out);
    log.clocks(&mut out);
    log.shots(&mut out);
    log.back(&mut out);
    log.running(&mut out);
    log.practice(&mut out);
    log.experience(&mut out);
    log.equipment(&mut out);
    log.guests(&mut out);
    log.travel(&mut out);
    out.sort_by_key(|c| c.topic);
    out
}

/// Prints how far the rules are from a log. `false` if it has nothing to say.
pub fn show(text: &str) -> bool {
    let checks = checks(text);
    let mut topic = "";
    for check in &checks {
        if check.topic != topic {
            topic = check.topic;
            println!(
                "\n{topic:<56}{:>10}{:>10}{:>10}",
                "original", "rule", "error, %"
            );
        }
        println!(
            "  {:<54}{:>10.3}{:>10.3}{:>+10.1}",
            check.name,
            check.measured,
            check.rule,
            check.error() * 100.0
        );
    }
    !checks.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = include_str!("../../../../docs/measurements/formulas-1.174.log");
    /// Experiments that were added after the first log.
    const MORE: &str = include_str!("../../../../docs/measurements/formulas-more-1.174.log");
    const CHANGED: &str = include_str!("../../../../docs/measurements/formulas-changed-1.174.log");
    const PLAYER_LOG: &str = include_str!("../../../../docs/measurements/player-1.174.log");
    const SPEED: &str = include_str!("../../../../docs/measurements/speed-1.174.log");

    /// How far the original may be from a rule. What is counted or drawn at
    /// random needs more room than what is exact.
    fn tolerance(topic: &str) -> f64 {
        match topic {
            "blows that break a shield"
            | "equipment by seed"
            | "experience"
            | "half the width of shields"
            | "proficiencies"
            | "speed of people" => 0.0005,
            "speed of parties" => 0.01,
            "damage to shields" | "speed of missiles" | "times of triggers" => 0.02,
            "acceleration of people" | "speed of weapons" | "what armor leaves" => 0.035,
            "damage of blows" | "damage of missiles" | "damage of the player" => 0.05,
            "damage of riders" => 0.06,
            "arrows through shields" | "choice of equipment" => 0.1,
            // The damage changes quickly at the beginning and the end.
            "damage by speed" => 0.14,
            // Eight arrows each.
            "what a shield on the back leaves" => 0.12,
            _ => panic!("no tolerance for {topic}"),
        }
    }

    #[track_caller]
    fn fits(text: &str) -> BTreeMap<&'static str, usize> {
        let mut topics = BTreeMap::new();
        for check in checks(text) {
            assert!(
                check.error().abs() <= tolerance(check.topic),
                "{}, {}: {} is not {}",
                check.topic,
                check.name,
                check.measured,
                check.rule
            );
            *topics.entry(check.topic).or_default() += 1;
        }
        topics
    }

    #[test]
    fn the_rules_describe_the_original() {
        let topics = fits(LOG);
        assert_eq!(topics.len(), 18, "{topics:?}");
        assert_eq!(topics["speed of people"], 14);
        assert_eq!(topics["speed of parties"], 50);
        assert_eq!(topics["blows that break a shield"], 6);
    }

    #[test]
    fn they_describe_the_second_log_too() {
        let topics = fits(MORE);
        assert_eq!(topics["half the width of shields"], 3);
        assert_eq!(topics["speed of missiles"], 4);
        assert_eq!(topics["blows that break a shield"], 2);
    }

    #[test]
    fn they_follow_the_settings_of_a_module() {
        let topics = fits(CHANGED);
        assert_eq!(topics["speed of people"], 14);
        assert_eq!(topics["what armor leaves"], 2);
    }

    /// Between 1 and 2 the power in `module.ini` counts as it is. 0 does what 1
    /// does, and 4 what 2 does.
    #[test]
    fn damage_grows_with_a_power_of_the_speed() {
        assert!(fits(SPEED)["damage by speed"] > 140);
        for power in ["power 0,", "power 1,", "power 1.5,", "power 4,"] {
            let checks = checks(SPEED).into_iter();
            let errors: Vec<f64> = checks
                .filter(|c| c.name.starts_with(power))
                .map(|c| c.error())
                .collect();
            assert!(errors.len() > 30, "{power}");
            let error = mean(errors).unwrap();
            assert!(error.abs() < 0.02, "{power} {error}");
        }
    }

    /// The player had to be measured by hand, with the keys of the original.
    #[test]
    fn they_describe_the_player_too() {
        let topics = fits(PLAYER_LOG);
        assert_eq!(topics["speed of people"], 3);
        assert_eq!(topics["damage of the player"], 5);
        assert_eq!(topics["damage of missiles"], 5);
        assert_eq!(topics["half the width of shields"], 2);
        assert_eq!(topics["blows that break a shield"], 1);
        // Four settings of the combat speed, and what else was tried.
        assert_eq!(topics["speed of weapons"], 2 * (4 + 2 + 8));
    }

    /// The hand of the player goes up alike with any skill and any shield.
    #[test]
    fn no_skill_raises_a_shield_faster() {
        let log = Log::read(PLAYER_LOG);
        let heights = |name: &str| -> Vec<f64> {
            let at = |frame: i64| {
                let rows = log.about(about::GUARD, 3).filter(|(n, _)| *n == name);
                let frames = rows.map(|(_, r)| ((r[0] as f64 / FRAME).round() as i64, r[1]));
                median(
                    frames
                        .filter(|(f, _)| *f == frame)
                        .map(|(_, h)| h as f64)
                        .collect(),
                )
            };
            (0..19).filter_map(at).collect()
        };
        let slow = heights("raises a shield of speed 60, skill 0, the player");
        assert_eq!(slow.len(), 19);
        for name in ["60, skill 10", "150, skill 0", "150, skill 10"] {
            let other = heights(&format!("raises a shield of speed {name}, the player"));
            for (a, b) in slow.iter().zip(&other) {
                // Millimeters, on a way of 20 cm.
                assert!((a - b).abs() < 8.0, "{name}: {a} and {b}");
            }
        }
    }

    /// Guests wear what the entry of the mission allows them.
    #[test]
    fn heroes_dress_for_the_mission() {
        let log = Log::read(LOG);
        let worn = |name: &str| {
            let mut rows = log.about(about::EQUIPMENT, 7);
            let (_, row) = rows.find(|(n, _)| *n == name).unwrap();
            (row[4], row[5])
        };
        let (helmet, coat) = worn("guest: a hero free to choose");
        // Each piece comes right after the cheaper one of its kind.
        let (open, _) = worn("guest: a hero without closed helmets");
        assert_eq!(open, helmet - 1);
        let (_, civilian) = worn("guest: a hero in civilian clothes");
        assert_eq!(civilian, coat - 1);
    }

    /// Without a seed the place decides, and the hat is the only thing that
    /// may be another one the next time.
    #[test]
    fn strangers_look_almost_the_same_again() {
        let log = Log::read(MORE);
        let worn = |time: &str| -> Vec<Vec<i64>> {
            let rows = log.about(about::EQUIPMENT, 7);
            let rows = rows.filter(|(n, _)| n.starts_with("stranger") && n.ends_with(time));
            let mut all: Vec<_> = rows.map(|(n, r)| (n.to_owned(), r.to_vec())).collect();
            all.sort();
            all.into_iter().map(|(_, r)| r).collect()
        };
        let (first, second) = (worn("first time"), worn("second time"));
        assert_eq!(first.len(), 12);
        for (a, b) in first.iter().zip(&second) {
            assert_eq!((&a[..4], a[5]), (&b[..4], b[5]));
        }
        assert_eq!(first.iter().zip(&second).filter(|(a, b)| a == b).count(), 8);
    }

    /// Heroes fill every free slot, soldiers only by chance.
    #[test]
    fn heroes_take_all_that_fits() {
        let log = Log::read(MORE);
        let full = |name: &str| {
            let rows = log.about(about::EQUIPMENT, 7).filter(|(n, _)| *n == name);
            let full: Vec<bool> = rows.map(|(_, r)| r[..4].iter().all(|i| *i >= 0)).collect();
            full.iter().filter(|f| **f).count() as f64 / full.len() as f64
        };
        assert_eq!(
            full("owns: a hero with a bow, two quivers and a sword"),
            1.0
        );
        assert_eq!(full("owns: a hero with swords and javelins"), 1.0);
        let soldiers = full("owns: a bow and two quivers, guaranteed");
        assert!((0.3..0.5).contains(&soldiers), "{soldiers}");
    }
}

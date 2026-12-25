//! How much a blow hurts, and how fast weapons, missiles and people are.
//!
//! `module.ini` holds some of the coefficients. The laws that use them are
//! those of `docs/specs/combat.md`, which were measured in version 1.174; the
//! tests compare them with the logs. In [`Tuning`], charging horses are still an
//! estimate. Estimates in the laws say so.

use warhorn_data::Module;

use super::gear::{Shot, Talent};
use super::moves::Way;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    Cut,
    Pierce,
    Blunt,
}

/// The damage of a weapon as items store it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Harm {
    pub amount: f32,
    pub kind: DamageKind,
    /// The property "extra penetration", which the item has and not its damage.
    pub penetrates: bool,
}

impl Harm {
    /// `None` if the weapon cannot hit this way.
    pub fn new(code: i64) -> Option<Self> {
        let amount = (code & 0xff) as f32;
        let kind = match code >> 8 & 3 {
            0 => DamageKind::Cut,
            1 => DamageKind::Pierce,
            _ => DamageKind::Blunt,
        };
        (amount > 0.0).then_some(Self {
            amount,
            kind,
            penetrates: false,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Head,
    Body,
    Legs,
}

/// The best speed on foot in meters per second, before [`Rules::swiftness`].
pub const RUN: f32 = 3.0;
/// The middle setting for the speed of combat, which changes nothing.
pub const USUAL_SPEED: i64 = 2;
/// No blow and no shot does more.
pub const LIMIT: f32 = 500.0;
/// Nobody strikes slower than this, whatever hinders them. An estimate.
const SLOWEST: f32 = 0.2;

/// How fast a weapon is, compared with the middle of the strike, by the
/// milliseconds since the order to let go, at a speed of the weapon of 1. It is
/// the same for all weapons, on foot and on a horse.
const THRUST: [[f32; 2]; 17] = [
    [50.0, 0.09],
    [83.0, 0.23],
    [117.0, 0.35],
    [150.0, 0.47],
    [183.0, 0.59],
    [217.0, 0.71],
    [250.0, 0.84],
    [267.0, 0.89],
    [283.0, 0.96],
    [300.0, 1.0],
    [450.0, 1.0],
    [467.0, 0.83],
    [483.0, 0.65],
    [500.0, 0.46],
    [517.0, 0.28],
    [533.0, 0.09],
    [550.0, 0.0],
];
/// What comes after the last line is hardly known: a few late hits of the
/// original had a speed of 0.9.
const OVER: [[f32; 2]; 8] = [
    [200.0, 0.0],
    [217.0, 0.22],
    [233.0, 0.41],
    [250.0, 0.59],
    [267.0, 0.78],
    [283.0, 0.97],
    [300.0, 1.0],
    [350.0, 1.0],
];
/// What each meter per second at which two fighters come closer adds to the
/// speed of a weapon: thrusts at any time, and swings from the side and blows
/// from above by the same milliseconds. A weapon that turns away from the way
/// of a horse gets less.
const CLOSING: f32 = 1.0 / 16.0;
const SIDE_CLOSING: [[f32; 2]; 4] = [
    [333.0, CLOSING],
    [350.0, 0.055],
    [367.0, 0.038],
    [383.0, 0.03],
];
/// For people on foot, whose swings cross the way of a rider who comes.
const FOOT_CLOSING: [[f32; 2]; 5] = [
    [300.0, 0.03],
    [317.0, 0.045],
    [333.0, 0.055],
    [350.0, 0.043],
    [367.0, 0.008],
];
const OVER_CLOSING: [[f32; 2]; 10] = [
    [300.0, 0.03],
    [317.0, 0.01],
    [333.0, 0.0],
    [350.0, -0.014],
    [367.0, -0.029],
    [383.0, -0.038],
    [400.0, -0.055],
    [433.0, -0.055],
    [480.0, -0.04],
    [520.0, -0.03],
];
/// Up to so many degrees to the side a swing of people on foot does all its
/// damage. It loses some at 60 degrees, more if the victim is where the swing
/// ends, and that with a `melee_power` of 1 and of 2, and most at 75 degrees.
/// Behind that nothing was measured on purpose, but four swings of runners at
/// 107 degrees and more did nothing.
const AHEAD: f32 = 45.0;
const ASIDE: f32 = 60.0;
const FAR_ASIDE: f32 = 75.0;
const SWING_BEGINS: [f32; 2] = [0.74, 0.83];
const SWING_ENDS: [f32; 2] = [0.74, 0.35];
const SWING_FAR_ASIDE: f32 = 0.17;
const BEHIND: f32 = 105.0;
/// A couched lance does its damage, and so much more, at this speed in meters
/// per second. It grows with the square of the speed, whatever `melee_power`
/// is.
const COUCHED_MORE: f32 = 2.0;
const COUCHED_SPEED: f32 = 3.0;
/// Soldiers whom a script sends somewhere run at most this fast (instead of
/// [`RUN`]) for some seconds, and then gain speed evenly, in meters per second
/// squared. The original took between 1.9 and 3.1 seconds.
const STARTING: f32 = 2.5;
const STARTING_SECONDS: f32 = 2.5;
const STARTING_GAIN: f32 = 0.58;
/// What a blow gains by the seconds for which it is held back.
const HELD: [[f32; 2]; 3] = [[0.0, 1.0], [0.5, 1.25], [1.1, 1.10]];

/// The value between the points of a line, and that of its ends beyond them.
pub(super) fn along(line: &[[f32; 2]], at: f32) -> f32 {
    let after = line.iter().position(|[x, _]| *x >= at);
    match after {
        Some(0) => line[0][1],
        Some(after) => {
            let ([from, a], [to, b]) = (line[after - 1], line[after]);
            a + (b - a) * (at - from) / (to - from)
        }
        None => line.last().map_or(0.0, |last| last[1]),
    }
}

/// A long weapon in one hand, because the other holds a shield or the reins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grip {
    pub polearm: bool,
    /// Whether it is made for both hands.
    pub both_hands: bool,
}

impl Grip {
    /// The part of its damage that a weapon keeps.
    pub fn harm(self) -> f32 {
        let kind = if self.polearm { 0.72 } else { 0.85 };
        kind * if self.both_hands { 0.9 } else { 1.0 }
    }

    /// What it loses of its speed.
    pub fn slowness(self) -> f32 {
        if self.both_hands { 0.20 } else { 0.15 }
    }
}

/// How a blow meets its victim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landing {
    /// Milliseconds since the order to let go, at a speed of the weapon of 1.
    pub moment: f32,
    /// Degrees from where the striker looks to the victim, positive to the
    /// left.
    pub aside: f32,
    /// Meters per second at which the two come closer.
    pub closing: f32,
    /// Whether the striker rides.
    pub mounted: bool,
}

impl Landing {
    /// In the middle of a strike of somebody who stands still.
    pub const FULL: Self = Self {
        moment: 325.0,
        aside: 0.0,
        closing: 0.0,
        mounted: false,
    };
}

/// What helps or hinders someone who shoots or throws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aid {
    /// The damage of the weapon is multiplied by this.
    pub harm: f32,
    /// So is the energy of the missile.
    pub energy: f32,
}

/// Numbers that are in no file.
#[derive(Debug, Clone)]
pub struct Tuning {
    /// How much one point of armor weakens what gets through it.
    pub armor_point: f32,
    /// The smallest part of its armor that a victim gets; the largest is 1.
    pub armor_low: f32,
    /// The smallest part of its harm that any hit keeps; the largest is 1.
    pub harm_low: f32,
    /// Blows from above do so much more.
    pub over: f32,
    pub strength_point: f32,
    pub power_strike: f32,
    /// For each level of power draw: more damage, and more energy.
    pub power_draw: [f32; 2],
    /// Levels above what the bow needs that still count.
    pub spare_draw: f32,
    pub power_throw: f32,
    /// What is left of bows and thrown weapons on a horse, and what each level
    /// of horse archery adds.
    pub riding: [f32; 2],
    /// What rain leaves of bows and of crossbows.
    pub rain: [f32; 2],
    /// Meters per second of a missile for each point of its weapon.
    pub missile_speed: f32,
    /// What a missile keeps of its harm behind a shield.
    pub behind_shield: f32,
    /// A shield on the back protects like armor: its resistance and this.
    pub back_shield: f32,
    /// For each point of proficiency above 100: how much faster a bow is
    /// drawn, and any other weapon moved.
    pub quickness: [f32; 2],
    /// For each step of the setting for the speed of combat.
    pub speed_step: f32,
    /// What a fighter without any proficiency does, and what each point adds.
    pub proficiency: [f32; 2],
    /// What the second victim of a blow gets: a rider whose horse it has hit,
    /// or, as an estimate, whoever a swing from the side reaches next.
    pub second: f32,
    pub charge_speed: f32,
    /// By part of the body, for blades and for missiles.
    pub parts: [[f32; 2]; 3],
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            armor_point: 0.014,
            armor_low: 0.45,
            harm_low: 0.9,
            over: 1.1,
            strength_point: 0.2,
            power_strike: 0.08,
            power_draw: [0.14, 0.12],
            spare_draw: 4.0,
            power_throw: 0.1,
            riding: [0.8, 0.019],
            rain: [0.9, 0.75],
            missile_speed: 1.2,
            behind_shield: 0.5,
            back_shield: 10.0,
            quickness: [0.0011, 0.0007],
            speed_step: 0.03,
            proficiency: [0.85, 0.0015],
            second: 0.5,
            charge_speed: 6.0,
            parts: [[1.2, 2.1], [1.0, 1.0], [0.9, 0.9]],
        }
    }
}

/// The rules of a module.
#[derive(Debug, Clone)]
pub struct Rules {
    /// By damage kind: what armor takes away, and how much it weakens the
    /// rest.
    soak: [f32; 3],
    reduction: [f32; 3],
    /// Factors for both if the weapon has extra penetration.
    pub penetrating: [f32; 2],
    pub interrupt: f32,
    pub charge: f32,
    pub couched: f32,
    pub fall: f32,
    /// What it takes to shoot through a shield: this much more than it
    /// resists, and then this much for each point.
    pub penetration: [f32; 2],
    pub missile_power: f32,
    pub melee_power: f32,
    pub friction: f32,
    pub crush: f32,
    /// Speed at which a lance or a pike stops a horse.
    pub pike_speed: f32,
    pub rearing: bool,
    /// `can_run_faster_with_skills`: agility and athletics count for more.
    pub runs_faster: bool,
    /// `disable_attack_while_jumping`: nobody on foot begins a blow in the
    /// air.
    pub no_jump_attacks: bool,
    /// `horses_try_running_away`: a horse that has lost its rider runs from
    /// people.
    pub horses_flee: bool,
    pub tuning: Tuning,
}

impl Default for Rules {
    /// The numbers of Native.
    fn default() -> Self {
        Self {
            soak: [0.8, 0.65, 0.5],
            reduction: [1.0, 0.5, 0.75],
            penetrating: [1.0; 2],
            interrupt: 3.0,
            charge: 1.0,
            couched: 0.65,
            fall: 1.0,
            penetration: [30.0, 3.0],
            missile_power: 1.9,
            melee_power: 2.0,
            friction: 0.002,
            crush: 2.4,
            pike_speed: 3.0,
            rearing: true,
            runs_faster: false,
            no_jump_attacks: false,
            horses_flee: false,
            tuning: Tuning::default(),
        }
    }
}

impl Rules {
    pub fn new(module: &Module) -> Self {
        let value = |key: &str, other: f32| {
            let found = module.ini.get(key).and_then(|v| v.parse().ok());
            found.unwrap_or(other)
        };
        let kinds = |name: &str, other: [f32; 3]| {
            let key = |kind| format!("armor_{name}_factor_against_{kind}");
            [
                value(&key("cut"), other[0]),
                value(&key("pierce"), other[1]),
                value(&key("blunt"), other[2]),
            ]
        };
        let d = Self::default();
        Self {
            soak: kinds("soak", d.soak),
            reduction: kinds("reduction", d.reduction),
            penetrating: [
                value("extra_penetration_factor_soak", d.penetrating[0]),
                value("extra_penetration_factor_reduction", d.penetrating[1]),
            ],
            interrupt: value("damage_interrupt_attack_threshold", d.interrupt),
            charge: value("horse_charge_damage_multiplier", d.charge),
            couched: value("couched_lance_damage_multiplier", d.couched),
            fall: value("fall_damage_multiplier", d.fall),
            penetration: [
                value("shield_penetration_offset", d.penetration[0]),
                value("shield_penetration_factor", d.penetration[1]),
            ],
            missile_power: value("missile_damage_speed_power", d.missile_power),
            // The original limits it to this range.
            melee_power: value("melee_damage_speed_power", d.melee_power).clamp(1.0, 2.0),
            friction: value("air_friction_arrow", d.friction),
            // The key is misspelled in the game.
            crush: value("crush_through_treshold", d.crush),
            pike_speed: value("lance_pike_effect_speed", d.pike_speed),
            rearing: value("horses_rear_with_attack", 1.0) > 0.0,
            runs_faster: value("can_run_faster_with_skills", 0.0) > 0.0,
            no_jump_attacks: value("disable_attack_while_jumping", 0.0) > 0.0,
            horses_flee: value("horses_try_running_away", 0.0) > 0.0,
            tuning: d.tuning,
        }
    }

    /// What a blow does more or less by how it meets the victim.
    pub fn landed(&self, way: Way, landing: Landing) -> f32 {
        let Landing {
            moment,
            aside,
            closing,
            mounted,
        } = landing;
        // Swings of riders do not lose anything to the side: those at 75
        // degrees did as much as those at 30. (Some that hit somebody behind
        // the horse did less, see the specification; that is left out.)
        let swing = |aside: f32| match mounted {
            true => (1.0, along(&SIDE_CLOSING, moment), 1.0),
            false => (1.0, along(&FOOT_CLOSING, moment), self.beside(aside)),
        };
        let (speed, gain, more) = match way {
            Way::Thrust => (along(&THRUST, moment), CLOSING, 1.0),
            Way::Over => (
                along(&OVER, moment),
                along(&OVER_CLOSING, moment),
                self.tuning.over,
            ),
            Way::Right => swing(aside),
            Way::Left => swing(-aside),
        };
        // That whoever moves away gets less is not measured.
        (speed + closing * gain).max(0.0).powf(self.melee_power) * more
    }

    /// What is left of a swing at somebody to the side: degrees, positive where
    /// the swing ends.
    fn beside(&self, aside: f32) -> f32 {
        let [one, two] = if aside > 0.0 {
            SWING_ENDS
        } else {
            SWING_BEGINS
        };
        let middle = one + (two - one) * (self.melee_power - 1.0);
        let line = [
            [AHEAD, 1.0],
            [ASIDE, middle],
            [FAR_ASIDE, SWING_FAR_ASIDE],
            [BEHIND, 0.0],
        ];
        along(&line, aside.abs())
    }

    /// The harm of a couched lance before the skills of the rider count.
    pub fn couched(&self, harm: Harm, closing: f32) -> Harm {
        let speed = closing.max(0.0) / COUCHED_SPEED;
        Harm {
            amount: (harm.amount + COUCHED_MORE) * self.couched * speed * speed,
            ..harm
        }
    }

    /// Meters per second that someone who was sent somewhere can reach some
    /// seconds after the start, if `swiftness` is theirs. Whether this also
    /// holds for people who fight is not known.
    pub fn starting(&self, swiftness: f32, seconds: f32) -> f32 {
        let gained = STARTING_GAIN * (seconds - STARTING_SECONDS).max(0.0);
        (STARTING * swiftness + gained).min(RUN * swiftness)
    }

    /// What a blow gains while it is held back, by the seconds since it was
    /// ready. Missiles gain nothing: javelins do the same after 0.05 and after
    /// 1.3 seconds.
    pub fn held(&self, seconds: f32) -> f32 {
        along(&HELD, seconds)
    }

    /// How fast a weapon is moved, compared with its animations. `setting` is
    /// that for the speed of combat, from 0 to 4, and only for melee.
    pub fn quickness(
        &self,
        rating: f32,
        proficiency: f32,
        grip: Option<Grip>,
        bow: bool,
        setting: i64,
    ) -> f32 {
        let point = self.tuning.quickness[usize::from(!bow)];
        let skilled = rating * (1.0 + point * (proficiency - 100.0));
        let speed = skilled - grip.map_or(0.0, Grip::slowness);
        let steps = (setting - USUAL_SPEED) as f32;
        (speed * (1.0 + self.tuning.speed_step * steps)).max(SLOWEST)
    }

    /// What the skills, a horse and rain do to a shot.
    pub fn aid(&self, shot: &Shot, talent: &Talent, mounted: bool, rain: bool) -> Aid {
        let tuning = &self.tuning;
        let (mut harm, mut energy) = (1.0, 1.0);
        if shot.thrown {
            harm += tuning.power_throw * talent.power_throw;
            energy = harm;
        } else if !shot.reloads {
            let levels = talent.power_draw.min(shot.needs + tuning.spare_draw);
            harm += tuning.power_draw[0] * levels;
            energy += tuning.power_draw[1] * levels;
        }
        let [least, level] = tuning.riding;
        let hindered = match (mounted, shot.reloads) {
            (true, false) => least + level * talent.horse_archery,
            _ => 1.0,
        };
        let wet = if rain && !shot.thrown {
            tuning.rain[usize::from(shot.reloads)]
        } else {
            1.0
        };
        Aid {
            harm: harm * hindered * wet,
            energy: energy * hindered * wet,
        }
    }

    /// Meters per second at which a missile starts.
    pub fn missile_speed(&self, shot: &Shot, aid: Aid) -> f32 {
        shot.rating * self.tuning.missile_speed * aid.energy.sqrt()
    }

    /// How fast someone runs, compared with [`RUN`]. `load` is the weight of
    /// everything worn, and that of the drawn weapon once more for every 0.4
    /// meters of its length.
    pub fn swiftness(&self, talent: &Talent, load: f32) -> f32 {
        let [agility, athletics, more, body] = if self.runs_faster {
            [0.3, 1.8, 7.5, 30.0]
        } else {
            [0.49, 2.1, 17.5, 70.0]
        };
        0.9 + (agility * talent.agility + athletics * talent.athletics + more) / (load + body)
    }

    /// Meters per second squared at which someone starts to run. `load` is the
    /// weight of what is worn. They stop as fast.
    pub fn acceleration(&self, talent: &Talent, load: f32) -> f32 {
        let skill = 6.67 * talent.athletics + 2.67 * talent.agility + 5.33;
        350.0 / (load + 70.0) * (1.0 + skill / (load + 40.0))
    }

    /// What is left of a blow behind armor. `luck` holds numbers from 0 to 1.
    pub fn through_armor(&self, harm: Harm, armor: f32, luck: [f32; 3]) -> f32 {
        let from = |low: f32, luck: f32| low + (1.0 - low) * luck;
        let share = [luck[0], luck[1]].map(|l| armor * from(self.tuning.armor_low, l));
        let kind = harm.kind as usize;
        let [soak, reduction] = if harm.penetrates {
            self.penetrating
        } else {
            [1.0; 2]
        };
        let amount = harm.amount * from(self.tuning.harm_low, luck[2]);
        let left = amount - share[0] * self.soak[kind] * soak;
        if left <= 0.0 {
            return 0.0;
        }
        left / (share[1] * self.reduction[kind] * reduction * self.tuning.armor_point).exp()
    }

    pub fn part(&self, part: Part, missile: bool) -> f32 {
        self.tuning.parts[part as usize][usize::from(missile)]
    }

    pub fn skilled(&self, proficiency: f32) -> f32 {
        let [none, point] = self.tuning.proficiency;
        none + point * proficiency
    }

    /// What a missile loses with its speed.
    pub fn slowed(&self, speed: f32, start: f32) -> f32 {
        (speed / start.max(1.0)).max(0.0).powf(self.missile_power)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_say_what_a_blow_does() {
        let pierce = Harm::new(278).unwrap();
        assert_eq!((pierce.amount, pierce.kind), (22.0, DamageKind::Pierce));
        assert_eq!(Harm::new(27).unwrap().kind, DamageKind::Cut);
        assert_eq!(Harm::new(543).unwrap().kind, DamageKind::Blunt);
        assert_eq!(Harm::new(0), None);
    }

    #[test]
    fn armor_stops_cuts_better_than_the_rest() {
        let rules = Rules::default();
        let left = |kind, armor| {
            let harm = Harm {
                amount: 40.0,
                kind,
                penetrates: false,
            };
            rules.through_armor(harm, armor, [0.5, 0.5, 1.0])
        };
        assert_eq!(left(DamageKind::Cut, 0.0), 40.0);
        let [cut, pierce, blunt] =
            [DamageKind::Cut, DamageKind::Pierce, DamageKind::Blunt].map(|k| left(k, 40.0));
        assert!(cut < pierce && pierce < blunt, "{cut} {pierce} {blunt}");
        // 40 - 29 * 0.8 = 16.8, divided by e^0.406.
        assert!((cut - 11.19).abs() < 0.01, "{cut}");
        assert_eq!(left(DamageKind::Cut, 100.0), 0.0);
    }

    #[test]
    fn missiles_lose_harm_with_their_speed() {
        let rules = Rules::default();
        assert!((rules.slowed(50.0, 100.0) - 0.268).abs() < 1e-3);
    }

    #[test]
    fn a_weapon_gains_speed_and_loses_it_again() {
        let rules = Rules::default();
        let close = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b}");
        let landed = |way, moment| {
            let full = Landing::FULL;
            rules.landed(way, Landing { moment, ..full })
        };
        close(landed(Way::Thrust, 183.0), 0.59 * 0.59);
        close(landed(Way::Thrust, 400.0), 1.0);
        close(landed(Way::Thrust, 500.0), 0.46 * 0.46);
        close(landed(Way::Thrust, 600.0), 0.0);
        close(landed(Way::Over, 250.0), 1.1 * 0.59 * 0.59);
        close(landed(Way::Over, 325.0), 1.1);
        close(landed(Way::Left, 150.0), 1.0);
        for (seconds, gain) in [(0.0, 1.0), (0.25, 1.125), (0.5, 1.25), (0.8, 1.175)] {
            close(rules.held(seconds), gain);
        }
        close(rules.held(9.0), 1.1);
    }

    #[test]
    fn a_gallop_counts_for_thrusts_and_swings_but_not_for_chops() {
        let rules = Rules::default();
        let landed = |way, moment, closing| {
            let full = Landing::FULL;
            rules.landed(
                way,
                Landing {
                    moment,
                    closing,
                    ..full
                },
            )
        };
        let near = |ours: f32, speed: f32| assert!((ours - speed * speed).abs() < 1e-3);
        near(landed(Way::Thrust, 310.0, 9.6), 1.6);
        near(landed(Way::Left, 333.0, 9.6), 1.0 + 0.055 * 9.6);
        near(landed(Way::Left, 367.0, 9.6), 1.0 + 0.008 * 9.6);
        let rider = Landing {
            moment: 310.0,
            closing: 9.6,
            mounted: true,
            ..Landing::FULL
        };
        near(rules.landed(Way::Left, rider), 1.6);
        assert!(landed(Way::Over, 400.0, 9.6) < 0.3);
        assert_eq!(landed(Way::Thrust, 60.0, -9.0), 0.0);
    }

    #[test]
    fn swings_lose_harm_where_they_begin_and_more_where_they_end() {
        let rules = Rules::default();
        let landed = |way, aside| {
            let full = Landing::FULL;
            rules.landed(way, Landing { aside, ..full })
        };
        assert_eq!(landed(Way::Right, 45.0), 1.0);
        assert_eq!(landed(Way::Right, 60.0), landed(Way::Left, -60.0));
        assert!(landed(Way::Right, 60.0) < landed(Way::Right, -60.0));
        assert_eq!(landed(Way::Right, 75.0), SWING_FAR_ASIDE);
        assert_eq!(landed(Way::Right, 120.0), 0.0);
        assert_eq!(landed(Way::Thrust, 100.0), 1.0);
        let rider = Landing {
            aside: 75.0,
            mounted: true,
            ..Landing::FULL
        };
        assert_eq!(rules.landed(Way::Right, rider), 1.0);
    }
}

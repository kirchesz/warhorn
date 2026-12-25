//! Blows: what a weapon touches, and what comes of it.

use bevy::math::{Quat, Vec3};

use super::gear::{Proficiency, Weapon};
use super::hands::{KICK_LANDS, KICK_LINGERS};
use super::moves::{Hold, Style, Way};
use super::rules::{DamageKind, Grip, Harm, LIMIT, Landing, Part};
use super::{
    Act, Battle, Event, Fate, Fighter, GUARD_RAISED, Plain, SADDLE, Scenery, Side, Struck,
};

/// Blows from farther aside than this pass a shield and a weapon.
const SHIELD_ANGLE: f32 = 1.4;
const WEAPON_ANGLE: f32 = 1.1;
/// How thick a weapon is, with the hands of its owner.
const THICKNESS: f32 = 0.04;
/// The part of a weapon that hurts begins here.
const EDGE: f32 = 0.35;
/// No part of a body, or of a horse, is farther than this from its middle.
pub(super) const BULK: f32 = 1.6;
/// The shoulders, around which a blow goes up and down.
const SHOULDERS: f32 = 1.4;
/// Bonus against shields of axes, and what each level of the shield skill
/// takes away.
const SPLITTING: f32 = 2.0;
const SHIELD_SKILL: f32 = 0.08;
/// So many of the blows heavy enough to crush do so through a shield on foot;
/// all do through a weapon, and all of a rider.
const CRUSH_SHIELD: f32 = 0.84;
/// What is left of the damage of such a blow behind a shield, and behind a
/// weapon.
const CRUSHED: [f32; 2] = [0.5, 0.7];
/// The chance of a fighter with no hit points to live.
const SURVIVAL: f32 = 0.25;
/// Where a couched lance is held, how far it reaches past the hand, and what
/// it touches to the sides.
const COUCHED: Vec3 = Vec3::new(0.25, 1.35 + SADDLE, -0.3);
/// Charging horses hurt from this speed on.
const CHARGE: f32 = 3.0;

/// A part of a body: a line with a radius, relative to the feet.
struct Limb {
    part: Part,
    from: Vec3,
    to: Vec3,
    radius: f32,
}

const fn limb(part: Part, from: [f32; 3], to: [f32; 3], radius: f32) -> Limb {
    Limb {
        part,
        from: Vec3::new(from[0], from[1], from[2]),
        to: Vec3::new(to[0], to[1], to[2]),
        radius,
    }
}

const ON_FOOT: [Limb; 3] = [
    limb(Part::Head, [0.0, 1.6, -0.05], [0.0, 1.68, -0.05], 0.14),
    limb(Part::Body, [0.0, 1.0, 0.0], [0.0, 1.38, 0.0], 0.21),
    limb(Part::Legs, [0.0, 0.2, 0.0], [0.0, 0.85, 0.0], 0.17),
];
const RIDING: [Limb; 3] = [
    limb(Part::Head, [0.0, 2.25, -0.05], [0.0, 2.33, -0.05], 0.14),
    limb(Part::Body, [0.0, 1.65, 0.0], [0.0, 2.03, 0.0], 0.21),
    limb(Part::Legs, [0.0, 1.0, -0.1], [0.0, 1.5, 0.0], 0.36),
];
const HORSE: [Limb; 3] = [
    limb(Part::Head, [0.0, 1.5, -0.8], [0.0, 1.85, -1.15], 0.17),
    limb(Part::Body, [0.0, 1.15, 0.6], [0.0, 1.2, -0.6], 0.33),
    limb(Part::Legs, [0.0, 0.5, 0.6], [0.0, 0.5, -0.6], 0.2),
];

/// The number of the bone for a part of the body, as the scripts are told it.
/// The engine knows only three parts, so which bone of the original stands for
/// each is an estimate; the head of a horse is its bone 7.
fn bone(part: Part, horse: bool) -> i64 {
    match part {
        Part::Head if horse => 7,
        Part::Head => 9,
        Part::Body => 8,
        Part::Legs => 1,
    }
}

/// Where two lines are closest: how far along each, and how far apart.
fn closest(a: [Vec3; 2], b: [Vec3; 2]) -> (f32, f32, f32) {
    let (u, v, w) = (a[1] - a[0], b[1] - b[0], a[0] - b[0]);
    let (uu, uv, vv) = (u.dot(u).max(1e-9), u.dot(v), v.dot(v).max(1e-9));
    let (uw, vw) = (u.dot(w), v.dot(w));
    let d = uu * vv - uv * uv;
    let s = if d > 1e-9 {
        ((uv * vw - vv * uw) / d).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = ((uv * s + vw) / vv).clamp(0.0, 1.0);
    let s = ((uv * t - uw) / uu).clamp(0.0, 1.0);
    (s, t, (a[0] + u * s).distance(b[0] + v * t))
}

impl Fighter {
    fn limbs(&self) -> &'static [Limb; 3] {
        match (self.is_horse(), self.is_rider()) {
            (true, _) => &HORSE,
            (_, true) => &RIDING,
            _ => &ON_FOOT,
        }
    }

    /// The first part of the body that a line touches, and how far along the
    /// line that is.
    pub(super) fn touched(&self, line: [Vec3; 2], thickness: f32) -> Option<(Part, f32)> {
        // Most of them are far away.
        let middle = (line[0] + line[1]) / 2.0;
        let reach = line[0].distance(line[1]) / 2.0 + BULK;
        if self.chest().distance_squared(middle) > reach * reach {
            return None;
        }
        let turn = Quat::from_rotation_y(-self.yaw);
        let line = line.map(|p| turn * (p - self.feet));
        (self.limbs().iter())
            .filter_map(|limb| {
                let (along, _, distance) = closest(line, [limb.from, limb.to]);
                (distance <= limb.radius + thickness).then_some((limb.part, along, distance))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(part, along, _)| (part, along))
    }

    /// Where the weapon is, from the part that hurts to the tip, if it is
    /// turned towards `yaw`.
    fn blade(&self, yaw: f32, hold: Hold, reach: f32) -> [Vec3; 2] {
        let shoulders = Vec3::Y * (SHOULDERS + if self.is_rider() { SADDLE } else { 0.0 });
        let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(self.pitch);
        let place = |p: Vec3| self.feet + shoulders + turn * (p - shoulders);
        [
            place(hold.hand + hold.along * reach * EDGE),
            place(hold.hand + hold.along * reach),
        ]
    }

    /// The side from which something comes.
    pub(super) fn side(&self, from: Vec3) -> Side {
        let angle = self.aside(from);
        match angle.abs() {
            a if a < 0.8 => Side::Front,
            a if a > 2.4 => Side::Back,
            _ if angle > 0.0 => Side::Left,
            _ => Side::Right,
        }
    }

    /// Whether a blow meets the shield or the weapon. The answer is whether
    /// it is the shield. It goes by where they look, for riders too: in the
    /// original a rider who looked at the striker stopped blows from every
    /// side, although the arm does not turn that far.
    fn stops(&self, from: Vec3, way: Way, attacker: &Weapon) -> Option<bool> {
        let (guard, raised) = match self.act {
            Act::Guard(guard) => (guard, self.time >= GUARD_RAISED),
            Act::Parry(guard) => (guard, true),
            _ => return None,
        };
        let angle = self.aside(from).abs();
        if !raised {
            None
        } else if self.has_shield() {
            (angle < SHIELD_ANGLE).then_some(true)
        } else {
            let armed = self.weapon().item >= 0 || attacker.item < 0;
            (armed && angle < WEAPON_ANGLE && guard == way.answer()).then_some(false)
        }
    }
}

/// A blow that has met someone.
pub(super) struct Blow {
    pub attacker: usize,
    pub victim: usize,
    pub part: Part,
    /// Before armor.
    pub harm: Harm,
    /// Where it comes from.
    pub from: Vec3,
    /// Where it hits.
    pub place: Vec3,
    pub missile: bool,
    /// The item that flew, the arrows for an arrow; -1 if nothing did.
    pub flew: i64,
    pub knocks_down: bool,
    /// Who the scripts hear struck: the horse for a charge.
    pub by: usize,
    /// The item of the weapon, or -1.
    pub weapon: i64,
    /// The bone that the scripts hear of, if it is not that of the part.
    pub bone: Option<i64>,
}

impl Battle {
    /// Moves the weapons of everyone who strikes.
    pub(super) fn strike(&mut self, seconds: f32, scenery: &impl Scenery) {
        for index in self.turns() {
            let fighter = &self.fighters[index];
            if let Act::Kick { landed: false } = fighter.act
                && fighter.is_up()
                && (KICK_LANDS..=KICK_LINGERS).contains(&fighter.time)
            {
                if self.kick(index, scenery) {
                    self.fighters[index].act = Act::Kick { landed: true };
                }
                continue;
            }
            if !fighter.is_up() || fighter.weapon().shot.is_some() {
                continue;
            }
            match fighter.act {
                Act::Release { way, spent } if !spent || fighter.struck.is_some() => {
                    self.swing(index, way, seconds, scenery);
                }
                Act::Free if fighter.is_couched() => self.couched(index, scenery),
                _ => {}
            }
        }
    }

    /// Finds the enemy that a weapon touches first. A blow that has hit someone
    /// already goes on, if it is a swing from the side, to anyone else, and
    /// otherwise only from a horse to its rider.
    fn find(&self, attacker: usize, way: Way, blade: [Vec3; 2]) -> Option<(usize, Part)> {
        let me = &self.fighters[attacker];
        let middle = (blade[0] + blade[1]) / 2.0;
        let reach = blade[0].distance(blade[1]) / 2.0 + BULK;
        (self.near(middle, reach))
            .filter(|(i, f)| {
                let may = match me.struck {
                    None => true,
                    Some((_, rider)) if !way.is_sideways() => rider == Some(*i),
                    // In the original no rider was hit before the horse by a
                    // blow that hit both.
                    Some((first, _)) => *i != first && !(f.is_horse() && f.partner == Some(first)),
                };
                may && self.foes(attacker, *i)
            })
            .filter_map(|(i, f)| {
                let (part, along) = f.touched(blade, THICKNESS)?;
                Some((i, part, along))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, part, _)| (i, part))
    }

    fn swing(&mut self, index: usize, way: Way, seconds: f32, scenery: &impl Scenery) {
        const STEPS: usize = 3;
        let fighter = &self.fighters[index];
        let weapon = fighter.weapon();
        let motion = (self.moves).blow(fighter.style(), way, fighter.is_rider());
        let release = motion.release / self.quickness(index);
        // Where the weapon goes, which for a rider may not be where they look.
        let facing = self.facing(fighter);
        let (to, from) = (fighter.time / release, (fighter.time - seconds) / release);
        let hit = (1..=STEPS).find_map(|step| {
            let progress = from + (to - from) * step as f32 / STEPS as f32;
            if !(motion.danger[0]..=motion.danger[1]).contains(&progress) {
                return None;
            }
            let blade = fighter.blade(facing, motion.hold(progress), weapon.reach);
            let (mut victim, mut part) = self.find(index, way, blade)?;
            let (mut rider, mut together) = (None, None);
            if fighter.struck.is_none() {
                // A blow that meets a rider and the horse at once meets the
                // horse first, even where the rider is nearer.
                if self.fighters[victim].is_rider()
                    && let Some(horse) = self.fighters[victim].partner
                    && let Some((under, _)) = self.fighters[horse].touched(blade, THICKNESS)
                {
                    (victim, part) = (horse, under);
                }
                if self.fighters[victim].is_horse() {
                    rider = self.fighters[victim].partner;
                    together = rider.and_then(|r| {
                        let (part, _) = self.fighters[r].touched(blade, THICKNESS)?;
                        Some((r, part))
                    });
                }
            }
            Some((victim, part, rider, together, progress))
        });
        let Some((victim, part, rider, together, progress)) = hit else {
            let during = to >= motion.danger[0] && from <= motion.danger[1];
            if during && fighter.struck.is_none() && scenery.has_targets() {
                let progress = to.clamp(motion.danger[0], motion.danger[1]);
                let [_, tip] = fighter.blade(facing, motion.hold(progress), weapon.reach);
                if let Some(prop) = scenery.target(fighter.chest(), tip) {
                    self.strike_prop(index, way, prop, tip);
                }
            }
            return;
        };
        let moment = progress * motion.release * 1000.0;
        let striker = &mut self.fighters[index];
        striker.act = Act::Release { way, spent: true };
        // Nobody knows of a third victim.
        let first = striker.struck.is_none();
        let goes_on = first && together.is_none() && (way.is_sideways() || rider.is_some());
        striker.struck = goes_on.then_some((victim, rider));
        // Nobody strikes through a wall.
        let (from, to) = (self.fighters[index].chest(), self.fighters[victim].chest());
        if scenery.obstacle(from, to).is_none() {
            self.meet(index, victim, part, way, moment, first, scenery);
            // Unless a shield or a weapon has stopped it.
            if let Some((rider, part)) = together
                && matches!(self.fighters[index].act, Act::Release { .. })
            {
                self.meet(index, rider, part, way, moment, false, scenery);
            }
        }
    }

    /// A blow ends on a scene prop. That the prop takes the damage of the
    /// weapon without armor, luck or speed is an estimate.
    fn strike_prop(&mut self, index: usize, way: Way, prop: usize, place: Vec3) {
        let Some(harm) = self.harm(index, way) else {
            return;
        };
        let damage = harm.amount * self.against_buildings(index);
        if let Act::Release { spent, .. } = &mut self.fighters[index].act {
            *spent = true;
        }
        self.events.push(Event::PropHit {
            attacker: index,
            prop,
            damage,
            place,
            missile: false,
        });
    }

    /// Weapons with a bonus against shields do more to buildings and catapults.
    pub(super) fn against_buildings(&self, index: usize) -> f32 {
        if self.fighters[index].weapon().breaks_shields {
            1.1
        } else {
            1.0
        }
    }

    /// The speed at which two fighters come together, as it counts for blows:
    /// along the way of the horse, or where someone on foot looks. In the
    /// original all of the speed of a horse counts, even if the victim is 70
    /// degrees to the side.
    fn closing(&self, attacker: usize, victim: usize) -> f32 {
        let (a, v) = (&self.fighters[attacker], &self.fighters[victim]);
        let carrier = a.partner.map_or(a, |horse| &self.fighters[horse]);
        (a.velocity - v.velocity).dot(carrier.forward())
    }

    /// The harm of a weapon in the hands of a fighter, before it counts how the
    /// blow was held back and how it lands.
    pub fn harm(&self, attacker: usize, way: Way) -> Option<Harm> {
        self.harm_times(attacker, way, 1.0)
    }

    /// The same if the blow is stronger or weaker than that. Strength does not
    /// care about it.
    fn harm_times(&self, attacker: usize, way: Way, more: f32) -> Option<Harm> {
        let fighter = &self.fighters[attacker];
        let (weapon, talent) = (fighter.weapon(), &fighter.talent);
        let tuning = &self.rules.tuning;
        let mut harm = weapon.harm(way)?;
        harm.amount *= self.rules.skilled(talent.proficiency(weapon))
            * (1.0 + tuning.power_strike * talent.power_strike)
            * fighter.grip().map_or(1.0, Grip::harm)
            * more;
        harm.amount = (harm.amount + talent.strength * tuning.strength_point).min(LIMIT);
        Some(harm)
    }

    /// The harm of a blow. It does less to the second one that it hits.
    pub fn blow(&self, attacker: usize, way: Way, landing: Landing, first: bool) -> Option<Harm> {
        let fighter = &self.fighters[attacker];
        let tuning = &self.rules.tuning;
        let landed = match fighter.weapon().item {
            // Fists did the same at every moment.
            item if item < 0 && way == Way::Over => tuning.over,
            item if item < 0 => 1.0,
            _ => self.rules.landed(way, landing),
        };
        let share = if first { 1.0 } else { tuning.second };
        let held = self.rules.held(fighter.held_back);
        self.harm_times(attacker, way, held * landed * share)
    }

    /// The damage above which a blow from above with this weapon can crush
    /// through a block of this weight, see "Crushing through a block" in
    /// `docs/specs/combat.md`. The numbers are a fit to the original.
    pub fn crush_limit(&self, weapon: &Weapon, kind: DamageKind, block: f32) -> f32 {
        let points = match kind {
            DamageKind::Cut => 1.0,
            DamageKind::Pierce | DamageKind::Blunt => 2.0 / 3.0,
        };
        let hands = match weapon.proficiency {
            Proficiency::OneHanded => 2.0,
            _ => 1.0,
        };
        self.rules.crush * 12.0 * points * hands * (25.5 + block) / (3.75 + weapon.weight)
    }

    /// How a blow meets someone at a moment as in [`Landing`].
    pub(super) fn landing(&self, attacker: usize, victim: usize, moment: f32) -> Landing {
        let aside = self.fighters[attacker].aside(self.fighters[victim].feet);
        Landing {
            moment,
            aside: aside.to_degrees(),
            closing: self.closing(attacker, victim),
            mounted: self.fighters[attacker].is_rider(),
        }
    }

    /// A blow reaches a body, or what is held before it, at a moment as in
    /// [`Landing`].
    #[allow(clippy::too_many_arguments)]
    fn meet(
        &mut self,
        attacker: usize,
        victim: usize,
        part: Part,
        way: Way,
        moment: f32,
        first: bool,
        scenery: &impl Scenery,
    ) {
        let landing = self.landing(attacker, victim, moment);
        let closing = landing.closing;
        let Some(mut harm) = self.blow(attacker, way, landing, first) else {
            return;
        };
        let from = self.fighters[attacker].feet;
        let weapon = self.fighters[attacker].weapon().clone();
        if let Some(shield) = self.fighters[victim].stops(from, way, &weapon) {
            let other = &self.fighters[victim];
            let block = match &other.gear.shield {
                Some(held) if shield => held.weight,
                _ => other.weapon().weight,
            };
            // What a shield is told of the blow, see [`Event::ShieldHit`].
            let told = match shield && weapon.breaks_shields {
                true => harm.amount * SPLITTING,
                false => harm.amount,
            };
            // A blow from above with the property for it crushes through a
            // block if it is heavy enough: through a weapon always, through a
            // shield mostly, and from horseback always. Measured with horses
            // that stood; at a gallop it is taken to be the same.
            let crushes = weapon.crushes
                && way == Way::Over
                && told > self.crush_limit(&weapon, harm.kind, block)
                && (!shield
                    || self.fighters[attacker].is_rider()
                    || self.random.unit() < CRUSH_SHIELD);
            if !crushes {
                self.stopped(attacker, victim, way, shield, harm.amount, &weapon);
                return;
            }
            harm.amount *= CRUSHED[usize::from(!shield)];
        }
        if self.fighters[victim].is_horse()
            && self.rules.rearing
            && way == Way::Thrust
            && weapon.stops_horses
            && closing > self.rules.pike_speed
            && self.fighters[victim].side(from) == Side::Front
        {
            self.rear(victim);
        }
        let blow = Blow {
            attacker,
            victim,
            part,
            harm,
            from,
            place: self.fighters[victim].part(part),
            missile: false,
            flew: -1,
            knocks_down: weapon.knocks_down && way == Way::Over,
            by: attacker,
            weapon: weapon.item,
            bone: None,
        };
        self.wound(blow, scenery);
    }

    fn rear(&mut self, horse: usize) {
        let horse = &mut self.fighters[horse];
        if horse.act != Act::Rear {
            horse.start(Act::Rear);
            horse.jolt = Some(Vec3::ZERO);
        }
    }

    fn stopped(
        &mut self,
        attacker: usize,
        victim: usize,
        way: Way,
        shield: bool,
        amount: f32,
        weapon: &Weapon,
    ) {
        self.fighters[attacker].start(Act::Stopped {
            way,
            parried: !shield,
        });
        self.events.push(Event::Blocked {
            attacker,
            victim,
            shield,
        });
        let guard = match self.fighters[victim].act {
            Act::Guard(guard) | Act::Parry(guard) => guard,
            _ => way.answer(),
        };
        self.fighters[victim].start(Act::Parry(guard));
        if shield {
            let split = if weapon.breaks_shields {
                SPLITTING
            } else {
                1.0
            };
            self.batter(victim, amount * split, attacker, None);
        }
    }

    /// A shield takes a blow, or the missile with this item. Where the scripts
    /// of the shield have a say, they are asked first, see
    /// [`Event::ShieldHit`].
    pub(super) fn batter(
        &mut self,
        owner: usize,
        amount: f32,
        striker: usize,
        missile: Option<i64>,
    ) {
        if (self.fighters[owner].gear.shield.as_ref()).is_some_and(|s| s.asks) {
            let weapon = self.fighters[striker].weapon().item;
            self.events.push(Event::ShieldHit {
                holder: owner,
                striker,
                damage: amount,
                weapon,
                missile: missile.unwrap_or(-1),
            });
        } else {
            self.wear_shield(owner, self.shield_loss(owner, amount));
        }
    }

    /// The hit points that a shield loses by so much damage.
    pub fn shield_loss(&self, owner: usize, amount: f32) -> f32 {
        let fighter = &self.fighters[owner];
        let skill = (1.0 - SHIELD_SKILL * fighter.talent.shield).max(0.0);
        let shield = fighter.gear.shield.as_ref();
        shield.map_or(0.0, |s| ((amount - s.resistance).max(0.0) * skill).floor())
    }

    /// Takes hit points from the shield of someone, which may break it.
    pub fn wear_shield(&mut self, owner: usize, loss: f32) {
        let fighter = &mut self.fighters[owner];
        if let Some(shield) = &mut fighter.gear.shield {
            shield.hit_points -= loss;
            if shield.hit_points <= 0.0 {
                // Another one that is carried goes to the arm, an estimate.
                fighter.gear.shield = fighter.gear.spare.pop();
                self.events.push(Event::ShieldBroken(owner));
            }
        }
    }

    /// How many hit points a hit takes.
    pub(super) fn damage(&mut self, harm: Harm, armor: f32, part: Part, missile: bool) -> f32 {
        let luck = [(); 3].map(|()| self.random.unit());
        (self.rules.through_armor(harm, armor, luck) * self.rules.part(part, missile))
            .round()
            .min(LIMIT)
    }

    /// Takes hit points away.
    pub(super) fn wound(&mut self, blow: Blow, scenery: &impl Scenery) {
        let victim = &self.fighters[blow.victim];
        let mut armor = match &victim.steed {
            Some(steed) => steed.armor,
            None => victim.gear.armor[blow.part as usize],
        };
        if blow.missile
            && blow.part == Part::Body
            && let Some(shield) = victim.shield_on_back()
            && victim.side(blow.from) == Side::Back
        {
            armor += shield.resistance + self.rules.tuning.back_shield;
        }
        let damage = self.damage(blow.harm, armor, blow.part, blow.missile);
        let damage = (damage * self.spared(blow.victim)).round();
        let struck = Struck {
            victim: blow.victim,
            attacker: Some(blow.by),
            damage,
            weapon: blow.weapon,
            bone: blow
                .bone
                .unwrap_or_else(|| bone(blow.part, self.fighters[blow.victim].is_horse())),
            missile: blow.flew,
            place: blow.place,
        };
        let damage = self.heed(scenery, &struck);
        self.events.push(Event::Hit {
            attacker: blow.attacker,
            victim: blow.victim,
            part: blow.part,
            damage,
            raw: blow.harm.amount,
            kind: blow.harm.kind,
            place: blow.place,
            missile: blow.missile,
        });
        let blunt = blow.harm.kind == DamageKind::Blunt;
        self.hurt_in(scenery, blow.victim, Some(blow.attacker), damage, blunt);
        let interrupt = self.rules.interrupt;
        let victim = &mut self.fighters[blow.victim];
        if !victim.is_up() || victim.is_horse() || damage < interrupt {
            return;
        }
        if matches!(victim.act, Act::Fallen { .. }) {
            return;
        }
        if blow.knocks_down && !victim.is_rider() {
            victim.start(Act::Fallen { from_horse: false });
            return;
        }
        let side = victim.side(blow.from);
        victim.start(Act::Hurt {
            part: blow.part,
            side,
        });
    }

    /// Asks about a hit and returns the damage that it is to do.
    fn heed(&mut self, scenery: &impl Scenery, struck: &Struck) -> f32 {
        let Some(verdict) = scenery.hit(self, struck) else {
            return struck.damage;
        };
        for (index, health) in verdict.health {
            if let Some(fighter) = self.fighters.get_mut(index).filter(|f| f.is_up()) {
                fighter.health = health.clamp(1.0, fighter.full);
            }
        }
        verdict.damage.unwrap_or(struck.damage)
    }

    /// Damage that is no blow and no missile, such as a script deals it.
    pub fn deal(
        &mut self,
        scenery: &impl Scenery,
        victim: usize,
        attacker: Option<usize>,
        damage: f32,
        weapon: i64,
    ) {
        if !self.fighters[victim].is_up() {
            return;
        }
        let struck = Struck {
            victim,
            attacker,
            damage,
            weapon,
            // Damage that a script deals is at no bone.
            bone: 0,
            missile: -1,
            place: self.fighters[victim].chest(),
        };
        let damage = self.heed(scenery, &struck);
        self.hurt_in(scenery, victim, attacker, damage, false);
    }

    /// Takes hit points away, whatever the reason, and asks nobody.
    pub fn hurt(&mut self, index: usize, by: Option<usize>, damage: f32, blunt: bool) {
        self.hurt_in(&Plain, index, by, damage, blunt);
    }

    fn hurt_in(
        &mut self,
        scenery: &impl Scenery,
        index: usize,
        by: Option<usize>,
        damage: f32,
        blunt: bool,
    ) {
        let damage = damage * by.map_or(1.0, |b| self.fighters[b].power);
        let fighter = &mut self.fighters[index];
        if !fighter.is_up() {
            return;
        }
        fighter.health = (fighter.health - damage).max(0.0);
        if fighter.health > 0.0 {
            return;
        }
        let lives = blunt || fighter.is_hero || fighter.spared || self.random.unit() < SURVIVAL;
        let fighter = &mut self.fighters[index];
        fighter.fate = if lives && !fighter.is_horse() {
            Fate::Wounded
        } else {
            Fate::Dead
        };
        fighter.start(Act::Down);
        let (fate, partner) = (fighter.fate, fighter.partner.take());
        let (is_horse, speed) = (fighter.is_horse(), fighter.velocity.length());
        self.events.push(Event::Down {
            victim: index,
            killer: by,
            fate,
        });
        if let Some(by) = by.filter(|_| !is_horse) {
            self.fighters[by].kills += 1;
        }
        let Some(partner) = partner else { return };
        self.fighters[partner].partner = None;
        self.fighters[partner].lost_rider = !is_horse;
        if is_horse {
            // The rider falls with it.
            let rider = &mut self.fighters[partner];
            rider.start(Act::Fallen { from_horse: true });
            rider.velocity = Vec3::ZERO;
            self.events.push(Event::Dismounted {
                rider: partner,
                horse: index,
            });
            let fall = (speed * 1.2 * self.rules.fall * self.spared(partner)).round();
            let struck = Struck {
                victim: partner,
                attacker: by,
                damage: fall,
                weapon: -1,
                bone: 0,
                missile: -1,
                place: self.fighters[partner].chest(),
            };
            let fall = self.heed(scenery, &struck);
            self.hurt_in(scenery, partner, by, fall, true);
        }
    }

    /// The harm of the weapon in the hand if it is couched, by the speed at
    /// which it meets someone. Neither strength nor the grip counts. That this
    /// is the speed of both and not only that of the horse is not measured.
    pub fn couched_harm(&self, index: usize, closing: f32) -> Option<Harm> {
        let (weapon, talent) = (self.fighters[index].weapon(), &self.fighters[index].talent);
        let mut harm = self.rules.couched(weapon.thrust?, closing);
        harm.amount *= self.rules.skilled(talent.proficiency(weapon))
            * (1.0 + self.rules.tuning.power_strike * talent.power_strike);
        harm.amount = harm.amount.min(LIMIT);
        Some(harm)
    }

    /// A lance under the arm hits whatever it runs into.
    fn couched(&mut self, index: usize, scenery: &impl Scenery) {
        let fighter = &self.fighters[index];
        let weapon = fighter.weapon();
        let turn =
            Quat::from_rotation_y(self.facing(fighter)) * Quat::from_rotation_x(fighter.pitch);
        let place = |ahead: f32| fighter.feet + turn * (COUCHED + Vec3::NEG_Z * ahead);
        let blade = [place(weapon.reach * 0.6), place(weapon.reach)];
        let Some((victim, part)) = self.find(index, Way::Thrust, blade) else {
            return;
        };
        let weapon = weapon.clone();
        let Some(harm) = self.couched_harm(index, self.closing(index, victim)) else {
            return;
        };
        let from = fighter.feet;
        let shielded = self.fighters[victim].stops(from, Way::Thrust, &weapon) == Some(true);
        self.fighters[index].start(Act::Stopped {
            way: Way::Thrust,
            parried: false,
        });
        if shielded {
            self.stopped(index, victim, Way::Thrust, true, harm.amount, &weapon);
        } else {
            let blow = Blow {
                attacker: index,
                victim,
                part,
                harm,
                from,
                place: self.fighters[victim].part(part),
                missile: false,
                flew: -1,
                knocks_down: true,
                by: index,
                weapon: weapon.item,
                bone: None,
            };
            self.wound(blow, scenery);
        }
    }

    /// Horses run over those who stand in their way.
    pub(super) fn trample(&mut self, scenery: &impl Scenery) {
        for index in 0..self.fighters.len() {
            let horse = &self.fighters[index];
            let speed = horse.velocity.dot(horse.forward());
            let Some(rider) = horse.partner.filter(|_| horse.is_horse()) else {
                continue;
            };
            if !horse.is_up() || speed < CHARGE {
                continue;
            }
            let charge = horse.steed.as_ref().map_or(0.0, |s| s.charge);
            let front = horse.feet + Vec3::Y * 0.8;
            let line = [front, front + horse.forward() * 1.25];
            let (team, forward, velocity) = (horse.team, horse.forward(), horse.velocity);
            let victims: Vec<usize> = (self.near(front, 1.25 + BULK))
                .filter(|(_, f)| {
                    let on_foot = f.is_up() && !f.is_horse() && !f.is_rider();
                    on_foot && f.trampled == 0.0 && self.are_enemies(team, f.team)
                })
                .filter(|(_, f)| f.touched(line, 0.3).is_some())
                .map(|(i, _)| i)
                .collect();
            for victim in victims {
                let tuning = &self.rules.tuning;
                let ratio = (speed / tuning.charge_speed).powf(self.rules.melee_power);
                let harm = Harm {
                    amount: charge * ratio * self.rules.charge,
                    kind: DamageKind::Blunt,
                    penetrates: false,
                };
                let other = &mut self.fighters[victim];
                other.trampled = 1.5;
                let side = Quat::from_rotation_y(-0.6) * forward;
                other.jolt = Some(side * speed * 0.5);
                let blow = Blow {
                    attacker: rider,
                    victim,
                    part: Part::Body,
                    harm,
                    from: front,
                    place: self.fighters[victim].chest(),
                    missile: false,
                    flew: -1,
                    knocks_down: speed > CHARGE * 1.5,
                    // The scripts of Diplomacy look for the horse here.
                    by: index,
                    weapon: -1,
                    bone: None,
                };
                self.wound(blow, scenery);
                self.fighters[index].jolt = Some(velocity * 0.75);
            }
        }
    }

    /// The style and the kind of blow, for showing it.
    pub fn style_of(&self, index: usize) -> (Style, bool) {
        let fighter = &self.fighters[index];
        (fighter.style(), fighter.is_rider())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_know_their_distance() {
        let x = [Vec3::ZERO, Vec3::X * 2.0];
        let above = [Vec3::new(1.0, 1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)];
        let (s, t, distance) = closest(x, above);
        assert_eq!((s, t, distance), (0.5, 0.5, 1.0));
        let (_, _, distance) = closest(x, [Vec3::X * 5.0, Vec3::X * 7.0]);
        assert_eq!(distance, 3.0);
    }

    #[test]
    fn a_line_finds_the_part_it_touches() {
        let fighter = Fighter::new(
            super::super::Talent::default(),
            super::super::Gear::default(),
            0,
            Vec3::new(5.0, 0.0, 5.0),
            1.0,
        );
        let at = |height: f32| {
            let from = Vec3::new(5.0, height, 6.0);
            fighter
                .touched([from, from - Vec3::Z * 2.0], 0.0)
                .map(|t| t.0)
        };
        assert_eq!(at(1.65), Some(Part::Head));
        assert_eq!(at(1.2), Some(Part::Body));
        assert_eq!(at(0.5), Some(Part::Legs));
        assert_eq!(at(2.5), None);
    }
}

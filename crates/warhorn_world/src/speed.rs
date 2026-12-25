//! How fast parties are, how far they see and how strong they are.
//!
//! The original computes all of this in its engine, and no file says how. The
//! speed was measured in version 1.174 with the module of `script reference`;
//! `docs/measurements` has the log. How far parties see is still an estimate,
//! except that each level of Spotting adds 10 percent.

use warhorn_data::Module;
use warhorn_script::Machine;

use crate::map::is_forest;
use crate::parties::{Party, Stack};
use crate::paths::Point;
use crate::troops::{Levels, is_goods, is_horse};
use crate::windows::companions;
use crate::{MAIN_PARTY, PLAYER, Troop, World, battles};

/// The law of the speed, measured, `docs/specs/world-map.md`:
/// `SPEED × pace × skill × morale / (ln(CROWD + size) × load)`.
const SPEED: f32 = 2.6;
/// The way that parties made was this much shorter than the law says. Measured,
/// and nobody knows why.
const WAY_MADE: f32 = 0.9735;
const CROWD: f32 = 16.0;
/// The pace of one member is `PACE × (PACE_BASE + skill)`, with the athletics
/// of walkers and the riding of riders, who count as some levels higher, as
/// heroes do.
const PACE: f32 = 0.2855;
const PACE_BASE: f32 = 25.0;
const RIDER_LEVELS: f32 = 5.0;
const HERO_LEVELS: f32 = 1.25;
/// A party goes mostly at its average pace, and partly at that of its slowest.
const SLOWEST_SHARE: f32 = 0.2;
/// How much a prisoner counts in the size of the party.
const PRISONER: f32 = 0.5;
/// Morale moves the speed evenly between these, from 0 to 100.
const MORALE: [f32; 2] = [0.975, 1.025];
/// What each kilogram that a carrier has to carry adds to the load, and what
/// carries besides the members: each spare horse as so many of them, and some
/// more.
const LOAD_PER_KILO: f32 = 0.007;
const HORSE_CARRIES: i64 = 4;
const CARRIERS_BESIDES: i64 = 3;
/// Kilograms of one unit of goods in the flags of a party, and where they are.
const GOODS_UNIT: f32 = 50.0;
const GOODS_SHIFT: u32 = 48;
const PATHFINDING_GAIN: f32 = 0.03;
const SPOTTING_GAIN: f32 = 0.1;
const FOREST: f32 = 0.7;
const NIGHT: f32 = 0.6;
const NIGHT_SIGHT: f32 = 0.6;
const FOREST_SIGHT: f32 = 0.7;

/// What the campaign takes from `module.ini` and the skills of the module.
#[derive(Debug, Clone)]
pub struct Rules {
    pub seeing_range: f32,
    /// The corners of the part of the map where parties travel.
    pub bounds: [Point; 2],
    /// How much faster than usual the player, the other heroes and the
    /// soldiers of the player learn in battles.
    pub experience: [f32; 3],
    /// The least hit points with which the player and another hero can still
    /// fight.
    pub wounded: [i64; 2],
    pub levels: Levels,
    /// What the experience that an upgrade needs is multiplied by.
    upgrade_scale: f32,
    /// How many soldiers the leader can have without any skill, and how many
    /// more each level of leadership adds; and the prisoners per level of
    /// prisoner management. Only for a module that has no scripts for them.
    companions: Option<[i64; 2]>,
    prisoners: Option<i64>,
    leadership: Option<usize>,
    prisoner_management: Option<usize>,
    pathfinding: Option<usize>,
    spotting: Option<usize>,
    athletics: Option<usize>,
    riding: Option<usize>,
}

/// What the speed of a party on open ground by day is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speed {
    /// The pace of its members together.
    pub pace: f32,
    pub pathfinding: i64,
    pub morale: i64,
    pub members: i64,
    pub prisoners: i64,
    /// Horses in the bags of the hero who leads that nobody rides.
    pub spare_horses: i64,
    /// Kilograms of goods.
    pub goods: f32,
}

impl Speed {
    /// How large the party is for the law: prisoners count half, and so do
    /// spare horses, of which an odd one is left out.
    pub fn size(&self) -> f32 {
        self.members as f32 + PRISONER * self.prisoners as f32 + (self.spare_horses / 2) as f32
    }

    /// What the goods divide the speed by.
    pub fn load(&self) -> f32 {
        let carriers = self.members + HORSE_CARRIES * self.spare_horses + CARRIERS_BESIDES;
        1.0 + LOAD_PER_KILO * self.goods / carriers as f32
    }

    /// Units of the map that the party covers in an hour.
    pub fn units(&self) -> f32 {
        let skill = 1.0 + PATHFINDING_GAIN * self.pathfinding as f32;
        let part = self.morale.clamp(0, 100) as f32 / 100.0;
        let morale = MORALE[0] + (MORALE[1] - MORALE[0]) * part;
        SPEED * WAY_MADE * self.pace * skill * morale / ((CROWD + self.size()).ln() * self.load())
    }
}

impl Rules {
    pub fn new(module: &Module) -> Self {
        let number = |key: &str, usual: f32| {
            let value = module.ini.get(key).and_then(|v| v.parse().ok());
            value.unwrap_or(usual)
        };
        let skill = |id: &str| module.skills.iter().position(|s| s.id == id);
        Self {
            seeing_range: number("seeing_range", 6.5),
            bounds: [
                [number("map_min_x", -180.0), number("map_min_y", -145.0)],
                [number("map_max_x", 180.0), number("map_max_y", 145.0)],
            ],
            experience: [
                number("player_xp_multiplier", 2.0),
                number("hero_xp_multiplier", 2.0),
                number("regulars_xp_multiplier", 3.0),
            ],
            wounded: [
                number("player_wounded_treshold", 5.0) as i64,
                number("hero_wounded_treshold", 15.0) as i64,
            ],
            levels: Levels::new(module),
            upgrade_scale: number("level_boundary_multiplier", 1.0).max(0.0),
            companions: module
                .ini
                .number("base_companion_limit")
                .map(|base| [base as i64, number("skill_leadership_bonus", 0.0) as i64]),
            prisoners: (module.ini.number("skill_prisoner_management_bonus")).map(|v| v as i64),
            leadership: skill("skl_leadership"),
            prisoner_management: skill("skl_prisoner_management"),
            pathfinding: skill("skl_pathfinding"),
            spotting: skill("skl_spotting"),
            athletics: skill("skl_athletics"),
            riding: skill("skl_riding"),
        }
    }

    /// What an upgrade needs where a module asks for `needed`.
    pub fn upgrade_cost(&self, needed: i64) -> i64 {
        ((needed as f64 * f64::from(self.upgrade_scale)) as i64).max(1)
    }

    pub fn is_inside(&self, [x, y]: Point) -> bool {
        let [low, high] = self.bounds;
        (low[0]..=high[0]).contains(&x) && (low[1]..=high[1]).contains(&y)
    }
}

/// What one soldier adds to the strength of a party, as Native's own scripts
/// count it.
pub(crate) fn strength(troop: &Troop) -> f32 {
    let level = (troop.level + 4) as f32;
    (level * level / 50.0).max(1.0)
}

/// What the leader of the party adds to party skills.
fn leader_bonus(level: i64) -> i64 {
    match level {
        ..=1 => 0,
        2..=4 => 1,
        5..=7 => 2,
        8..=9 => 3,
        _ => 4,
    }
}

/// The flag of a skill that counts for the whole party.
const PARTY_SKILL: i64 = 0x10;

/// Asks the module what books of reference add to the skills of the heroes of
/// the player. The original asks whenever it needs a skill; Warhorn asks every
/// hour and when a window opens or closes, and keeps the answers.
pub fn read_books(machine: &mut Machine<World>) {
    if (machine.program.script("game_get_skill_modifier_for_troop")).is_none() {
        return;
    }
    let world = &machine.host;
    let skills: Vec<i64> = (world.module.skills.iter().enumerate())
        .filter_map(|(number, s)| (s.flags & PARTY_SKILL != 0).then_some(number as i64))
        .collect();
    let mut found = Vec::new();
    for troop in companions(world) {
        for &skill in &skills {
            let name = "game_get_skill_modifier_for_troop";
            let levels = battles::call(machine, name, &[troop, skill]).unwrap_or(0);
            if levels != 0 {
                found.push([troop, skill, levels]);
            }
        }
    }
    machine.host.book_skills = found;
}

impl World {
    /// The limit of the soldiers, or of the prisoners, of the player by the
    /// numbers of `module.ini`, if it names them. Whether the original counts
    /// the leader among them is not known.
    pub(crate) fn limit_of_the_leader(&self, prisoners: bool) -> Option<i64> {
        let level = |skill: Option<usize>| skill.map_or(0, |s| self.skill_with_books(PLAYER, s));
        if prisoners {
            let each = self.rules.prisoners?;
            Some(each.saturating_mul(level(self.rules.prisoner_management)))
        } else {
            let [base, each] = self.rules.companions?;
            let more = each.saturating_mul(level(self.rules.leadership));
            Some(base.saturating_add(more))
        }
    }

    /// Whether a troop is too hurt to fight and to use its party skills. The
    /// thresholds of `module.ini` are hit points, not percent.
    pub fn is_wounded(&self, troop: i64) -> bool {
        let least = self.rules.wounded[usize::from(troop != PLAYER)];
        self.troop(troop).is_ok_and(|t| t.hit_points()[0] < least)
    }

    /// A skill of a troop with what books add to it.
    pub fn skill_with_books(&self, troop: i64, skill: usize) -> i64 {
        let own = self.troop(troop).ok();
        let own = own.and_then(|t| t.skills.get(skill).copied()).unwrap_or(0);
        let added = self.book_skills.iter();
        let added = added.filter(|[t, s, _]| *t == troop && *s == skill as i64);
        own + added.map(|[.., levels]| levels).sum::<i64>()
    }

    /// The level of a party skill: that of the best hero who is well, or of
    /// whoever leads the party.
    pub fn party_skill(&self, party: &Party, skill: usize) -> i64 {
        let heroes = (party.members.iter().enumerate())
            .filter_map(|(at, s)| Some((at, s.troop, self.troop(s.troop).ok()?)))
            .filter(|(at, id, t)| (*at == 0 || t.is_hero()) && !self.is_wounded(*id))
            .map(|(_, id, _)| id);
        let level = |id: i64| self.skill_with_books(id, skill);
        let best = heroes.map(level).max().unwrap_or(0);
        let leader = party.members.first();
        best + leader.map_or(0, |s| leader_bonus(level(s.troop)))
    }

    /// The pace of one member. Agility, the weight of armor and the speed of
    /// the horse do not count.
    fn member_pace(&self, troop: &Troop) -> f32 {
        let rides = troop.rides(&self.module);
        let skill = if rides {
            self.rules.riding
        } else {
            self.rules.athletics
        };
        let skill = skill
            .and_then(|s| troop.skills.get(s))
            .copied()
            .unwrap_or(0);
        let mut levels = PACE_BASE + skill as f32;
        if rides {
            levels += RIDER_LEVELS;
        }
        if troop.is_hero() {
            levels += HERO_LEVELS;
        }
        PACE * levels
    }

    /// The horses that nobody rides and the kilograms of goods in the bag of
    /// the hero who leads. Bags of other heroes are left out: whether they
    /// count was not measured.
    fn baggage(&self, party: &Party) -> (i64, f32) {
        let leader = party.members.first();
        let leader = leader.and_then(|s| self.troop(s.troop).ok());
        let Some(leader) = leader.filter(|t| t.is_hero()) else {
            return (0, 0.0);
        };
        let (mut horses, mut goods) = (0, 0.0);
        for slot in leader.bag.iter().flatten() {
            let Ok(item) = self.item(slot.item) else {
                continue;
            };
            if is_horse(item) {
                horses += 1;
            } else if is_goods(item) {
                goods += item.weight;
            }
        }
        // Who has none to wear rides one of those in the bag.
        if horses > 0 && !leader.wears_a_horse(&self.module) {
            horses -= 1;
        }
        (horses, goods)
    }

    /// What the speed of a party is made of.
    pub fn speed_parts(&self, party: &Party) -> Speed {
        let (mut sum, mut all, mut slowest) = (0.0, 0, f32::INFINITY);
        for Stack { troop, count, .. } in party.members.iter().chain(&party.prisoners) {
            let Ok(troop) = self.troop(*troop) else {
                continue;
            };
            if *count > 0 {
                let pace = self.member_pace(troop);
                sum += pace * *count as f32;
                all += count;
                slowest = slowest.min(pace);
            }
        }
        let pace = if all > 0 {
            (1.0 - SLOWEST_SHARE) * sum / all as f32 + SLOWEST_SHARE * slowest
        } else {
            PACE * PACE_BASE
        };
        let (spare_horses, goods) = self.baggage(party);
        let carried = (party.flags >> GOODS_SHIFT) & 0xff;
        Speed {
            pace,
            pathfinding: (self.rules.pathfinding).map_or(0, |s| self.party_skill(party, s)),
            morale: party.morale,
            members: party.size(),
            prisoners: party.prisoners.iter().map(|s| s.count).sum(),
            spare_horses,
            goods: goods + GOODS_UNIT * carried as f32,
        }
    }

    /// Units of the map that a party covers in an hour, by day on open ground,
    /// before the script of Diplomacy that changes it.
    pub fn speed(&self, party: &Party) -> f32 {
        self.speed_parts(party).units()
    }

    /// What the ground and the hour leave of the speed.
    pub fn conditions(&self, [x, y]: Point) -> f32 {
        let ground = match self.map.at(x, y) {
            Some((terrain, _)) if is_forest(terrain) => FOREST,
            _ => 1.0,
        };
        if self.realm.is_night() {
            ground * NIGHT
        } else {
            ground
        }
    }

    /// Units of the map that a party covers in an hour where it is now.
    pub fn pace(&self, party: &Party) -> f32 {
        party.course.speed * self.conditions(party.place())
    }

    /// How far a party sees by day.
    pub(crate) fn sight(&self, party: &Party) -> f32 {
        let skill = (self.rules.spotting).map_or(0, |s| self.party_skill(party, s));
        self.rules.seeing_range * (1.0 + SPOTTING_GAIN * skill as f32)
    }

    /// How much of it is left for a party that stands at `place`.
    pub(crate) fn haze(&self, [x, y]: Point) -> f32 {
        let forest = self.map.at(x, y).is_some_and(|(t, _)| is_forest(t));
        let forest = if forest { FOREST_SIGHT } else { 1.0 };
        let night = if self.realm.is_night() {
            NIGHT_SIGHT
        } else {
            1.0
        };
        forest * night
    }

    /// The strength of every party together with those attached to it.
    pub(crate) fn strengths(&self) -> Vec<f32> {
        let mut out = vec![0.0; self.parties.len()];
        for (id, party) in self.parties.iter().enumerate() {
            let Some(party) = party else { continue };
            let own: f32 = (party.members.iter())
                .filter_map(|s| {
                    let troop = self.troop(s.troop).ok()?;
                    Some(strength(troop) * (s.count - s.wounded) as f32)
                })
                .sum();
            out[id] += own;
            if let Some(host) = usize::try_from(party.attached_to).ok()
                && let Some(host) = out.get_mut(host)
            {
                *host += own;
            }
        }
        out
    }

    /// The party of the player, unless a script removed it.
    pub fn main_party(&self) -> Option<&Party> {
        self.party(MAIN_PARTY).ok()
    }
}

//! A battle as a mission template describes it: who comes where, what the
//! scripts do in the meantime, and who stands where when a group is told to.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use bevy::prelude::*;
use warhorn_render::{costs, to_bevy_vec};
use warhorn_script::MISSION_START;
use warhorn_script::{Patience, Position, Schedule};
use warhorn_world::agents::{DIVISIONS, Orders, TEAMS, order};
use warhorn_world::cues::Source;
use warhorn_world::stage;
use warhorn_world::{Dress, MAIN_PARTY, NOBODY, PLAYER, World};

use crate::battle::{Battle, Event, Fate, Struck, Verdict};
use crate::fight::note;
use crate::nav::Paths;
use crate::props::{self, Campaign, from_bevy, standing};
use crate::walker::{Build, Limits, Solid};
use crate::{Catalog, LoadedScene};

/// Events of mission templates, by the number of their trigger.
/// Steps of a trigger in one tick. A thousand fighters or so need no more; the
/// triggers of greater battles that compare everyone with everyone go on in the
/// next ticks. About 10 ms, and then 2 ms per tick.
const PATIENCE: Patience = Patience {
    first: 1_500_000,
    then: 200_000,
};
const BEFORE_START: f32 = -19.0;
const ON_SPAWN: f32 = -25.0;
const ON_DOWN: f32 = -26.0;
/// An agent is hit; the answer is the damage that it takes.
const ON_HIT: f32 = -28.0;
const ON_ANSWER: f32 = -8.0;
const ON_TAB: f32 = -21.0;
const ON_BAG: f32 = -22.0;
const ON_EDGE: f32 = -30.0;
/// So close to the ground a missile has hit it and not something that stands.
const GROUND: f32 = 0.2;
const AFTER_START: f32 = -20.0;
const ON_WINDOW: f32 = -24.0;
/// An agent gets on a horse. Riders who appear in the saddle did not set it
/// off in the original.
const ON_MOUNT: f32 = -55.0;
/// An agent gets off its horse, or the horse falls under it.
const ON_DISMOUNT: f32 = -56.0;
/// An agent puts away what it had in a hand.
const ON_PUT_AWAY: f32 = -58.0;

/// Flags of mission templates.
const PRACTICE: i64 = 0x1;
const BATTLE: i64 = 0x2;

/// Flags of the places where troops appear.
/// Those who live in the scene stand here, and the player may arrive here.
const RESIDENTS: i64 = 0x4;
const DEFENDERS: i64 = 0x40;
const ATTACKERS: i64 = 0x80;
const VISITORS: i64 = 0x10;
const TEAM_SHIFT: u32 = 12;
const TEAM_MASK: i64 = 0xf;
/// Leaves the horse behind.
const WITHOUT_HORSE: i64 = 0x100;

/// Meters between neighbors in a line, and between lines.
const SPACING: f32 = 1.5;
const RIDER_SPACING: f32 = 2.8;
/// Lines are at most this long.
const LONGEST_LINE: usize = 20;
/// Armies start this far from the middle of scenes without entry points.
const APART: f32 = 45.0;
/// Paces of an order to advance or to fall back.
const PACES: f32 = 10.0;
/// Seconds between looking after the lines.
const ARRANGING: f32 = 0.5;
/// The scene of a troop, and the entry point where it stands.
const HOME_SCENE: i64 = 0xffff;
const HOME_ENTRY: u32 = 16;
/// Whoever comes this near to the edge of the scene leaves it, in meters.
const EDGE: f32 = 1.5;
/// A script cannot call more than this at once.
const MOST_ARRIVALS: i64 = 200;
/// Seconds after the last enemy is gone until the battle ends, if no script
/// ends it before.
const PEACE: f32 = 8.0;

/// What a battle is made of.
#[derive(Resource, Debug, Clone)]
pub struct Muster {
    /// The number of the mission template.
    pub template: usize,
    /// Troops and their numbers, for the defenders (or the first side) and
    /// for the attackers.
    pub sides: [Vec<(i64, u32)>; 2],
    /// The parties that the troops belong to.
    pub parties: [i64; 2],
    /// Which side the player is on, as the first of its troops.
    pub player: Option<usize>,
    /// How many fight at the same time; the others come later.
    pub size: usize,
    pub seed: u64,
    /// What the campaign says, unless the battle was put together by hand.
    pub cast: Option<Cast>,
}

/// Who takes part in a mission of the campaign.
#[derive(Debug, Clone, Default)]
pub struct Cast {
    /// Troops by the spawn record at which scripts have put them.
    pub visitors: BTreeMap<i64, Vec<i64>>,
    /// Those who live in the scene, by entry point.
    pub residents: Vec<(i64, i64)>,
    /// Troops with their parties, for the defenders and the attackers.
    pub armies: [Vec<(i64, i64)>; 2],
    /// The party of the player.
    pub own: Vec<(i64, i64)>,
    /// Where the player arrives.
    pub entry: i64,
    /// What scripts have changed about what is worn, by spawn record.
    pub dress: BTreeMap<i64, Dress>,
    /// Whether the teams are enemies.
    pub is_battle: bool,
    /// The troop that the player plays.
    pub player: i64,
}

impl Muster {
    /// The mission in a scene that the scripts have asked for.
    pub fn called(world: &World, scene: usize, entry: Option<u32>, size: usize, seed: u64) -> Self {
        let mission = &world.realm.mission;
        let template = mission.template.and_then(|t| usize::try_from(t).ok());
        let template = template.unwrap_or(0);
        let kind = world.module.missions.get(template);
        let flags = kind.map_or(0, |m| m.flags);
        let place = scene as i64;
        let visitors = (mission.visitors.iter())
            .filter(|((scene, _), _)| *scene == place)
            .map(|((_, record), troops)| (*record, troops.clone()));
        let residents = (0..)
            .zip(&world.module.troops)
            .filter(|(_, t)| t.scene > 0 && t.scene & HOME_SCENE == place)
            .map(|(id, t)| (t.scene >> HOME_ENTRY, id));
        let needs_armies = kind
            .is_some_and(|m| (m.spawns.iter()).any(|s| s.values[1] & (DEFENDERS | ATTACKERS) != 0));
        let (armies, mine) = if needs_armies {
            world.armies()
        } else {
            Default::default()
        };
        let id = template as i64;
        let dress = mission.dress.range((id, i64::MIN)..=(id, i64::MAX));
        Self {
            template,
            sides: Default::default(),
            parties: [NOBODY; 2],
            player: Some(mine),
            size,
            seed,
            cast: Some(Cast {
                visitors: visitors.collect(),
                residents: residents.collect(),
                armies,
                own: world.line_up(&[MAIN_PARTY]),
                entry: entry.map_or(mission.entry, i64::from),
                dress: dress.map(|((_, record), d)| (*record, d.clone())).collect(),
                is_battle: mission.is_battle || flags & (PRACTICE | BATTLE) != 0,
                player: world.player_troop,
            }),
        }
    }
}

/// What a place of a mission template does to what people wear there.
#[derive(Debug, Clone, Default)]
pub struct Attire {
    /// See [`crate::outfit`].
    pub flags: i64,
    pub items: Vec<i64>,
}

/// A place where troops appear.
struct Record {
    entry: i64,
    team: i64,
    side: usize,
    on_foot: bool,
    /// In units of the module, see [`warhorn_world::agents::Field::heads`].
    count: i64,
    /// Troops with their parties.
    visitors: Vec<(i64, i64)>,
    attire: Option<Attire>,
}

/// Someone who is about to appear.
#[derive(Debug, Clone)]
pub struct Recruit {
    pub troop: i64,
    pub team: i64,
    pub party: i64,
    pub entry: i64,
    pub on_foot: bool,
    pub is_player: bool,
    pub feet: Vec3,
    pub yaw: f32,
    pub seed: u32,
    /// `None` for battles that were put together by hand.
    pub attire: Option<Attire>,
    /// A script has spawned them.
    pub scripted: Option<Scripted>,
}

/// What is already known of someone whom a script has spawned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scripted {
    /// The number that the scripts have been given.
    pub agent: usize,
    /// The item of the horse.
    pub horse: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The team that is left, if only one is.
    pub winner: Option<i64>,
    pub seconds: f32,
}

/// A group that was told to stand somewhere.
struct Line {
    number: u32,
    middle: Vec3,
    yaw: f32,
    /// Everyone stays where they were.
    places: Option<HashMap<usize, Vec3>>,
}

/// What the scripts have said about hits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hits {
    pub asked: u64,
    /// How often they answered with another damage.
    pub changed: u64,
    /// The last of those: victim, attacker, damage and what it became.
    pub last: Option<[i64; 4]>,
    /// How often they gave someone other hit points meanwhile, as they do for
    /// more damage than the hit itself.
    pub wounded: u64,
}

#[derive(Resource)]
pub struct Mission {
    pub hits: Hits,
    muster: Muster,
    schedule: Schedule,
    records: Vec<Record>,
    lines: HashMap<(i64, i64), Line>,
    arranging: f32,
    /// Where each team came from.
    homes: HashMap<i64, Vec3>,
    started: bool,
    /// Seconds since it began, and whether the scripts have been told that it
    /// has started.
    age: f64,
    opened: bool,
    /// How many have come to each side.
    recruited: [u32; 2],
    quiet: f32,
    pub outcome: Option<Outcome>,
    /// Events that the template has triggers for.
    events: Vec<f32>,
    /// Whether nobody is really hurt.
    pub is_practice: bool,
    has_player: bool,
    entries: HashMap<i64, (Vec3, f32)>,
    outdoors: bool,
}

/// Finds a mission template by `mst_name` or `name`.
pub fn find_template(catalog: &Catalog, name: &str) -> Option<usize> {
    let bare = |id: &str| id.to_lowercase().trim_start_matches("mst_").to_owned();
    let wanted = bare(name);
    let missions = &catalog.module.missions;
    missions.iter().position(|m| bare(&m.id) == wanted)
}

impl Mission {
    /// Tells the scripts about the mission. The scene must have been entered.
    pub fn new(
        campaign: &mut Campaign,
        catalog: &Catalog,
        loaded: &LoadedScene,
        limits: &Limits,
        muster: Muster,
    ) -> Self {
        let template = &catalog.module.missions[muster.template];
        let mut records: Vec<Record> = (template.spawns.iter())
            .enumerate()
            .map(|(index, spawn)| {
                let [entry, flags, dress, _, count] = spawn.values;
                let team = ((flags >> TEAM_SHIFT & TEAM_MASK) - 1).max(0);
                let cast = muster.cast.as_ref();
                let changed = cast.and_then(|c| c.dress.get(&(index as i64)));
                let dress = changed.and_then(|d| d.flags).unwrap_or(dress);
                let items = changed.and_then(|d| d.items.clone());
                let mut record = Record {
                    entry,
                    team,
                    side: match flags & (DEFENDERS | ATTACKERS) {
                        DEFENDERS => 0,
                        ATTACKERS => 1,
                        _ => (team % 2) as usize,
                    },
                    on_foot: dress & WITHOUT_HORSE != 0 || loaded.indoors,
                    count: if flags & VISITORS != 0 { 0 } else { count },
                    visitors: Vec::new(),
                    attire: cast.map(|_| Attire {
                        flags: dress,
                        items: items.unwrap_or_else(|| spawn.equipment.clone()),
                    }),
                };
                if let Some(cast) = cast {
                    record.gather(index as i64, flags, cast);
                }
                record
            })
            .collect();
        let visited = (template.spawns.iter()).any(|s| s.values[1] & VISITORS != 0);

        let field = &mut campaign.0.host.stage.field;
        field.peaceful = muster.cast.as_ref().is_some_and(|c| !c.is_battle);
        let mut totals = (muster.sides.each_ref())
            .map(|side| side.iter().map(|(_, count)| *count as usize).sum::<usize>());
        if let Some(cast) = &muster.cast {
            totals = cast.armies.each_ref().map(Vec::len);
        }
        let all = (totals[0] + totals[1]).max(1);
        for (side, stacks) in muster.sides.iter().enumerate() {
            let party = muster.parties[side];
            let mut troops: VecDeque<(i64, i64)> = (stacks.iter())
                .flat_map(|(troop, count)| std::iter::repeat_n((*troop, party), *count as usize))
                .collect();
            if let Some(cast) = &muster.cast {
                troops = cast.armies[side].iter().copied().collect();
            } else if visited {
                // Each kind of troops has its own place.
                let places: Vec<usize> = (0..records.len())
                    .filter(|&i| records[i].side == side)
                    .collect();
                for (n, (troop, count)) in stacks.iter().enumerate() {
                    if let Some(place) = places.get(n % places.len().max(1)) {
                        let visitors = &mut records[*place].visitors;
                        visitors.extend(std::iter::repeat_n((*troop, party), *count as usize));
                    }
                }
                troops.clear();
            }
            let share = (muster.size * totals[side]).div_ceil(all);
            let team = &mut field.teams[side];
            team.strength = totals[side].min(share) as i64;
            team.reserves = troops;
        }

        let mut entries: HashMap<i64, (Vec3, f32)> = (loaded.entry_points().into_iter())
            .map(|(number, _)| {
                let place = loaded.entry(number);
                let ahead = place.forward();
                let yaw = (-ahead.x).atan2(-ahead.z);
                (i64::from(number), (place.translation, yaw))
            })
            .collect();
        // Generated scenes have no entry points: the armies face each other.
        let center = loaded.center();
        for record in &records {
            entries.entry(record.entry).or_insert_with(|| {
                let side = if record.side == 0 { 1.0 } else { -1.0 };
                let place = center + Vec3::Z * side * APART;
                let yaw = if side > 0.0 {
                    0.0
                } else {
                    std::f32::consts::PI
                };
                (loaded.above_ground(place), yaw)
            });
        }
        field.entries = (entries.iter())
            .map(|(number, (place, yaw))| (*number, standing(*place, *yaw)))
            .collect();
        let corner = |v: Vec2| Position {
            origin: from_bevy(Vec3::new(v.x, 0.0, v.y)),
            ..Position::default()
        };
        // From the lowest to the highest numbers, in the axes of the game.
        field.corners = [
            corner(Vec2::new(limits.area.min.x, limits.area.max.y)),
            corner(Vec2::new(limits.area.max.x, limits.area.min.y)),
        ];
        let heights = loaded.outdoors.as_ref().map(|o| o.ground.clone());
        campaign.0.host.stage.ground = heights.map(|ground| {
            let height = move |x: f32, y: f32| ground.height_at(x, y);
            std::sync::Arc::new(height) as std::sync::Arc<warhorn_world::stage::Heights>
        });

        let homes = (records.iter().rev())
            .map(|r| (r.team, entries[&r.entry].0))
            .collect();
        if let Some(cast) = &muster.cast {
            // The player may arrive where nobody else does.
            entries.entry(cast.entry).or_insert_with(|| {
                let place = loaded.entry(u32::try_from(cast.entry).unwrap_or(0));
                let ahead = place.forward();
                (place.translation, (-ahead.x).atan2(-ahead.z))
            });
        }
        let mut schedule = Schedule::new(&template.triggers, &template.id);
        schedule.scatter(&mut campaign.0.state.random);
        schedule.event(&mut campaign.0, BEFORE_START, &[]);
        Self {
            muster,
            schedule,
            records,
            lines: HashMap::new(),
            arranging: 0.0,
            homes,
            started: false,
            age: 0.0,
            opened: false,
            recruited: [0; 2],
            quiet: 0.0,
            outcome: None,
            events: template.triggers.iter().map(|t| t.check_interval).collect(),
            is_practice: template.flags & PRACTICE != 0,
            hits: Hits::default(),
            has_player: false,
            entries,
            outdoors: loaded.outdoors.is_some(),
        }
    }

    /// Those who appear now: everyone at the start, and later whom the scripts
    /// call from the reserves.
    pub fn recruits(
        &mut self,
        campaign: &mut Campaign,
        solid: &Solid,
        paths: &Paths,
    ) -> Vec<Recruit> {
        let mut calls: Vec<Summons> = Vec::new();
        let field = &mut campaign.0.host.stage.field;
        let draw = |field: &mut warhorn_world::agents::Field, record: &Record, units: i64| {
            let heads = field.heads(record.side as i64, units).max(0) as usize;
            let reserves = &mut field.teams[record.side].reserves;
            let heads = heads.min(reserves.len());
            reserves.drain(..heads).collect::<Vec<_>>()
        };
        let first = !self.started;
        if first {
            self.started = true;
            for (index, record) in self.records.iter().enumerate() {
                let mut troops = record.visitors.clone();
                if record.count > 0 {
                    troops.extend(draw(field, record, record.count));
                }
                calls.push(Summons::new(index, troops));
            }
            let me = (self.muster.cast.as_ref()).map_or(PLAYER, |c| c.player);
            let is_there = calls.iter().any(|c| c.troops.iter().any(|t| t.0 == me));
            if let Some(cast) = self.muster.cast.as_ref().filter(|_| !is_there) {
                let place = self.records.iter().position(|r| r.entry == cast.entry);
                calls.push(Summons {
                    entry: Some(cast.entry),
                    ..Summons::new(place.unwrap_or(0), vec![(me, MAIN_PARTY)])
                });
            }
        }
        for arrival in std::mem::take(&mut field.arrivals) {
            let index = usize::try_from(arrival.record).unwrap_or(usize::MAX);
            if index < self.records.len() {
                let count = arrival.count.clamp(0, MOST_ARRIVALS) as usize;
                let troops = vec![(arrival.troop, NOBODY); count];
                calls.push(Summons {
                    team: arrival.team,
                    ..Summons::new(index, troops)
                });
            }
        }
        for (index, units) in std::mem::take(&mut field.reinforcements) {
            let index = usize::try_from(index).unwrap_or(usize::MAX);
            if let Some(record) = self.records.get(index) {
                calls.push(Summons::new(index, draw(field, record, units)));
            }
        }

        let mut out = Vec::new();
        let mut player = self.muster.player.filter(|_| first);
        let mut filled: HashMap<i64, usize> = HashMap::new();
        for summons in calls {
            let Some(record) = self.records.get(summons.record) else {
                continue;
            };
            let (team, troops) = (summons.team, summons.troops);
            let entry = summons.entry.unwrap_or(record.entry);
            let (place, yaw) = self.entries[&entry];
            let width = line_width(troops.len());
            // Several kinds that come at one place stand behind each other.
            let before = filled.entry(entry).or_default();
            let spacing = if record.on_foot || !self.outdoors {
                SPACING
            } else {
                RIDER_SPACING
            };
            for (n, (troop, party)) in troops.into_iter().enumerate() {
                let offset = slot(n + *before, width, spacing);
                let wanted = place + Quat::from_rotation_y(yaw) * offset;
                let known =
                    (paths.near(wanted, place)).and_then(|place| solid.floor(&Build::HUMAN, place));
                let open = self.outdoors && paths.is_empty();
                let feet = known
                    .or_else(|| solid.stand(&Build::HUMAN, place, wanted, open))
                    .unwrap_or(place);
                let number = &mut self.recruited[record.side];
                *number += 1;
                let is_player = if let Some(cast) = &self.muster.cast {
                    troop == cast.player && !std::mem::replace(&mut self.has_player, true)
                } else {
                    player.take_if(|side| *side == record.side).is_some()
                };
                out.push(Recruit {
                    troop,
                    team: team.unwrap_or(record.team),
                    party,
                    entry,
                    on_foot: record.on_foot,
                    is_player,
                    feet,
                    yaw,
                    seed: self.muster.seed as u32 * 1000 + *number,
                    attire: record.attire.clone(),
                    scripted: None,
                });
            }
            *before = out.len().next_multiple_of(width);
        }
        out
    }

    /// Runs the triggers of an agent that has just appeared.
    pub fn appeared(&mut self, campaign: &mut Campaign, agent: usize) {
        (self.schedule).event(&mut campaign.0, ON_SPAWN, &[agent as i64]);
    }

    /// What the dice of someone's outfit start from, for the agent with this
    /// number that a script has spawned.
    pub(crate) fn seed(&self, number: usize) -> u32 {
        self.muster.seed as u32 * 1000 + 500_000 + number as u32
    }

    /// Whether the scripts of the campaign have asked for it.
    pub fn is_of_campaign(&self) -> bool {
        self.muster.cast.is_some()
    }

    /// The triggers of the mission and when they run.
    pub fn triggers(&self) -> &Schedule {
        &self.schedule
    }

    /// How many triggers go on over several ticks, because they are long.
    pub fn slow_triggers(&self) -> usize {
        self.schedule.slow()
    }

    fn waits_for(&self, event: f32) -> bool {
        self.events.contains(&event)
    }

    /// Runs the triggers of a key. Returns whether they allow what it does.
    fn ask(&mut self, campaign: &mut Campaign, event: f32) -> bool {
        (self.schedule.event(&mut campaign.0, event, &[])).is_some_and(|answer| answer != 0)
    }

    /// The player wants to leave.
    pub fn leave(&mut self, campaign: &mut Campaign) {
        if !self.waits_for(ON_TAB) || self.ask(campaign, ON_TAB) {
            self.end(campaign, None);
        }
    }

    /// Whether the player may look at the inventory now.
    pub fn opens_bag(&mut self, campaign: &mut Campaign) -> bool {
        self.ask(campaign, ON_BAG)
    }

    /// The player has answered the question of a script.
    pub fn answer(&mut self, campaign: &mut Campaign, yes: bool) {
        campaign.0.host.stage.field.question = None;
        (self.schedule).event(&mut campaign.0, ON_ANSWER, &[i64::from(!yes)]);
    }

    pub fn end(&mut self, campaign: &Campaign, winner: Option<i64>) {
        let seconds = campaign.0.host.stage.field.seconds;
        (self.outcome).get_or_insert(Outcome { winner, seconds });
    }

    /// The player is this far from the edge of the scene.
    pub fn watch_edge(&mut self, campaign: &mut Campaign, distance: f32) {
        if distance < EDGE && self.outcome.is_none() && self.waits_for(ON_EDGE) {
            self.schedule.event(&mut campaign.0, ON_EDGE, &[]);
            self.end(campaign, None);
        }
    }

    /// Lets time pass for the scripts.
    pub fn pass(&mut self, campaign: &mut Campaign, battle: &Battle, seconds: f32) {
        let field = &mut campaign.0.host.stage.field;
        field.seconds += seconds;
        if let Some(fallen) = &mut field.fallen {
            *fallen += seconds;
        }
        self.age += f64::from(seconds);
        if !self.opened && self.age >= MISSION_START {
            self.opened = true;
            self.schedule.event(&mut campaign.0, AFTER_START, &[]);
            // The window of the battle opens with it. In which order the two
            // come is not measured.
            self.schedule.event(&mut campaign.0, ON_WINDOW, &[]);
        }
        (self.schedule).pass_within(&mut campaign.0, f64::from(seconds), PATIENCE);

        let field = &mut campaign.0.host.stage.field;
        let mut teams: Vec<i64> = (battle.fighters.iter())
            .filter(|f| f.is_up() && !f.is_horse())
            .map(|f| f.team)
            .collect();
        teams.sort_unstable();
        teams.dedup();
        let waiting = |team: usize| !field.teams[team].reserves.is_empty();
        let sides = |t: &i64| (*t % 2) as usize;
        let mut left: Vec<usize> = teams.iter().map(sides).collect();
        left.extend((0..2).filter(|side| waiting(*side)));
        left.sort_unstable();
        left.dedup();
        self.quiet = if left.len() < 2 {
            self.quiet + seconds
        } else {
            0.0
        };
        // The scripts of the campaign end its missions themselves.
        let mut over = self.quiet > PEACE && self.muster.cast.is_none();
        if let Some(finish) = &mut field.finish {
            *finish -= seconds;
            over |= *finish <= 0.0;
        }
        if over && self.outcome.is_none() {
            self.outcome = Some(Outcome {
                winner: (left.len() == 1).then(|| left[0] as i64),
                seconds: field.seconds,
            });
        }
    }

    /// Whether the mission wants to hear of hits before they hurt.
    pub fn hears_hits(&self) -> bool {
        self.waits_for(ON_HIT)
    }

    /// Asks the scripts about a hit: what damage it is to do, and whom they
    /// have given other hit points meanwhile. They find the item in `reg0` and
    /// the place in `pos1`, the bone and the missile as the fourth and fifth
    /// parameter. Every trigger is told the damage before any answer, and of
    /// several that answer the last one counts, as in the original.
    pub fn judge(&mut self, campaign: &mut Campaign, battle: &Battle, struck: &Struck) -> Verdict {
        let _asked = costs::span("fight/hits");
        let machine = &mut campaign.0;
        let agents = &mut machine.host.stage.agents;
        for (agent, fighter) in agents.iter_mut().zip(&battle.fighters) {
            agent.hit_points = fighter.health.round() as i64;
        }
        for index in [Some(struck.victim), struck.attacker].into_iter().flatten() {
            if let (Some(agent), Some(fighter)) =
                (agents.get_mut(index), battle.fighters.get(index))
            {
                note(agent, fighter);
            }
        }
        machine.state.registers[0] = struck.weapon;
        machine.state.positions[1] = Position {
            origin: from_bevy(struck.place),
            ..Position::default()
        };
        let damage = struck.damage as i64;
        let attacker = struck.attacker.map_or(-1, |a| a as i64);
        let parameters = [
            struck.victim as i64,
            attacker,
            damage,
            struck.bone,
            struck.missile,
        ];
        let answer = self.schedule.event(machine, ON_HIT, &parameters);
        let health: Vec<(usize, f32)> = (machine.host.stage.agents.iter())
            .zip(&battle.fighters)
            .enumerate()
            .filter(|(_, (agent, fighter))| agent.hit_points != fighter.health.round() as i64)
            .map(|(index, (agent, _))| (index, agent.hit_points as f32))
            .collect();
        self.hits.wounded += u64::from(!health.is_empty());
        let changed = answer.filter(|a| *a != damage);
        self.hits.asked += 1;
        if let Some(changed) = changed {
            self.hits.changed += 1;
            self.hits.last = Some([struck.victim as i64, attacker, damage, changed]);
        }
        Verdict {
            // What they leave as it was keeps its fraction.
            damage: changed.map(|d| d.max(0) as f32),
            health,
        }
    }

    /// Lets the scripts of items hear of what has been done with them and to
    /// them: a shot, a missile that has come to rest, a hit on a shield.
    pub fn use_items(&mut self, campaign: &mut Campaign, battle: &mut Battle) {
        let module = Arc::clone(&campaign.0.host.module);
        let waits = |item: i64, event: f32| {
            let item = usize::try_from(item).ok().and_then(|i| module.items.get(i));
            item.is_some_and(|item| stage::waits_for(item, event))
        };
        let at = |place: Vec3| Position {
            origin: from_bevy(place),
            ..Position::default()
        };
        // Shields that break add events of their own.
        for number in 0..battle.events.len() {
            match battle.events[number] {
                Event::Shot(shooter) => {
                    let fighter = &battle.fighters[shooter];
                    let item = fighter.weapon().item;
                    if waits(item, stage::ON_WEAPON_USED) {
                        // Where the original takes the frame of the weapon to
                        // be is an estimate.
                        let mut weapon = standing(fighter.muzzle(), fighter.yaw);
                        weapon.rotate(0, fighter.pitch.to_degrees());
                        campaign.0.state.positions[1] = weapon;
                        let shooter = shooter as i64;
                        let speaker = Source::Agent(shooter);
                        let event = stage::ON_WEAPON_USED;
                        stage::item_event(&mut campaign.0, item, event, speaker, &[shooter]);
                    }
                }
                Event::Arrived {
                    shooter,
                    item,
                    victim,
                    stopped,
                    place,
                } if waits(item, stage::ON_MISSILE_LANDS) => {
                    // What it hit, in the numbers of the scripts.
                    let what = match victim {
                        Some(_) if stopped => 5,
                        Some(victim) => {
                            let team = |i: usize| battle.fighters[i].team;
                            let (own, other) = (team(shooter), team(victim));
                            match own == other {
                                true => 8,
                                false if battle.are_enemies(own, other) => 1,
                                false => 9,
                            }
                        }
                        None => {
                            let prop = match battle.events.get(number + 1) {
                                Some(Event::PropHit { prop, .. }) => Some(*prop),
                                _ => None,
                            };
                            let stage = &campaign.0.host.stage;
                            let [x, y, z] = from_bevy(place);
                            let ground = stage.height(x, y);
                            match prop.and_then(|p| stage.props.get(p)) {
                                Some(prop) if prop.motion.is_some() => 2,
                                Some(_) => 4,
                                None if ground.is_some_and(|h| (z - h).abs() < GROUND) => 0,
                                None => 3,
                            }
                        }
                    };
                    campaign.0.state.positions[1] = at(place);
                    let parameters = [shooter as i64, what];
                    let speaker = Source::Place(from_bevy(place));
                    let event = stage::ON_MISSILE_LANDS;
                    stage::item_event(&mut campaign.0, item, event, speaker, &parameters);
                }
                Event::ShieldHit {
                    holder,
                    striker,
                    damage,
                    weapon,
                    missile,
                } => {
                    let shield = battle.fighters[holder].gear.shield.as_ref();
                    let Some(shield) = shield.map(|s| s.item) else {
                        continue;
                    };
                    let parameters = [
                        holder as i64,
                        striker as i64,
                        damage as i64,
                        weapon,
                        missile,
                    ];
                    let speaker = Source::Agent(holder as i64);
                    let event = stage::ON_SHIELD_HIT;
                    let answer =
                        stage::item_event(&mut campaign.0, shield, event, speaker, &parameters);
                    // The answer takes the place of the damage: resistance and
                    // skill still count.
                    let damage = answer.map_or(damage, |said| said.max(0) as f32);
                    battle.wear_shield(holder, battle.shield_loss(holder, damage));
                }
                _ => {}
            }
        }
    }

    /// Tells the scripts what an agent has taken out of a hand.
    pub fn put_away(&mut self, campaign: &mut Campaign, agent: usize, item: i64) {
        if self.waits_for(ON_PUT_AWAY) {
            let parameters = [agent as i64, item];
            (self.schedule).event(&mut campaign.0, ON_PUT_AWAY, &parameters);
        }
    }

    /// Tells the scripts who fell, who fled and who got on or off a horse.
    pub fn report(&mut self, campaign: &mut Campaign, battle: &Battle, events: &[Event]) {
        for event in events {
            if let Event::PropHit {
                attacker,
                prop,
                damage,
                place,
                ..
            } = event
            {
                props::strike(campaign, *prop, *damage as i64, *attacker as i64, *place);
            }
            let saddle = match event {
                Event::Mounted { rider, horse } => Some((ON_MOUNT, rider, horse)),
                Event::Dismounted { rider, horse } => Some((ON_DISMOUNT, rider, horse)),
                _ => None,
            };
            if let Some((number, rider, horse)) = saddle {
                let parameters = [*rider as i64, *horse as i64];
                (self.schedule).event(&mut campaign.0, number, &parameters);
            }
            let Event::Down {
                victim,
                killer,
                fate,
            } = event
            else {
                continue;
            };
            let stage = &mut campaign.0.host.stage;
            if stage.player == Some(*victim as i64) {
                stage.field.fallen = Some(0.0);
            }
            if let Some(killer) = killer.filter(|k| stage.player == Some(*k as i64)) {
                let (a, b) = (&battle.fighters[killer], &battle.fighters[*victim]);
                // Horses are not troops. Whether practice counts in the
                // original is not known; here everything does.
                if !b.is_horse() {
                    let own = 2 * usize::from(a.team == b.team);
                    let wounded = usize::from(*fate == Fate::Wounded);
                    campaign.0.host.tally[own + wounded] += 1;
                }
            }
            // A practice mission is one with teams of the arena kind.
            if let Some(killer) = *killer {
                (campaign.0.host).reward(killer as i64, *victim as i64, self.is_practice);
            }
            let parameters = [
                *victim as i64,
                killer.map_or(-1, |k| k as i64),
                i64::from(*fate == Fate::Wounded),
            ];
            (self.schedule).event(&mut campaign.0, ON_DOWN, &parameters);
        }
    }

    /// Sends everyone to the place that their orders give them.
    pub fn arrange(
        &mut self,
        campaign: &Campaign,
        battle: &mut Battle,
        paths: &Paths,
        seconds: f32,
    ) {
        self.arranging -= seconds;
        let field = &campaign.0.host.stage.field;
        battle.orders = field.teams.iter().map(|t| t.orders.to_vec()).collect();
        if self.arranging > 0.0 {
            return;
        }
        self.arranging = ARRANGING;
        let friends = (0..TEAMS as i64)
            .flat_map(|a| (a + 1..TEAMS as i64).map(move |b| (a, b)))
            .filter(|(a, b)| !field.are_enemies(*a, *b))
            .collect();
        battle.set_friends(friends);

        let mut groups: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (index, fighter) in battle.fighters.iter().enumerate() {
            if fighter.is_up() && !fighter.is_horse() && fighter.mind.is_some() {
                let division = fighter.division.clamp(0, DIVISIONS as i64 - 1);
                (groups.entry((fighter.team, division)).or_default()).push(index);
            }
        }
        for ((team, division), members) in groups {
            let Some(orders) = field.orders(team, division) else {
                continue;
            };
            self.line_up((team, division), &members, orders, campaign, battle, paths);
        }
        for fighter in &mut battle.fighters {
            if fighter.fleeing {
                // Without a map of ways, they run for the edge.
                fighter.post = (!paths.is_empty())
                    .then(|| self.homes.get(&fighter.team).map(|home| (*home, 0.0)))
                    .flatten();
            }
        }
    }

    fn line_up(
        &mut self,
        group: (i64, i64),
        members: &[usize],
        orders: &Orders,
        campaign: &Campaign,
        battle: &mut Battle,
        paths: &Paths,
    ) {
        let places = |battle: &Battle, of: &[usize]| {
            let sum: Vec3 = of.iter().map(|i| battle.fighters[*i].feet).sum();
            sum / of.len().max(1) as f32
        };
        if orders.movement == order::CHARGE {
            self.lines.remove(&group);
            members.iter().for_each(|i| battle.fighters[*i].post = None);
            return;
        }
        let known = (self.lines.get(&group)).filter(|line| line.number == orders.number);
        let line = match known {
            Some(_) => None,
            None => {
                let middle = places(battle, members);
                let enemies: Vec<usize> = (0..battle.fighters.len())
                    .filter(|&i| {
                        let f = &battle.fighters[i];
                        f.is_up() && !f.is_horse() && battle.are_enemies(group.0, f.team)
                    })
                    .collect();
                let before = self.lines.get(&group).map(|line| (line.middle, line.yaw));
                let ahead = if enemies.is_empty() {
                    let yaw = before.map_or(battle.fighters[members[0]].yaw, |b| b.1);
                    Quat::from_rotation_y(yaw) * Vec3::NEG_Z
                } else {
                    let way = places(battle, &enemies) - middle;
                    way.with_y(0.0).normalize_or(Vec3::NEG_Z)
                };
                let start = before.map_or(middle, |b| b.0);
                let place = orders.place.map(|p| to_bevy_vec(p.origin));
                let middle = match orders.movement {
                    order::ADVANCE => start + ahead * PACES,
                    order::FALL_BACK => start - ahead * PACES,
                    _ => place.unwrap_or(middle),
                };
                let stay = orders.movement == order::STAND_GROUND && place.is_none();
                Some(Line {
                    number: orders.number,
                    middle,
                    yaw: (-ahead.x).atan2(-ahead.z),
                    places: stay.then(|| {
                        (members.iter())
                            .map(|i| (*i, battle.fighters[*i].feet))
                            .collect()
                    }),
                })
            }
        };
        if let Some(line) = line {
            self.lines.insert(group, line);
        }
        let Some(line) = self.lines.get_mut(&group) else {
            return;
        };
        if orders.movement == order::FOLLOW
            && let Some(leader) = (campaign.0.host).team_leader(group.0)
            && let Some(leader) = battle.fighters.get(leader as usize)
        {
            line.yaw = leader.yaw;
            line.middle = leader.feet - leader.forward() * (3.0 + 3.0 * group.1 as f32);
        }
        let mounted = members.iter().any(|i| battle.fighters[*i].is_rider());
        let spacing = if mounted { RIDER_SPACING } else { SPACING };
        let spacing = spacing * (1.0 + 0.3 * orders.spacing as f32);
        let width = line_width(members.len());
        let home = self.homes.get(&group.0).copied().unwrap_or(line.middle);
        for (n, index) in members.iter().enumerate() {
            let place = match &mut line.places {
                Some(places) => {
                    let feet = battle.fighters[*index].feet;
                    *places.entry(*index).or_insert(feet)
                }
                None => {
                    let offset = slot(n, width, spacing);
                    let place = line.middle + Quat::from_rotation_y(line.yaw) * offset;
                    paths.near(place, home).unwrap_or(place)
                }
            };
            battle.fighters[*index].post = Some((place, line.yaw));
        }
    }
}

/// Troops that a spawn record gets now.
struct Summons {
    record: usize,
    /// Where they appear and for whom they fight, if not as the record says.
    entry: Option<i64>,
    team: Option<i64>,
    /// With their parties.
    troops: Vec<(i64, i64)>,
}

impl Summons {
    fn new(record: usize, troops: Vec<(i64, i64)>) -> Self {
        Self {
            record,
            entry: None,
            team: None,
            troops,
        }
    }
}

impl Record {
    /// Finds those who come here in a mission of the campaign.
    fn gather(&mut self, index: i64, flags: i64, cast: &Cast) {
        if flags & (DEFENDERS | ATTACKERS) != 0 {
            return;
        }
        let count = std::mem::take(&mut self.count);
        if flags & (RESIDENTS | VISITORS) == 0 {
            // The player with a few of the party.
            let count = usize::try_from(count).unwrap_or(0);
            self.visitors = cast.own.iter().take(count).copied().collect();
            return;
        }
        let party = |troop: i64| {
            let own = cast.own.iter().any(|(t, _)| *t == troop);
            if own { MAIN_PARTY } else { NOBODY }
        };
        let visitors = cast.visitors.get(&index).into_iter().flatten().copied();
        let residents = (cast.residents.iter())
            .filter(|(entry, _)| flags & RESIDENTS != 0 && *entry == self.entry)
            .map(|(_, troop)| *troop);
        self.visitors = visitors.chain(residents).map(|t| (t, party(t))).collect();
    }
}

fn line_width(count: usize) -> usize {
    let width = (count as f32 * 4.0).sqrt().ceil() as usize;
    width.clamp(1, LONGEST_LINE)
}

/// The place of someone in lines, relative to the middle of the first one.
fn slot(n: usize, width: usize, spacing: f32) -> Vec3 {
    let (row, column) = (n / width, n % width);
    // From the middle outwards.
    let side = if column.is_multiple_of(2) { 1.0 } else { -1.0 };
    let x = column.div_ceil(2) as f32 * side;
    Vec3::new(x * spacing, 0.0, row as f32 * spacing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::Fighter;
    use crate::battle::gear::{Gear, Shield, Talent, Weapon};
    use crate::battle::moves::Moves;
    use crate::battle::rules::Rules;
    use warhorn_data::Module;
    use warhorn_formats::text::{FullTrigger, Item, Operation, Trigger};
    use warhorn_script::op;
    use warhorn_world::agents::Agent;

    /// A mission with one trigger for each of the events, which counts in the
    /// register of its place in the list, and notes the parameters.
    fn waiting(events: &[f32]) -> (Mission, Campaign) {
        const REGISTER: i64 = 1 << 56;
        let step = |opcode, arguments: [i64; 2]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let triggers: Vec<FullTrigger> = (events.iter().enumerate())
            .map(|(n, &event)| {
                let n = n as i64;
                FullTrigger {
                    check_interval: event,
                    delay_interval: 0.0,
                    rearm_interval: 0.0,
                    conditions: Vec::new(),
                    consequences: vec![
                        step(op::val_add, [REGISTER | n, 1]),
                        step(op::store_trigger_param_1, [REGISTER | (10 + n), 0])
                            .with_one_argument(),
                        step(op::store_trigger_param_2, [REGISTER | (20 + n), 0])
                            .with_one_argument(),
                    ],
                }
            })
            .collect();
        let module = Arc::new(Module::default());
        let campaign = Campaign(warhorn_world::campaign(module, 1));
        let mission = Mission {
            muster: Muster {
                template: 0,
                sides: Default::default(),
                parties: [0; 2],
                player: None,
                size: 0,
                seed: 1,
                cast: None,
            },
            schedule: Schedule::new(&triggers, "test"),
            records: Vec::new(),
            lines: HashMap::new(),
            arranging: 0.0,
            homes: HashMap::new(),
            started: false,
            age: 0.0,
            opened: false,
            recruited: [0; 2],
            quiet: 0.0,
            outcome: None,
            events: events.to_vec(),
            is_practice: false,
            hits: Hits::default(),
            has_player: false,
            entries: HashMap::new(),
            outdoors: false,
        };
        (mission, campaign)
    }

    trait OneArgument {
        fn with_one_argument(self) -> Self;
    }

    impl OneArgument for Operation {
        fn with_one_argument(mut self) -> Self {
            self.arguments.truncate(1);
            self
        }
    }

    #[test]
    fn what_the_player_brings_down_is_counted_for_the_campaign() {
        let (mut mission, mut campaign) = waiting(&[]);
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        // The player, an enemy and a friend.
        for team in [0, 1, 0] {
            let fighter = Fighter::new(Talent::default(), Gear::default(), team, Vec3::ZERO, 0.0);
            battle.join(fighter, None);
        }
        campaign.0.host.stage.player = Some(0);
        for (victim, killer, fate) in [
            (1, Some(0), Fate::Dead),
            (1, Some(0), Fate::Wounded),
            (1, Some(0), Fate::Wounded),
            (2, Some(0), Fate::Dead),
            // Not the work of the player.
            (1, Some(2), Fate::Dead),
            (1, None, Fate::Dead),
        ] {
            let down = Event::Down {
                victim,
                killer,
                fate,
            };
            mission.report(&mut campaign, &battle, &[down]);
        }
        assert_eq!(campaign.0.host.tally, [1, 2, 1, 0]);
    }

    #[test]
    fn the_scripts_hear_of_the_events_of_a_mission() {
        let events = [AFTER_START, ON_WINDOW, ON_DISMOUNT, ON_PUT_AWAY];
        let (mut mission, mut campaign) = waiting(&events);
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        let registers =
            |campaign: &Campaign, from: usize| campaign.0.state.registers[from..from + 4].to_vec();
        // The mission has started after a fifth of a second.
        mission.pass(&mut campaign, &battle, 0.15);
        assert_eq!(registers(&campaign, 0), [0, 0, 0, 0]);
        mission.pass(&mut campaign, &battle, 0.1);
        mission.pass(&mut campaign, &battle, 0.1);
        assert_eq!(registers(&campaign, 0), [1, 1, 0, 0]);
        battle.events.push(Event::Dismounted { rider: 3, horse: 4 });
        mission.report(&mut campaign, &battle, &battle.events);
        mission.put_away(&mut campaign, 5, 6);
        assert_eq!(registers(&campaign, 0), [1, 1, 1, 1]);
        assert_eq!(registers(&campaign, 10), [0, 0, 3, 5]);
        assert_eq!(registers(&campaign, 20), [0, 0, 4, 6]);
    }

    #[test]
    fn the_scripts_hear_who_gets_on_a_horse() {
        let (mut mission, mut campaign) = waiting(&[ON_MOUNT]);
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        battle.events.push(Event::Mounted { rider: 3, horse: 4 });
        mission.report(&mut campaign, &battle, &battle.events);
        assert_eq!(campaign.0.state.registers[0], 1);
        assert_eq!(campaign.0.state.registers[10], 3);
        assert_eq!(campaign.0.state.registers[20], 4);
    }

    #[test]
    fn the_scripts_say_what_a_hit_does() {
        const REGISTER: i64 = 1 << 56;
        const LOCAL: i64 = 17 << 56;
        let step = |opcode, arguments: &[i64]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let (mut mission, mut campaign) = waiting(&[]);
        assert!(!mission.hears_hits());
        // Twice the damage, and the one who strikes is healed.
        let trigger = FullTrigger {
            check_interval: ON_HIT,
            delay_interval: 0.0,
            rearm_interval: 0.0,
            conditions: Vec::new(),
            consequences: vec![
                step(op::assign, &[REGISTER | 1, REGISTER]),
                step(op::store_trigger_param_1, &[REGISTER | 2]),
                step(op::store_trigger_param_2, &[REGISTER | 3]),
                step(op::store_trigger_param_3, &[LOCAL]),
                step(op::store_trigger_param, &[REGISTER | 4, 4]),
                step(op::store_trigger_param, &[REGISTER | 5, 5]),
                step(op::val_mul, &[LOCAL, 2]),
                step(op::agent_set_hit_points, &[REGISTER | 3, 90, 1]),
                step(op::set_trigger_result, &[LOCAL]),
            ],
        };
        mission.schedule = Schedule::new(&[trigger], "test");
        mission.events = vec![ON_HIT];
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        for team in [0, 1] {
            let gear = Gear::default();
            let mut fighter = Fighter::new(Talent::default(), gear, team, Vec3::ZERO, 0.0);
            (fighter.full, fighter.health) = (100.0, 50.0);
            battle.join(fighter, None);
            let agents = &mut campaign.0.host.stage.agents;
            agents.push(Agent::new(0, Position::default(), true));
        }
        let struck = Struck {
            victim: 1,
            attacker: Some(0),
            damage: 30.0,
            weapon: 7,
            bone: 9,
            missile: 12,
            place: Vec3::ZERO,
        };
        let verdict = mission.judge(&mut campaign, &battle, &struck);
        assert!(mission.hears_hits());
        assert_eq!(campaign.0.state.registers[1..6], [7, 1, 0, 9, 12]);
        assert_eq!(verdict.damage, Some(60.0));
        assert_eq!(verdict.health, [(0, 90.0)]);
        assert_eq!(
            (mission.hits.asked, mission.hits.changed, mission.hits.last),
            (1, 1, Some([1, 0, 30, 60]))
        );
        assert_eq!(mission.hits.wounded, 1);
    }

    #[test]
    fn items_hear_of_what_is_done_with_them() {
        const REGISTER: i64 = 1 << 56;
        let step = |opcode, arguments: &[i64]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let on = |interval, operations| Trigger {
            interval,
            operations,
        };
        // One thing that is a weapon, its missile and a shield at once.
        let item = Item {
            id: "itm_thing".to_owned(),
            name: "Thing".to_owned(),
            plural: "Things".to_owned(),
            meshes: Vec::new(),
            flags: 0,
            capabilities: 0,
            value: 0,
            modifiers: 0,
            weight: 1.0,
            abundance: 100,
            stats: [0; 11],
            factions: Vec::new(),
            triggers: vec![
                on(
                    stage::ON_WEAPON_USED,
                    vec![step(op::val_add, &[REGISTER, 1])],
                ),
                on(
                    stage::ON_MISSILE_LANDS,
                    vec![
                        step(op::val_add, &[REGISTER | 1, 100]),
                        step(op::store_trigger_param_2, &[REGISTER | 2]),
                        step(op::val_add, &[REGISTER | 1, REGISTER | 2]),
                    ],
                ),
                on(
                    stage::ON_SHIELD_HIT,
                    vec![
                        step(op::store_trigger_param_3, &[REGISTER | 3]),
                        step(op::set_trigger_result, &[5]),
                    ],
                ),
            ],
        };
        let (mut mission, _) = waiting(&[]);
        let module = Module {
            items: vec![item],
            ..Module::default()
        };
        let mut campaign = Campaign(warhorn_world::campaign(Arc::new(module), 1));
        let mut battle = Battle::new(Rules::default(), Moves::simple(), 1);
        for team in [0, 1] {
            let mut weapon = Weapon::fists();
            weapon.item = 0;
            let gear = Gear {
                weapons: vec![weapon],
                shield: Some(Shield {
                    item: 0,
                    hit_points: 100.0,
                    full: 100.0,
                    resistance: 2.0,
                    size: 0.5,
                    weight: 3.0,
                    asks: true,
                }),
                ..Gear::default()
            };
            battle.join(
                Fighter::new(Talent::default(), gear, team, Vec3::ZERO, 0.0),
                None,
            );
        }
        let arrived = |victim, stopped| Event::Arrived {
            shooter: 0,
            item: 0,
            victim,
            stopped,
            place: Vec3::ZERO,
        };
        battle.events = vec![
            Event::Shot(0),
            // At an enemy, into a shield, and into something that stands.
            arrived(Some(1), false),
            arrived(Some(1), true),
            arrived(None, false),
            Event::ShieldHit {
                holder: 1,
                striker: 0,
                damage: 40.0,
                weapon: 0,
                missile: -1,
            },
        ];
        mission.use_items(&mut campaign, &mut battle);
        let registers = &campaign.0.state.registers;
        assert_eq!(registers[..4], [1, 300 + 1 + 5 + 3, 3, 40]);
        // The answer of 5 takes the place of the damage, of which the
        // resistance of 2 still takes its share.
        let shield = battle.fighters[1].gear.shield.as_ref().unwrap();
        assert_eq!(shield.hit_points, 97.0);
    }

    #[test]
    fn lines_grow_from_the_middle() {
        assert_eq!(slot(0, 5, 2.0), Vec3::ZERO);
        assert_eq!(slot(1, 5, 2.0), Vec3::new(-2.0, 0.0, 0.0));
        assert_eq!(slot(2, 5, 2.0), Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(slot(7, 5, 2.0), Vec3::new(2.0, 0.0, 2.0));
        assert_eq!((line_width(1), line_width(16)), (2, 8));
        assert_eq!(line_width(1000), LONGEST_LINE);
    }
}

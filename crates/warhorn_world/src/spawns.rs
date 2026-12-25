//! What scripts bring into a scene that is running: people, horses, items and
//! scene props. The world keeps their records at once, because scripts go on
//! to use their numbers; whoever shows the scene gives them bodies.

use warhorn_script::{Call, Entry, Fault, OK, Outcome, Position, Random, done, op, partial};

use crate::agents::Agent;
use crate::loadout;
use crate::stage::{Lay, Prop, Thing};
use crate::{NOBODY, World, answer, record};

/// Someone or something that waits for a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Newcomer {
    /// A troop, by its agent number, with the item of its horse if it rides.
    /// The horse has the next number.
    Person { agent: usize, horse: Option<i64> },
    /// A horse without a rider.
    Horse { agent: usize, item: i64 },
}

/// No script gets more agents into a scene than this.
const MOST_AGENTS: usize = 4000;
/// Nor more props or items.
const MOST_THINGS: usize = 4000;
/// The hit points of a prop that a script puts into the scene, whatever the
/// module names for its kind. Measured, see `docs/specs/scenes-and-missions.md`.
const SPAWNED_HIT_POINTS: i64 = 100;

/// Item flag for the kind of an item, and the kind of horses.
const ITEM_KIND: i64 = 0xff;
const HORSE: i64 = 1;
/// Where the horse of a hero is among what they have equipped.
const HORSE_SLOT: usize = 8;

/// What the loops over the items of a scene count, and those over spawned
/// items: what scripts have put there and what the player has dropped, but not
/// what the fallen have left, as measured in the original.
const SCENE: &[Lay] = &[Lay::Scene];
const SPAWNED: &[Lay] = &[Lay::Script, Lay::Dropped];

impl World {
    /// The item of the horse that a troop comes on: what a hero has equipped,
    /// or else what a soldier of this kind draws.
    fn horse_of(&self, troop: i64, random: &mut Random) -> Option<i64> {
        let person = self.troop(troop).ok()?;
        if person.is_hero() {
            return (person.equipment[HORSE_SLOT].as_ref()).map(|slot| slot.item);
        }
        let record = self.module.troops.get(usize::try_from(troop).ok()?)?;
        let (numbers, owned): (Vec<i64>, Vec<_>) = (record.inventory.iter())
            .filter_map(|[item, _]| {
                let found = self.module.items.get(usize::try_from(*item).ok()?)?;
                Some((*item, found))
            })
            .unzip();
        let taken = loadout::draw(&owned, person.flags, random);
        taken.horse.map(|at| numbers[at])
    }

    /// Whether the player has nobody to play.
    fn player_is_gone(&self) -> bool {
        let agent = self.stage.player.and_then(|p| usize::try_from(p).ok());
        let agent = agent.and_then(|p| self.stage.agents.get(p));
        agent.is_none_or(|a| !a.alive || a.wounded || a.vanishes)
    }

    fn spawn_place(&self) -> Position {
        self.stage.field.spawn_at
    }

    /// Returns the number of the new agent.
    fn spawn_person(&mut self, troop: i64, random: &mut Random) -> Option<usize> {
        self.troop(troop).ok()?;
        let agent = self.stage.agents.len();
        if agent + 2 > MOST_AGENTS {
            return None;
        }
        let place = self.spawn_place();
        let horse = self.horse_of(troop, random);
        // The player of a scene who is gone comes back as this troop: the
        // modules change who is played by removing and spawning.
        let takes_over = troop == self.player_troop && self.player_is_gone();
        self.stage.agents.push(Agent::new(troop, place, true));
        if let Some(item) = horse {
            let mut mount = Agent::new(item, place, false);
            mount.partner = Some(agent as i64);
            self.stage.agents[agent].partner = Some(agent as i64 + 1);
            self.stage.agents.push(mount);
        }
        if takes_over {
            self.stage.player = Some(agent as i64);
        }
        (self.stage.field.newcomers).push(Newcomer::Person { agent, horse });
        Some(agent)
    }

    fn spawn_horse(&mut self, item: i64) -> Option<usize> {
        let kind = self.module.items.get(usize::try_from(item).ok()?)?;
        let agent = self.stage.agents.len();
        if kind.flags & ITEM_KIND != HORSE || agent >= MOST_AGENTS {
            return None;
        }
        let place = self.spawn_place();
        self.stage.agents.push(Agent::new(item, place, false));
        (self.stage.field.newcomers).push(Newcomer::Horse { agent, item });
        Some(agent)
    }

    fn spawn_prop(&mut self, kind: i64, place: Position) -> Option<usize> {
        usize::try_from(kind)
            .ok()
            .filter(|k| *k < self.module.scene_props.len())?;
        let number = self.stage.props.len();
        if number >= MOST_THINGS {
            return None;
        }
        let prop = Prop::new(kind, place, SPAWNED_HIT_POINTS);
        self.stage.props.push(prop);
        self.stage.field.new_props.push(number);
        Some(number)
    }

    /// Puts an item on the ground for a script. It stays until it is taken.
    fn spawn_thing(&mut self, item: i64, modifier: i64) {
        if self.stage.things().count() >= MOST_THINGS {
            return;
        }
        let thing = Thing {
            item,
            modifier,
            left: None,
            lay: Lay::Script,
            since: self.stage.field.seconds,
        };
        let number = self.stage.lay(thing, self.spawn_place());
        self.stage.field.new_props.push(number);
    }

    /// The numbers of the things of an item that have come to lie in one of
    /// these ways.
    fn things_of(&self, item: i64, lays: &'static [Lay]) -> impl Iterator<Item = usize> {
        (self.stage.things())
            .filter(move |(.., thing)| thing.item == item && lays.contains(&thing.lay))
            .map(|(number, ..)| number)
    }

    /// How many things of an item there are, see [`World::things_of`].
    fn count_things(&self, item: i64, lays: &'static [Lay], c: &mut Call) -> Outcome {
        let count = self.things_of(item, lays).count();
        answer(c, Ok(count as i64))
    }

    /// The number of one of them among the props, or -1. Returns whether there
    /// is one.
    fn nth_thing(&self, lays: &'static [Lay], c: &mut Call) -> Result<bool, Fault> {
        let number = usize::try_from(c.int(2)?).unwrap_or(usize::MAX);
        let found = self.things_of(c.int(1)?, lays).nth(number);
        c.set(0, found.map_or(NOBODY, |n| n as i64))?;
        Ok(found.is_some())
    }
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::set_spawn_position => done(|w, c| {
            w.stage.field.spawn_at = c.position(0)?;
            OK
        }),
        // Which team they begin in is not known; scripts set it at once.
        op::spawn_agent => partial(|w, c| {
            let troop = c.int(0)?;
            let agent = w.spawn_person(troop, &mut c.state.random);
            c.state.registers[0] = agent.map_or(NOBODY, |a| a as i64);
            OK
        }),
        op::spawn_horse => partial(|w, c| {
            let agent = w.spawn_horse(c.int(0)?);
            c.state.registers[0] = agent.map_or(NOBODY, |a| a as i64);
            OK
        }),
        op::spawn_item => done(|w, c| {
            let (item, modifier) = (c.int(0)?, c.int_or(1, 0)?);
            record(&w.module.items, item, "item")?;
            w.spawn_thing(item, modifier);
            OK
        }),
        // Which items these loops see is an estimate: those of the file of
        // the scene, and those that scripts have put there.
        op::scene_item_get_num_instances => done(|w, c| {
            let item = c.int(1)?;
            w.count_things(item, SCENE, c)
        }),
        op::scene_item_get_instance => done(|w, c| w.nth_thing(SCENE, c)),
        op::scene_spawned_item_get_num_instances => done(|w, c| {
            let item = c.int(1)?;
            w.count_things(item, SPAWNED, c)
        }),
        op::scene_spawned_item_get_instance => done(|w, c| {
            w.nth_thing(SPAWNED, c)?;
            OK
        }),
        // The scripts of the tutorial note where the items are, and put new
        // ones there later.
        op::replace_scene_items_with_scene_props => done(|w, c| {
            let (item, kind) = (c.int(0)?, c.int(1)?);
            let found: Vec<usize> = w.things_of(item, SCENE).collect();
            for number in found {
                let place = w.stage.props[number].position;
                w.stage.take(number);
                w.spawn_prop(kind, place);
            }
            OK
        }),
        op::spawn_scene_prop => done(|w, c| {
            let place = w.spawn_place();
            let number = w.spawn_prop(c.int(0)?, place);
            c.state.registers[0] = number.map_or(NOBODY, |p| p as i64);
            OK
        }),
        op::scene_prop_get_team => done(|w, c| {
            let team = record(&w.stage.props, c.int(1)?, "prop in the scene")?.team;
            c.set(0, team)?;
            OK
        }),
        op::scene_prop_set_team => done(|w, c| {
            let (prop, team) = (c.int(0)?, c.int(1)?);
            prop_of(w, prop)?.team = team;
            OK
        }),
        // They come and go at once, without the fading.
        op::scene_prop_fade_out => partial(|w, c| {
            prop_of(w, c.int(0)?)?.visible = false;
            OK
        }),
        op::scene_prop_fade_in => partial(|w, c| {
            prop_of(w, c.int(0)?)?.visible = true;
            OK
        }),
        // Positions here keep their whole rotation, so there is nothing to
        // prepare.
        op::prop_instance_initialize_rotation_angles => partial(|w, c| {
            prop_of(w, c.int(0)?)?;
            OK
        }),
        // "On it" is taken for: over the box around it, and not far above.
        op::scene_prop_has_agent_on_it => partial(|w, c| {
            let (prop, agent) = (c.int(0)?, c.int(1)?);
            let prop = record(&w.stage.props, prop, "prop in the scene")?;
            let agent = record(&w.stage.agents, agent, "agent in the scene")?;
            Ok(prop.carries(agent.position.origin))
        }),
        _ => return None,
    })
}

fn prop_of(w: &mut World, number: i64) -> Result<&mut Prop, Fault> {
    let found = usize::try_from(number).ok();
    let found = found.and_then(|n| w.stage.props.get_mut(n));
    found.ok_or_else(|| Fault(format!("there is no prop in the scene {number}")))
}

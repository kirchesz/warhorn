//! What scripts know about the mission that is running: the props of the scene
//! and the agents in it. Whoever runs the mission moves the agents, and shows
//! what the scripts do to the props.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use warhorn_formats::text::SceneProp;
use warhorn_script::{
    Call, Code, Each, Entry, Fault, Machine, OK, Outcome, Position, done, op, partial,
};

use crate::agents::{self, Agent, Field};
use crate::cues::Source;
use crate::{World, answer, record, record_mut};

/// Events of scene props, by the number of their trigger.
pub const ON_HIT: f32 = -42.0;
pub const ON_DESTROY: f32 = -43.0;
pub const ON_USE: f32 = -44.0;
pub const ON_ANIMATING: f32 = -45.0;
pub const ON_ARRIVAL: f32 = -46.0;

/// Events of items, by the number of their trigger.
pub const ON_WEAPON_USED: f32 = -51.0;
pub const ON_MISSILE_LANDS: f32 = -52.0;
pub const ON_SHIELD_HIT: f32 = -80.0;

/// Whether an item has a trigger for an event.
pub fn waits_for(item: &warhorn_formats::text::Item, event: f32) -> bool {
    item.triggers.iter().any(|t| t.interval == event)
}

/// Runs the triggers of an item for an event. Sounds that they play come from
/// `speaker`. Returns what they answered.
pub fn item_event(
    machine: &mut Machine<World>,
    item: i64,
    event: f32,
    speaker: Source,
    parameters: &[i64],
) -> Option<i64> {
    let module = Arc::clone(&machine.host.module);
    let item = usize::try_from(item)
        .ok()
        .and_then(|i| module.items.get(i))?;
    let mut answer = None;
    for trigger in item.triggers.iter().filter(|t| t.interval == event) {
        let code = Code::new(&trigger.operations);
        machine.host.cues.speaker = Some(speaker);
        machine.run(&code, &item.id, parameters);
        machine.host.cues.speaker = None;
        answer = machine.state.result.or(answer);
    }
    answer
}

/// The flag of a kind of prop that can be destroyed.
const DESTRUCTIBLE: i64 = 0x8000;
const UNNAMED_HIT_POINTS: i64 = 100;
/// The flag of a kind that shows a bar with its hit points.
const SHOWS_HIT_POINTS: i64 = 0x800;
/// Meters along the ground from the player to a prop up to which its bar is
/// seen. In the original it was seen at 3.5 m and not from 4 m on; where
/// between them it ends is an estimate.
pub const BAR_REACH: f32 = 3.75;

/// Whether the player sees a bar over a prop of this kind, if they look at it
/// from this far away. One without triggers of its own shows none.
pub fn shows_bar(kind: &SceneProp, distance: f32) -> bool {
    kind.flags & SHOWS_HIT_POINTS != 0 && !kind.triggers.is_empty() && distance < BAR_REACH
}
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    from: Position,
    to: Position,
    seconds: f32,
    elapsed: f32,
}

/// A scene prop that stands in the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    /// Its number in the module.
    pub kind: i64,
    pub start: Position,
    pub position: Position,
    pub motion: Option<Motion>,
    pub hit_points: i64,
    /// The most that it has had, for the bar that shows what is left.
    pub full: i64,
    /// Its hit points are gone.
    pub broken: bool,
    /// The two numbers that the scene gives to each of its objects.
    pub variation: [i64; 2],
    pub visible: bool,
    /// Seconds until it can be used again.
    pub busy: f32,
    /// The team that a script has given it, or -1.
    pub team: i64,
    /// The lowest and the highest corner of the box around what is solid of
    /// it, as far as whoever shows the scene has said.
    pub reach: Option<[[f32; 3]; 2]>,
    /// The item that this is, if it is a thing that lies in the scene and not
    /// a scene prop. Scripts move those like props.
    pub thing: Option<Thing>,
}

/// Where a thing that lies in a scene comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lay {
    /// The file of the scene.
    Scene,
    /// A script has put it there.
    Script,
    /// Somebody has dropped it.
    Dropped,
    /// A missile that has stuck.
    Missile,
    /// The dead and the stunned have let go of it.
    Body,
}

impl Lay {
    /// Whether it goes after a while. What the scene and the scripts have put
    /// there stays.
    pub fn goes(self) -> bool {
        matches!(self, Self::Dropped | Self::Missile | Self::Body)
    }
}

/// An item that lies in a scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thing {
    pub item: i64,
    /// The modifier of this piece, 0 for none.
    pub modifier: i64,
    /// Arrows or javelins that are left of it, or the hit points of a shield.
    /// `None` is as new.
    pub left: Option<i64>,
    pub lay: Lay,
    /// Seconds of the mission when it began to lie.
    pub since: f32,
}

impl Prop {
    pub fn new(kind: i64, position: Position, hit_points: i64) -> Self {
        Self {
            kind,
            start: position,
            position,
            motion: None,
            hit_points,
            full: hit_points,
            broken: false,
            variation: [0; 2],
            visible: true,
            busy: 0.0,
            team: -1,
            reach: None,
            thing: None,
        }
    }

    /// An item that lies there.
    pub fn lying(thing: Thing, position: Position) -> Self {
        Self {
            thing: Some(thing),
            ..Self::new(-1, position, 0)
        }
    }

    /// Whether someone whose feet are there is on it: over the box around
    /// it, from a little below its bottom to half a meter above its top.
    /// Both margins are estimates.
    pub fn carries(&self, feet: [f32; 3]) -> bool {
        const BELOW: f32 = 0.1;
        const ABOVE: f32 = 0.5;
        let Some([low, high]) = self.reach else {
            return false;
        };
        let over = (0..2).all(|i| (low[i]..=high[i]).contains(&feet[i]));
        over && (low[2] - BELOW..=high[2] + ABOVE).contains(&feet[2])
    }

    /// The hit points of a prop of a kind with these flags, for which the
    /// module names this many. A destructible one with none has 100.
    pub fn starting_hit_points(flags: i64, named: i64) -> i64 {
        match named {
            0 if flags & DESTRUCTIBLE != 0 => UNNAMED_HIT_POINTS,
            named => named,
        }
    }

    /// Whether blows and missiles take hit points from a prop with these flags.
    pub fn destructible(flags: i64) -> bool {
        flags & DESTRUCTIBLE != 0
    }

    /// Takes hit points after a blow or a missile. Returns whether that has
    /// destroyed the prop. `flags` are those of its kind.
    pub fn damage(&mut self, amount: i64, flags: i64) -> bool {
        if self.broken || !Self::destructible(flags) {
            return false;
        }
        self.hit_points = (self.hit_points - amount.max(0)).max(0);
        self.broken = self.hit_points == 0;
        self.broken
    }

    pub fn set_hit_points(&mut self, points: i64) {
        self.hit_points = points;
        self.full = self.full.max(points);
        self.broken &= points <= 0;
    }

    /// Returns whether it was on its way, and how long it still is.
    fn advance(&mut self, seconds: f32) -> Option<Option<f32>> {
        self.busy = (self.busy - seconds).max(0.0);
        let motion = self.motion.as_mut()?;
        motion.elapsed += seconds;
        if motion.elapsed >= motion.seconds {
            self.position = motion.to;
            self.motion = None;
            Some(None)
        } else {
            self.position = motion.from.mix(&motion.to, motion.elapsed / motion.seconds);
            Some(Some(motion.seconds - motion.elapsed))
        }
    }
}

/// Finds the height of the ground from x and y.
pub type Heights = dyn Fn(f32, f32) -> Option<f32> + Send + Sync;
#[derive(Clone, Default)]
pub struct Stage {
    pub scene: Option<i64>,
    pub props: Vec<Prop>,
    pub agents: Vec<Agent>,
    pub player: Option<i64>,
    /// The menu whose options are behind the doors of the scene.
    pub passages: Option<i64>,
    pub field: Field,
    pub ground: Option<Arc<Heights>>,
}

impl Hash for Stage {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.scene, self.player, self.passages).hash(state);
        for prop in &self.props {
            (prop.kind, prop.position, prop.hit_points, prop.visible).hash(state);
            (prop.full, prop.broken, prop.team).hash(state);
            if let Some(thing) = &prop.thing {
                (thing.item, thing.modifier, thing.left, thing.lay).hash(state);
            }
            if let Some(motion) = &prop.motion {
                (motion.to, motion.elapsed.to_bits()).hash(state);
            }
        }
        self.agents.hash(state);
    }
}

impl Stage {
    pub fn height(&self, x: f32, y: f32) -> Option<f32> {
        self.ground.as_ref().and_then(|height| height(x, y))
    }

    /// Lays a thing down. Returns its number among the props.
    pub fn lay(&mut self, thing: Thing, position: Position) -> usize {
        let prop = Prop::lying(thing, position);
        // The numbers of things that are gone, and that nothing shows any
        // more, are used again.
        match self.field.free.pop() {
            Some(number) if number < self.props.len() => {
                self.props[number] = prop;
                number
            }
            _ => {
                self.props.push(prop);
                self.props.len() - 1
            }
        }
    }

    /// Takes a thing away from the ground.
    pub fn take(&mut self, number: usize) -> Option<Thing> {
        let prop = self.props.get_mut(number)?;
        let thing = prop.thing.take()?;
        prop.visible = false;
        prop.motion = None;
        self.field.gone.push(number);
        Some(thing)
    }

    /// The things that lie in the scene, with their numbers.
    pub fn things(&self) -> impl Iterator<Item = (usize, &Prop, Thing)> {
        (self.props.iter().enumerate()).filter_map(|(n, prop)| Some((n, prop, prop.thing?)))
    }

    /// Moves the props that scripts set in motion. Returns those that were on
    /// their way, with the seconds that are left to each that has not arrived.
    pub fn advance(&mut self, seconds: f32) -> Vec<(usize, Option<f32>)> {
        let props = self.props.iter_mut().enumerate();
        props
            .filter_map(|(index, prop)| Some((index, prop.advance(seconds)?)))
            .collect()
    }

    /// Instances of a prop, in the order they were placed.
    fn instances(&self, kind: i64) -> impl Iterator<Item = i64> {
        (0i64..)
            .zip(&self.props)
            .filter(move |(_, p)| p.kind == kind)
            .map(|(index, _)| index)
    }

    pub(crate) fn next(&self, each: Each, last: Option<i64>, arguments: &[i64]) -> Option<i64> {
        let from = last.map_or(0, |l| l + 1);
        match each {
            // Without a kind, the loop visits every prop.
            // With -1 for the kind and a sort of things, the original lists
            // the things of that sort: 7 what scripts have placed, 9 what the
            // fallen have left (measured). That what the player has dropped is
            // among the first is an estimate.
            Each::PropInstance => (from..self.props.len() as i64).find(|&i| {
                let prop = &self.props[i as usize];
                match (arguments.first(), arguments.get(1)) {
                    (Some(-1), Some(&sort @ (PLACED | LEFT))) => {
                        prop.thing.is_some_and(|thing| match thing.lay {
                            Lay::Script | Lay::Dropped => sort == PLACED,
                            Lay::Body => sort == LEFT,
                            Lay::Scene | Lay::Missile => false,
                        })
                    }
                    (kind, _) => kind.is_none_or(|kind| prop.kind == *kind),
                }
            }),
            Each::Agent => (from < self.agents.len() as i64).then_some(from),
            _ => None,
        }
    }
}

/// The sorts of things that a loop over prop instances can ask for.
const PLACED: i64 = 7;
const LEFT: i64 = 9;

fn prop(w: &World, id: i64) -> Result<&Prop, Fault> {
    record(&w.stage.props, id, "prop in the scene")
}

fn prop_mut(w: &mut World, id: i64) -> Result<&mut Prop, Fault> {
    record_mut(&mut w.stage.props, id, "prop in the scene")
}

/// Scripts give durations in hundredths of a second.
fn animate(w: &mut World, c: &mut Call) -> Outcome {
    let (to, seconds) = (c.position(1)?, c.int(2)? as f32 / 100.0);
    let prop = prop_mut(w, c.int(0)?)?;
    prop.motion = Some(Motion {
        from: prop.position,
        to,
        seconds: seconds.max(0.01),
        elapsed: 0.0,
    });
    OK
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    props(opcode).or_else(|| agents::find(opcode))
}

fn props(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::set_passage_menu => done(|w, c| {
            w.stage.passages = Some(c.int(0)?);
            OK
        }),
        op::prop_instance_is_valid => done(|w, c| Ok(prop(w, c.int(0)?).is_ok())),
        op::prop_instance_get_position => done(|w, c| {
            let position = prop(w, c.int(1)?)?.position;
            c.set_position(0, position)?;
            OK
        }),
        op::prop_instance_get_starting_position => done(|w, c| {
            let position = prop(w, c.int(1)?)?.start;
            c.set_position(0, position)?;
            OK
        }),
        op::prop_instance_get_animation_target_position => done(|w, c| {
            let prop = prop(w, c.int(1)?)?;
            let target = prop.motion.as_ref().map_or(prop.position, |m| m.to);
            c.set_position(0, target)?;
            OK
        }),
        op::prop_instance_get_scale => done(|w, c| {
            let scale = prop(w, c.int(1)?)?.position.scale;
            let position = Position {
                scale,
                ..Position::default()
            };
            c.set_position(0, position)?;
            OK
        }),
        op::prop_instance_set_position => done(|w, c| {
            let position = c.position(1)?;
            let prop = prop_mut(w, c.int(0)?)?;
            let scale = prop.position.scale;
            prop.position = Position { scale, ..position };
            prop.motion = None;
            OK
        }),
        op::prop_instance_animate_to_position => done(animate),
        // The full turns that a winch makes on its way are not shown.
        op::prop_instance_rotate_to_position => partial(animate),
        op::scene_prop_enable_after_time => done(|w, c| {
            let seconds = c.int(1)? as f32 / 100.0;
            prop_mut(w, c.int(0)?)?.busy = seconds;
            OK
        }),
        op::prop_instance_stop_animating => done(|w, c| {
            prop_mut(w, c.int(0)?)?.motion = None;
            OK
        }),
        op::prop_instance_is_animating => done(|w, c| {
            let moving = prop(w, c.int(1)?).map(|p| i64::from(p.motion.is_some()));
            answer(c, moving)
        }),
        op::prop_instance_get_scene_prop_kind => done(|w, c| {
            let kind = prop(w, c.int(1)?).map(|p| p.kind);
            answer(c, kind)
        }),
        op::scene_prop_get_num_instances => done(|w, c| {
            let count = w.stage.instances(c.int(1)?).count();
            answer(c, Ok(count as i64))
        }),
        op::scene_prop_get_instance => done(|w, c| {
            let number = usize::try_from(c.int(2)?).unwrap_or(usize::MAX);
            let found = w.stage.instances(c.int(1)?).nth(number);
            c.set(0, found.unwrap_or(-1))?;
            Ok(found.is_some())
        }),
        op::scene_prop_get_hit_points => done(|w, c| {
            let points = prop(w, c.int(1)?).map(|p| p.hit_points);
            answer(c, points)
        }),
        op::scene_prop_set_hit_points => done(|w, c| {
            let points = c.int(1)?;
            prop_mut(w, c.int(0)?)?.set_hit_points(points);
            OK
        }),
        op::prop_instance_refill_hit_points => done(|w, c| {
            let prop = prop_mut(w, c.int(0)?)?;
            (prop.hit_points, prop.broken) = (prop.full, false);
            OK
        }),
        // That the numbers of a scene object are these is an estimate.
        op::prop_instance_get_variation_id => partial(|w, c| {
            let number = prop(w, c.int(1)?).map(|p| p.variation[0]);
            answer(c, number)
        }),
        op::prop_instance_get_variation_id_2 => partial(|w, c| {
            let number = prop(w, c.int(1)?).map(|p| p.variation[1]);
            answer(c, number)
        }),
        // Bodies are solid all the time, and nothing falls or rolls.
        op::prop_instance_enable_physics => partial(|w, c| {
            prop(w, c.int(0)?)?;
            OK
        }),
        // Above the terrain; floors that are meshes are not looked at.
        op::position_get_distance_to_ground_level | op::position_get_distance_to_terrain => {
            partial(|w, c| {
                let [x, y, z] = c.position(1)?.origin;
                let ground = w.stage.height(x, y).unwrap_or(0.0);
                c.set_fixed(0, f64::from(z - ground))?;
                OK
            })
        }
        op::scene_prop_get_visibility => done(|w, c| {
            let visible = prop(w, c.int(1)?).map(|p| i64::from(p.visible));
            answer(c, visible)
        }),
        op::scene_prop_set_visibility => done(|w, c| {
            let visible = c.int(1)? != 0;
            prop_mut(w, c.int(0)?)?.visible = visible;
            OK
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod bar_tests {
    use warhorn_formats::text::Trigger;

    use super::*;

    /// As in the original with a prop with triggers and one without.
    #[test]
    fn a_bar_is_seen_near_props_with_triggers() {
        let mut kind = SceneProp {
            id: "thing".to_owned(),
            flags: DESTRUCTIBLE | SHOWS_HIT_POINTS,
            hit_points: 100,
            mesh: String::new(),
            body: String::new(),
            triggers: Vec::new(),
        };
        assert!(!shows_bar(&kind, 1.1));
        kind.triggers.push(Trigger {
            interval: ON_HIT,
            operations: Default::default(),
        });
        assert!([1.1, 3.0, 3.5].iter().all(|d| shows_bar(&kind, *d)));
        assert!([4.0, 5.0, 10.0].iter().all(|d| !shows_bar(&kind, *d)));
        kind.flags = DESTRUCTIBLE;
        assert!(!shows_bar(&kind, 1.1));
    }
}

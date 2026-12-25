//! Lights, fires and the sounds of them are not data fields: a scene prop or
//! an item creates them in a script that runs when it appears.

use std::sync::Arc;

use warhorn_formats::text::{Block, Trigger};
use warhorn_script::{Code, Entry, Host, Machine, OK, Position, Program, done, op};
use warhorn_world::cues::LOOPING;

/// The triggers that run when something appears.
pub const PROP_INIT: f32 = -40.0;
pub const ITEM_INIT: f32 = -50.0;

/// What scripts take for the hour of the day.
const NOON: i64 = 12;
const LATE: i64 = 23;

#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    /// Linear color; values above 1 make the light brighter.
    pub color: [f32; 3],
    /// Offset from the prop, in Warband axes.
    pub offset: [f32; 3],
}

/// Particles that rise from a point.
#[derive(Debug, Clone, PartialEq)]
pub struct Emitter {
    pub system: i64,
    pub offset: [f32; 3],
    /// It emits even if the system does not do so by itself.
    pub forced: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fittings {
    pub light: Option<Light>,
    pub emitters: Vec<Emitter>,
    /// Sounds that go on and on, and those that do so only if they are loops
    /// by themselves.
    pub sounds: Vec<(i64, bool)>,
}

/// The thing whose script is running.
struct Thing {
    scale: f32,
    night: bool,
    color: Option<[f32; 3]>,
    offset: [f32; 3],
    fittings: Fittings,
}

impl Host for Thing {
    fn find(opcode: u32) -> Option<Entry<Self>> {
        Some(match opcode {
            op::is_currently_night => done(|thing, _| Ok(thing.night)),
            op::store_time_of_day => done(|thing, c| {
                c.set(0, if thing.night { LATE } else { NOON })?;
                OK
            }),
            op::prop_instance_get_scale => done(|thing, c| {
                let position = Position {
                    scale: [thing.scale; 3],
                    ..Position::default()
                };
                c.set_position(0, position)?;
                OK
            }),
            op::set_current_color => done(|thing, c| {
                let [r, g, b] = [c.fixed(0)?, c.fixed(1)?, c.fixed(2)?];
                thing.color = Some([r as f32, g as f32, b as f32]);
                OK
            }),
            // In centimeters, whatever the multiplier is.
            op::set_position_delta => done(|thing, c| {
                let [x, y, z] = [c.int(0)?, c.int(1)?, c.int(2)?];
                thing.offset = [x, y, z].map(|v| v as f32 / 100.0);
                OK
            }),
            op::add_point_light | op::add_point_light_to_entity => done(|thing, _| {
                let offset = thing.offset;
                let light = thing.color.map(|color| Light { color, offset });
                thing.fittings.light = thing.fittings.light.take().or(light);
                OK
            }),
            op::particle_system_add_new => done(|thing, c| {
                let emitter = Emitter {
                    system: c.int(0)?,
                    offset: thing.offset,
                    forced: false,
                };
                thing.fittings.emitters.push(emitter);
                OK
            }),
            op::particle_system_emit => done(|thing, c| {
                let system = c.int(0)?;
                for emitter in &mut thing.fittings.emitters {
                    emitter.forced |= emitter.system == system;
                }
                OK
            }),
            op::play_sound => done(|thing, c| {
                let looping = c.int_or(1, 0)? & LOOPING != 0;
                thing.fittings.sounds.push((c.int(0)?, looping));
                OK
            }),
            _ => return None,
        })
    }
}

/// What a thing with this script and scale brings with it.
pub fn from_script(script: &Block, scale: f32, night: bool) -> Fittings {
    let thing = Thing {
        scale,
        night,
        color: None,
        offset: [0.0; 3],
        fittings: Fittings::default(),
    };
    let mut machine = Machine::new(Arc::new(Program::default()), thing, 0);
    // Scripts of items count on the multiplier that the others leave behind.
    machine.state.multiplier = 100;
    // The parameters are the number and the kind of a prop, or the agent and
    // the troop that carry an item.
    machine.run(&Code::new(script), "fittings", &[0, 0]);
    machine.host.fittings
}

/// The same for everything that runs at an event.
pub fn from_triggers(triggers: &[Trigger], event: f32, scale: f32, night: bool) -> Fittings {
    let mut all = Fittings::default();
    for trigger in triggers.iter().filter(|t| t.interval == event) {
        let found = from_script(&trigger.operations, scale, night);
        all.light = all.light.or(found.light);
        all.emitters.extend(found.emitters);
        all.sounds.extend(found.sounds);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::text::Operation;

    fn operation(opcode: u32, arguments: &[i64]) -> Operation {
        Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        }
    }

    #[test]
    fn color_grows_with_scale() {
        let (s, r) = (0x1100_0000_0000_0000, 0x1100_0000_0000_0001);
        let script = vec![
            operation(op::set_fixed_point_multiplier, &[100]),
            operation(op::prop_instance_get_scale, &[5, 0]),
            operation(op::position_get_scale_x, &[s, 5]),
            operation(op::store_mul, &[r, 600, s]),
            operation(op::val_div, &[r, 100]),
            operation(op::set_current_color, &[r, r, 50]),
            operation(op::add_point_light_to_entity, &[10, 30]),
        ];
        let light = from_script(&script, 2.0, false).light.unwrap();
        assert_eq!(light.color, [12.0, 12.0, 0.5]);
    }

    #[test]
    fn some_fittings_need_the_night() {
        let script = vec![
            operation(op::is_currently_night, &[]),
            operation(op::set_current_color, &[1, 1, 1]),
            operation(op::add_point_light, &[10, 30]),
            operation(op::set_position_delta, &[0, -35, 48]),
            operation(op::particle_system_add_new, &[7]),
            operation(op::particle_system_add_new, &[8]),
            operation(op::particle_system_emit, &[8, 9_000_000]),
            operation(op::play_sound, &[3, 0]),
        ];
        assert_eq!(from_script(&script, 1.0, false), Fittings::default());
        let night = from_script(&script, 1.0, true);
        assert!(night.light.is_some());
        let forced: Vec<_> = night
            .emitters
            .iter()
            .map(|e| (e.system, e.forced))
            .collect();
        assert_eq!(forced, [(7, false), (8, true)]);
        assert_eq!(night.emitters[0].offset, [0.0, -0.35, 0.48]);
        assert_eq!(night.sounds, [(3, false)]);
    }
}

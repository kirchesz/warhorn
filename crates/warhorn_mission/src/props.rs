//! Scene props that scripts can use and move, such as gates and winches.

use std::sync::Arc;

use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_formats::sco::SceneObject;
use warhorn_formats::text::SceneProp;
use warhorn_render::to_bevy_vec;
use warhorn_script::{Code, Machine, Position};
use warhorn_world::agents::Agent;
use warhorn_world::cues::Source;
use warhorn_world::stage::{self, Lay, Prop, Thing};
use warhorn_world::{World, campaign, doors};

use crate::{Catalog, ITEM, LoadedScene, PROP, fittings, place};

/// The campaign that the scripts of the mission belong to.
#[derive(Resource)]
pub struct Campaign(pub Machine<World>);

/// Hours of the day that scripts take for day and night.
const NOON: i64 = 12;
const LATE: i64 = 23;

impl Campaign {
    /// Starts a new campaign.
    pub fn new(module: Arc<Module>, night: bool) -> Self {
        let mut machine = campaign(module, 1);
        if let Some(script) = machine.program.script("game_start") {
            machine.call(script, &[]);
        }
        machine.host.realm.hours = if night { LATE } else { NOON };
        Self(machine)
    }

    /// Tells the scripts about someone in the scene. Returns their number.
    pub fn join(&mut self, troop: i64, position: Position, human: bool) -> i64 {
        let stage = &mut self.0.host.stage;
        stage.agents.push(Agent::new(troop, position, human));
        stage.agents.len() as i64 - 1
    }
}

/// Belongs to the scene prop with this number.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PropPart {
    pub prop: usize,
    /// Where it is shown, once it has moved.
    shown: Option<Position>,
    hidden: bool,
}

impl PropPart {
    pub fn new(prop: usize) -> Self {
        Self {
            prop,
            shown: None,
            hidden: false,
        }
    }
}

/// Scene prop flag of gates, winches and everything else that scripts move.
const MOVES: i64 = 0x1_0000;

pub fn moves(prop: &SceneProp) -> bool {
    prop.flags & MOVES != 0
}

pub fn position(object: &SceneObject) -> Position {
    Position {
        axes: object.rotation,
        origin: object.position,
        scale: object.scale,
    }
}

/// Tells the scripts what stands in the scene and lets the props set
/// themselves up.
pub fn enter(campaign: &mut Campaign, catalog: &Catalog, loaded: &LoadedScene, night: bool) {
    doors::enter(&mut campaign.0, loaded.index, night);
    furnish(campaign, catalog, loaded);
}

/// Does the same for a scene that the scripts themselves have chosen.
pub fn open(campaign: &mut Campaign, catalog: &Catalog, loaded: &LoadedScene) {
    doors::begin(&mut campaign.0, loaded.index);
    furnish(campaign, catalog, loaded);
}

fn furnish(campaign: &mut Campaign, catalog: &Catalog, loaded: &LoadedScene) {
    let machine = &mut campaign.0;
    let props = &catalog.module.scene_props;
    let objects = loaded.scene.objects.iter().filter(|o| o.kind == PROP);
    machine.host.stage.field.gone.clear();
    machine.host.stage.field.free.clear();
    machine.host.stage.props = objects
        .map(|object| {
            let kind = catalog.prop(&object.name);
            let hit_points = kind.map_or(0, |k| {
                Prop::starting_hit_points(props[k].flags, props[k].hit_points)
            });
            let mut prop = Prop::new(kind.map_or(-1, |k| k as i64), position(object), hit_points);
            prop.variation = [object.entry, object.menu_entry].map(i64::from);
            prop
        })
        .collect();
    // Items of the scene come after its props, in the order of the file, so
    // that the numbers of the props stay as they are.
    let items = loaded.scene.objects.iter().filter(|o| o.kind == ITEM);
    for object in items {
        let Some(item) = catalog.item(&object.name) else {
            continue;
        };
        let thing = Thing {
            item: item as i64,
            modifier: 0,
            left: None,
            lay: Lay::Scene,
            since: 0.0,
        };
        (machine.host.stage.props).push(Prop::lying(thing, position(object)));
    }
    for index in 0..machine.host.stage.props.len() {
        run(machine, props, index, fittings::PROP_INIT, |index, kind| {
            vec![index, kind]
        });
    }
    // The fires and their sounds are there already, see [`crate::Hum`].
    machine.host.cues.end_scene();
}

/// Lets a prop that has appeared later set itself up, as those of the scene did
/// when it opened.
pub(crate) fn set_up(campaign: &mut Campaign, catalog: &Catalog, index: usize) {
    let props = &catalog.module.scene_props;
    run(
        &mut campaign.0,
        props,
        index,
        fittings::PROP_INIT,
        |index, kind| vec![index, kind],
    );
}

fn run(
    machine: &mut Machine<World>,
    props: &[SceneProp],
    index: usize,
    event: f32,
    parameters: impl Fn(i64, i64) -> Vec<i64>,
) -> Heard {
    let mut heard = Heard::default();
    let Some(kind) = (machine.host.stage.props.get(index)).map(|p| p.kind) else {
        return heard;
    };
    let Some(prop) = usize::try_from(kind).ok().and_then(|k| props.get(k)) else {
        return heard;
    };
    for trigger in prop.triggers.iter().filter(|t| t.interval == event) {
        let code = Code::new(&trigger.operations);
        machine.host.cues.speaker = Some(Source::Prop(index as i64));
        machine.run(&code, &prop.id, &parameters(index as i64, kind));
        machine.host.cues.speaker = None;
        heard.ran = true;
        heard.answer = machine.state.result.or(heard.answer);
    }
    heard
}

/// Whether a prop had a trigger for an event, and what that answered.
#[derive(Debug, Default, Clone, Copy)]
struct Heard {
    ran: bool,
    answer: Option<i64>,
}

/// Which props of the scene blows and missiles do something to: those that the
/// module makes react and those that can be destroyed. Empty if none.
pub(crate) fn targets(campaign: &Campaign) -> Vec<bool> {
    let world = &campaign.0.host;
    let reacts = |prop: &Prop| {
        let kind = usize::try_from(prop.kind).ok();
        let kind = kind.and_then(|k| world.module.scene_props.get(k));
        kind.is_some_and(|kind| {
            let events = [stage::ON_HIT, stage::ON_DESTROY];
            let waits = kind.triggers.iter().any(|t| events.contains(&t.interval));
            prop.visible && !prop.broken && (waits || prop.full > 0)
        })
    };
    let out: Vec<bool> = world.stage.props.iter().map(reacts).collect();
    if out.contains(&true) { out } else { Vec::new() }
}

/// A blow or a missile of an agent has met a prop. The scripts hear of the hit
/// while the prop still has its old hit points, and then of its end. They find
/// the place of the hit in `pos1` and the number of the agent as x of `pos2`,
/// as the scripts of Native read them.
pub fn strike(campaign: &mut Campaign, index: usize, damage: i64, agent: i64, place: Vec3) {
    let machine = &mut campaign.0;
    let module = Arc::clone(&machine.host.module);
    let Some(prop) = machine.host.stage.props.get(index) else {
        return;
    };
    if prop.broken {
        return;
    }
    let kind = prop.kind;
    let at = |origin| Position {
        origin,
        ..Position::default()
    };
    machine.state.positions[1] = at(from_bevy(place));
    machine.state.positions[2] = at([agent as f32, 0.0, 0.0]);
    let props = &module.scene_props;
    let flags = usize::try_from(kind)
        .ok()
        .and_then(|k| props.get(k))
        .map_or(0, |k| k.flags);
    // Props that cannot be destroyed hear of blows that do nothing.
    let damage = if Prop::destructible(flags) { damage } else { 0 };
    let heard = run(machine, props, index, stage::ON_HIT, |index, _| {
        vec![index, damage]
    });
    // What the trigger answers takes the place of the damage.
    let damage = heard.answer.map_or(damage, |said| said.max(0));
    let ends =
        (machine.host.stage.props.get_mut(index)).is_some_and(|prop| prop.damage(damage, flags));
    if ends {
        run(machine, props, index, stage::ON_DESTROY, |index, _| {
            vec![index, agent]
        });
    }
}

/// Lets an agent use a prop. Returns whether the prop can be used.
pub fn use_prop(campaign: &mut Campaign, catalog: &Catalog, index: usize, agent: i64) -> bool {
    let props = &catalog.module.scene_props;
    run(&mut campaign.0, props, index, stage::ON_USE, |index, _| {
        vec![agent, index]
    })
    .ran
}

pub fn usable(prop: &SceneProp) -> bool {
    prop.triggers.iter().any(|t| t.interval == stage::ON_USE)
}

/// The words that the module has for the use of a prop, such as opening or
/// closing a gate. It may answer with other words at any time. Only asked of
/// modules that say `can_use_scene_props_in_single_player`.
pub fn use_words(campaign: &mut Campaign, index: usize) -> Option<String> {
    let machine = &mut campaign.0;
    let key = "can_use_scene_props_in_single_player";
    if !machine.host.module.ini.flag(key).unwrap_or(false) {
        return None;
    }
    let script = machine.program.script("game_get_use_string")?;
    machine.state.strings[0].clear();
    machine.call(script, &[index as i64]);
    let words = machine.state.strings[0].clone();
    Some(words).filter(|w| !w.trim().is_empty())
}

/// Moves the props that scripts have set in motion, and tells the scripts of
/// those that are on their way and of those that have arrived. That the second
/// number of the event on the way is the time that is left, in hundredths of a
/// second, is an estimate from what the ladders of Native do with it.
fn animate(machine: &mut Machine<World>, seconds: f32) {
    let moved = machine.host.stage.advance(seconds);
    if moved.is_empty() {
        return;
    }
    let module = Arc::clone(&machine.host.module);
    for (index, left) in moved {
        let props = &module.scene_props;
        match left {
            Some(left) => {
                let left = (left * 100.0).round() as i64;
                run(machine, props, index, stage::ON_ANIMATING, |index, _| {
                    vec![index, left]
                });
            }
            None => {
                run(machine, props, index, stage::ON_ARRIVAL, |index, _| {
                    vec![index]
                });
            }
        }
    }
}

/// Moves the props that scripts have moved, and hides those they have hidden.
pub(crate) fn follow_scripts(
    time: Res<Time>,
    campaign: Option<ResMut<Campaign>>,
    mut parts: Query<(&mut PropPart, &mut Transform, Option<&mut Visibility>)>,
) {
    let Some(mut campaign) = campaign else {
        return;
    };
    let machine = &mut campaign.bypass_change_detection().0;
    animate(machine, time.delta_secs());
    let stage = &mut machine.host.stage;
    // What someone carries goes where they go.
    for agent in &stage.agents {
        let Some((prop, right, up)) = agent.carries else {
            continue;
        };
        let prop = usize::try_from(prop).ok();
        if let Some(prop) = prop.and_then(|p| stage.props.get_mut(p)) {
            let mut place = agent.position;
            let side = place.axes[0];
            for (axis, origin) in place.origin.iter_mut().enumerate() {
                *origin += side[axis] * right as f32 + place.axes[2][axis] * up as f32;
            }
            place.scale = prop.position.scale;
            prop.position = place;
            prop.motion = None;
        }
    }
    for (mut part, mut transform, visibility) in &mut parts {
        let Some(prop) = stage.props.get(part.prop) else {
            continue;
        };
        let is_mesh = visibility.is_some();
        if let Some(mut visibility) = visibility.filter(|_| part.hidden == prop.visible) {
            part.hidden = !prop.visible;
            *visibility = if part.hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        if part.shown.unwrap_or(prop.start) == prop.position {
            continue;
        }
        let Position {
            axes,
            origin,
            scale,
        } = prop.position;
        part.shown = Some(prop.position);
        let place = place(axes, origin, scale);
        // The scale is baked into colliders.
        *transform = if is_mesh {
            place
        } else {
            place.with_scale(Vec3::ONE)
        };
    }
}

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, follow_scripts);
    }
}

pub fn from_bevy(v: Vec3) -> [f32; 3] {
    [v.x, -v.z, v.y]
}

/// Where a character stands, for scripts.
pub fn standing(feet: Vec3, yaw: f32) -> Position {
    let mut position = Position {
        origin: from_bevy(feet),
        ..Position::default()
    };
    position.rotate(2, yaw.to_degrees());
    debug_assert!(to_bevy_vec(position.origin).distance(feet) < 1e-3);
    position
}

#[cfg(test)]
mod tests {
    use warhorn_formats::text::{Operation, Trigger};
    use warhorn_script::op;

    use super::*;

    const REGISTER: i64 = 1 << 56;

    fn step(opcode: u32, arguments: &[i64]) -> Operation {
        Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        }
    }

    /// A door that notes what it hears: hits in register 0, their damage in
    /// register 1, the hit points before each in register 2, its end in register
    /// 3, the frames on its way in register 4 and its arrival in register 5.
    fn door() -> Campaign {
        let count = |register: i64| step(op::val_add, &[REGISTER | register, 1]);
        let on = |interval, operations| Trigger {
            interval,
            operations,
        };
        let hit = vec![
            count(0),
            step(op::store_trigger_param_2, &[REGISTER | 1]),
            step(op::scene_prop_get_hit_points, &[REGISTER | 2, 0]),
            // Swings away from the blow.
            step(op::prop_instance_animate_to_position, &[0, 1, 100]),
        ];
        let kind = SceneProp {
            id: "spr_door".to_owned(),
            flags: MOVES | 0x8000,
            hit_points: 0,
            mesh: "0".to_owned(),
            body: "0".to_owned(),
            triggers: vec![
                on(stage::ON_HIT, hit),
                on(
                    stage::ON_DESTROY,
                    vec![step(op::val_add, &[REGISTER | 3, 1])],
                ),
                on(stage::ON_ANIMATING, vec![count(4)]),
                on(stage::ON_ARRIVAL, vec![count(5)]),
            ],
        };
        let module = Module {
            scene_props: vec![kind],
            ..Module::default()
        };
        let mut campaign = Campaign(warhorn_world::campaign(Arc::new(module), 1));
        let mut prop = Prop::new(0, Position::default(), 0);
        prop.set_hit_points(100);
        campaign.0.host.stage.props = vec![prop];
        campaign
    }

    #[test]
    fn a_module_that_lets_props_be_used_names_the_use() {
        let script = warhorn_formats::text::Script {
            name: "game_get_use_string".to_owned(),
            operations: vec![step(op::str_store_string, &[0, 22 << 56])],
        };
        let words = warhorn_formats::text::Named {
            id: "qstr_open".to_owned(),
            text: "Open_Door".to_owned(),
        };
        let with = |ini: &str| {
            let module = Module {
                ini: warhorn_formats::ini::ModuleIni::parse(ini),
                scripts: vec![script.clone()],
                quick_strings: vec![words.clone()],
                ..Module::default()
            };
            Campaign(warhorn_world::campaign(Arc::new(module), 1))
        };
        let mut campaign = with("can_use_scene_props_in_single_player = 1");
        assert_eq!(use_words(&mut campaign, 0).as_deref(), Some("Open Door"));
        for ini in ["", "can_use_scene_props_in_single_player = 0"] {
            assert_eq!(use_words(&mut with(ini), 0), None);
        }
    }

    #[test]
    fn a_prop_hears_of_the_blows_until_it_is_destroyed() {
        let mut campaign = door();
        assert_eq!(targets(&campaign), [true]);
        strike(&mut campaign, 0, 60, 7, Vec3::new(1.0, 2.0, 3.0));
        let registers = |campaign: &Campaign| campaign.0.state.registers[..4].to_vec();
        // The hit points are still the old ones while the hit is told.
        assert_eq!(registers(&campaign), [1, 60, 100, 0]);
        assert_eq!(campaign.0.state.positions[1].origin, [1.0, -3.0, 2.0]);
        assert_eq!(campaign.0.state.positions[2].origin[0], 7.0);
        strike(&mut campaign, 0, 60, 7, Vec3::ZERO);
        assert_eq!(registers(&campaign), [2, 60, 40, 1]);
        // Nothing more happens to what is gone.
        strike(&mut campaign, 0, 60, 7, Vec3::ZERO);
        assert_eq!(registers(&campaign), [2, 60, 40, 1]);
        assert!(targets(&campaign).is_empty());
    }

    #[test]
    fn the_answer_of_a_hit_takes_the_place_of_the_damage() {
        let mut campaign = door();
        let module = Arc::get_mut(&mut campaign.0.host.module).unwrap();
        module.scene_props[0].triggers[0]
            .operations
            .push(step(op::set_trigger_result, &[10]));
        strike(&mut campaign, 0, 60, 0, Vec3::ZERO);
        assert_eq!(campaign.0.host.stage.props[0].hit_points, 90);
    }

    #[test]
    fn a_prop_that_cannot_be_destroyed_loses_nothing() {
        let mut campaign = door();
        let module = Arc::get_mut(&mut campaign.0.host.module).unwrap();
        module.scene_props[0].flags = MOVES;
        strike(&mut campaign, 0, 60, 0, Vec3::ZERO);
        assert_eq!(campaign.0.state.registers[1], 0);
        assert_eq!(campaign.0.host.stage.props[0].hit_points, 100);
        assert_eq!(Prop::starting_hit_points(MOVES, 0), 0);
        assert_eq!(Prop::starting_hit_points(0x8000, 0), 100);
        assert_eq!(Prop::starting_hit_points(0x8000, 1), 1);
    }

    #[test]
    fn a_prop_that_moves_tells_the_scripts() {
        let mut campaign = door();
        strike(&mut campaign, 0, 1, 0, Vec3::ZERO);
        animate(&mut campaign.0, 0.4);
        animate(&mut campaign.0, 0.4);
        assert_eq!(campaign.0.state.registers[4..6], [2, 0]);
        animate(&mut campaign.0, 0.4);
        animate(&mut campaign.0, 0.4);
        assert_eq!(campaign.0.state.registers[4..6], [2, 1]);
    }
}

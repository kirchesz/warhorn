//! Doors between scenes. A passage in a scene names an option of a menu and an
//! entry point. Using it does what the option does, and the player arrives at
//! the entry point.
//!
//! The shop and the dungeon show that the conditions of the option do not
//! matter: theirs can never be true, but the doors exist in every town.

use warhorn_script::{Code, Kind, Machine};

use crate::World;

/// Towns and castles open this menu; the doors of their scenes belong to it.
const TOWN_MENU: &str = "menu_town";
/// The global variables that tell scripts where the player is.
const HERE: [&str; 2] = ["current_town", "g_encountered_party"];
const FACTION_HERE: &str = "g_encountered_party_faction";
/// Set once the player has been inside: the first visit begins at the gate.
const ENTERED: &str = "town_entered";
const NIGHT: &str = "town_nighttime";

/// Where a door leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    /// The number of the scene.
    pub scene: usize,
    pub entry: u32,
}

fn bare(id: &str, prefix: &str) -> String {
    let id = id.to_lowercase();
    id.strip_prefix(prefix).unwrap_or(&id).to_owned()
}

/// The town, castle or village a scene belongs to: `town_1_tavern` is part of
/// `town_1`.
pub fn settlement(world: &World, scene: usize) -> Option<i64> {
    let scene = bare(&world.module.scenes.get(scene)?.id, "scn_");
    (world.module.parties.iter())
        .position(|party| {
            let party = bare(&party.id, "p_");
            (scene.strip_prefix(&party))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
        })
        .map(|index| index as i64)
}

fn set_global(machine: &mut Machine<World>, name: &str, value: i64) {
    let variables = &machine.host.module.variables;
    if let Some(index) = variables.iter().position(|v| v == name) {
        machine.state.globals[index] = value;
    }
}

/// Clears the stage for a scene.
pub fn begin(machine: &mut Machine<World>, scene: usize) {
    clear(machine);
    let world = &mut machine.host;
    world.stage.scene = Some(scene as i64);
    world.stage.passages = world.stage.passages.or_else(|| {
        let menus = &world.module.menus;
        (menus.iter())
            .position(|m| m.id == TOWN_MENU)
            .map(|i| i as i64)
    });
}

/// Forgets the scene and everyone in it, but not the menu of its doors.
pub fn clear(machine: &mut Machine<World>) {
    let world = &mut machine.host;
    for (kind, count) in [
        (Kind::SceneProp, world.stage.props.len()),
        (Kind::Agent, world.stage.agents.len()),
    ] {
        (0..count as i64).for_each(|id| machine.state.slots.clear(kind, id));
    }
    world.stage = crate::Stage {
        passages: world.stage.passages,
        ..crate::Stage::default()
    };
}

/// Tells the scripts that the player is in this scene, as if they had come
/// through the gate of its town.
pub fn enter(machine: &mut Machine<World>, scene: usize, night: bool) {
    begin(machine, scene);
    let world = &mut machine.host;
    if let Some(party) = settlement(world, scene) {
        let faction = world.party(party).map_or(0, |p| p.faction);
        for name in HERE {
            set_global(machine, name, party);
        }
        set_global(machine, FACTION_HERE, faction);
    }
    set_global(machine, ENTERED, 1);
    set_global(machine, NIGHT, i64::from(night));
}

/// Goes through a passage. If the door stays closed, returns what the scripts
/// had to say about it.
pub fn pass(machine: &mut Machine<World>, entry: u32, option: u32) -> Result<Arrival, String> {
    let world = &mut machine.host;
    let menu = world
        .stage
        .passages
        .and_then(|m| world.module.menus.get(m as usize));
    let option = menu.and_then(|m| m.options.get(option as usize));
    let option = option.ok_or_else(|| "This door leads nowhere.".to_owned())?;
    let (code, name) = (Code::new(&option.consequences), option.id.clone());
    world.realm.mission.clear();
    let said = world.realm.messages.len();
    machine.run(&code, &name, &[]);

    let realm = &machine.host.realm;
    match realm.mission.scene.filter(|_| realm.mission.requested) {
        Some(scene) => Ok(Arrival {
            scene: usize::try_from(scene).map_err(|e| e.to_string())?,
            // Not confirmed: which of the two entry points wins.
            entry: if entry > 0 {
                entry
            } else {
                u32::try_from(realm.mission.entry).unwrap_or(0)
            },
        }),
        None => Err((realm.messages.iter().skip(said).next_back())
            .map_or_else(|| "The door is closed.".to_owned(), |m| m.text.clone())),
    }
}

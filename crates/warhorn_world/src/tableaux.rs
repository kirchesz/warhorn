//! Pictures that scripts paint on shields and armor, such as the arms of the
//! lord whom someone follows. The scripts only say what is to be painted;
//! whoever shows the item does it.

use warhorn_formats::text::Item;
use warhorn_script::{Code, Entry, Machine, OK, Position, done, op, partial};

use crate::cues::Source;
use crate::{World, record};

/// No item or person gets more added to them than this.
const MOST_ADDED: usize = 16;
/// Nor does a scene have more props that paint themselves.
const MOST_PAINTED: usize = 1024;

/// The trigger that runs when an item appears.
pub const ITEM_INIT: f32 = -50.0;
/// A map icon is set up for a party.
pub const ICON_INIT: f32 = -70.0;

/// A mesh in the picture. What has a higher z covers the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// A number in `meshes.txt`.
    pub mesh: i64,
    pub position: Position,
    pub scale: f32,
    /// `0xAARRGGBB`
    pub color: u32,
}

/// Someone in the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Sitter {
    pub troop: i64,
    pub position: Position,
    /// The number of an action.
    pub action: i64,
    /// Chooses the things of those who are not heroes.
    pub seed: i64,
    /// What they leave behind, as in mission templates.
    pub flags: i64,
    /// What they wear instead.
    pub items: Vec<i64>,
}

/// A horse that nobody has to ride.
#[derive(Debug, Clone, PartialEq)]
pub struct Mount {
    pub item: i64,
    pub position: Position,
}

/// Where a picture in perspective is taken from. The camera looks against the
/// third of its axes, and the second one goes up.
#[derive(Debug, Clone, PartialEq)]
pub struct Eye {
    pub position: Position,
    /// Width and height of what is seen at a distance of 1.
    pub view: [f32; 2],
}

/// Light from far away. It shines along the second of its axes.
#[derive(Debug, Clone, PartialEq)]
pub struct Sun {
    pub position: Position,
    pub color: [f32; 3],
}

/// What a tableau shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Painting {
    /// The number of the tableau.
    pub tableau: i64,
    pub background: u32,
    /// Width and height of what the camera sees. Its middle is at zero.
    pub view: [f32; 2],
    pub layers: Vec<Layer>,
    /// Pictures of people have perspective.
    pub eye: Option<Eye>,
    pub sitters: Vec<Sitter>,
    pub mounts: Vec<Mount>,
    /// Things of the campaign map: the number of an icon and its place.
    pub icons: Vec<(i64, Position)>,
    pub suns: Vec<Sun>,
}

/// Finds a tableau by its name.
pub fn find_tableau(world: &World, id: &str) -> Option<i64> {
    let mut all = world.module.tableaux.iter();
    all.position(|t| t.id == id).map(|at| at as i64)
}

/// What a script does now.
#[derive(Debug, Clone, Default)]
pub struct Easel {
    painting: Option<Painting>,
    /// The tableau that an item gets, and its parameter.
    chosen: Option<(i64, i64)>,
    /// What people in the picture leave behind.
    flags: i64,
    /// What they wear instead of it.
    items: Vec<i64>,
    /// Meshes that the trigger of an item has added to it.
    pub added: Vec<String>,
}

/// Paints a tableau. `None` if its script does nothing that can be shown.
pub fn paint(machine: &mut Machine<World>, tableau: i64, parameter: i64) -> Option<Painting> {
    let module = machine.host.module.clone();
    let record = usize::try_from(tableau).ok();
    let record = record.and_then(|t| module.tableaux.get(t))?;
    machine.host.easel.painting = Some(Painting {
        tableau,
        background: 0xff00_0000,
        view: [1.0; 2],
        layers: Vec::new(),
        eye: None,
        sitters: Vec::new(),
        mounts: Vec::new(),
        icons: Vec::new(),
        suns: Vec::new(),
    });
    machine.host.easel.flags = 0;
    machine.host.easel.items.clear();
    machine.run(&Code::new(&record.operations), &record.id, &[parameter]);
    let painting = machine.host.easel.painting.take()?;
    let empty =
        painting.layers.is_empty() && painting.sitters.is_empty() && painting.icons.is_empty();
    (!empty).then_some(painting)
}

/// What an item shows when someone carries it. The agent is -1 outside of
/// scenes.
pub fn heraldry(
    machine: &mut Machine<World>,
    item: &Item,
    agent: i64,
    troop: i64,
) -> Option<Painting> {
    machine.host.easel.chosen = None;
    machine.host.easel.added.clear();
    // Torches light up in the same trigger, which is done elsewhere.
    let cues = std::mem::take(&mut machine.host.cues);
    for trigger in item.triggers.iter().filter(|t| t.interval == ITEM_INIT) {
        machine.run(&Code::new(&trigger.operations), &item.id, &[agent, troop]);
    }
    machine.host.cues = cues;
    let (tableau, parameter) = machine.host.easel.chosen.take()?;
    paint(machine, tableau, parameter)
}

/// The meshes that the last [`heraldry`] has added to the item.
pub fn added(machine: &mut Machine<World>) -> Vec<String> {
    std::mem::take(&mut machine.host.easel.added)
}

/// What the icon of a party on the map shows, such as the banner of its lord.
pub fn map_icon(machine: &mut Machine<World>, icon: i64, party: i64) -> Option<Painting> {
    let module = machine.host.module.clone();
    let icon = usize::try_from(icon).ok();
    let icon = icon.and_then(|i| module.map_icons.get(i))?;
    machine.host.easel.chosen = None;
    for trigger in icon.triggers.iter().filter(|t| t.interval == ICON_INIT) {
        machine.run(&Code::new(&trigger.operations), &icon.id, &[party]);
    }
    let (tableau, parameter) = machine.host.easel.chosen.take()?;
    paint(machine, tableau, parameter)
}

fn add(w: &mut World, layer: Layer) -> Result<(), warhorn_script::Fault> {
    record(&w.module.mesh_resources, layer.mesh, "mesh")?;
    if let Some(painting) = &mut w.easel.painting {
        painting.layers.push(layer);
    }
    Ok(())
}

/// Nothing stands for the usual size.
fn size(scale: f64) -> f32 {
    if scale > 0.0 { scale as f32 } else { 1.0 }
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::cur_item_set_tableau_material | op::cur_map_icon_set_tableau_material => {
            done(|w, c| {
                let (tableau, parameter) = (c.int(0)?, c.int(1)?);
                record(&w.module.tableaux, tableau, "tableau")?;
                w.easel.chosen = Some((tableau, parameter));
                OK
            })
        }
        op::cur_tableau_set_background_color => done(|w, c| {
            let color = c.int(0)? as u32;
            if let Some(painting) = &mut w.easel.painting {
                painting.background = color;
            }
            OK
        }),
        op::cur_tableau_set_camera_parameters => done(|w, c| {
            let view = [c.fixed(1)? as f32, c.fixed(2)? as f32];
            let near = c.fixed(3)? as f32;
            if let Some(painting) = &mut w.easel.painting
                && view.iter().all(|side| *side > 0.0)
            {
                painting.view = view;
                if c.int(0)? != 0 && near > 0.0 {
                    let position = painting
                        .eye
                        .take()
                        .map_or_else(Position::default, |e| e.position);
                    painting.eye = Some(Eye {
                        position,
                        view: view.map(|side| side / near),
                    });
                }
            }
            OK
        }),
        op::cur_tableau_set_camera_position => done(|w, c| {
            let place = c.position(0)?;
            if let Some(eye) = w.easel.painting.as_mut().and_then(|p| p.eye.as_mut()) {
                eye.position = place;
            }
            OK
        }),
        op::cur_tableau_add_troop => done(|w, c| {
            let sitter = Sitter {
                troop: c.int(0)?,
                position: c.position(1)?,
                action: c.int(2)?,
                seed: c.int_or(3, 0)?,
                flags: w.easel.flags,
                items: w.easel.items.clone(),
            };
            w.troop(sitter.troop)?;
            if let Some(painting) = &mut w.easel.painting {
                painting.sitters.push(sitter);
            }
            OK
        }),
        op::cur_tableau_add_horse => done(|w, c| {
            let mount = Mount {
                item: c.int(0)?,
                position: c.position(1)?,
            };
            w.item(mount.item)?;
            if let Some(painting) = &mut w.easel.painting {
                painting.mounts.push(mount);
            }
            OK
        }),
        op::cur_tableau_add_map_icon => done(|w, c| {
            let icon = (c.int(0)?, c.position(1)?);
            record(&w.module.map_icons, icon.0, "map icon")?;
            if let Some(painting) = &mut w.easel.painting {
                painting.icons.push(icon);
            }
            OK
        }),
        op::cur_tableau_set_override_flags => done(|w, c| {
            w.easel.flags = c.int(0)?;
            OK
        }),
        op::cur_tableau_add_override_item => done(|w, c| {
            let item = c.int(0)?;
            w.item(item)?;
            if w.easel.items.len() < MOST_ADDED {
                w.easel.items.push(item);
            }
            OK
        }),
        op::cur_tableau_clear_override_items => done(|w, _| {
            w.easel.items.clear();
            OK
        }),
        // Only what is rigid is shown: the flags of lances, not cloaks.
        // The mesh is named by a text, in which underscores may have become
        // spaces.
        op::cur_item_add_mesh => partial(|w, c| {
            let name = c.text(w, 0)?;
            let name = name.trim_start_matches("{!}").replace(' ', "_");
            if w.easel.added.len() < MOST_ADDED {
                w.easel.added.push(name);
            }
            OK
        }),
        // A scene prop paints itself, such as a banner or a pavise.
        op::cur_scene_prop_set_tableau_material => done(|w, c| {
            let (tableau, parameter) = (c.int(0)?, c.int(1)?);
            record(&w.module.tableaux, tableau, "tableau")?;
            if let Some(Source::Prop(prop)) = w.cues.speaker
                && let Ok(prop) = usize::try_from(prop)
                && w.stage.field.painted.len() < MOST_PAINTED
            {
                w.stage.field.painted.push((prop, tableau, parameter));
            }
            OK
        }),
        op::cur_tableau_add_sun_light => done(|w, c| {
            let sun = Sun {
                position: c.position(0)?,
                color: [c.fixed(1)? as f32, c.fixed(2)? as f32, c.fixed(3)? as f32],
            };
            if let Some(painting) = &mut w.easel.painting {
                painting.suns.push(sun);
            }
            OK
        }),
        // No picture of the modules that were looked at has one.
        op::cur_tableau_add_point_light => partial(|_, _| OK),
        op::cur_tableau_render_as_alpha_mask => done(|_, _| OK),
        op::cur_tableau_add_mesh => done(|w, c| {
            let layer = Layer {
                mesh: c.int(0)?,
                position: c.position(1)?,
                scale: size(c.fixed(2)?),
                color: u32::MAX,
            };
            add(w, layer)?;
            OK
        }),
        op::cur_tableau_add_mesh_with_vertex_color => done(|w, c| {
            let layer = Layer {
                mesh: c.int(0)?,
                position: c.position(1)?,
                scale: size(c.fixed(2)?),
                color: c.int(4)? as u32,
            };
            add(w, layer)?;
            OK
        }),
        op::cur_tableau_add_mesh_with_scale_and_vertex_color => done(|w, c| {
            let mut position = c.position(1)?;
            position.scale = c.position(2)?.origin;
            let layer = Layer {
                mesh: c.int(0)?,
                position,
                scale: 1.0,
                color: c.int(4)? as u32,
            };
            add(w, layer)?;
            OK
        }),
        op::cur_tableau_set_ambient_light => done(|_, _| OK),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use warhorn_data::Module;
    use warhorn_formats::text::{MapIcon, MeshResource, Operation, Tableau, Trigger};
    use warhorn_vfs::GameDir;

    #[test]
    fn a_map_icon_is_painted_by_its_script() {
        const REGISTER: i64 = 1 << 56;
        let step = |opcode: u32, arguments: &[i64]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let icon = MapIcon {
            id: "icon_banner".to_owned(),
            flags: 0,
            mesh: "banner".to_owned(),
            scale: 1.0,
            sound: 0,
            offset: [0.0; 3],
            triggers: vec![Trigger {
                interval: ICON_INIT,
                // The number of the party goes on to the tableau.
                operations: vec![
                    step(op::store_trigger_param_1, &[REGISTER]),
                    step(op::cur_map_icon_set_tableau_material, &[0, REGISTER]),
                ],
            }],
        };
        let tableau = Tableau {
            id: "tab_banner".to_owned(),
            flags: 0,
            material: "banner".to_owned(),
            values: [64; 6],
            operations: vec![
                step(op::store_script_param_1, &[REGISTER | 1]),
                step(op::cur_tableau_add_mesh, &[0, 0, 0]),
            ],
        };
        let mesh = MeshResource {
            id: "mesh_arms".to_owned(),
            flags: 0,
            mesh: "arms".to_owned(),
            transform: [0.0; 9],
        };
        let module = Module {
            map_icons: vec![icon],
            tableaux: vec![tableau],
            mesh_resources: vec![mesh],
            ..Module::default()
        };
        let mut machine = crate::campaign(Arc::new(module), 1);
        let picture = map_icon(&mut machine, 0, 12).expect("a picture");
        assert_eq!((picture.tableau, picture.layers.len()), (0, 1));
        assert_eq!(machine.state.registers[1], 12);
        // There is no such icon.
        assert!(map_icon(&mut machine, 5, 12).is_none());
    }

    #[test]
    fn scripts_add_to_an_item_and_paint_a_prop() {
        let step = |opcode: u32, arguments: &[i64]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let tableau = Tableau {
            id: "tab_banner".to_owned(),
            flags: 0,
            material: "banner".to_owned(),
            values: [64; 6],
            operations: Vec::new(),
        };
        let module = Module {
            tableaux: vec![tableau],
            ..Module::default()
        };
        let mut machine = crate::campaign(Arc::new(module), 1);
        machine.state.strings[0] = "{!}pike flag".to_owned();
        let code = vec![step(op::cur_item_add_mesh, &[0])];
        machine.run(&Code::new(&code), "item", &[]);
        assert_eq!(added(&mut machine), ["pike_flag"]);
        assert!(added(&mut machine).is_empty());
        let code = vec![step(op::cur_scene_prop_set_tableau_material, &[0, 9])];
        machine.host.cues.speaker = Some(Source::Prop(3));
        machine.run(&Code::new(&code), "prop", &[]);
        assert_eq!(machine.host.stage.field.painted, [(3, 0, 9)]);
    }

    /// The icons of custom banners run their scripts without a fault.
    #[test]
    #[ignore = "needs the game"]
    fn the_banner_icons_of_the_modules_run() {
        let game = GameDir::discover(None).unwrap();
        for name in ["Native", "Diplomacy 4.litdum"] {
            let Ok(module) = warhorn_data::module::load(&game, name) else {
                continue;
            };
            let module = Arc::new(module);
            let mut machine = crate::campaign(Arc::clone(&module), 1);
            let start = machine.program.script("game_start").unwrap();
            machine.call(start, &[]);
            let waits = |icon: &warhorn_formats::text::MapIcon| {
                icon.triggers.iter().any(|t| t.interval == ICON_INIT)
            };
            let mut ran = 0;
            for (number, icon) in module.map_icons.iter().enumerate() {
                if waits(icon) {
                    map_icon(&mut machine, number as i64, crate::MAIN_PARTY);
                    ran += 1;
                }
            }
            assert!(ran > 0, "{name}");
            let faults = &machine.report.faults;
            assert!(faults.is_empty(), "{name}: {faults:?}");
        }
    }

    /// Every shield and every coat with arms can be painted.
    #[test]
    #[ignore = "needs the game"]
    fn shields_of_native_carry_arms() {
        let game = GameDir::discover(None).unwrap();
        let module = Arc::new(warhorn_data::module::load(&game, "Native").unwrap());
        let mut machine = crate::campaign(Arc::clone(&module), 1);
        let start = machine.program.script("game_start").unwrap();
        machine.call(start, &[]);
        // Lords have a banner of their own.
        let lord = (module.troops.iter()).position(|t| t.id == "trp_knight_1_1");
        let mut painted = 0;
        for item in &module.items {
            let Some(painting) = heraldry(&mut machine, item, -1, lord.unwrap() as i64) else {
                continue;
            };
            painted += 1;
            let names = painting.layers.iter().map(|l| {
                let mesh = &module.mesh_resources[l.mesh as usize];
                mesh.id.as_str()
            });
            let names: Vec<_> = names.collect();
            assert!(
                names.iter().any(|n| n.starts_with("mesh_arms")),
                "{names:?}"
            );
        }
        assert_eq!(painted, 29);
    }

    /// Portraits have a camera before the face, and lords their banner.
    #[test]
    #[ignore = "needs the game"]
    fn portraits_of_native_have_people() {
        let game = GameDir::discover(None).unwrap();
        let module = Arc::new(warhorn_data::module::load(&game, "Native").unwrap());
        let mut machine = crate::campaign(Arc::clone(&module), 1);
        let start = machine.program.script("game_start").unwrap();
        machine.call(start, &[]);
        let lord = (module.troops.iter()).position(|t| t.id == "trp_knight_1_1");
        let lord = lord.unwrap() as i64;
        for (id, parameter, near, layers) in [
            ("tab_troop_note_color", lord, 1.5, 1),
            ("tab_troop_character_color", lord, 3.7, 0),
            ("tab_troop_inventory_color", lord * 4, 3.9, 0),
        ] {
            let tableau = find_tableau(&machine.host, id).unwrap();
            let painting = paint(&mut machine, tableau, parameter).unwrap();
            assert_eq!(painting.sitters[0].troop, lord, "{id}");
            assert_eq!(painting.layers.len(), layers, "{id}");
            // The sun shines down and at the front of them.
            let sun = &painting.suns[0];
            assert_eq!(sun.color, [1.75, 1.5, 1.25], "{id}");
            let [_, along, down] = sun.position.axes[1];
            assert!(along < 0.0 && down < -0.5, "{id}: {along} {down}");
            let eye = painting.eye.unwrap();
            let [_, y, z] = eye.position.origin;
            assert!((1.0..near).contains(&y), "{id}: {y}");
            assert!((1.0..3.0).contains(&z), "{id}: {z}");
            assert!(
                eye.position.axes[2][1] > 0.8,
                "{id}: {:?}",
                eye.position.axes
            );
        }
    }
}

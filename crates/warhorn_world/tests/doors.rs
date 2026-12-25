//! Every door of the installed modules, there and back.

use std::collections::BTreeMap;
use std::sync::Arc;

use warhorn_data::module;
use warhorn_formats::sco::Scene;
use warhorn_vfs::GameDir;
use warhorn_world::{campaign, doors};

const ENTRY: u32 = 1;
const PASSAGE: u32 = 5;
/// Everyone meets at an entry point this close to the door they came through.
const NEAR: f32 = 4.0;

#[test]
#[ignore = "needs the game"]
fn doors_lead_there_and_back() {
    let game = GameDir::discover(None).unwrap();
    let module = Arc::new(module::load(&game, "Native").unwrap());
    let mut machine = campaign(Arc::clone(&module), 1);
    let script = machine.program.script("game_start").unwrap();
    machine.call(script, &[]);
    machine.host.realm.hours = 12;

    let read = |scene: usize| {
        let path = format!("Modules/Native/SceneObj/{}.sco", module.scenes[scene].id);
        Some(Scene::parse(&game.read(path.as_ref()).ok()?).unwrap())
    };
    let mut closed = BTreeMap::new();
    let (mut opened, mut returned, mut far) = (0, 0, Vec::new());
    for (from, definition) in module.scenes.iter().enumerate() {
        let id = &definition.id;
        if !id.ends_with("_center") && !id.ends_with("_exterior") {
            continue;
        }
        let Some((party, scene)) = doors::settlement(&machine.host, from).zip(read(from)) else {
            continue;
        };
        for door in scene.objects.iter().filter(|o| o.kind == PASSAGE) {
            doors::enter(&mut machine, from, false);
            let inside = match doors::pass(&mut machine, door.entry, door.menu_entry) {
                Ok(arrival) => arrival,
                Err(said) => {
                    *closed.entry((door.menu_entry, said)).or_insert(0) += 1;
                    continue;
                }
            };
            opened += 1;
            assert_eq!(
                doors::settlement(&machine.host, inside.scene),
                Some(party),
                "{id}"
            );
            let Some(room) = read(inside.scene) else {
                continue;
            };
            assert!(
                room.objects
                    .iter()
                    .any(|o| o.kind == ENTRY && o.entry == inside.entry)
            );
            doors::enter(&mut machine, inside.scene, false);
            for exit in room.objects.iter().filter(|o| o.kind == PASSAGE) {
                let outside = doors::pass(&mut machine, exit.entry, exit.menu_entry);
                let outside = outside.unwrap_or_else(|e| panic!("{id}: {e}"));
                assert_eq!(outside.scene, from, "{id}");
                let place =
                    (scene.objects.iter()).find(|o| o.kind == ENTRY && o.entry == outside.entry);
                let Some(place) = place else {
                    far.push(format!("{id}: no entry point {}", outside.entry));
                    continue;
                };
                let distance = (place.position.iter().zip(door.position))
                    .map(|(a, b)| (a - b).powi(2))
                    .sum::<f32>()
                    .sqrt();
                returned += 1;
                if distance > NEAR {
                    far.push(format!("{id} option {}: {distance:.1} m", door.menu_entry));
                }
            }
        }
    }
    // Only the dungeons are locked: their lords let nobody in. One passage
    // names an option that does nothing.
    let others: Vec<_> = closed.keys().filter(|(option, _)| *option != 7).collect();
    assert_eq!(others.len(), 1, "{closed:#?}");
    assert!(opened > 120 && returned >= opened, "{opened} {returned}");
    // In a few towns the entry point is elsewhere or missing.
    assert!(far.len() < 10, "{far:#?}");
    assert!(
        machine.report.faults.is_empty(),
        "{:?}",
        machine.report.faults
    );
}

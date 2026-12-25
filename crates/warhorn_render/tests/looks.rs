//! The grounds and skies of the modules of the player's game.

use bevy::asset::Assets;
use bevy::image::Image;
use warhorn_data::{Resources, module};
use warhorn_render::ground::GroundTextures;
use warhorn_vfs::GameDir;

#[test]
#[ignore = "needs the game"]
fn every_ground_and_sky_of_both_modules_can_be_drawn() {
    let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
    let game = GameDir::discover(Some(dir.as_ref())).unwrap();
    for name in ["Native", "Diplomacy 4.litdum"] {
        let loaded = module::load(&game, name).unwrap();
        let resources = Resources::load(&game, name).unwrap();
        let mut images = Assets::<Image>::default();
        let ground = GroundTextures::load(&game, &resources, &loaded.ground_specs, &mut images);
        let replaced: Vec<String> = ground.replaced().collect();
        assert!(replaced.is_empty(), "{name}: {replaced:?}");
        if name == "Native" {
            assert!(ground.layers.iter().all(|l| l.changes.is_empty()));
        }
        assert!(!loaded.skyboxes.is_empty(), "{name}");
        for sky in &loaded.skyboxes {
            let mesh = resources.mesh(&sky.mesh);
            let material = mesh.and_then(|m| resources.material(&m.material));
            let texture = material.and_then(|m| m.textures.first());
            let file = texture.and_then(|t| resources.texture(t));
            assert!(file.is_some(), "{name}: sky {}", sky.mesh);
        }
    }
}

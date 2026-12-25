//! The game without a window, for tests.

use std::time::Duration;

use bevy::asset::AssetPlugin;
use bevy::image::ImagePlugin;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::mesh::MeshPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorOptions, PrimaryWindow};
use warhorn_data::Resources;
use warhorn_mission::Catalog;
use warhorn_mission::props::Campaign;
use warhorn_render::Library;
use warhorn_vfs::GameDir;

/// Everything but the plugin of a command. Keys are pressed by the test, and
/// every update takes a sixtieth of a second.
pub fn without_window() -> (App, GameDir, Catalog) {
    with_module("Native")
}

pub fn with_module(module: &str) -> (App, GameDir, Catalog) {
    let game = GameDir::discover(None).unwrap();
    let module = warhorn_data::module::load(&game, module).unwrap();
    let catalog = Catalog::new(module, warhorn_data::noise(&game).unwrap());
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin::default(),
        ImagePlugin::default(),
        MeshPlugin,
    ))
    .init_asset::<StandardMaterial>()
    .init_asset::<bevy::shader::Shader>()
    .init_resource::<GlobalAmbientLight>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .add_message::<bevy::input::keyboard::KeyboardInput>()
    .add_message::<bevy::input::mouse::MouseWheel>()
    .init_resource::<AccumulatedMouseMotion>()
    .init_resource::<AccumulatedMouseScroll>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )))
    .insert_resource(Campaign::new(catalog.module.clone(), false))
    .insert_resource(Library::new(
        game.clone(),
        Resources::load(&game, &catalog.module.name).unwrap(),
    ));
    crate::console::without_window(&mut app);
    app.world_mut()
        .spawn((Window::default(), CursorOptions::default(), PrimaryWindow));
    (app, game, catalog)
}

pub fn begin(app: &mut App) {
    app.finish();
    app.cleanup();
}

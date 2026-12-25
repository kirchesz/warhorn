//! `view scene` and `view all-scenes`.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_mission::sky::{self, TimeOfDay};
use warhorn_mission::{Catalog, LoadedScene, MissionPlugin, SceneEntity, draw_markers};
use warhorn_render::camera::FreeCamera;
use warhorn_world::cues::Weather;

use crate::stage::Stage;

pub struct ViewScenePlugin {
    pub name: String,
    /// The entry point the camera starts at.
    pub entry: Option<u32>,
    pub time: TimeOfDay,
    pub weather: Weather,
}

#[derive(Resource)]
struct Viewed {
    name: String,
    entry: Option<u32>,
    time: TimeOfDay,
    weather: Weather,
}

#[derive(Resource)]
struct Current {
    loaded: LoadedScene,
    markers: bool,
}

/// The scene that `view scene` shows.
pub fn shown(app: &World) -> Option<&str> {
    Some(&app.get_resource::<Current>()?.loaded.id)
}

impl Plugin for ViewScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Viewed {
            name: self.name.clone(),
            entry: self.entry,
            time: self.time,
            weather: self.weather,
        })
        .add_plugins(MissionPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, markers);
    }
}

fn setup(
    mut stage: Stage,
    viewed: Res<Viewed>,
    catalog: Res<Catalog>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let loaded = match catalog.load(&stage.library.game, &viewed.name) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("error: {error}");
            exit.write(AppExit::error());
            return;
        }
    };
    let lens = stage.open(&catalog, &loaded, viewed.time, viewed.weather);

    let entries = loaded.entry_points();
    let start = (entries.iter())
        .find(|(number, _)| viewed.entry.is_none_or(|wanted| wanted == *number))
        .map(|(_, transform)| *transform)
        .unwrap_or_else(|| {
            let center = loaded.center();
            Transform::from_translation(center + Vec3::new(0.0, 15.0, 40.0))
                .looking_at(center, Vec3::Y)
        });
    let projection = Projection::from(PerspectiveProjection {
        far: sky::FAR_PLANE,
        ..default()
    });
    let eye = (
        Camera3d::default(),
        projection,
        FreeCamera::default(),
        start,
    );
    lens.put_on(&mut stage.commands.spawn(eye));
    window.title = format!("{} — {}", warhorn_vfs::ENGINE_NAME, loaded.id);
    stage.commands.insert_resource(Current {
        loaded,
        markers: false,
    });
}

/// G shows and hides entry points and passages.
fn markers(keys: Res<ButtonInput<KeyCode>>, current: Option<ResMut<Current>>, mut gizmos: Gizmos) {
    let Some(mut current) = current else {
        return;
    };
    if keys.just_pressed(KeyCode::KeyG) {
        current.markers = !current.markers;
    }
    if current.markers {
        draw_markers(&current.loaded, &mut gizmos);
    }
}

/// Opens every scene of the module in turn.
pub struct AllScenesPlugin;

/// Frames each scene stays on screen.
const FRAMES_PER_SCENE: u32 = 2;

impl Plugin for AllScenesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MissionPlugin);
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera3d::default(), FreeCamera::default()));
        })
        .add_systems(Update, next_scene);
    }
}

#[derive(Default)]
struct Progress {
    frame: u32,
    next: usize,
    opened: usize,
    objects: usize,
    lights: usize,
    without_file: Vec<String>,
    failed: Vec<String>,
}

fn next_scene(
    mut stage: Stage,
    catalog: Res<Catalog>,
    mut progress: Local<Progress>,
    old: Query<Entity, With<SceneEntity>>,
    mut camera: Single<&mut Transform, With<FreeCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    progress.frame += 1;
    if progress.frame % FRAMES_PER_SCENE != 1 {
        return;
    }
    old.iter().for_each(|e| stage.commands.entity(e).despawn());

    let Some(definition) = catalog.module.scenes.get(progress.next) else {
        println!(
            "{} of {} scenes opened: {} objects, {} lights",
            progress.opened,
            catalog.module.scenes.len(),
            progress.objects,
            progress.lights
        );
        println!("{} scenes have no .sco file", progress.without_file.len());
        println!("{} scenes failed to load", progress.failed.len());
        progress.failed.iter().for_each(|f| println!("  {f}"));
        println!("placeholders or skipped:");
        stage.library.missing.iter().for_each(|m| println!("  {m}"));
        exit.write(if progress.failed.is_empty() {
            AppExit::Success
        } else {
            AppExit::error()
        });
        return;
    };
    progress.next += 1;

    let path = format!(
        "Modules/{}/SceneObj/{}.sco",
        catalog.module.name, definition.id
    );
    if !stage.library.game.root().join(path).is_file() {
        progress.without_file.push(definition.id.clone());
        return;
    }
    match catalog.load(&stage.library.game, &definition.id) {
        Ok(loaded) => {
            progress.lights += stage.spawner().spawn(&catalog, &loaded, false);
            let skies = &catalog.module.skyboxes;
            let sky = sky::choose(skies, TimeOfDay::Day, Weather::FAIR.clouds);
            if let Some(sky) = sky.filter(|_| loaded.sky) {
                stage.sky(sky, sky::far_plane(&catalog.module));
            }
            progress.objects += loaded.scene.objects.len();
            progress.opened += 1;
            **camera = (loaded.entry_points().first())
                .map(|(_, transform)| *transform)
                .unwrap_or_default();
        }
        Err(error) => progress.failed.push(error),
    }
}

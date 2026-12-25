//! Shows a loaded scene in the window: what stands in it, the sky and the
//! weather.

use std::sync::Arc;

use bevy::camera::Hdr;
use bevy::ecs::system::SystemParam;
use bevy::post_process::bloom::{Bloom, BloomPrefilter};
use bevy::prelude::*;
use warhorn_formats::text::{PostFx, Skybox};
use warhorn_mission::sky::{self, Environment, TimeOfDay};
use warhorn_mission::{Catalog, LoadedScene, SceneEntity, Spawner};
use warhorn_render::Library;
use warhorn_render::ground::GroundMaterial;
use warhorn_render::particles::{Emitter, Particles};
use warhorn_world::cues::{Fall, Weather};
use warhorn_world::stage::Heights;

use crate::din::Ground;

/// How much of the blur of `postfx.txt` Bevy needs for the same glow. An
/// estimate.
const GLOW: f32 = 0.6;
/// The fog of the thickest haze, compared with that of a clear day.
const HAZE: f32 = 4.0;
/// Rain takes this much of the sight.
const DAMP: f32 = 2.0;

/// The weather for commands without a campaign.
#[derive(clap::Args, Debug, Clone, Copy, Default)]
pub struct WeatherOptions {
    /// Let it rain, from 0 to 100
    #[arg(long, value_name = "PERCENT", conflicts_with = "snow")]
    rain: Option<i64>,
    /// Let it snow, from 0 to 100
    #[arg(long, value_name = "PERCENT")]
    snow: Option<i64>,
    /// How much of the sky is covered
    #[arg(long, value_name = "PERCENT")]
    clouds: Option<i64>,
    /// How thick the haze is
    #[arg(long, value_name = "PERCENT")]
    haze: Option<i64>,
}

impl WeatherOptions {
    pub fn weather(self) -> Weather {
        let rain = self.rain.map(|amount| (Fall::Rain, amount));
        let falls = rain.or(self.snow.map(|amount| (Fall::Snow, amount)));
        let fair = Weather::FAIR;
        Weather {
            clouds: (self.clouds).unwrap_or(if falls.is_some() { 90 } else { fair.clouds }),
            haze: self.haze.unwrap_or(fair.haze),
            falls,
        }
    }
}

#[derive(SystemParam)]
pub struct Stage<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub library: ResMut<'w, Library>,
    meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    ground_materials: ResMut<'w, Assets<GroundMaterial>>,
    ambient: ResMut<'w, GlobalAmbientLight>,
    particles: Option<ResMut<'w, Particles>>,
}

/// What the camera needs to see a scene as it should be seen.
#[derive(Default)]
pub struct Lens {
    fog: Option<DistanceFog>,
    bloom: Option<Bloom>,
}

impl Lens {
    pub fn put_on(self, camera: &mut EntityCommands) {
        match self.fog {
            Some(fog) => camera.insert(fog),
            None => camera.remove::<DistanceFog>(),
        };
        match self.bloom {
            Some(bloom) => camera.insert((bloom, Hdr)),
            None => camera.remove::<Bloom>(),
        };
    }
}

/// Rain and snow fall around the camera.
#[derive(Component)]
pub struct Falling {
    /// Above the camera.
    height: f32,
}

type Eyes = (With<Camera3d>, Without<Falling>);

pub fn fall(
    cameras: Query<(&Camera, &Transform), Eyes>,
    mut falling: Query<(&mut Transform, &Falling)>,
) {
    let Some((_, eye)) = cameras.iter().find(|(c, _)| c.is_active) else {
        return;
    };
    // Most of it falls before the eyes.
    let ahead = eye.forward().with_y(0.0).normalize_or_zero() * 4.0;
    for (mut place, falling) in &mut falling {
        place.translation = eye.translation + ahead + Vec3::Y * falling.height;
    }
}

/// The glow of bright things, as a skybox wants it.
fn bloom(effects: &[PostFx], name: &str) -> Option<Bloom> {
    let effect = effects.iter().find(|e| e.id == name)?;
    let [_, _, _, _, threshold, _, _, blur, ..] = effect.values;
    (blur > 0.01).then(|| Bloom {
        intensity: (blur * GLOW).min(0.4),
        prefilter: BloomPrefilter {
            // The original compares with a picture whose white is below 1.
            threshold: 1.0 + threshold,
            threshold_softness: 0.5,
        },
        composite_mode: bevy::post_process::bloom::BloomCompositeMode::Additive,
        ..Bloom::NATURAL
    })
}

impl<'w, 's> Stage<'w, 's> {
    pub fn spawner(&mut self) -> Spawner<'_, 'w, 's> {
        Spawner {
            commands: &mut self.commands,
            library: &mut self.library,
            meshes: &mut self.meshes,
            images: &mut self.images,
            materials: &mut self.materials,
            ground_materials: &mut self.ground_materials,
        }
    }

    pub fn sky(&mut self, sky: &Skybox, far: f32) -> Environment {
        self.spawner().sky(sky, far)
    }

    fn falls(&mut self, fall: Fall, amount: i64) {
        // Rain lives for half a second and snow for two.
        let (name, height) = match fall {
            Fall::Rain => ("game_rain", 3.5),
            Fall::Snow => ("game_snow", 5.0),
        };
        let system = self.particles.as_ref().and_then(|p| p.find(name));
        if let Some(system) = system {
            self.commands.spawn((
                SceneEntity,
                Falling { height },
                Emitter::new(system, amount as f32 / 50.0),
                Transform::default(),
            ));
        }
    }

    /// Spawns a scene with its sky and light.
    pub fn open(
        &mut self,
        catalog: &Catalog,
        loaded: &LoadedScene,
        time: TimeOfDay,
        weather: Weather,
    ) -> Lens {
        let night = time == TimeOfDay::Night;
        let lights = self.spawner().spawn(catalog, loaded, night);
        println!(
            "{}: {} objects, {lights} lights",
            loaded.id,
            loaded.scene.objects.len()
        );
        let module = &catalog.module;
        let sky = (loaded.sky)
            .then(|| sky::choose(&module.skyboxes, time, weather.clouds))
            .flatten();
        self.library.sky = None;
        let environment = sky.map(|sky| self.sky(sky, sky::far_plane(module)));
        if loaded.sky && sky.is_none() {
            (self.library.missing).insert("sky: the module lists none".to_owned());
        }
        for missing in &self.library.missing {
            println!("  placeholder or skipped: {missing}");
        }
        *self.ambient = match &environment {
            Some(environment) => environment.ambient.clone(),
            None => GlobalAmbientLight {
                brightness: 250.0,
                ..default()
            },
        };
        let falls = weather.falls.filter(|_| !loaded.indoors);
        if let Some((fall, amount)) = falls {
            self.falls(fall, amount);
        }
        let heights = loaded.outdoors.as_ref().map(|o| o.ground.clone());
        let water = loaded.water();
        self.commands.insert_resource(Ground {
            indoors: loaded.indoors,
            water,
            heights: heights.map(|ground| {
                let height = move |x: f32, y: f32| ground.height_at(x, y);
                Arc::new(height) as Arc<Heights>
            }),
            falls: falls.map(|(fall, _)| fall),
        });
        if let Some(particles) = &mut self.particles {
            particles.clear();
            particles.water = water;
            particles.light = environment.as_ref().map_or(Vec3::splat(0.5), |e| e.light);
        }
        let postfx = sky.map_or("pfx_indoors", |sky| sky.postfx.as_str());
        let fog = environment.map(|e| {
            let mut fog = e.fog;
            if let FogFalloff::Exponential { density } = &mut fog.falloff {
                let haze = weather.haze as f32 / 100.0;
                *density *= 1.0 + (HAZE - 1.0) * haze;
                *density *= if falls.is_some() { DAMP } else { 1.0 };
            }
            fog
        });
        Lens {
            fog,
            bloom: bloom(&module.postfx, postfx),
        }
    }
}

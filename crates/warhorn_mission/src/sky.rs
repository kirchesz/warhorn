//! Sky dome, sun, ambient light and fog, as `skyboxes.txt` describes them.

use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_formats::text::Skybox;
use warhorn_render::library::SkyReport;
use warhorn_render::to_bevy_vec;

use crate::{SceneEntity, Spawner};

// Skybox flags: the low bits are the time of day.
const TIME: i64 = 0x0f;
/// How cloudy it is, from 0 to 3.
const CLOUDS: i64 = 0x30;
const DAWN: i64 = 1;
const NIGHT: i64 = 2;
/// Marks the variant meant for HDR.
const HDR: i64 = 0x2000_0000;

/// Sky dome meshes are about 1.5 m in radius.
const DOME_SCALE: f32 = 2000.0;
/// Enough to see the whole dome.
pub const FAR_PLANE: f32 = 4000.0;

/// How far one can see in scenes: `far_plane_distance` of the module, if it
/// names it. The sky is drawn nearer then.
pub fn far_plane(module: &Module) -> f32 {
    let named = module.ini.number("far_plane_distance");
    named.map_or(FAR_PLANE, |far| far.clamp(50.0, FAR_PLANE))
}

/// Not calibrated against the original yet: lux for a sun color of 1 and
/// brightness for an ambient color of 1.
const SUN_LUX: f32 = 6000.0;
const AMBIENT: f32 = 6000.0;
/// The light of the sun and the sky on a sunny day.
const SUNNY: f32 = 1.75;
/// Fog density times the distance where the original starts it.
const FOG_DENSITY: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeOfDay {
    #[default]
    Day,
    Sunset,
    Night,
}

impl TimeOfDay {
    /// The sun is low for two hours after dawn and before dusk. An estimate.
    pub fn at(hour: i64) -> Self {
        match hour.rem_euclid(24) {
            6..18 => Self::Day,
            4..20 => Self::Sunset,
            _ => Self::Night,
        }
    }
}

/// The plain skybox for a time of day whose clouds, from 0 to 100, come
/// nearest.
pub fn choose(skyboxes: &[Skybox], time: TimeOfDay, clouds: i64) -> Option<&Skybox> {
    let wanted = |flags: i64| match flags & TIME {
        DAWN => time == TimeOfDay::Sunset,
        NIGHT => time == TimeOfDay::Night,
        _ => time == TimeOfDay::Day,
    };
    let level = (clouds / 25).clamp(0, 3);
    (skyboxes.iter())
        .filter(|s| s.flags & HDR == 0 && wanted(s.flags))
        .min_by_key(|s| ((s.flags & CLOUDS) / 0x10 - level).abs())
}

/// Keeps the dome centered on the camera.
#[derive(Component)]
pub struct SkyDome;

type Eyes = (With<Camera3d>, Without<SkyDome>);

pub fn follow_camera(
    camera: Query<(&Camera, &Transform), Eyes>,
    mut domes: Query<&mut Transform, With<SkyDome>>,
) {
    if let Some((_, camera)) = camera.iter().find(|(camera, _)| camera.is_active) {
        for mut dome in &mut domes {
            dome.translation = camera.translation;
        }
    }
}

/// The unit vector from the ground to the sun, in Warband axes.
fn toward_sun(sky: &Skybox) -> [f32; 3] {
    let (sin, cos) = sky.sun_heading.to_radians().sin_cos();
    let (up, flat) = sky.sun_altitude.to_radians().sin_cos();
    [sin * flat, cos * flat, up]
}

fn split_color(color: [f32; 3]) -> (Color, f32) {
    let peak = color.into_iter().fold(1e-6f32, f32::max);
    let [r, g, b] = color.map(|c| c / peak);
    (Color::linear_rgb(r, g, b), peak)
}

/// What the camera and the world need besides the spawned entities.
pub struct Environment {
    pub fog: DistanceFog,
    pub ambient: GlobalAmbientLight,
    /// The light on things that have no sides, such as smoke. 1 on a sunny day.
    pub light: Vec3,
}

impl Spawner<'_, '_, '_> {
    pub fn sky(&mut self, sky: &Skybox, far: f32) -> Environment {
        let [b, g, r, _] = (sky.fog_color as u32).to_le_bytes();
        let fog_color = Color::srgb_u8(r, g, b);
        let mut drawn = SkyReport {
            mesh: sky.mesh.clone(),
            ..SkyReport::default()
        };
        drawn.material = (self.library.data.mesh(&sky.mesh)).map(|m| m.material.clone());
        drawn.texture = (drawn.material.as_deref())
            .and_then(|m| self.library.data.material(m))
            .and_then(|m| m.textures.first().cloned());
        let texture = drawn.texture.as_deref();
        let texture = texture.and_then(|t| self.library.image(t, self.images));
        let lacks = match (&drawn.material, &drawn.texture, &texture) {
            (None, ..) => Some("no mesh"),
            (_, None, _) => Some("no material"),
            (.., None) => Some("no texture that can be read"),
            _ => None,
        };
        if let Some(what) = lacks {
            self.missing(format!("sky {}: {what}", sky.mesh));
        }
        self.library.sky = Some(drawn);
        let material = self.materials.add(StandardMaterial {
            // Without its picture the sky has the color of the haze.
            base_color: texture.as_ref().map_or(fog_color, |_| Color::WHITE),
            base_color_texture: texture,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        });
        let parts = (self.library).model(&sky.mesh, 0, self.meshes, self.images, self.materials);
        for part in parts {
            self.commands.spawn((
                SceneEntity,
                SkyDome,
                Mesh3d(part.mesh),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(Vec3::splat(DOME_SCALE * far / FAR_PLANE)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }

        let (color, strength) = split_color(sky.sun_color);
        self.commands.spawn((
            SceneEntity,
            DirectionalLight {
                color,
                illuminance: strength * SUN_LUX,
                shadow_maps_enabled: true,
                ..default()
            },
            CascadeShadowConfigBuilder {
                maximum_distance: 150.0,
                first_cascade_far_bound: 12.0,
                ..default()
            }
            .build(),
            Transform::from_translation(to_bevy_vec(toward_sun(sky)))
                .looking_at(Vec3::ZERO, Vec3::Y),
        ));

        let (color, strength) = split_color(sky.ambient_color);
        Environment {
            fog: DistanceFog {
                color: fog_color,
                falloff: FogFalloff::Exponential {
                    density: FOG_DENSITY / sky.fog_start.max(1.0),
                },
                ..default()
            },
            ambient: GlobalAmbientLight {
                color,
                brightness: strength * AMBIENT,
                ..default()
            },
            light: {
                let sum = Vec3::from(sky.sun_color) + Vec3::from(sky.ambient_color);
                (sum / SUNNY).map(|c| c.clamp(0.0, 1.0).sqrt())
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_ini_says_how_far_one_can_see() {
        let far = |ini: &str| {
            far_plane(&Module {
                ini: warhorn_formats::ini::ModuleIni::parse(ini),
                ..Module::default()
            })
        };
        assert_eq!(far(""), FAR_PLANE);
        assert_eq!(far("far_plane_distance = 1250"), 1250.0);
        assert_eq!(far("far_plane_distance = 1e9"), FAR_PLANE);
    }

    fn sky(flags: i64) -> Skybox {
        Skybox {
            mesh: String::new(),
            flags,
            sun_heading: 180.0,
            sun_altitude: 0.0,
            flare_strength: 0.0,
            postfx: String::new(),
            sun_color: [1.0; 3],
            hemisphere_color: [0.0; 3],
            ambient_color: [0.0; 3],
            fog_start: 100.0,
            fog_color: 0,
        }
    }

    #[test]
    fn picks_the_time_of_day() {
        let all = [sky(HDR | 0x10), sky(0x10), sky(0x12), sky(0x11), sky(0x30)];
        let flags = |time| choose(&all, time, 30).unwrap().flags;
        assert_eq!(flags(TimeOfDay::Day), 0x10);
        assert_eq!(flags(TimeOfDay::Night), 0x12);
        assert_eq!(flags(TimeOfDay::Sunset), 0x11);
        assert_eq!(choose(&all, TimeOfDay::Day, 90).unwrap().flags, 0x30);
        assert_eq!(choose(&all, TimeOfDay::Night, 90).unwrap().flags, 0x12);
        assert_eq!(TimeOfDay::at(43), TimeOfDay::Sunset);
    }

    #[test]
    fn heading_180_is_south() {
        let [x, y, z] = toward_sun(&sky(0));
        assert!(x.abs() < 1e-6 && (y + 1.0).abs() < 1e-6 && z.abs() < 1e-6);
    }
}

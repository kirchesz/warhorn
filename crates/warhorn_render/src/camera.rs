//! A free-flying camera: WASD to move, Q and E for down and up, hold the right
//! mouse button to look around, wheel to change speed, Shift to go faster.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

#[derive(Component)]
pub struct FreeCamera {
    /// Meters per second.
    pub speed: f32,
}

impl Default for FreeCamera {
    fn default() -> Self {
        Self { speed: 4.0 }
    }
}

pub struct FreeCameraPlugin;

impl Plugin for FreeCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, fly);
    }
}

fn fly(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    time: Res<Time>,
    mut cameras: Query<(&mut Transform, &mut FreeCamera)>,
) {
    for (mut transform, mut camera) in &mut cameras {
        if scroll.delta.y != 0.0 {
            camera.speed = (camera.speed * 1.2f32.powf(scroll.delta.y.signum())).clamp(0.2, 200.0);
        }
        if buttons.pressed(MouseButton::Right) && motion.delta != Vec2::ZERO {
            let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
            let pitch = (pitch - motion.delta.y * 0.003).clamp(-1.54, 1.54);
            let yaw = yaw - motion.delta.x * 0.003;
            transform.rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
        }
        let axis = |plus, minus| f32::from(keys.pressed(plus)) - f32::from(keys.pressed(minus));
        let direction = transform.rotation
            * Vec3::new(
                axis(KeyCode::KeyD, KeyCode::KeyA),
                0.0,
                axis(KeyCode::KeyS, KeyCode::KeyW),
            )
            + Vec3::Y * axis(KeyCode::KeyE, KeyCode::KeyQ);
        let boost = if keys.pressed(KeyCode::ShiftLeft) {
            4.0
        } else {
            1.0
        };
        transform.translation +=
            direction.normalize_or_zero() * camera.speed * boost * time.delta_secs();
    }
}

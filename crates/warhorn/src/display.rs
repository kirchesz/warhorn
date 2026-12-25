//! Opens the window on the display that was asked for.

use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryWindow, WindowResolution};
use bevy::winit::WinitMonitors;

/// The part of the display that a window may take.
const SHARE: f32 = 0.95;

/// Shows the window on this display, counted from 1. On a small display the
/// window becomes smaller.
pub struct DisplayPlugin(pub usize);

#[derive(Resource)]
struct Wanted(usize);

impl Plugin for DisplayPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Wanted(self.0))
            .add_systems(Update, show.run_if(resource_exists::<Wanted>));
    }
}

fn show(
    mut commands: Commands,
    wanted: Res<Wanted>,
    displays: Res<WinitMonitors>,
    monitors: Query<(Entity, &Monitor)>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    // They are known a moment after the start.
    if monitors.is_empty() {
        return;
    }
    commands.remove_resource::<Wanted>();
    let handle = wanted.0.checked_sub(1).and_then(|n| displays.nth(n));
    let found = (monitors.iter())
        .find(|(entity, _)| handle.is_some() && displays.find_entity(*entity) == handle);
    let Some((_, monitor)) = found else {
        eprintln!("warning: there is no display {}", wanted.0);
        return;
    };
    let room = monitor.physical_size().as_vec2();
    let size = fitting(window.physical_size().as_vec2(), room);
    if size != window.physical_size() {
        let scale = window.resolution.scale_factor_override();
        window.resolution = WindowResolution::new(size.x, size.y);
        window.resolution.set_scale_factor_override(scale);
    }
    let corner = ((room - size.as_vec2()) / 2.0).as_ivec2();
    window.position = WindowPosition::At(monitor.physical_position + corner);
}

/// Reads a size such as 1280x960.
pub fn size(text: &str) -> Result<UVec2, String> {
    let read = |part: &str| part.parse().ok().filter(|n| (320..=16_384).contains(n));
    let parts = text.split_once('x').map(|(w, h)| (read(w), read(h)));
    match parts {
        Some((Some(w), Some(h))) => Ok(UVec2::new(w, h)),
        _ => Err("expected a size such as 1280x960".to_owned()),
    }
}

/// The size of a window with the same shape that fits.
fn fitting(size: Vec2, room: Vec2) -> UVec2 {
    let scale = (room * SHARE / size).min_element().min(1.0);
    (size * scale).as_uvec2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sizes() {
        assert_eq!(size("1280x960"), Ok(UVec2::new(1280, 960)));
        assert!(size("1280").is_err() && size("1x960").is_err());
    }

    #[test]
    fn windows_fit_the_display() {
        let window = Vec2::new(1280.0, 720.0);
        let size = fitting(window, Vec2::new(1920.0, 1080.0));
        assert_eq!(size, UVec2::new(1280, 720));
        let size = fitting(window, Vec2::new(1080.0, 1920.0));
        assert_eq!(size, UVec2::new(1026, 577));
    }
}

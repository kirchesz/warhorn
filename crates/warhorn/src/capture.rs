//! `--screenshot`: waits for assets to reach the GPU, saves one picture, exits.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};

/// Frames to keep running so the file is written.
const COOL_DOWN: u32 = 30;

pub struct CapturePlugin {
    pub path: PathBuf,
    /// Seconds before the picture is taken. Shaders have to compile and
    /// assets to reach the GPU.
    pub after: f32,
}

#[derive(Resource)]
struct Capture {
    path: PathBuf,
    after: f32,
    frames: u32,
    requested: bool,
    taken_at: Option<u32>,
}

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Capture {
            path: self.path.clone(),
            after: self.after,
            frames: 0,
            requested: false,
            taken_at: None,
        })
        .add_systems(Update, run);
    }
}

fn run(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    capture.frames += 1;
    if !capture.requested && time.elapsed_secs() > capture.after {
        capture.requested = true;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(capture.path.clone()))
            .observe(|_: On<ScreenshotCaptured>, mut capture: ResMut<Capture>| {
                capture.taken_at = Some(capture.frames);
            });
    }
    if capture
        .taken_at
        .is_some_and(|at| capture.frames > at + COOL_DOWN)
    {
        exit.write(AppExit::Success);
    }
}

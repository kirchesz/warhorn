//! `view particle`.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_render::camera::FreeCamera;
use warhorn_render::particles::{Emitter, Particles};

pub struct ViewParticlePlugin {
    pub system: usize,
}

#[derive(Resource)]
struct Current(usize);

/// Where the particles come from.
#[derive(Component)]
struct Source;

impl Plugin for ViewParticlePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Current(self.system))
            .insert_resource(ClearColor(Color::srgb(0.2, 0.22, 0.26)))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn((Camera3d::default(), FreeCamera::default()));
            })
            .add_systems(Update, (switch, show, ground).chain());
    }
}

/// Left and right go through the systems of the module.
fn switch(
    keys: Res<ButtonInput<KeyCode>>,
    particles: Res<Particles>,
    mut current: ResMut<Current>,
) {
    let count = particles.len();
    if keys.just_pressed(KeyCode::ArrowRight) {
        current.0 = (current.0 + 1) % count;
    } else if keys.just_pressed(KeyCode::ArrowLeft) {
        current.0 = (current.0 + count - 1) % count;
    }
}

fn show(
    mut commands: Commands,
    current: Res<Current>,
    mut particles: ResMut<Particles>,
    old: Query<Entity, With<Source>>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if !current.is_changed() {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    particles.clear();
    let Some(recipe) = particles.recipe(current.0) else {
        return;
    };
    commands.spawn((Source, Emitter::new(current.0, 1.0), Transform::default()));
    let distance = (recipe.reach() * 1.6).clamp(0.4, 60.0);
    let eye = Vec3::new(0.3, 0.35, 1.0).normalize() * distance;
    **camera = Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y);
    window.title = format!(
        "{} — {}: {} in a second, each for {:.1} s",
        warhorn_vfs::ENGINE_NAME,
        recipe.id,
        recipe.rate,
        recipe.life
    );
}

/// A cross of a meter on the ground, to see how large everything is.
fn ground(mut gizmos: Gizmos) {
    let color = Color::srgb(0.45, 0.45, 0.5);
    for way in [Vec3::X, Vec3::Z] {
        gizmos.line(way * -0.5, way * 0.5, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;
    use warhorn_render::Library;
    use warhorn_render::particles::ParticlePlugin;

    #[test]
    #[ignore = "needs the game"]
    fn all_particles_of_native_can_be_seen() {
        let (mut app, _, catalog) = testing::without_window();
        let systems = &catalog.module.particle_systems;
        app.insert_resource(Particles::new(systems))
            .add_plugins(ParticlePlugin);
        app.world_mut().spawn(Camera3d::default());
        for index in 0..systems.len() {
            app.world_mut().spawn((
                Emitter::new(index, 1.0),
                Transform::from_xyz(0.0, 0.0, -5.0),
            ));
        }
        testing::begin(&mut app);
        // The rarest come every few seconds.
        let mut seen = vec![false; systems.len()];
        for _ in 0..600 {
            app.update();
            let particles = app.world().resource::<Particles>();
            for (index, seen) in seen.iter_mut().enumerate() {
                *seen |= particles.alive(index) > 0;
            }
        }
        let library = app.world().resource::<Library>();
        for (system, seen) in systems.iter().zip(seen) {
            assert!(seen, "{}", system.id);
            let mesh = library.data.mesh(&system.mesh);
            let mesh = mesh.unwrap_or_else(|| panic!("{} has no mesh", system.id));
            assert!(!mesh.triangles.is_empty(), "{}", system.id);
        }
        assert!(library.missing.is_empty(), "{:?}", library.missing);
        println!("{} systems", systems.len());
    }
}

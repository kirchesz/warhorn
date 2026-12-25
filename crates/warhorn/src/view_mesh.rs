//! `view mesh` and `view all-meshes`.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use warhorn_formats::brf::{Body, BodyPart};
use warhorn_render::camera::FreeCamera;
use warhorn_render::{Library, to_bevy_vec};

pub struct ViewMeshPlugin {
    pub name: String,
    pub body: bool,
}

#[derive(Resource)]
struct Viewed {
    name: String,
    lod: u32,
    show_body: bool,
    changed: bool,
}

#[derive(Component)]
struct Model;

impl Plugin for ViewMeshPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Viewed {
            name: self.name.to_lowercase(),
            lod: 0,
            show_body: self.body,
            changed: true,
        })
        .add_systems(Startup, setup)
        .add_systems(Update, (controls, show, draw_body).chain());
    }
}

fn setup(mut commands: Commands, mut ambient: ResMut<GlobalAmbientLight>) {
    ambient.brightness = 1500.0;
    commands.spawn((
        Camera3d::default(),
        FreeCamera::default(),
        Transform::default(),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            ..default()
        },
        Transform::from_xyz(2.0, 4.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn controls(keys: Res<ButtonInput<KeyCode>>, mut viewed: ResMut<Viewed>, library: Res<Library>) {
    if keys.just_pressed(KeyCode::KeyL) {
        viewed.lod = (viewed.lod + 1) % library.data.lod_count(&viewed.name);
        viewed.changed = true;
    }
    if keys.just_pressed(KeyCode::KeyB) {
        viewed.show_body = !viewed.show_body;
    }
    let step = i64::from(keys.just_pressed(KeyCode::ArrowRight))
        - i64::from(keys.just_pressed(KeyCode::ArrowLeft));
    if step != 0 {
        // Skip the parts and levels of detail, which have dots in their names.
        let names: Vec<&String> = (library.data.mesh_names.iter())
            .filter(|n| !n.contains('.'))
            .collect();
        let at = names.iter().position(|n| **n == viewed.name).unwrap_or(0) as i64;
        let next = (at + step).rem_euclid(names.len() as i64);
        viewed.name = names[next as usize].clone();
        viewed.lod = 0;
        viewed.changed = true;
    }
}

#[expect(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    mut viewed: ResMut<Viewed>,
    mut library: ResMut<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<Model>>,
    mut camera: Single<&mut Transform, With<FreeCamera>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if !viewed.changed {
        return;
    }
    viewed.changed = false;
    old.iter().for_each(|e| commands.entity(e).despawn());

    let parts = library.model(
        &viewed.name,
        viewed.lod,
        &mut meshes,
        &mut images,
        &mut materials,
    );
    for part in parts {
        commands.spawn((Model, Mesh3d(part.mesh), MeshMaterial3d(part.material)));
    }

    let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
    for mesh in library.data.model(&viewed.name, viewed.lod) {
        for position in &mesh.positions {
            let p = to_bevy_vec(*position);
            min = min.min(p);
            max = max.max(p);
        }
    }
    if min.x <= max.x {
        let center = (min + max) / 2.0;
        let distance = (max - min).length().max(0.2) * 1.3;
        // Warband models face +y, which is -z here: look from the front.
        let eye = center + Vec3::new(0.35, 0.25, -1.0).normalize() * distance;
        **camera = Transform::from_translation(eye).looking_at(center, Vec3::Y);
    }
    window.title = format!(
        "{} — {} (LOD {}/{})",
        warhorn_vfs::ENGINE_NAME,
        viewed.name,
        viewed.lod,
        library.data.lod_count(&viewed.name) - 1
    );
}

/// Draws the collision body that goes with the model, as lines.
fn draw_body(viewed: Res<Viewed>, library: Res<Library>, mut gizmos: Gizmos) {
    if !viewed.show_body {
        return;
    }
    let body = (library.data.body(&format!("bo_{}", viewed.name)))
        .or_else(|| library.data.body(&viewed.name));
    if let Some(body) = body {
        draw(body, &mut gizmos);
    }
}

fn draw(body: &Body, gizmos: &mut Gizmos) {
    let color = Color::srgb(0.2, 1.0, 0.2);
    let mut outline = |points: &[[f32; 3]], indices: &mut dyn Iterator<Item = u32>| {
        let mut ring: Vec<Vec3> = indices
            .filter_map(|i| points.get(i as usize))
            .map(|p| to_bevy_vec(*p))
            .collect();
        if let Some(first) = ring.first().copied() {
            ring.push(first);
            gizmos.linestrip(ring, color);
        }
    };
    for part in &body.parts {
        match part {
            BodyPart::Manifold { positions, faces } => {
                for face in faces {
                    outline(positions, &mut face.indices.iter().copied());
                }
            }
            BodyPart::Face { positions, .. } => {
                outline(positions, &mut (0..positions.len() as u32));
            }
            _ => {}
        }
    }
    for part in &body.parts {
        match part {
            BodyPart::Sphere { radius, center, .. } => {
                gizmos.sphere(to_bevy_vec(*center), *radius, color);
            }
            BodyPart::Capsule {
                radius, start, end, ..
            } => {
                let (a, b) = (to_bevy_vec(*start), to_bevy_vec(*end));
                gizmos.sphere(a, *radius, color);
                gizmos.sphere(b, *radius, color);
                gizmos.line(a, b, color);
            }
            _ => {}
        }
    }
}

/// Spawns every mesh in batches, so that each one reaches the GPU.
pub struct AllMeshesPlugin;

const BATCH: usize = 200;
/// Frames each batch stays on screen.
const FRAMES_PER_BATCH: u32 = 2;

impl Plugin for AllMeshesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, show_batch);
    }
}

#[derive(Default)]
struct Progress {
    frame: u32,
    next: usize,
    drawn: usize,
}

#[expect(clippy::too_many_arguments)]
fn show_batch(
    mut commands: Commands,
    mut progress: Local<Progress>,
    mut library: ResMut<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<Model>>,
    mut exit: MessageWriter<AppExit>,
) {
    progress.frame += 1;
    if progress.frame % FRAMES_PER_BATCH != 1 {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    let total = library.data.mesh_names.len();
    if progress.next >= total {
        let missing = library.missing.len();
        println!("{total} mesh names, {} parts drawn", progress.drawn);
        println!("{missing} things were replaced by placeholders:");
        library.missing.iter().for_each(|m| println!("  {m}"));
        exit.write(AppExit::Success);
        return;
    }
    let end = (progress.next + BATCH).min(total);
    let names: Vec<String> = library.data.mesh_names[progress.next..end].to_vec();
    progress.next = end;
    for name in names {
        // Each name is one mesh here; parts are drawn under their own names.
        let Some(source) = library.data.mesh(&name) else {
            continue;
        };
        let material = source.material.clone();
        let Some(mesh) = warhorn_render::convert::mesh(source) else {
            library
                .missing
                .insert(format!("mesh {name} (not drawable)"));
            continue;
        };
        let material = library.material(&material, &mut images, &mut materials);
        commands.spawn((Model, Mesh3d(meshes.add(mesh)), MeshMaterial3d(material)));
        progress.drawn += 1;
    }
}

//! Plants that the terrain generator grows. Trees and rocks are ordinary
//! entities. Grass is merged into blocks, which exist only near the camera.

use std::collections::HashMap;

use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use warhorn_formats::text::FloraKind;
use warhorn_render::to_bevy_vec;
use warhorn_terrain::Plant;

use crate::{SceneEntity, Spawner};

/// Side of a grass block in meters.
const BLOCK: f32 = 20.0;
/// Grass thins out between these distances.
const FADE: std::ops::Range<f32> = 40.0..60.0;
/// Blocks appear a bit earlier than they can be seen, and stay a bit longer.
const BUILD_DISTANCE: f32 = 75.0;
const DROP_DISTANCE: f32 = 95.0;

type BlockKey = [i32; 2];

/// The part of the grass that grows, from 0 to 1.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct GrassDensity(pub f32);

impl Default for GrassDensity {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Whether a plant grows. The same ones are left out every time.
fn grows(at: Vec3, density: f32) -> bool {
    // Any number that is different for neighbours will do.
    let chance = (at.x * 12.9898 + at.z * 78.233).sin() * 43_758.547;
    chance.rem_euclid(1.0) < density
}

/// One material's share of a grass model.
struct Tuft {
    mesh: Mesh,
    material: Handle<StandardMaterial>,
}

/// All grass of a scene. Its blocks are children of this entity.
#[derive(Component)]
pub struct GrassField {
    tufts: Vec<Tuft>,
    blocks: HashMap<BlockKey, Vec<(usize, Transform)>>,
    built: HashMap<BlockKey, Entity>,
}

pub(crate) fn plant_transform(plant: &Plant) -> Transform {
    let up = to_bevy_vec(plant.up).normalize_or(Vec3::Y);
    let [x, y, z] = plant.scale;
    Transform {
        translation: to_bevy_vec(plant.position),
        rotation: Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(plant.yaw),
        scale: Vec3::new(x, z, y),
    }
}

fn block_center([x, z]: BlockKey) -> Vec2 {
    (Vec2::new(x as f32, z as f32) + 0.5) * BLOCK
}

impl Spawner<'_, '_, '_> {
    pub(crate) fn plants(&mut self, plants: &[Plant], kinds: &[FloraKind]) {
        for plant in plants {
            let mesh = &kinds[plant.kind].variants[plant.variant].mesh;
            self.model(mesh, plant_transform(plant));
        }
    }

    pub(crate) fn grass(&mut self, grass: &[Plant], kinds: &[FloraKind]) {
        let mut tufts = Vec::new();
        let mut known: HashMap<(usize, usize), std::ops::Range<usize>> = HashMap::new();
        let mut blocks: HashMap<BlockKey, Vec<(usize, Transform)>> = HashMap::new();
        for plant in grass {
            let key = (plant.kind, plant.variant);
            let parts = known.entry(key).or_insert_with(|| {
                let from = tufts.len();
                let mesh = &kinds[plant.kind].variants[plant.variant].mesh;
                for part in (self.library).model(mesh, 0, self.meshes, self.images, self.materials)
                {
                    if let Some(mesh) = self.meshes.get(&part.mesh) {
                        // Light grass like the ground it grows on.
                        let up = vec![[0.0, 1.0, 0.0]; mesh.count_vertices()];
                        tufts.push(Tuft {
                            mesh: mesh
                                .clone()
                                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up),
                            material: part.material,
                        });
                    }
                }
                from..tufts.len()
            });
            // Grass without a mesh leaves no block behind: a block has parts.
            if parts.start == parts.end {
                continue;
            }
            let transform = plant_transform(plant);
            let block = [transform.translation.x, transform.translation.z]
                .map(|v| (v / BLOCK).floor() as i32);
            (blocks.entry(block).or_default()).extend(parts.clone().map(|part| (part, transform)));
        }
        self.commands.spawn((
            SceneEntity,
            Transform::IDENTITY,
            Visibility::default(),
            GrassField {
                tufts,
                blocks,
                built: HashMap::new(),
            },
        ));
    }
}

impl GrassField {
    fn build(
        &self,
        key: BlockKey,
        density: f32,
        parent: Entity,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) -> Entity {
        let center = block_center(key);
        let origin = Vec3::new(center.x, self.blocks[&key][0].1.translation.y, center.y);
        // One mesh for each material.
        let mut merged: Vec<(Handle<StandardMaterial>, Mesh)> = Vec::new();
        let plants = self.blocks[&key].iter();
        for (tuft, transform) in plants.filter(|(_, t)| grows(t.translation, density)) {
            let Tuft { mesh, material } = &self.tufts[*tuft];
            let local = transform.with_translation(transform.translation - origin);
            let mesh = mesh.clone().transformed_by(local);
            match merged.iter_mut().find(|(m, _)| m == material) {
                // All model meshes have the same attributes.
                Some((_, all)) => _ = all.merge(&mesh),
                None => merged.push((material.clone(), mesh)),
            }
        }
        commands
            .spawn((
                Transform::from_translation(origin),
                Visibility::default(),
                ChildOf(parent),
            ))
            .with_children(|block| {
                for (material, mesh) in merged {
                    block.spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material),
                        VisibilityRange {
                            start_margin: 0.0..0.0,
                            end_margin: FADE,
                            use_aabb: false,
                        },
                        NotShadowCaster,
                    ));
                }
            })
            .id()
    }
}

/// Builds grass near the camera and removes it far away.
pub fn grow_grass(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Query<&Transform, With<Camera3d>>,
    density: Option<Res<GrassDensity>>,
    mut fields: Query<(Entity, &mut GrassField)>,
) {
    let Some(camera) = camera.iter().next() else {
        return;
    };
    let here = camera.translation.xz();
    let thinned = density.as_ref().is_some_and(|d| d.is_changed());
    let density = density.map_or(1.0, |d| d.0);
    for (entity, mut field) in &mut fields {
        if thinned && !field.built.is_empty() {
            for (_, block) in field.built.drain() {
                commands.entity(block).despawn();
            }
        }
        let near: Vec<BlockKey> = (field.blocks.keys().copied())
            .filter(|key| block_center(*key).distance(here) < BUILD_DISTANCE)
            .filter(|key| !field.built.contains_key(key))
            .collect();
        for key in near {
            let block = field.build(key, density, entity, &mut commands, &mut meshes);
            field.built.insert(key, block);
        }
        let far = |key: &BlockKey| block_center(*key).distance(here) > DROP_DISTANCE;
        // Checked first, so that a still scene does not count as changed.
        if field.built.keys().any(far) {
            field.built.retain(|key, block| {
                let keep = !far(key);
                if !keep {
                    commands.entity(*block).despawn();
                }
                keep
            });
        }
    }
}

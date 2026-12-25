//! What stops a walker: the ground, and the collision bodies of props, plants
//! and rooms.

use avian3d::prelude::*;
use bevy::prelude::*;
use warhorn_data::Resources;
use warhorn_formats::brf::{Body, BodyPart};
use warhorn_render::to_bevy_vec;
use warhorn_terrain::Ground;

use crate::props::PropPart;
use crate::{Catalog, LoadedScene, PLANT, PROP, SceneEntity, is_none, object_transform, plants};

/// The low byte of the scene prop flags is what the prop is for.
const TYPE_MASK: i64 = 0xff;
/// Limits only computer-controlled agents.
const AI_LIMITER: i64 = 8;
/// The edge of the scene, where people leave for the map.
const EXIT: i64 = 10;
/// Ladders and stairs, which can be climbed however steep they are.
const LADDER: i64 = 11;

/// Bodies thinner than this have no use.
const SMALLEST: f32 = 1e-4;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Plain,
    Ladder,
    /// The edge of the scene, where people leave for the map.
    Exit,
}

/// What a solid thing belongs to. Its colliders are children of it.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub name: String,
    /// The number of the scene prop, if it is one.
    pub prop: Option<usize>,
}

impl Known {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            prop: None,
        }
    }
}

/// Turns the parts of a body into colliders. All faces go into one mesh.
/// Sizes are baked in, because a collider must not be scaled or mirrored.
pub fn colliders(body: &Body, scale: Vec3) -> Vec<Collider> {
    let point = |p: [f32; 3]| to_bevy_vec(p) * scale;
    let radius = |r: f32| (r * scale.abs().element_sum() / 3.0).max(SMALLEST);
    let mut vertices: Vec<Vec3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut out = Vec::new();
    for part in &body.parts {
        let from = vertices.len() as u32;
        let mut fan = |corners: &[u32]| {
            for pair in corners.windows(2).skip(1) {
                triangles.push([from + corners[0], from + pair[0], from + pair[1]]);
            }
        };
        match part {
            BodyPart::Manifold { positions, faces } => {
                faces.iter().for_each(|f| fan(&f.indices));
                vertices.extend(positions.iter().map(|p| point(*p)));
            }
            BodyPart::Face { positions, .. } => {
                fan(&(0..positions.len() as u32).collect::<Vec<_>>());
                vertices.extend(positions.iter().map(|p| point(*p)));
            }
            BodyPart::Sphere {
                radius: r, center, ..
            } => {
                let center = point(*center);
                out.push(Collider::capsule_endpoints(
                    radius(*r),
                    center,
                    center + Vec3::Y * SMALLEST,
                ));
            }
            BodyPart::Capsule {
                radius: r,
                start,
                end,
                ..
            } => out.push(Collider::capsule_endpoints(
                radius(*r),
                point(*start),
                point(*end) + Vec3::Y * SMALLEST,
            )),
        }
    }
    out.extend(trimesh(vertices, triangles));
    out
}

fn trimesh(vertices: Vec<Vec3>, mut triangles: Vec<[u32; 3]>) -> Option<Collider> {
    // Triangles without an area have no direction to push to.
    triangles.retain(|t| {
        let [a, b, c] = t.map(|i| vertices[i as usize]);
        (b - a).cross(c - a).length_squared() > SMALLEST * SMALLEST * 1e-2
    });
    if triangles.is_empty() {
        return None;
    }
    Collider::try_trimesh(vertices, triangles).ok()
}

pub fn ground(ground: &Ground) -> Option<Collider> {
    // Vertices are stored column by column.
    let [_, rows] = ground.vertices;
    let vertices = (0..ground.heights.len())
        .map(|i| to_bevy_vec(ground.position(i / rows, i % rows)))
        .collect();
    let triangles = (ground.triangles().iter())
        .map(|t| t.map(|i| i as u32))
        .collect();
    trimesh(vertices, triangles)
}

/// Places a body with its parts under one entity.
pub fn place(
    commands: &mut Commands,
    body: &Body,
    transform: Transform,
    surface: Surface,
    moves: bool,
) -> Entity {
    let rigid = if moves {
        RigidBody::Kinematic
    } else {
        RigidBody::Static
    };
    let place = transform.with_scale(Vec3::ONE);
    let colliders = colliders(body, transform.scale);
    commands
        .spawn((SceneEntity, rigid, place))
        .with_children(|parent| {
            for collider in colliders {
                parent.spawn((collider, surface, Transform::default()));
            }
        })
        .id()
}

/// What could not be made solid.
#[derive(Debug, Default)]
pub struct Solids {
    pub bodies: usize,
    pub missing: Vec<String>,
}

/// Makes everything in a scene solid.
pub fn spawn(
    commands: &mut Commands,
    catalog: &Catalog,
    data: &Resources,
    loaded: &LoadedScene,
) -> Solids {
    let module = &catalog.module;
    let mut out = Solids::default();
    let mut add = |commands: &mut Commands, name: &str, transform, surface, moves| {
        if is_none(name) {
            return None;
        }
        let Some(body) = data.body(name) else {
            out.missing.push(format!("collision body {name}"));
            return None;
        };
        out.bodies += 1;
        let entity = place(commands, body, transform, surface, moves);
        commands.entity(entity).insert(Known::new(name));
        Some(entity)
    };

    add(
        commands,
        &loaded.body,
        Transform::IDENTITY,
        Surface::Plain,
        false,
    );
    if let Some(outdoors) = &loaded.outdoors
        && let Some(collider) = ground(&outdoors.ground)
    {
        commands.spawn((
            SceneEntity,
            RigidBody::Static,
            Known::new("ground"),
            collider,
            Surface::Plain,
            Transform::default(),
        ));
    }
    let mut stored_plants = false;
    let mut number = 0;
    for object in &loaded.scene.objects {
        let transform = object_transform(object);
        match object.kind {
            PROP => {
                let index = number;
                number += 1;
                let Some(prop) = catalog.prop(&object.name).map(|i| &module.scene_props[i]) else {
                    continue;
                };
                let kind = prop.flags & TYPE_MASK;
                if kind == AI_LIMITER {
                    continue;
                }
                let surface = match kind {
                    LADDER => Surface::Ladder,
                    EXIT => Surface::Exit,
                    _ => Surface::Plain,
                };
                let moves = crate::props::moves(prop);
                let entity = add(commands, &prop.body, transform, surface, moves);
                if let Some(entity) = entity {
                    commands.entity(entity).insert(Known {
                        name: prop.id.clone(),
                        prop: Some(index),
                    });
                    if moves {
                        commands.entity(entity).insert(PropPart::new(index));
                    }
                }
            }
            PLANT => {
                stored_plants = true;
                if let Some(variant) = catalog.plant(object) {
                    add(commands, &variant.body, transform, Surface::Plain, false);
                }
            }
            _ => {}
        }
    }
    if let Some(outdoors) = loaded.outdoors.as_ref().filter(|_| !stored_plants) {
        for plant in &outdoors.flora.plants {
            let variant = &module.flora_kinds[plant.kind].variants[plant.variant];
            let transform = plants::plant_transform(plant);
            add(commands, &variant.body, transform, Surface::Plain, false);
        }
    }
    out.missing.sort();
    out.missing.dedup();
    out
}

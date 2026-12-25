//! Looks at what cannot be seen in a scene: the colliders, and what a line
//! from the eyes hits.

use avian3d::parry::shape::TypedShape;
use avian3d::prelude::*;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::solid::{Known, Surface};

/// The first solid thing on a line.
#[derive(Debug, Clone, PartialEq)]
pub struct Struck {
    pub known: Known,
    pub place: Vec3,
    pub distance: f32,
}

/// Looks along lines through the scene.
#[derive(SystemParam)]
pub struct Sight<'w, 's> {
    solid: SpatialQuery<'w, 's>,
    parents: Query<'w, 's, &'static ChildOf>,
    known: Query<'w, 's, &'static Known>,
}

impl Sight<'_, '_> {
    /// The first solid thing from a place in a direction, up to this far.
    pub fn first(&self, from: Vec3, way: Dir3, far: f32) -> Option<Struck> {
        let filter = SpatialQueryFilter::DEFAULT;
        let hit = self.solid.cast_ray(from, way, far, true, &filter)?;
        let mut owner = hit.entity;
        while self.known.get(owner).is_err() {
            let Ok(parent) = self.parents.get(owner) else {
                break;
            };
            owner = parent.parent();
        }
        let known = self.known.get(owner).cloned().unwrap_or(Known {
            name: "something".to_owned(),
            prop: None,
        });
        Some(Struck {
            known,
            place: from + way * hit.distance,
            distance: hit.distance,
        })
    }
}

/// Finds what stands in the way from a place in a direction.
pub fn strike(In((from, way)): In<(Vec3, Dir3)>, sight: Sight) -> Option<Struck> {
    sight.first(from, way, 2000.0)
}

/// The colliders of the scene.
#[derive(SystemParam)]
pub struct Outlines<'w, 's> {
    solids: Query<
        'w,
        's,
        (
            &'static Collider,
            &'static GlobalTransform,
            &'static Surface,
        ),
    >,
}

impl Outlines<'_, '_> {
    /// Gives every line of the colliders near a place.
    pub fn draw(&self, around: Vec3, radius: f32, mut line: impl FnMut(Vec3, Vec3, Surface)) {
        for (collider, place, surface) in &self.solids {
            let place = place.to_isometry();
            let center = place.inverse() * around;
            match collider.shape_scaled().as_typed_shape() {
                TypedShape::TriMesh(mesh) => {
                    let points = mesh.vertices();
                    for corners in mesh.indices() {
                        let corners = corners.map(|i| {
                            let p = points[i as usize];
                            Vec3::new(p.x, p.y, p.z)
                        });
                        let near = |p: Vec3| p.distance_squared(center) < radius * radius;
                        if !corners.into_iter().any(near) {
                            continue;
                        }
                        let [a, b, c] = corners.map(|p| place * p);
                        line(a, b, *surface);
                        line(b, c, *surface);
                        line(c, a, *surface);
                    }
                }
                TypedShape::Capsule(capsule) => {
                    let (a, b) = (capsule.segment.a, capsule.segment.b);
                    let ends = [Vec3::new(a.x, a.y, a.z), Vec3::new(b.x, b.y, b.z)];
                    if ends[0].distance(center) > radius {
                        continue;
                    }
                    let size = capsule.radius;
                    for side in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                        let [a, b] = ends.map(|p| place * (p + side * size));
                        line(a, b, *surface);
                    }
                }
                _ => {}
            }
        }
    }
}

//! The ground, the land around it and the water.

use crate::{Catalog, LoadedScene, Outdoors, PLANT, SceneEntity, Spawner, is_none};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use warhorn_render::ground::{GroundTextures, mesh};

const WATER_MATERIAL: &str = "water_river";
/// Meters that one repeat of the water texture covers.
const WATER_TILE: f32 = 10.0;
/// How far water reaches beyond the scene, in scene sizes.
const WATER_MARGIN: f32 = 1.0;

impl Spawner<'_, '_, '_> {
    pub(crate) fn outdoor(&mut self, catalog: &Catalog, loaded: &LoadedScene, outdoors: &Outdoors) {
        let ground = &outdoors.ground;
        if self.library.ground.is_none() {
            let textures = GroundTextures::load(
                &self.library.game,
                &self.library.data,
                &catalog.module.ground_specs,
                self.images,
            );
            let replaced: Vec<String> = textures.replaced().collect();
            replaced.into_iter().for_each(|what| self.missing(what));
            self.library.ground = Some(textures);
        }
        let mesh = self.meshes.add(mesh(ground));
        let mut entity = self.commands.spawn((SceneEntity, Mesh3d(mesh)));
        if let Some(textures) = &self.library.ground {
            let material = textures.material(ground, self.images);
            entity.insert(MeshMaterial3d(self.ground_materials.add(material)));
        }

        let [width, depth] = ground.size();
        if !is_none(&loaded.outer_terrain) {
            // These meshes surround a unit square, which stands for the scene.
            let scale = Vec3::new(width, (width + depth) / 2.0, depth);
            self.model(&loaded.outer_terrain, Transform::from_scale(scale));
        }
        if let Some(level) = outdoors.water_level {
            self.water(level, [width, depth]);
        }
        let kinds = &catalog.module.flora_kinds;
        self.grass(&outdoors.flora.grass, kinds);
        // A scene that was edited stores its trees and rocks.
        if !loaded.scene.objects.iter().any(|o| o.kind == PLANT) {
            self.plants(&outdoors.flora.plants, kinds);
        }
    }

    fn water(&mut self, level: f32, [width, depth]: [f32; 2]) {
        let texture = (self.library.data.material(WATER_MATERIAL)).map(|m| m.textures[0].clone());
        let texture = texture.and_then(|t| self.library.image(&t, self.images));
        let size = Vec2::new(width, depth) * (1.0 + 2.0 * WATER_MARGIN);
        let material = self.materials.add(StandardMaterial {
            base_color: Color::srgba(0.45, 0.55, 0.55, 0.75),
            base_color_texture: texture,
            uv_transform: bevy::math::Affine2::from_scale(size / WATER_TILE),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.15,
            reflectance: 0.5,
            ..default()
        });
        let plane = Plane3d::new(Vec3::Y, size / 2.0);
        self.commands.spawn((
            SceneEntity,
            Mesh3d(self.meshes.add(plane)),
            MeshMaterial3d(material),
            Transform::from_xyz(width / 2.0, level, -depth / 2.0),
            NotShadowCaster,
        ));
    }
}

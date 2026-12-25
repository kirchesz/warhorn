//! Shows the scene props and items that come into a scene that is open, takes
//! away the pictures of things that have been taken, and says where the solid
//! ones are.

use avian3d::prelude::ColliderAabb;
use bevy::prelude::*;
use warhorn_render::Library;

use crate::props::{self, Campaign, PropPart, from_bevy};
use crate::solid::{self, Known, Surface};
use crate::{Catalog, INVISIBLE, SceneEntity, Spawner, fittings, is_none, outfit, transform};
use warhorn_render::ground::GroundMaterial;

/// Scene prop flags that say what kind of thing it is.
const TYPE_MASK: i64 = 0xff;
const LADDER: i64 = 8;

/// Where the pictures of the new things are kept.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Stores<'w> {
    library: Option<ResMut<'w, Library>>,
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    ground_materials: Option<ResMut<'w, Assets<GroundMaterial>>>,
}

/// Puts into the scene what scripts have asked for since the last frame.
pub(crate) fn appear(
    mut commands: Commands,
    catalog: Option<Res<Catalog>>,
    campaign: Option<ResMut<Campaign>>,
    stores: Stores,
    parts: Query<(Entity, &PropPart)>,
) {
    let (Some(catalog), Some(mut campaign)) = (catalog, campaign) else {
        return;
    };
    let field = &campaign.0.host.stage.field;
    if !field.gone.is_empty() {
        let field = &mut campaign.0.host.stage.field;
        let gone = std::mem::take(&mut field.gone);
        let taken: std::collections::HashSet<usize> = gone.iter().copied().collect();
        for (entity, part) in &parts {
            if taken.contains(&part.prop) {
                commands.entity(entity).try_despawn();
            }
        }
        field.free.extend(gone);
    }
    if campaign.0.host.stage.field.new_props.is_empty() {
        return;
    }
    let Stores {
        library: Some(mut library),
        meshes: Some(mut meshes),
        images: Some(mut images),
        materials: Some(mut materials),
        ground_materials: Some(mut ground_materials),
    } = stores
    else {
        return;
    };
    let field = &mut campaign.0.host.stage.field;
    let new = std::mem::take(&mut field.new_props);
    let night = campaign.0.host.realm.is_night();
    let module = &catalog.module;
    let mut spawner = Spawner {
        commands: &mut commands,
        library: &mut library,
        meshes: &mut meshes,
        images: &mut images,
        materials: &mut materials,
        ground_materials: &mut ground_materials,
    };
    for &index in &new {
        let Some(placed) = campaign.0.host.stage.props.get(index) else {
            continue;
        };
        let place = transform(&placed.position);
        if let Some(thing) = placed.thing {
            let item = usize::try_from(thing.item)
                .ok()
                .and_then(|i| module.items.get(i));
            if let Some(mesh) = item.and_then(outfit::lying_mesh) {
                // What the scene and the scripts have placed stands as they
                // have placed it.
                spawner.lying(mesh, place, index, thing.lay.goes());
            }
            continue;
        }
        let kind = usize::try_from(placed.kind).ok();
        let Some(kind) = kind.and_then(|k| module.scene_props.get(k)) else {
            continue;
        };
        if kind.flags & INVISIBLE == 0 && kind.mesh != "0" {
            spawner.model_of(&kind.mesh, place, Some(index));
        }
        let scale = place.scale.x;
        let fittings = fittings::from_triggers(&kind.triggers, fittings::PROP_INIT, scale, night);
        spawner.fit(module, &fittings, place);
        let body = (!is_none(&kind.body))
            .then(|| spawner.library.data.body(&kind.body))
            .flatten();
        if let Some(body) = body {
            let surface = if kind.flags & TYPE_MASK == LADDER {
                Surface::Ladder
            } else {
                Surface::Plain
            };
            // Scripts may move it later.
            let solid = solid::place(spawner.commands, body, place, surface, true);
            let known = Known {
                name: kind.id.clone(),
                prop: Some(index),
            };
            (spawner.commands.entity(solid)).insert((SceneEntity, known, PropPart::new(index)));
        }
    }
    for index in new {
        props::set_up(&mut campaign, &catalog, index);
    }
}

/// Tells the world where the solid props are, so that scripts can ask whether
/// someone stands on one.
pub(crate) fn measure(
    campaign: Option<ResMut<Campaign>>,
    solids: Query<(&Known, &Children)>,
    moved: Query<(), Changed<ColliderAabb>>,
    boxes: Query<&ColliderAabb>,
) {
    let Some(mut campaign) = campaign else {
        return;
    };
    let props = &mut campaign.bypass_change_detection().0.host.stage.props;
    for (known, parts) in &solids {
        let Some(prop) = known.prop.and_then(|p| props.get_mut(p)) else {
            continue;
        };
        if prop.reach.is_some() && !parts.iter().any(|part| moved.contains(part)) {
            continue;
        }
        let around = (parts.iter())
            .filter_map(|part| boxes.get(part).ok())
            .map(|b| (b.min, b.max))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        if let Some((low, high)) = around {
            prop.reach = Some(reach(low, high));
        }
    }
}

/// The corners of a box in the axes of the scripts.
fn reach(low: Vec3, high: Vec3) -> [[f32; 3]; 2] {
    let (a, b) = (from_bevy(low), from_bevy(high));
    std::array::from_fn(|corner| {
        std::array::from_fn(|i| {
            if corner == 0 {
                a[i].min(b[i])
            } else {
                a[i].max(b[i])
            }
        })
    })
}

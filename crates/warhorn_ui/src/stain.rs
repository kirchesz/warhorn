//! Pictures that are multiplied with what is under them, or added to it. The
//! drawings of the game menus have a white ground, which leaves the parchment as
//! it is; the circle to aim with has a black one, which adds nothing.

use bevy::asset::embedded_asset;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{
    AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin,
};

/// The bits of the flags of a material that say how it is mixed with what is
/// behind it, and their value for a product. Seen in the pictures of the menus.
const MIXING: u32 = 0x700;
const PRODUCT: u32 = 0x300;
const SUM: u32 = 0x200;

/// How a picture is mixed with what is under it, if it does not cover that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mixing {
    Product,
    Sum,
}

pub(crate) fn mixing(flags: u32) -> Option<Mixing> {
    match flags & MIXING {
        PRODUCT => Some(Mixing::Product),
        SUM => Some(Mixing::Sum),
        _ => None,
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
#[bind_group_data(Mixing)]
pub(crate) struct Stain {
    pub mixing: Mixing,
    #[texture(0)]
    #[sampler(1)]
    pub picture: Handle<Image>,
}

impl From<&Stain> for Mixing {
    fn from(stain: &Stain) -> Self {
        stain.mixing
    }
}

impl Material2d for Stain {
    fn fragment_shader() -> ShaderRef {
        "embedded://warhorn_ui/stain.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let mix = |src_factor, dst_factor| BlendComponent {
            src_factor,
            dst_factor,
            operation: BlendOperation::Add,
        };
        let targets = descriptor.fragment.iter_mut().flat_map(|f| &mut f.targets);
        for target in targets.flatten() {
            target.blend = Some(BlendState {
                color: match key.bind_group_data {
                    Mixing::Product => mix(BlendFactor::Dst, BlendFactor::Zero),
                    Mixing::Sum => mix(BlendFactor::SrcAlpha, BlendFactor::One),
                },
                alpha: mix(BlendFactor::Zero, BlendFactor::One),
            });
        }
        Ok(())
    }
}

pub(crate) struct StainPlugin;

impl Plugin for StainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "stain.wesl");
        app.add_plugins(Material2dPlugin::<Stain>::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_stains_from_other_pictures() {
        assert_eq!(mixing(768), Some(Mixing::Product));
        assert_eq!(mixing(0x200_0201), Some(Mixing::Sum));
        assert!([0, 0x100, 201_326_593].iter().all(|f| mixing(*f).is_none()));
    }
}

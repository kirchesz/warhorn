// A picture that is mixed with what is under it, as ink on paper or as light.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The blend state multiplies this with the color that is there, or adds it.
    return textureSample(picture, picture_sampler, in.uv);
}
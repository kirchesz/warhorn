// Mixes the ground textures of a scene by per-vertex weights.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

const LAYERS: u32 = 11u;

struct Ground {
    // Texture repeats per meter, four layers per vector.
    scales: array<vec4<f32>, 3>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ground: Ground;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var textures: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var textures_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var weights: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var weights_sampler: sampler;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // Sampling happens inside branches, so take the derivatives up front.
    let position = in.world_position.xz;
    let dx = dpdx(position);
    let dy = dpdy(position);

    var color = vec3<f32>(0.0);
    var total = 0.0;
    for (var layer = 0u; layer < LAYERS; layer += 1u) {
        let group = textureSampleLevel(weights, weights_sampler, in.uv, layer / 4u, 0.0);
        let weight = group[layer % 4u];
        if weight > 0.003 {
            let scale = ground.scales[layer / 4u][layer % 4u];
            let texel = textureSampleGrad(
                textures, textures_sampler, position * scale, layer, dx * scale, dy * scale);
            color += texel.rgb * weight;
            total += weight;
        }
    }

    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let tint = pbr_input.material.base_color.rgb;
    pbr_input.material.base_color = vec4<f32>(tint * color / max(total, 0.001), 1.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

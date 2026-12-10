// Аниме-шейдер: стандартное PBR-освещение, затем квантование яркости в полосы
// и светлый ободок по силуэту. Параметры см. в src/render/toon.rs.

import bevy_pbr::render::{
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
};

struct ToonParams {
    // x — полосы, y — мягкость, z — ободок, w — уровень тени
    params: vec4<f32>,
    // аура стихии: rgb — цвет свечения, w — сила
    overlay_a: vec4<f32>,
    // состояние (лёд, грязь): rgb — цвет корки, w — сила
    overlay_b: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> toon: ToonParams;

const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    let base = pbr_input.material.base_color;
    let lit = apply_pbr_lighting(pbr_input);

    // Во сколько раз свет осветлил/затемнил базовый цвет.
    let ratio = dot(lit.rgb, LUMA) / max(dot(base.rgb, LUMA), 0.0001);

    // Квантуем отношение в полосы с мягкими границами.
    let bands = toon.params.x;
    let soft = toon.params.y;
    let shadow_level = toon.params.w;
    let x = clamp(ratio, 0.0, 1.5) * bands;
    let band = floor(x) + smoothstep(0.5 - soft, 0.5 + soft, fract(x));
    let shade = max(band / bands, shadow_level);

    // Ободок по силуэту, сильнее на освещённой стороне.
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    let n = normalize(pbr_input.N);
    let rim = pow(1.0 - saturate(dot(n, v)), 4.0) * toon.params.z * saturate(ratio);

    // Тень с лёгким холодным оттенком, как в аниме.
    let shadow_tint = mix(vec3<f32>(0.75, 0.80, 1.0), vec3<f32>(1.0), saturate((shade - shadow_level) / (1.0 - shadow_level)));
    var color = base.rgb * shade * shadow_tint + vec3<f32>(rim);

    // Слой B: корка состояния (лёд, грязь) поверх цвета, по краям сильнее.
    let fres = pow(1.0 - saturate(dot(n, v)), 2.0);
    let b = toon.overlay_b;
    color = mix(color, b.rgb * (0.85 + 0.5 * fres), b.w * (0.6 + 0.4 * fres));

    // Слой A: пульсирующее свечение ауры по силуэту. Значения > 1 дают bloom.
    let a = toon.overlay_a;
    let pulse = 0.75 + 0.25 * sin(globals.time * 6.0 + in.world_position.y * 5.0);
    color = color + a.rgb * a.w * (0.15 + 2.2 * fres) * pulse;

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, vec4<f32>(color, base.a));
    return out;
}

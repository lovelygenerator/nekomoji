// nekomoji の四角形を描くフラグメントシェーダー。頂点は Bevy の 2D メッシュの既定のシェーダーを使う。
import bevy_sprite_render::mesh2d::{
    vertex_output::VertexOutput,
    view_bindings::view,
};

@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// 描く範囲(ワールド座標の 左・下・右・上)。外は描かない
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> clip: vec4<f32>;
// 字形のアトラス(R にカバレッジ)
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var atlas_sampler: sampler;
// 文中のアイコン([icon])の絵(RGBA)
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var icons: texture_2d<f32>;

// アイコンの絵の四角形は、UV の u にこの値を足して渡される(mesh.rs の ICON_U_OFFSET)
const ICON_U_OFFSET: f32 = 2.0;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let is_icon = in.uv.x >= ICON_U_OFFSET - 0.5;
    // 一様な制御の流れで両方を引いてから選ぶ(textureSample は分岐の中に置けない)
    let cov = textureSample(atlas, atlas_sampler, in.uv).r;
    let pic = textureSample(icons, atlas_sampler, vec2<f32>(in.uv.x - ICON_U_OFFSET, in.uv.y));

    var tint = vec4<f32>(1.0);
@if(VERTEX_COLORS)
    tint = in.color;

    // 字形は色にカバレッジを掛け、アイコンの絵は色で乗せる(白なら絵のまま)
    var color = vec4<f32>(tint.rgb, tint.a * cov);
    if is_icon {
        color = vec4<f32>(pic.rgb * tint.rgb, pic.a * tint.a);
    }

    let p = in.world_position.xy;
    if p.x < clip.x || p.y < clip.y || p.x > clip.z || p.y > clip.w {
        color.a = 0.0;
    }

@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}

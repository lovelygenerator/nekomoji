//! nekomoji の四角形を描く 2D のマテリアル。

use bevy::asset::{embedded_asset, embedded_path, Asset, AssetPath, Handle};
use bevy::image::Image;
use bevy::math::Vec4;
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

/// 描く範囲を切らないときの [`NekoMaterial::clip`]。
pub const NO_CLIP: Vec4 = Vec4::new(f32::MIN, f32::MIN, f32::MAX, f32::MAX);

/// nekomoji の四角形のメッシュを描くマテリアル。字形のアトラス(R8)とアイコンの絵(RGBA)を引き、
/// 頂点の色を掛けてアルファ合成する。
///
/// [`NekoText`](crate::NekoText) を置けばプラグインが作って付けるので、ふつうは自分で作らない。
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct NekoMaterial {
    /// 描く範囲(ワールド座標の `左, 下, 右, 上`)。外は描かない。切らないときは [`NO_CLIP`]
    #[uniform(0)]
    pub clip: Vec4,
    /// 字形のアトラス
    #[texture(1)]
    #[sampler(2)]
    pub atlas: Handle<Image>,
    /// アイコンの絵のアトラス
    #[texture(3)]
    pub icons: Handle<Image>,
}

impl Material2d for NekoMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("text.wesl")).with_source("embedded"),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

pub(crate) fn plugin(app: &mut App) {
    embedded_asset!(app, "text.wesl");
    app.add_plugins(Material2dPlugin::<NekoMaterial>::default());
}

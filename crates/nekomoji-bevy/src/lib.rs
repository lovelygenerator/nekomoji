#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod material;
pub mod mesh;
mod systems;
mod text;

use bevy::prelude::*;

// フォント・アトラス・四角形は GPU 非依存の `nekomoji-render` にあり、同じ名前で再公開する
pub use nekomoji_render::{atlas, font, icon, quads, window};
pub use nekomoji_render::{
    CursorIcons, FaceStyle, FontSet, IconError, IconSet, Placement, Quad, TextWindow,
};

pub use material::NekoMaterial;
pub use text::{
    NekoFonts, NekoScreenSpace, NekoText, NekoTextEvent, NekoTextRender, DEFAULT_MAX_ATLAS_SIZE,
};

/// プラグインの仕事の順番。自分のシステムを前後に置くときに使う。
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NekoSystems {
    /// `Update`: 時間を進め、出来事を [`NekoTextEvent`] にする。
    /// クリックで進める処理は、この前か後ろのどちらに置いてもよい
    Advance,
    /// `PostUpdate`: [`NekoScreenSpace`] のテキストを窓の左上に置く(位置の伝播の前)
    Anchor,
    /// `PostUpdate`: 四角形をメッシュにし、アトラスを画像に写す(位置の伝播の後)
    Build,
}

/// nekomoji のテキストを Bevy の 2D で描くプラグイン。
///
/// [`NekoFonts`] のリソースと、[`NekoText`] を置いたエンティティ、`Camera2d` を用意する。
#[derive(Default)]
pub struct NekomojiPlugin;

impl Plugin for NekomojiPlugin {
    fn build(&self, app: &mut App) {
        material::plugin(app);
        app.add_message::<NekoTextEvent>()
            .configure_sets(
                PostUpdate,
                (
                    NekoSystems::Anchor.before(TransformSystems::Propagate),
                    NekoSystems::Build.after(TransformSystems::Propagate),
                ),
            )
            .add_systems(Update, systems::advance_texts.in_set(NekoSystems::Advance))
            .add_systems(
                PostUpdate,
                (
                    systems::anchor_screen_space.in_set(NekoSystems::Anchor),
                    systems::build_texts.in_set(NekoSystems::Build),
                ),
            );
    }
}

//! 利用者が置くもの: フォントとアトラスのリソース、テキストのコンポーネント、出来事のメッセージ。

use bevy::camera::visibility::NoFrustumCulling;
use bevy::prelude::*;
use bevy::sprite_render::MeshMaterial2d;
use nekomoji::neko::Neko;
use nekomoji::{Layout, NekoMode, Reveal, RevealOptions, TextEvent};
use nekomoji_render::atlas::Atlas;
use nekomoji_render::{Built, FontSet, Placement, Quad, TextWindow, DEFAULT_ATLAS_SIZE};

use crate::material::NekoMaterial;
use crate::mesh::MeshData;

/// アトラスの一辺の上限の既定(px)。[`NekoFonts::max_atlas_size`]。
pub const DEFAULT_MAX_ATLAS_SIZE: u32 = 4096;

/// フォントとアトラス。アプリに 1 つ置くと、すべての [`NekoText`] が共有する。
///
/// ```ignore
/// let fonts = FontSet::from_bytes(&font_bytes, 0, 32.0)?;
/// app.insert_resource(NekoFonts::new(fonts));
/// ```
///
/// 組版([`Layout::build`])には [`NekoFonts::fonts`] を渡す。字の大きさを窓ごとに変えるときは、
/// フォントを増やさずに [`Placement::px`] で決められる。
#[derive(Resource)]
pub struct NekoFonts {
    /// フォント。組版の送り幅(`FontMetrics`)と、字形のラスタライズに使う
    pub fonts: FontSet,
    /// 字形とアイコンの絵のアトラス。アイコンは `atlas.icons_mut().insert(…)` で登録する
    pub atlas: Atlas,
    /// アトラスの一辺の上限(px)。満杯になったら、ここまで 2 倍ずつ大きくする
    pub max_atlas_size: u32,
    pub(crate) images: Option<AtlasImages>,
}

/// アトラスを写した Bevy の画像。
pub(crate) struct AtlasImages {
    pub(crate) atlas: Handle<Image>,
    pub(crate) icons: Handle<Image>,
}

impl NekoFonts {
    /// フォントから作る。アトラスは既定の大きさ([`DEFAULT_ATLAS_SIZE`])で始める。
    pub fn new(fonts: FontSet) -> Self {
        Self {
            fonts,
            atlas: Atlas::new(DEFAULT_ATLAS_SIZE),
            max_atlas_size: DEFAULT_MAX_ATLAS_SIZE,
            images: None,
        }
    }

    /// アトラスの一辺の上限(px)を決める。端末のテクスチャの上限を超えない値にする。
    #[must_use]
    pub fn max_atlas_size(mut self, value: u32) -> Self {
        self.max_atlas_size = value;
        self
    }

    /// 字形のアトラスを写した画像(R8)。プラグインが最初に描くまでは `None`。
    pub fn atlas_image(&self) -> Option<&Handle<Image>> {
        self.images.as_ref().map(|i| &i.atlas)
    }

    /// アイコンの絵のアトラスを写した画像(RGBA)。プラグインが最初に描くまでは `None`。
    pub fn icon_image(&self) -> Option<&Handle<Image>> {
        self.images.as_ref().map(|i| &i.icons)
    }
}

/// 画面に出すテキスト 1 つ(メッセージ窓 1 つ)。配置の結果と文字送りの進行を持つ。
///
/// エンティティに置くと、プラグインが毎フレーム時間を進め、四角形をメッシュにして描く。
/// エンティティの位置が [`Placement::origin`] の `[0, 0]` で、文字はそこから右・下へ並ぶ
/// (縦書きは [`TextWindow`] が起点を右上にする)。重なりの順は `Transform` の `z` で決まる。
/// 画面の左上を原点にしたいときは [`NekoScreenSpace`] も置く。
///
/// ```ignore
/// let script = nekomoji::parse("こんにちは、[ruby せかい]世界[/ruby]。")?;
/// let layout = Layout::build(&script, &fonts.fonts, &LayoutOptions::default(), &Vars::new());
/// commands.spawn(NekoText::new(layout, RevealOptions::default()));
/// ```
#[derive(Component)]
#[require(
    Transform,
    Visibility,
    Mesh2d,
    MeshMaterial2d<NekoMaterial>,
    NoFrustumCulling,
    NekoTextRender
)]
#[non_exhaustive]
pub struct NekoText {
    /// 配置の結果。入れ替えるときは [`NekoText::relayout`] を使う(文字送りと猫も作り直す)
    pub layout: Layout,
    /// 文字送りの進行。クリックで進める・飛ばす・保存するときに触る
    pub reveal: Reveal,
    /// 描くときの配置(起点・行の間隔・既定の色・縁取り・影・カーソルのアイコン)
    pub placement: Placement,
    /// 描く範囲 `[左, 上, 幅, 高さ]`(エンティティの中の px。`y` は下向き)。外は描かない。
    /// エンティティを回しているときは、回す前の矩形を囲む範囲で切る
    pub clip: Option<[f32; 4]>,
    /// 真のあいだ、プラグインは時間を進めない(描きはする)
    pub paused: bool,
    neko: Option<(NekoMode, Neko)>,
}

impl NekoText {
    /// 配置の結果から作り、文字送りを最初から始める。
    pub fn new(layout: Layout, options: RevealOptions) -> Self {
        let reveal = Reveal::new(&layout, options);
        Self {
            layout,
            reveal,
            placement: Placement::default(),
            clip: None,
            paused: false,
            neko: None,
        }
    }

    /// 描くときの配置を決める。
    #[must_use]
    pub fn with_placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// 窓([`TextWindow`])に合わせる: 起点と行の間隔を配置に入れ、窓の矩形で描く範囲を切る。
    /// 窓の座標をそのまま使うので、ふつうは [`NekoScreenSpace`] と一緒に使う。
    /// 組版の幅・行数は、`window.layout_options(…)` を [`Layout::build`] に渡して合わせておく。
    #[must_use]
    pub fn in_window(mut self, window: &TextWindow) -> Self {
        self.placement = window.placement(self.placement);
        self.clip = Some(window.rect);
        self
    }

    /// 描く範囲 `[左, 上, 幅, 高さ]` を決める(`None` で切らない)。
    #[must_use]
    pub fn with_clip(mut self, clip: impl Into<Option<[f32; 4]>>) -> Self {
        self.clip = clip.into();
        self
    }

    /// 猫モードにする(飛ばされた文字と、入力待ちの肉球のカーソル)。
    #[must_use]
    pub fn with_neko(mut self, mode: NekoMode) -> Self {
        self.set_neko(Some(mode));
        self
    }

    /// 猫モードを切り替える。`None` で止める。
    pub fn set_neko(&mut self, mode: Option<NekoMode>) {
        self.neko = mode.map(|m| {
            let neko = Neko::new(&self.layout, m.clone());
            (m, neko)
        });
    }

    /// 猫モードの状態。猫モードでなければ `None`。
    pub fn neko(&self) -> Option<&Neko> {
        self.neko.as_ref().map(|(_, n)| n)
    }

    /// 配置を入れ替える(窓の大きさが変わって組み直したときなど)。猫モードは新しい配置で作り直す。
    ///
    /// 文字送りは、同じ台本と変数を組み直した配置なら、ページ割りが変わっても同じ文字から続ける
    /// ([`Reveal::resume_from`])。本文の文字の数が違う配置では、同じページ番号と時刻に戻し、その
    /// ページが無ければ最初から始める。
    pub fn relayout(&mut self, layout: Layout, options: RevealOptions) {
        let mut reveal = Reveal::new(&layout, options);
        if !reveal.resume_from(&self.reveal) {
            reveal.restore(self.reveal.state());
        }
        self.reveal = reveal;
        self.layout = layout;
        let mode = self.neko.take().map(|(m, _)| m);
        self.set_neko(mode);
    }

    /// 決定の入力(クリック・キー)。入力待ちなら次へ進め、文字送りの途中なら最後まで出す。
    /// 飛ばしたあいだの出来事を返す(プラグインは [`NekoTextEvent`] にしないので、要るならここで受ける)。
    pub fn press(&mut self) -> Vec<TextEvent> {
        if self.reveal.is_waiting() {
            self.reveal.proceed();
            Vec::new()
        } else {
            self.reveal.skip()
        }
    }
}

/// [`NekoText`] の位置を、窓の左上に合わせる印。付けると、プラグインが毎フレーム `Transform` の
/// `x`・`y` を主な窓の左上に置く(`z` と大きさはそのまま)。配置の座標が、画面の左上を原点にした
/// px(`y` は下向き)になる。カメラは動かしていない既定の `Camera2d` を前提にする。
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct NekoScreenSpace;

/// 文字送りの途中で起きた出来事(ボイス・効果音・入力待ちなど)。`MessageReader` で読む。
#[derive(Message, Debug, Clone)]
pub struct NekoTextEvent {
    /// 出来事を出した [`NekoText`] のエンティティ
    pub entity: Entity,
    /// 出来事
    pub event: TextEvent,
}

/// [`NekoText`] の描画の状態。プラグインが使う(利用者は触らない)。
#[derive(Component, Default)]
pub struct NekoTextRender {
    pub(crate) built: Built,
    /// 前にメッシュへ写した四角形。変わっていなければメッシュを作り直さない
    pub(crate) last: Vec<Quad>,
    pub(crate) data: MeshData,
    pub(crate) ready: bool,
}

impl NekoTextRender {
    /// 今のフレームで組み立てた四角形(画面の座標。`y` は下向き)。
    pub fn quads(&self) -> &[Quad] {
        &self.built.quads
    }

    /// 絵が登録されていなかったアイコンの ID。
    pub fn missing_icons(&self) -> &[String] {
        &self.built.missing_icons
    }
}

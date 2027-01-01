//! 連鎖の中の1つのフォント。フォントのバイト列と、ttf-parser で一度だけ読んだ表を持つ。
//!
//! 字形の輪郭は開くときに展開せず、描くときに1つずつ読む(`raster`)。開くときに作るのは
//! 文字 → 字形番号の表と送り幅の表だけなので、字の多い和文フォントでも開くのが速く、メモリも
//! フォントのバイト列と同じくらいで済む。

use std::collections::HashMap;
use std::sync::Arc;

use super::raster::{Coverage, Outline};
use super::tables::{
    parse, read_advances, read_cmap, read_line_metrics, read_proportional, read_typo_ascender,
    read_variants, read_vert,
};

/// プロポーショナル詰めの調整(全角比)。横書きは右向き、縦書きは下向きを正とする。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Adjust {
    /// 字形を置く位置のずれ
    pub(super) place: f32,
    /// 送りの増減
    pub(super) advance: f32,
}

/// 連鎖の中の1つのフォント。
pub(super) struct Face {
    /// フォントのバイト列(字形の輪郭を描くときに読む)
    data: Arc<[u8]>,
    /// ttc の番号
    index: u32,
    /// 1em の単位数
    units_per_em: f32,
    /// 文字 → 字形番号(cmap の Unicode の表)
    cmap: HashMap<char, u16>,
    /// 字形番号 → 横書きの送り幅(フォントの単位)
    advances: Vec<u16>,
    /// hhea の ascender(全角比)。typo ascender が無いときのベースラインに使う
    pub(super) hhea_ascent: f32,
    /// 縦書き用の字形の置き換え(横書きの字形番号 → 縦書きの字形番号)
    pub(super) vert: HashMap<u16, u16>,
    /// 異体字の字形(文字, 異体字セレクタ)→ 字形番号(cmap format 14 の non-default UVS)
    pub(super) variants: HashMap<(char, char), u16>,
    /// 取り消し線・下線の (上端のベースラインからの高さ, 太さ)(全角比、上向き正)
    pub(super) strike: Option<(f32, f32)>,
    pub(super) underline: Option<(f32, f32)>,
    /// OS/2 の typo ascender(全角比)。無いか 0 以下なら `None`
    pub(super) ascent: Option<f32>,
    /// 仮名の横書きの詰め(GPOS の `palt`)。字形番号 → 調整
    pub(super) palt: HashMap<u16, Adjust>,
    /// 仮名の縦書きの詰め(GPOS の `vpal`)。字形番号(縦書き用の字形があればそれ)→ 調整
    pub(super) vpal: HashMap<u16, Adjust>,
}

impl Face {
    pub(super) fn from_bytes(data: Arc<[u8]>, index: u32) -> Result<Self, String> {
        // 表は ttf-parser で一度だけ解析して読む
        let t = parse(&data, index)?;
        let units_per_em = f32::from(t.units_per_em());
        let (strike, underline) = read_line_metrics(&t);
        // 壊れたフォントは、表が字形の数を超える字形番号を指すことがある。字形が無いものとして
        // 扱えるように、ここで捨てる
        let count = t.number_of_glyphs();
        let mut vert = read_vert(&t);
        vert.retain(|_, to| *to < count);
        let mut variants = read_variants(&t);
        variants.retain(|_, id| *id < count);
        let cmap = read_cmap(&t);
        let (palt, vpal) = read_proportional(&t, &cmap, &vert);
        let face = Self {
            index,
            units_per_em,
            cmap,
            advances: read_advances(&t),
            hhea_ascent: f32::from(t.ascender()) / units_per_em,
            variants,
            strike,
            underline,
            ascent: read_typo_ascender(&t),
            vert,
            palt,
            vpal,
            data: Arc::clone(&data),
        };
        Ok(face)
    }

    /// 字形の横書きの送り幅(全角比)。
    pub(super) fn advance(&self, id: u16) -> f32 {
        let units = self.advances.get(usize::from(id)).copied().unwrap_or(0);
        f32::from(units) / self.units_per_em
    }

    /// 字形を `px` ピクセルで描く。輪郭の無い字形(空白など)は大きさ 0。
    pub(super) fn rasterize(&self, id: u16, px: f32) -> Coverage {
        // 解析は表の場所を読むだけで軽い。描くのはアトラスに無い字形だけなので、その都度でよい
        let Ok(t) = parse(&self.data, self.index) else {
            return Coverage::empty();
        };
        let mut outline = Outline::new(px / self.units_per_em);
        if t.outline_glyph(ttf_parser::GlyphId(id), &mut outline)
            .is_none()
        {
            return Coverage::empty();
        }
        outline.fill()
    }

    /// 文字の字形番号(無ければ 0)。異体字の字形があればそれ。
    pub(super) fn lookup(&self, ch: char, vs: Option<char>) -> u16 {
        let id = self.cmap.get(&ch).copied().unwrap_or(0);
        // 字形の数を超える番号(壊れた cmap)は、字形が無いものとして扱う
        if id == 0 || usize::from(id) >= self.advances.len() {
            return 0;
        }
        vs.and_then(|v| self.variants.get(&(ch, v)).copied())
            .unwrap_or(id)
    }
}

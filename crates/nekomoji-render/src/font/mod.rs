//! フォント。[`FontMetrics`] の実装とラスタライズを受け持つ。
//!
//! フォントの表(字形の輪郭・送り幅・縦書き用の字形の置き換え(GSUB の `vert`/`vrt2`)・仮名の
//! プロポーショナル詰め(GPOS の `palt`/`vpal`))は `ttf-parser` で読み、字形は使うときに1つずつ描く。
//!
//! - `face`: 連鎖の中の1つのフォント(フォントのバイト列と、ttf-parser で読んだ表)
//! - `raster`: 字形の輪郭をカバレッジのビットマップにする
//! - `named`: 名前つきの書体(`[font 名前]`)と、太字・斜体の書体(どちらも最初に使うときに開く)
//! - `synth`: 太字・斜体の書体が無いときに、字形を太らせる・傾ける
//! - `tables`: OpenType の表の読み取り(線・ベースライン・異体字・`palt`/`vpal`・`vert`)

mod face;
mod named;
mod raster;
mod synth;
mod tables;

use nekomoji::{FontMetrics, FontRef, LineKind};

use face::{Adjust, Face};
pub use named::FaceStyle;
use named::{Named, Variant};
use tables::is_kana;

/// 描く1文字: 文字と、付いている異体字セレクタ。
///
/// 書記素クラスタ([`nekomoji::Glyph::tail`])の最初が異体字セレクタ(`FE00`〜`FE0F`・IVS の
/// `E0100`〜`E01EF`)なら `vs` に入れる。フォントの cmap の異体字の表(format 14)に字形があれば
/// それを描き、無ければ `ch` の字形を描く。`char` から作れる(`'辻'.into()`。本命の書体)。
///
/// `face` は書体の番号([`FontSet::face_key`]。0 が本命)、`bold`・`italic` は太字・斜体。どれも
/// アトラスのキーに入るので、同じ文字でも書体が違えば別の字形として置く。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ch {
    /// 文字
    pub ch: char,
    /// 異体字セレクタ
    pub vs: Option<char>,
    /// 書体の番号([`FontSet::face_key`]。0 が本命の連鎖、1 からは [`FontSet::with_face`] で足した順)
    pub face: u16,
    /// 太字(`[b]`)。太字の書体([`FontSet::with_variant`])が無ければ字形を太らせる
    pub bold: bool,
    /// 斜体(`[i]`)。斜体の書体が無ければ字形を傾ける
    pub italic: bool,
}

impl Ch {
    /// 文字と、書記素クラスタの続き(`tail`)から作る。続きの最初が異体字セレクタなら使う。書体は本命。
    pub fn new(ch: char, tail: &str) -> Self {
        Self {
            ch,
            vs: tail.chars().next().filter(|&c| is_variation_selector(c)),
            face: 0,
            bold: false,
            italic: false,
        }
    }

    /// 書体の番号を決める([`FontSet::face_key`] で名前から引く)。
    #[must_use]
    pub fn in_face(mut self, face: u16) -> Self {
        self.face = face;
        self
    }

    /// 太字・斜体を決める。
    #[must_use]
    pub fn styled(mut self, bold: bool, italic: bool) -> Self {
        self.bold = bold;
        self.italic = italic;
        self
    }
}

impl From<char> for Ch {
    fn from(ch: char) -> Self {
        Self {
            ch,
            vs: None,
            face: 0,
            bold: false,
            italic: false,
        }
    }
}

/// 異体字セレクタか(`FE00`〜`FE0F`・`E0100`〜`E01EF`)。
pub fn is_variation_selector(c: char) -> bool {
    matches!(c as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

/// フォントの連鎖と基準のピクセル数。
///
/// 最初のフォント(本命)に字形が無い文字は、[`FontSet::with_fallback`] で足した代わりのフォントを
/// 足した順に探す(本命 → 大きいフォント)。名前入力など、シナリオから決まらない文字
/// (`[var 変数]` の値)をサブセットのフォントで描くときに、豆腐にならないようにする。
///
/// 探す順([`FontSet::glyph`]):
/// 1. 文字そのものを、連鎖の順に探す。最初に字形を持つフォントで、異体字セレクタ付き([`Ch::vs`])なら
///    そのフォントの異体字の字形、無ければ元の字形
/// 2. どのフォントにも無ければ、[`nekomoji::chars::fallback_chars`] の代わりの文字を、代わりの文字の順・
///    連鎖の順に探す
/// 3. それでも無ければ本命の .notdef
///
/// 名前つきの書体([`FontSet::with_face`]。`[font 名前]` で使う)の文字([`Ch::face`] が 1 以上)は、
/// 1 と 2 でその書体を本命の連鎖より先に探す(書体に無い文字は本命の連鎖へ落とす)。
/// 名前つきの書体は最初に字形や送り幅を引くときに開く(使わない書体はメモリを使わない)。
///
/// 太字・斜体の文字([`Ch::bold`]・[`Ch::italic`])は、その書体に結び付けた太字・斜体の書体
/// ([`FontSet::with_variant`])を最初に探す。無ければ普通の字形を太らせる・傾けて描く(送り幅は普通の字形)。
///
/// ベースライン(`ascent`)と線の位置は本命のフォントで決め、代わりのフォントの字形も同じ
/// ベースラインに置く。`ascent` は OS/2 の typo ascender(和文フォントでは仮想ボディの上端。
/// hhea の ascender は行の上下の余白を含み、字が枠より下へずれる)。幅の単位は「全角1文字 = 1.0」(`size` 倍率 1.0 のとき)。
///
/// [`FontSet::with_proportional`] で仮名をプロポーショナルに詰める(既定は詰めない)。
pub struct FontSet {
    /// 連鎖。0 番が本命
    faces: Vec<Face>,
    /// 名前つきの書体(足した順。[`Ch::face`] の 1 番が 0 番目)
    named: Vec<Named>,
    /// 太字・斜体の書体(足した順。[`FontGlyph::variant`] の 1 番が 0 番目)
    variants: Vec<Variant>,
    /// 縦書き用の字形の置き換えを使うか([`FontSet::without_vertical_forms`] で切る)
    vertical_forms: bool,
    /// 倍率 1.0 のときの文字の大きさ(px)
    pub base_px: f32,
    /// 仮名をプロポーショナルに詰めるか(`palt`・`vpal`)
    proportional: bool,
}

/// 連鎖の中の字形: どの書体の、何番目のフォントの、どの字形番号か。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FontGlyph {
    /// 連鎖の中のフォントの番号(0 が本命)。名前つきの書体の字形では 0
    pub font: usize,
    /// そのフォントの字形番号
    pub id: u16,
    /// 書体の番号([`Ch::face`] と同じ数え方)。0 は本命の連鎖、1 からは名前つきの書体
    pub face: u16,
    /// 太字・斜体の書体の番号(0 は普通の書体、1 からは [`FontSet::with_variant`] で足した順)
    pub variant: u16,
}

/// ラスタライズ結果(カバレッジ 8bit)。
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Raster {
    /// 幅(px)
    pub width: u32,
    /// 高さ(px)
    pub height: u32,
    /// 原点(ベースライン左)からビットマップ左端までの距離(px)
    pub xmin: i32,
    /// ベースラインからビットマップ下端までの距離(px、上向き正)
    pub ymin: i32,
    /// 横書きの送り幅(px)
    pub advance: f32,
    /// カバレッジ(1 画素 1 バイト、上の行から)
    pub bitmap: Vec<u8>,
}

/// 字形が無い文字に使う、本命の .notdef。
const NOTDEF: FontGlyph = FontGlyph {
    font: 0,
    id: 0,
    face: 0,
    variant: 0,
};

impl FontSet {
    /// ttf / otf / ttc のバイト列から作る(本命のフォント)。`collection_index` は ttc のときだけ効く。
    pub fn from_bytes(data: &[u8], collection_index: u32, base_px: f32) -> Result<Self, String> {
        Ok(Self {
            faces: vec![Face::from_bytes(data.into(), collection_index)?],
            named: Vec::new(),
            variants: Vec::new(),
            vertical_forms: true,
            base_px,
            proportional: false,
        })
    }

    /// 代わりのフォントを連鎖の最後に足す。本命と、それまでに足したフォントに字形が無い文字を
    /// このフォントで描く。
    ///
    /// ```no_run
    /// # use nekomoji_render::FontSet;
    /// # let (subset, large) = (vec![], vec![]);
    /// let font = FontSet::from_bytes(&subset, 0, 32.0)?.with_fallback(&large, 0)?;
    /// # Ok::<(), String>(())
    /// ```
    pub fn with_fallback(mut self, data: &[u8], collection_index: u32) -> Result<Self, String> {
        self.faces
            .push(Face::from_bytes(data.into(), collection_index)?);
        Ok(self)
    }

    /// 連鎖のフォントの数(本命を含む。名前つきの書体は数えない)。
    pub fn font_count(&self) -> usize {
        self.faces.len()
    }

    /// 文字 `ch` を描く字形(探す順は [`FontSet`] の説明)。どのフォントにも、代わりの文字も
    /// 無ければ `None`(描くときは本命の .notdef になる)。
    pub fn glyph(&self, ch: impl Into<Ch>) -> Option<FontGlyph> {
        let ch = ch.into();
        let variant = self.variant_for(ch.face, ch.bold, ch.italic);
        self.find(ch.ch, ch.vs, ch.face, variant).or_else(|| {
            nekomoji::chars::fallback_chars(ch.ch)
                .iter()
                .find_map(|&c| self.find(c, None, ch.face, variant))
        })
    }

    /// 文字そのものを、太字・斜体の書体(`variant` が 1 以上のとき)→ 名前つきの書体(`face` が 1 以上の
    /// とき)→ 本命の連鎖の順に探す。
    fn find(&self, ch: char, vs: Option<char>, face: u16, variant: u16) -> Option<FontGlyph> {
        if let Some(f) = self.variant_face(variant) {
            let id = f.lookup(ch, vs);
            if id != 0 {
                return Some(FontGlyph {
                    font: 0,
                    id,
                    face,
                    variant,
                });
            }
        }
        if let Some(f) = self.named_face(face) {
            let id = f.lookup(ch, vs);
            if id != 0 {
                return Some(FontGlyph {
                    font: 0,
                    id,
                    face,
                    variant: 0,
                });
            }
        }
        self.faces.iter().enumerate().find_map(|(font, f)| {
            let id = f.lookup(ch, vs);
            (id != 0).then_some(FontGlyph {
                font,
                id,
                face: 0,
                variant: 0,
            })
        })
    }

    /// 連鎖のどれかのフォントに `ch` の字形があるか(代わりの文字を含めない)。
    /// 書体を決めた文字([`Ch::in_face`])なら、その書体も見る。
    pub fn has_glyph(&self, ch: impl Into<Ch>) -> bool {
        let ch = ch.into();
        let variant = self.variant_for(ch.face, ch.bold, ch.italic);
        self.find(ch.ch, None, ch.face, variant).is_some()
    }

    /// 文字 `ch` を `px` ピクセルで描いたビットマップ。
    ///
    /// 太字・斜体の文字で、その書体が無ければ字形を太らせる・傾ける。
    pub fn rasterize(&self, ch: impl Into<Ch>, px: f32) -> Raster {
        let ch = ch.into();
        let g = self.glyph(ch).unwrap_or(NOTDEF);
        self.synthesize(ch, g, self.rasterize_glyph(g, px), px)
    }

    /// 縦書き用の字形があれば、それを `px` ピクセルで描いたビットマップ。
    pub fn rasterize_vertical(&self, ch: impl Into<Ch>, px: f32) -> Option<Raster> {
        let ch = ch.into();
        let g = self.vertical_glyph(ch)?;
        Some(self.synthesize(ch, g, self.rasterize_glyph(g, px), px))
    }

    /// 太字・斜体の文字を、字形を持つ書体で足りない分だけ太らせる・傾ける。
    fn synthesize(&self, ch: Ch, g: FontGlyph, r: Raster, px: f32) -> Raster {
        let (has_bold, has_italic) = self.variant_style(g.variant);
        let r = if ch.bold && !has_bold {
            synth::embolden(r, px)
        } else {
            r
        };
        if ch.italic && !has_italic {
            synth::slant(r)
        } else {
            r
        }
    }

    /// 文字を描くフォントが縦書き用の字形(`vert`/`vrt2`)を持っていれば、その字形。
    pub fn vertical_glyph(&self, ch: impl Into<Ch>) -> Option<FontGlyph> {
        let g = self.glyph(ch)?;
        let id = *self.face_of(g).vert.get(&g.id)?;
        Some(FontGlyph { id, ..g })
    }

    /// 連鎖のどれかのフォントが異体字の字形(cmap format 14)を持っているか(名前つきの書体は見ない)。
    pub fn has_variants(&self) -> bool {
        self.faces.iter().any(|f| !f.variants.is_empty())
    }

    /// 縦書き用の字形の置き換えを使わないようにする(対応表での補正だけになる)。
    ///
    /// `vert` を持たないフォントの見た目を確かめるときに使う。連鎖・名前つきの書体・太字と斜体の書体の
    /// すべてに効く。
    pub fn without_vertical_forms(mut self) -> Self {
        self.vertical_forms = false;
        for f in &mut self.faces {
            f.vert.clear();
        }
        // 開いてある名前つきの書体と、太字・斜体の書体(まだ開いていないものは開くときに消す)
        let opened = self
            .named
            .iter_mut()
            .chain(self.variants.iter_mut().map(|v| &mut v.named));
        for n in opened {
            if let Some(Some(f)) = n.face.get_mut() {
                f.vert.clear();
            }
        }
        self
    }

    /// 連鎖のどれかのフォントが縦書き用の字形の置き換え(`vert`/`vrt2` の単純置換)を持っているか
    /// (名前つきの書体は見ない)。
    pub fn has_vertical_forms(&self) -> bool {
        self.faces.iter().any(|f| !f.vert.is_empty())
    }

    /// 仮名をプロポーショナルに詰める(GPOS の `palt`、縦書きでは `vpal`)。
    ///
    /// 詰めるのは仮名(ひらがな・カタカナ・長音・`々` など)だけで、句読点・括弧などの約物は
    /// 詰めない(約物は [`nekomoji::LayoutOptions::punct_squeeze`] に任せる)。フォントが
    /// `palt`・`vpal` を持たない文字は全角のまま。送り幅([`FontMetrics::advance`]・
    /// [`FontMetrics::vertical_advance`])と、描くときの字形の位置の両方が変わるので、
    /// このフォントで組んだ [`nekomoji::Layout`] と同じ設定で描く。連鎖と名前つきの書体のすべてに効く。
    pub fn with_proportional(mut self) -> Self {
        self.proportional = true;
        self
    }

    /// 仮名をプロポーショナルに詰めるか([`FontSet::with_proportional`])。
    pub fn is_proportional(&self) -> bool {
        self.proportional
    }

    /// 連鎖のどれかのフォントが仮名の詰め(`palt` か `vpal`)を持っているか(名前つきの書体は見ない)。
    pub fn has_proportional(&self) -> bool {
        self.faces
            .iter()
            .any(|f| !f.palt.is_empty() || !f.vpal.is_empty())
    }

    /// 横書きの詰めの調整(詰めないときや表に無い文字は 0)。
    fn palt(&self, ch: impl Into<Ch>) -> Adjust {
        let ch = ch.into();
        if !self.proportional || !is_kana(ch.ch) {
            return Adjust::default();
        }
        self.glyph(ch)
            .and_then(|g| self.face_of(g).palt.get(&g.id).copied())
            .unwrap_or_default()
    }

    /// 縦書きの詰めの調整(縦書き用の字形があればその字形で引く)。
    fn vpal(&self, ch: impl Into<Ch>) -> Adjust {
        let ch = ch.into();
        if !self.proportional || !is_kana(ch.ch) {
            return Adjust::default();
        }
        self.vertical_glyph(ch)
            .or_else(|| self.glyph(ch))
            .and_then(|g| self.face_of(g).vpal.get(&g.id).copied())
            .unwrap_or_default()
    }

    /// 横書きで字形を置く位置の右へのずれ(全角比)。詰めないときは 0。
    pub(crate) fn palt_shift(&self, ch: Ch) -> f32 {
        self.palt(ch).place
    }

    /// 縦書きで字形を置く位置の下へのずれ(全角比)。詰めないときは 0。
    pub(crate) fn vpal_shift(&self, ch: Ch) -> f32 {
        self.vpal(ch).place
    }

    /// 詰めない横書きの送り幅(全角比)。
    pub(crate) fn full_advance(&self, ch: impl Into<Ch>) -> f32 {
        let g = self.glyph(ch).unwrap_or(NOTDEF);
        self.face_of(g).advance(g.id)
    }

    /// 組版の書体([`FontRef`])の文字。
    fn ch_in(&self, font: FontRef<'_>, ch: char) -> Ch {
        Ch::from(ch)
            .in_face(self.face_key(font.name))
            .styled(font.bold, font.italic)
    }

    /// 書体を決めた文字([`Ch::face`])の横書きの送り幅([`FontMetrics::advance_in`] と同じ)。
    pub(crate) fn advance_ch(&self, ch: Ch, size: f32) -> f32 {
        (self.full_advance(ch) + self.palt(ch).advance).max(0.0) * size
    }

    /// 書体を決めた文字の縦書きの送り([`FontMetrics::vertical_advance_in`] と同じ)。
    pub(crate) fn vertical_advance_ch(&self, ch: Ch, size: f32) -> f32 {
        match nekomoji::chars::vertical_form(ch.ch) {
            nekomoji::chars::VerticalForm::Sideways => self.full_advance(ch) * size,
            _ => (1.0 + self.vpal(ch).advance).max(0.0) * size,
        }
    }

    fn rasterize_glyph(&self, g: FontGlyph, px: f32) -> Raster {
        // 数でない大きさ(NaN・無限大)は空のビットマップにする。そのままラスタライザに渡すと、
        // 画素の数が決まらずパニックする(窓の大きさ 0 から字の大きさを割り算で求めたときなど)
        if !px.is_finite() {
            return Raster {
                width: 0,
                height: 0,
                xmin: 0,
                ymin: 0,
                advance: 0.0,
                bitmap: Vec::new(),
            };
        }
        let face = self.face_of(g);
        let c = face.rasterize(g.id, px);
        Raster {
            width: c.width,
            height: c.height,
            xmin: c.xmin,
            ymin: c.ymin,
            advance: face.advance(g.id) * px,
            bitmap: c.bitmap,
        }
    }

    /// 字の枠の上端からベースラインまでの距離(px)。本命のフォントで決める。
    ///
    /// OS/2 の typo ascender を使い、無ければ hhea の ascender、それも無ければ 0.88 倍。
    /// hhea の値は行の上下の余白を含むことが多く(Zen Maru Gothic は 1.16)、そのまま使うと
    /// 字が論理座標の字の枠より下へずれる。
    pub fn ascent(&self, px: f32) -> f32 {
        let face = &self.faces[0];
        if let Some(a) = face.ascent {
            return a * px;
        }
        if face.hhea_ascent > 0.0 {
            face.hhea_ascent * px
        } else {
            px * 0.88
        }
    }
}

impl FontMetrics for FontSet {
    /// 文字を描くフォント(連鎖の中で字形を持つもの)の送り幅。
    /// 詰めるとき([`FontSet::with_proportional`])は仮名に `palt` を効かせる。
    fn advance(&self, ch: char, size: f32) -> f32 {
        self.advance_ch(ch.into(), size)
    }

    /// 寝かせる文字は詰めない横の送り幅、それ以外は全角1文字。
    /// 詰めるとき([`FontSet::with_proportional`])は仮名に `vpal` を効かせる。
    fn vertical_advance(&self, ch: char, size: f32) -> f32 {
        self.vertical_advance_ch(ch.into(), size)
    }

    /// 本命のフォントの strikeout(OS/2)・underline(post)の値を使う。無ければ既定の比率。
    ///
    /// 文字はベースラインを「字の枠の上端 + ascent」に置くので、線もそれに合わせる。
    fn line_metrics(&self, kind: LineKind, size: f32) -> (f32, f32) {
        self.line_metrics_in(FontRef::default(), kind, size)
    }

    /// 名前つきの書体([`FontSet::with_face`])の文字は、その書体の送り幅(無い文字は本命の連鎖)。
    /// 太字・斜体の書体([`FontSet::with_variant`])があれば、その送り幅。知らない名前は本命の書体で測る。
    fn advance_in(&self, font: FontRef<'_>, ch: char, size: f32) -> f32 {
        self.advance_ch(self.ch_in(font, ch), size)
    }

    /// 名前つきの書体・太字・斜体の書体の縦の送り。
    fn vertical_advance_in(&self, font: FontRef<'_>, ch: char, size: f32) -> f32 {
        self.vertical_advance_ch(self.ch_in(font, ch), size)
    }

    /// 名前つきの書体の strikeout・underline の値(無ければ既定の比率)。ベースラインは本命で決める。
    fn line_metrics_in(&self, font: FontRef<'_>, kind: LineKind, size: f32) -> (f32, f32) {
        let face = self
            .named_face(self.face_key(font.name))
            .unwrap_or(&self.faces[0]);
        let m = match kind {
            LineKind::Strike => face.strike,
            LineKind::Underline => face.underline,
            _ => None,
        };
        match m {
            Some((top, thickness)) if thickness > 0.0 => {
                // 全角比で求める(`base_px` で割ると、大きさ 0 のフォントで NaN になる)
                let ascent = self.ascent(1.0);
                ((ascent - top + thickness / 2.0) * size, thickness * size)
            }
            _ => {
                let (y, t) = nekomoji::default_line_metrics(kind);
                (y * size, t * size)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 読めないデータからは書体を作らない() {
        assert!(FontSet::from_bytes(&[0, 1, 2, 3], 0, 32.0).is_err());
        let font = FontSet::from_bytes(
            &std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/web-demo/font.ttf"
            ))
            .unwrap(),
            0,
            32.0,
        )
        .unwrap();
        assert!(font.with_face("broken", &[0, 1, 2, 3], 0).is_err());
    }

    /// palt・vpal を持つフォント(Noto Sans CJK)がある環境でだけ確かめる。
    #[test]
    fn 詰めると仮名の送りが狭くなり約物と漢字は変わらない() {
        let path = std::env::var("NEKOMOJI_IVS_FONT")
            .unwrap_or_else(|_| "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into());
        let Ok(data) = std::fs::read(&path) else {
            eprintln!("{path} が無いので飛ばす");
            return;
        };
        let full = FontSet::from_bytes(&data, 0, 32.0).unwrap();
        assert!(full.has_proportional());
        assert!(!full.is_proportional());
        let font = FontSet::from_bytes(&data, 0, 32.0)
            .unwrap()
            .with_proportional();
        for c in ['く', 'ト', 'ッ'] {
            assert!(font.advance(c, 1.0) < full.advance(c, 1.0) - 0.01, "{c}");
            assert!(
                font.vertical_advance(c, 1.0) < full.vertical_advance(c, 1.0) - 0.01,
                "{c}"
            );
        }
        for c in ['、', '。', '「', '漢'] {
            assert_eq!(font.advance(c, 1.0), full.advance(c, 1.0), "{c}");
            assert_eq!(
                font.vertical_advance(c, 1.0),
                full.vertical_advance(c, 1.0),
                "{c}"
            );
            assert_eq!(font.palt_shift(c.into()), 0.0);
        }
        // 大きさに比例する
        assert!((font.advance('く', 2.0) - font.advance('く', 1.0) * 2.0).abs() < 1e-5);
        // 詰めないときはずれも 0
        assert_eq!(full.palt_shift('く'.into()), 0.0);
        assert_eq!(full.vpal_shift('く'.into()), 0.0);
    }

    /// 同梱の Zen Maru Gothic(hhea 1160・typo 880)がある環境でだけ確かめる。
    #[test]
    fn ベースラインは_hhea_ではなく_typo_ascender_で決める() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/ZenMaruGothic-Regular.ttf"
        );
        let Ok(data) = std::fs::read(path) else {
            eprintln!("{path} が無いので飛ばす");
            return;
        };
        let font = FontSet::from_bytes(&data, 0, 100.0).unwrap();
        assert!((font.ascent(100.0) - 88.0).abs() < 0.01);
        assert!((font.ascent(50.0) - 44.0).abs() < 0.01);
    }

    #[test]
    fn 書記素クラスタの続きの最初が異体字セレクタなら使う() {
        assert_eq!(Ch::new('辻', "\u{E0100}").vs, Some('\u{E0100}'));
        assert_eq!(Ch::new('葛', "\u{FE00}x").vs, Some('\u{FE00}'));
        assert_eq!(Ch::new('か', "\u{3099}").vs, None);
        assert_eq!(Ch::new('あ', "").vs, None);
    }

    /// IVS を持つフォント(Noto Sans CJK)がある環境でだけ確かめる。
    #[test]
    fn 異体字セレクタ付きの文字は異体字の字形を引く() {
        let path = std::env::var("NEKOMOJI_IVS_FONT")
            .unwrap_or_else(|_| "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into());
        let Ok(data) = std::fs::read(&path) else {
            eprintln!("{path} が無いので飛ばす");
            return;
        };
        let font = FontSet::from_bytes(&data, 0, 32.0).unwrap();
        assert!(font.has_variants());
        let plain = font.glyph('辻').unwrap();
        let ivs = font.glyph(Ch::new('辻', "\u{E0100}")).unwrap();
        assert_ne!(plain, ivs, "辻󠄀(一点しんにょう)は別の字形");
        // 表に無い組み合わせは元の字形
        assert_eq!(font.glyph(Ch::new('あ', "\u{E0100}")), font.glyph('あ'));
    }
}

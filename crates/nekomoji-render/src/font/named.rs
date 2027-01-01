//! 名前つきの書体(`[font 名前]`)。足すときは形だけ確かめ、最初に使うときに開く。閉じて、また開ける。

use std::sync::{Arc, OnceLock};

use super::face::Face;
use super::{FontGlyph, FontSet};

/// 太字・斜体の書体の種類([`FontSet::with_variant`])。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FaceStyle {
    /// 太字(`[b]`)
    Bold,
    /// 斜体(`[i]`)
    Italic,
    /// 太字の斜体(`[b][i]`)
    BoldItalic,
}

impl FaceStyle {
    /// (太字か, 斜体か)
    fn flags(self) -> (bool, bool) {
        match self {
            FaceStyle::Bold => (true, false),
            FaceStyle::Italic => (false, true),
            FaceStyle::BoldItalic => (true, true),
        }
    }
}

/// 書体に結び付けた太字・斜体の書体。
pub(super) struct Variant {
    /// どの書体の(書体の番号。0 は本命)
    pub(super) of: u16,
    /// 種類
    pub(super) style: FaceStyle,
    /// フォント(開き方は名前つきの書体と同じ)
    pub(super) named: Named,
}

/// 名前つきの書体。最初に使うときに開く。
pub(super) struct Named {
    /// 名前(`[font 名前]`)
    pub(super) name: String,
    /// フォントのバイト列。閉じた後にまた開けるように持っておく(開いた書体と同じ領域を使う)
    pub(super) data: Arc<[u8]>,
    /// ttc の番号
    pub(super) index: u32,
    /// 開いた書体。開けなければ `None`(その書体の文字は本命の連鎖で描く)
    pub(super) face: OnceLock<Option<Face>>,
}

impl FontSet {
    /// 名前つきの書体を足す。`[font 名前]` の文字と、[`nekomoji::LayoutOptions::font`] がこの名前の
    /// 本文を、この書体で組んで描く。この書体に無い文字は本命の連鎖(代わりのフォントを含む)で描く。
    ///
    /// ここではフォントの形を確かめてバイト列を写すだけで、字形を読むのは最初に使うとき(字形・
    /// 送り幅を引くとき)。使わない書体のために大きな表を作らない。閉じるのは
    /// [`FontSet::unload_face`]、先に開いておくのは [`FontSet::load_face`]。同じ名前を二度足すとエラー。
    /// ベースラインと行の並びは本命で決める(書体が変わっても同じ線にそろう)。
    ///
    /// ```no_run
    /// # use nekomoji_render::FontSet;
    /// # let (main, hand) = (vec![], vec![]);
    /// let font = FontSet::from_bytes(&main, 0, 32.0)?.with_face("hand", &hand, 0)?;
    /// assert!(font.has_face("hand"));
    /// # Ok::<(), String>(())
    /// ```
    pub fn with_face(
        mut self,
        name: impl Into<String>,
        data: &[u8],
        collection_index: u32,
    ) -> Result<Self, String> {
        let name = name.into();
        if self.has_face(&name) {
            return Err(format!("書体 {name:?} はもう足してある"));
        }
        if self.named.len() >= usize::from(u16::MAX) {
            return Err("書体が多すぎる".to_string());
        }
        super::tables::parse(data, collection_index)?;
        self.named.push(Named {
            name,
            data: data.into(),
            index: collection_index,
            face: OnceLock::new(),
        });
        Ok(self)
    }

    /// 名前つきの書体([`FontSet::with_face`])があるか。
    pub fn has_face(&self, name: &str) -> bool {
        self.named.iter().any(|n| n.name == name)
    }

    /// 名前つきの書体の名前(足した順)。`nekomoji::ParseOptions::fonts` に渡すと、台本の知らない
    /// 書体の名前を解析のエラーにできる。
    pub fn face_names(&self) -> impl Iterator<Item = &str> {
        self.named.iter().map(|n| n.name.as_str())
    }

    /// 書体の名前の番号([`Ch::face`](crate::font::Ch::face))。`None` と知らない名前は 0(本命)。
    pub fn face_key(&self, name: Option<&str>) -> u16 {
        name.and_then(|name| self.named.iter().position(|n| n.name == name))
            .map_or(0, |i| i as u16 + 1)
    }

    /// 名前つきの書体を開いたか(字形・送り幅を一度でも引いたか)。開けなかった書体も `true`。
    pub fn is_face_loaded(&self, name: &str) -> bool {
        self.named
            .iter()
            .any(|n| n.name == name && n.face.get().is_some())
    }

    /// 書体(`face` が `None` なら本命、`Some(名前)` なら [`FontSet::with_face`] の書体)に、太字・斜体の
    /// 書体を結び付ける。`[b]`・`[i]` の文字は、ここで足した書体で組んで描く(送り幅もその書体)。
    /// 足していない組み合わせは、普通の字形を太らせる・傾けて描く。太字の斜体は
    /// [`FaceStyle::BoldItalic`] → 太字(傾ける)→ 斜体(太らせる)の順に探す。
    ///
    /// 開くのは名前つきの書体と同じく最初に使うとき。同じ書体・種類を二度足すとエラー。
    ///
    /// ```no_run
    /// # use nekomoji_render::{FaceStyle, FontSet};
    /// # let (main, bold, hand, hand_bold) = (vec![], vec![], vec![], vec![]);
    /// let font = FontSet::from_bytes(&main, 0, 32.0)?
    ///     .with_variant(None, FaceStyle::Bold, &bold, 0)? // 本命の太字
    ///     .with_face("hand", &hand, 0)?
    ///     .with_variant(Some("hand"), FaceStyle::Bold, &hand_bold, 0)?;
    /// # Ok::<(), String>(())
    /// ```
    pub fn with_variant(
        mut self,
        face: Option<&str>,
        style: FaceStyle,
        data: &[u8],
        collection_index: u32,
    ) -> Result<Self, String> {
        let of = match face {
            None => 0,
            Some(name) if self.has_face(name) => self.face_key(Some(name)),
            Some(name) => return Err(format!("書体 {name:?} が無い(先に with_face で足す)")),
        };
        if self.variants.iter().any(|v| v.of == of && v.style == style) {
            return Err(format!(
                "{:?} の {style:?} はもう足してある",
                face.unwrap_or("本命")
            ));
        }
        if self.variants.len() >= usize::from(u16::MAX) {
            return Err("書体が多すぎる".to_string());
        }
        super::tables::parse(data, collection_index)?;
        self.variants.push(Variant {
            of,
            style,
            named: Named {
                name: format!("{}:{style:?}", face.unwrap_or("")),
                data: data.into(),
                index: collection_index,
                face: OnceLock::new(),
            },
        });
        Ok(self)
    }

    /// 書体 `face` の太字・斜体の文字を探す書体の番号([`FontGlyph::variant`])。無ければ 0。
    pub(super) fn variant_for(&self, face: u16, bold: bool, italic: bool) -> u16 {
        if !bold && !italic {
            return 0;
        }
        let order: &[FaceStyle] = match (bold, italic) {
            (true, true) => &[FaceStyle::BoldItalic, FaceStyle::Bold, FaceStyle::Italic],
            (true, false) => &[FaceStyle::Bold],
            _ => &[FaceStyle::Italic],
        };
        order
            .iter()
            .find_map(|s| {
                self.variants
                    .iter()
                    .position(|v| v.of == face && v.style == *s)
            })
            .map_or(0, |i| i as u16 + 1)
    }

    /// 太字・斜体の書体(番号は [`FontGlyph::variant`])。まだ開いていなければ開く。
    pub(super) fn variant_face(&self, variant: u16) -> Option<&Face> {
        let v = self.variants.get(usize::from(variant).checked_sub(1)?)?;
        self.open(&v.named)
    }

    /// 太字・斜体の書体の番号の字形が、(太字か, 斜体か) を持っているか。普通の書体は (false, false)。
    pub(super) fn variant_style(&self, variant: u16) -> (bool, bool) {
        usize::from(variant)
            .checked_sub(1)
            .and_then(|i| self.variants.get(i))
            .map_or((false, false), |v| v.style.flags())
    }

    /// 名前つきの書体を今開く(場面を切り替えるときに、最初の文字で待たないように)。
    /// 開けたら `true`。知らない名前・開けなかった書体は `false`。
    pub fn load_face(&self, name: &str) -> bool {
        self.has_face(name) && self.named_face(self.face_key(Some(name))).is_some()
    }

    /// 名前つきの書体を閉じ、開いた表のメモリを返す。次にその書体の文字を引くとき、また開く。
    /// 開いていた書体なら `true`。
    ///
    /// アトラスに置いたその書体の字形は残るので、[`Atlas::remove_face`](crate::atlas::Atlas::remove_face)
    /// に [`FontSet::face_key`] の番号を渡して捨てる。閉じる書体は、使う書体の一覧
    /// ([`nekomoji::Layout::fonts`])に無いもので選ぶ。
    ///
    /// ```no_run
    /// # use nekomoji_render::{atlas::Atlas, FontSet};
    /// # fn f(font: &mut FontSet, atlas: &mut Atlas, layout: &nekomoji::Layout) {
    /// let used = layout.fonts();
    /// let unused: Vec<String> = font
    ///     .face_names()
    ///     .filter(|n| !used.contains(n))
    ///     .map(str::to_owned)
    ///     .collect();
    /// for name in unused {
    ///     atlas.remove_face(font.face_key(Some(&name)));
    ///     font.unload_face(&name);
    /// }
    /// # }
    /// ```
    pub fn unload_face(&mut self, name: &str) -> bool {
        let key = self.face_key(Some(name));
        let Some(n) = self.named.iter_mut().find(|n| n.name == name) else {
            return false;
        };
        let was_open = n.face.take().is_some_and(|f| f.is_some());
        // 結び付けた太字・斜体の書体も閉じる
        for v in self.variants.iter_mut().filter(|v| v.of == key) {
            v.named.face.take();
        }
        was_open
    }

    /// 名前つきの書体(番号は [`Ch::face`])。まだ開いていなければ開く。
    pub(super) fn named_face(&self, face: u16) -> Option<&Face> {
        let n = self.named.get(usize::from(face).checked_sub(1)?)?;
        self.open(n)
    }

    /// 書体を開く(開いていればそれを返す)。
    fn open<'a>(&self, n: &'a Named) -> Option<&'a Face> {
        n.face
            .get_or_init(|| {
                let mut f = Face::from_bytes(Arc::clone(&n.data), n.index).ok()?;
                if !self.vertical_forms {
                    f.vert.clear();
                }
                Some(f)
            })
            .as_ref()
    }

    /// 字形を持つフォント。
    pub(super) fn face_of(&self, g: FontGlyph) -> &Face {
        if let Some(f) = self.variant_face(g.variant) {
            return f;
        }
        if g.face > 0 {
            if let Some(f) = self.named_face(g.face) {
                return f;
            }
        }
        &self.faces[g.font]
    }
}

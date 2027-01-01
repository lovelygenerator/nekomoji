//! ページの表示済みの文字(とルビ)を四角形にする。横書きはここで組み、縦書きは `vertical` に任せる。

use nekomoji::{Layout, Neko, Reveal, Style, Writing};

use super::glyph::{entry, is_stretched_dash, trim_dash_uv};
use super::icon::push_icon;
use super::layers::{finish_layers, with_layers, Layers};
use super::lines::push_lines;
use super::placement::{color_of, parse_color, Placement};
use super::vertical::{build_vertical, push_centered};
use super::{Built, Quad};
use crate::atlas::Atlas;
use crate::font::{Ch, FontSet};

pub(super) fn build_page(
    layout: &Layout,
    reveal: &Reveal,
    neko: Option<&Neko>,
    font: &FontSet,
    atlas: &mut Atlas,
    place: &Placement,
    out: &mut Built,
) {
    out.reset();
    // 文字の描画命令は `out` の領域を使い回す。組み立て中は `out` に四角形を積むので、いったん取り出す
    let mut glyphs = std::mem::take(&mut out.glyphs);
    let mut looks = std::mem::take(&mut out.looks);
    let knocked = match neko {
        Some(n) => {
            n.glyphs_into(layout, reveal, &mut glyphs);
            n.knocked(layout, reveal)
        }
        None => {
            reveal.glyphs_into(layout, &mut glyphs);
            Vec::new()
        }
    };
    if let Some(page) = layout.pages.get(reveal.page()) {
        style_looks(layout, font, &mut looks);
        let shown = Shown {
            layout,
            page,
            glyphs: &glyphs,
            knocked: &knocked,
            looks: &looks,
        };
        if layout.writing == Writing::Vertical {
            build_vertical(&shown, font, atlas, place, out);
        } else {
            build_horizontal(&shown, font, atlas, place, out);
        }
        push_lines(layout, reveal, font, atlas, place, out);
        finish_layers(out);
    }
    out.glyphs = glyphs;
    out.looks = looks;
}

/// 表示する文字の組み立てに使う、ページの中身(横書き・縦書きで同じ)。
#[derive(Clone, Copy)]
pub(super) struct Shown<'a> {
    /// 組んだ本文(スタイルの表を引く)
    pub(super) layout: &'a Layout,
    /// 今のページ
    pub(super) page: &'a nekomoji::Page,
    /// 表示済みの文字の描画命令(`i` 番目はページの `i` 番目の文字)
    pub(super) glyphs: &'a [nekomoji::GlyphInstance],
    /// 猫に飛ばされた文字
    pub(super) knocked: &'a [nekomoji::neko::Knocked],
    /// スタイルごとの見た目([`style_looks`])
    pub(super) looks: &'a [Look],
}

impl<'a> Shown<'a> {
    /// 文字のスタイル(縁取り・影を引く)。
    pub(super) fn style(&self, g: &nekomoji::GlyphInstance) -> &'a Style {
        self.layout.style_of(g.style)
    }

    /// 文字のスタイルの見た目(書体の番号と色)。
    pub(super) fn look(&self, g: &nekomoji::GlyphInstance) -> Look {
        self.looks.get(g.style).copied().unwrap_or_default()
    }
}

/// スタイルごとに1度だけ求める見た目。名前から書体の番号を引くのと、色の名前を読むのを、
/// 文字ごと・フレームごとにしないための表。
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Look {
    /// 書体の番号([`Ch::face`])
    pub(super) face: u16,
    /// 文字の色(`[color]`)。無ければ [`Placement::default_color`]
    pub(super) rgb: Option<[f32; 3]>,
    /// 太字(`[b]`)
    pub(super) bold: bool,
    /// 斜体(`[i]`)
    pub(super) italic: bool,
}

impl Look {
    /// この見た目で描く文字(書体の番号・太字・斜体)。
    pub(super) fn ch(self, ch: Ch) -> Ch {
        ch.in_face(self.face).styled(self.bold, self.italic)
    }
}

/// スタイルごとの見た目を `looks` に書く(`looks` は使い回す)。
fn style_looks(layout: &Layout, font: &FontSet, looks: &mut Vec<Look>) {
    looks.clear();
    looks.extend(layout.styles.iter().enumerate().map(|(i, s)| Look {
        face: font.face_key(layout.font_of_style(i)),
        rgb: s.color.as_deref().and_then(parse_color),
        bold: s.bold,
        italic: s.italic,
    }));
}

/// 横書きのページの文字とルビを四角形にする。
fn build_horizontal(
    shown: &Shown<'_>,
    font: &FontSet,
    atlas: &mut Atlas,
    place: &Placement,
    out: &mut Built,
) {
    let Shown {
        page,
        glyphs,
        knocked,
        ..
    } = *shown;
    let base = place.base_px(font);
    let tex = atlas.size() as f32;

    // 行の上端(ルビの場所の先が本文。大きな字のある行は広げる)
    let line_top = |line: usize| place.origin[1] + place.line_offset(page, line, base);
    let ascent = font.ascent(1.0);
    // 大きさ `size` の字の枠の上端(行で最も大きい字とベースラインをそろえる)
    let frame_top = |line: usize, size: f32| {
        line_top(line) + place.glyph_across(Writing::Horizontal, page, line, size, ascent, base)
    };

    let push = |ch: Ch,
                px: f32,
                x: f32,
                top: f32,
                color: [f32; 4],
                rotation: f32,
                atlas: &mut Atlas,
                out: &mut Built| {
        if color[3] <= 0.0 {
            return;
        }
        let Some(e) = entry(font, atlas, ch, px, false) else {
            out.overflow = true;
            return;
        };
        if e.w == 0 || e.h == 0 {
            return;
        }
        let baseline = top + font.ascent(px);
        // プロポーショナル詰め(`palt`)では字形を置く位置もずらす
        let mut qx = x + e.xmin as f32 + font.palt_shift(ch) * px;
        let mut qw = e.w as f32;
        if is_stretched_dash(ch.ch) {
            // 両端の滑らかな縁で継ぎ目が暗くならないよう、1px 重ねる
            qx = x - 0.5;
            qw = font.advance_ch(ch, 1.0) * px + 1.0;
        }
        let qy = baseline - e.ymin as f32 - e.h as f32;
        let mut q = Quad {
            pos: [qx, qy],
            size: [qw, e.h as f32],
            uv_min: [e.x as f32 / tex, e.y as f32 / tex],
            uv_max: [(e.x + e.w) as f32 / tex, (e.y + e.h) as f32 / tex],
            color,
            extra: [rotation, 0.0],
        };
        if is_stretched_dash(ch.ch) {
            trim_dash_uv(&mut q, 0, tex);
        }
        out.quads.push(q);
    };

    for g in glyphs {
        let px = base * g.size;
        // `[font]` の文字はその書体で引く(アトラスのキーにも書体が入る)
        let look = shown.look(g);
        let gch = look.ch(Ch::new(g.ch, &g.tail));
        let x = place.origin[0] + (g.x + g.offset.0) * base;
        // 上付き・下付きは周りの文字(baseline_size)のベースラインから rise だけずらす
        let shift = if g.rise != 0.0 || g.baseline_size != g.size {
            font.ascent(base * g.baseline_size) - font.ascent(px) - g.rise * base
        } else {
            0.0
        };
        let top = frame_top(g.line, g.baseline_size) + g.offset.1 * base + shift;
        // アイコン(`[icon]`)は字形ではなく絵を、字の枠(送り幅 × 字の大きさ)に収めて置く
        if g.icon.is_some() {
            push_icon(
                atlas,
                out,
                g,
                [x, top, g.width * base, px],
                color_of(g, look, place)[3],
            );
            continue;
        }
        let layers = Layers::of(g, shown.style(g), place);
        with_layers(font, atlas, out, gch, px, false, layers, |atlas, out| {
            push(
                gch,
                px,
                x,
                top,
                color_of(g, look, place),
                g.rotation,
                atlas,
                out,
            );
        });
    }

    // ルビ: 親文字の範囲の中央に、親文字の枠のすぐ上へ置く。大きさは親文字に合わせる
    for (ri, r) in page.rubies.iter().enumerate() {
        let Some(head) = glyphs.get(r.first_glyph) else {
            continue; // 親文字がまだ出ていない
        };
        let ruby_px = base * place.ruby_scale * head.baseline_size;
        // ルビ・圏点は親文字の書体で描く
        let head_look = shown.look(head);
        let layers = Layers::ruby_of(head, shown.style(head), place);
        let head_top = frame_top(r.line, head.baseline_size);
        if r.emphasis {
            let (dx, rot) = match flight_of(knocked, ri) {
                Some(k) => (k.fall.offset.0 * base, k.fall.rotation),
                None => (0.0, 0.0),
            };
            let mark = r.text.chars().next().unwrap_or(nekomoji::EMPHASIS_MARK);
            let center = [
                place.origin[0] + (r.x + r.width / 2.0) * base + dx,
                head_top - ruby_px * 0.4 + head.offset.1 * base,
            ];
            let mark = head_look.ch(Ch::from(mark));
            with_layers(
                font,
                atlas,
                out,
                mark,
                ruby_px,
                false,
                layers,
                |atlas, out| {
                    let color = color_of(head, head_look, place);
                    push_centered(font, atlas, out, mark, ruby_px, center, color, rot);
                },
            );
            continue;
        }
        let chars: Vec<char> = r.text.chars().collect();
        if chars.is_empty() {
            continue;
        }
        let adv: Vec<f32> = chars
            .iter()
            .map(|&c| font.advance_ch(head_look.ch(Ch::from(c)), ruby_px / base) * base)
            .collect();
        let total: f32 = adv.iter().sum();
        let span = r.width * base;
        // 収まるなら中央、はみ出すなら均等に配る(組版側が広げた幅に合わせる)
        let (mut x, gap) = if total <= span || chars.len() == 1 {
            (place.origin[0] + r.x * base + (span - total) / 2.0, 0.0)
        } else {
            (
                place.origin[0] + r.x * base,
                (span - total) / (chars.len() - 1) as f32,
            )
        };
        let top = head_top - ruby_px + head.offset.1 * base;
        // 飛ばされたルビは親文字と一緒に動く(揺れなどの x のずれは付けない)
        let (dx, rot) = match flight_of(knocked, ri) {
            Some(k) => (k.fall.offset.0 * base, k.fall.rotation),
            None => (0.0, 0.0),
        };
        x += dx;
        for (c, a) in chars.iter().zip(&adv) {
            let c = head_look.ch(Ch::from(*c));
            with_layers(font, atlas, out, c, ruby_px, false, layers, |atlas, out| {
                push(
                    c,
                    ruby_px,
                    x,
                    top,
                    color_of(head, head_look, place),
                    rot,
                    atlas,
                    out,
                );
            });
            x += a + gap;
        }
    }
}

/// ルビ `ri` を一緒に飛ばしている文字の動き(二度飛ばされていたら後のほう)。
pub(super) fn flight_of(
    knocked: &[nekomoji::neko::Knocked],
    ri: usize,
) -> Option<&nekomoji::neko::Knocked> {
    knocked.iter().rev().find(|k| k.ruby == Some(ri))
}

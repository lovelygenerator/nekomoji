//! OpenType の表の読み取り。ttf-parser で解析したフォントから、描画に使う値だけを取り出す。

use std::collections::HashMap;

use ttf_parser::Face;

use super::face::Adjust;

/// フォントを ttf-parser で解析する。フォントの解析は必ずここを通す。
///
/// ttf-parser は、数 × 大きさ が 4 GB を超える配列を読もうとすると、デバッグビルドでは
/// `debug_assert` でパニックする(リリースビルドでは読めないものとして扱う)。壊れたフォントでは
/// ttc の書体の数がそうなりうるので、先に確かめる。cmap の中の数は [`cmap_subtables`] が確かめる。
pub(super) fn parse(data: &[u8], index: u32) -> Result<Face<'_>, String> {
    if data.get(..4) == Some(b"ttcf") {
        let fonts = be32(data, 8).unwrap_or(0) as u64;
        if 12 + fonts * 4 > data.len() as u64 {
            return Err("ttc の書体の数がファイルの長さを超えている".to_string());
        }
    }
    Face::parse(data, index).map_err(|e| e.to_string())
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    let x = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([x[0], x[1]]))
}

fn be24(b: &[u8], at: usize) -> Option<u32> {
    let x = b.get(at..at.checked_add(3)?)?;
    Some(u32::from_be_bytes([0, x[0], x[1], x[2]]))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    let x = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}

/// cmap の中の表 1 つ。
struct CmapSubtable<'a> {
    platform: u16,
    encoding: u16,
    /// ttf-parser の `cmap.subtables` での番号
    index: u16,
    /// cmap の頭からの場所。同じ表を複数のレコードが指すことがある
    offset: u32,
    data: &'a [u8],
}

/// 文字 → 字形番号の表を作るときに、cmap 全体で列挙する文字の数の上限。
///
/// Unicode の符号位置は 0x110000 個で、正しい表は同じ文字を 2 度持たない。BMP の表(format 4)と
/// 全体の表(format 12)の両方を持つフォントでも、その 2 つ分を超えない。
const CMAP_CODEPOINT_BUDGET: u64 = 0x11_0000 * 4;

/// 機能(`vert`・`palt` など)から読むルックアップの番号の数の上限。番号は 16 ビットなので、
/// 重複を除けばこれを超えない。壊れた表が同じ番号の並びを何度も指しても、ここで打ち切る。
const LOOKUP_INDEX_LIMIT: usize = 1 << 16;
/// 1 つの機能のために見るルックアップの中の表の数の上限(種類を問わず)。
const SUBTABLE_VISIT_LIMIT: usize = 1024;
/// そのうち、中身を読む単純置換・単一調整の表の数の上限。正しいフォントでは 1〜数個。
const SUBTABLE_READ_LIMIT: usize = 64;

/// cmap の表を直接読んで、中の表を返す。
///
/// 中の数(グループ・レコードの数)が表の長さに収まらない表は返さない。ttf-parser に読ませると
/// デバッグビルドでパニックするので([`parse`])、ttf-parser の表を引くのは、ここが返した番号だけにする。
fn cmap_subtables<'a>(face: &Face<'a>) -> Vec<CmapSubtable<'a>> {
    let Some(cmap) = face.raw_face().table(ttf_parser::Tag::from_bytes(b"cmap")) else {
        return Vec::new();
    };
    let tables = be16(cmap, 2).unwrap_or(0);
    let mut out = Vec::new();
    for t in 0..tables {
        let rec = 4 + usize::from(t) * 8;
        let (Some(platform), Some(encoding), Some(offset)) =
            (be16(cmap, rec), be16(cmap, rec + 2), be32(cmap, rec + 4))
        else {
            break;
        };
        let Some(sub) = usize::try_from(offset).ok().and_then(|o| cmap.get(o..)) else {
            continue;
        };
        // (数の位置, 頭の長さ, 1つの大きさ)。32 ビットの数を持つ形式だけ確かめる
        let counted = match be16(sub, 0) {
            Some(10) => Some((16, 20, 2)),
            Some(12 | 13) => Some((12, 16, 12)),
            Some(14) => Some((6, 10, 11)),
            _ => None,
        };
        if let Some((at, head, size)) = counted {
            let Some(count) = be32(sub, at) else {
                continue;
            };
            if head + u64::from(count) * size > sub.len() as u64 {
                continue;
            }
        }
        out.push(CmapSubtable {
            platform,
            encoding,
            index: t,
            offset,
            data: sub,
        });
    }
    out
}

/// cmap の中の表が列挙する文字の数(ttf-parser の `codepoints` が呼び返す回数)。
///
/// 範囲で持つ形式(4・12・13)は、範囲の長さの合計。正しい表の範囲は重ならないが、壊れた表では
/// 終わりの番号が大きくなったり、同じ範囲が何度も並んだりして、合計が表の長さと関係なく増える
/// (Noto Sans CJK で終わりの番号が 1 バイト壊れると、開くのに 2 秒あまり。細工した 127 KB の
/// フォントで 2 分近く)。数の位置は [`cmap_subtables`] が長さに収まることを確かめている。
fn cmap_codepoints(sub: &[u8]) -> u64 {
    let span = |start: u32, end: u32| {
        if end >= start {
            u64::from(end - start) + 1
        } else {
            0
        }
    };
    match be16(sub, 0) {
        Some(0) => 256,
        Some(2) => 1 << 16,
        Some(4) => {
            let seg_x2 = usize::from(be16(sub, 6).unwrap_or(0));
            (0..seg_x2 / 2)
                .map_while(|i| {
                    let end = be16(sub, 14 + i * 2)?;
                    let start = be16(sub, 16 + seg_x2 + i * 2)?;
                    Some(span(u32::from(start), u32::from(end)))
                })
                .sum()
        }
        Some(6) => u64::from(be16(sub, 8).unwrap_or(0)),
        Some(10) => u64::from(be32(sub, 16).unwrap_or(0)),
        Some(12 | 13) => {
            let groups = be32(sub, 12).unwrap_or(0) as usize;
            (0..groups)
                .map_while(|i| {
                    let start = be32(sub, 16 + i * 12)?;
                    let end = be32(sub, 20 + i * 12)?;
                    Some(span(start, end))
                })
                .fold(0u64, u64::saturating_add)
        }
        _ => 0,
    }
}

/// 機能 `tags` に結び付いたルックアップの番号(重複なし・小さい順)。
fn feature_lookups(
    features: ttf_parser::opentype_layout::FeatureList<'_>,
    tags: &[ttf_parser::Tag],
) -> Vec<u16> {
    let mut lookups: Vec<u16> = features
        .into_iter()
        .filter(|f| tags.contains(&f.tag))
        .flat_map(|f| f.lookup_indices)
        .take(LOOKUP_INDEX_LIMIT)
        .collect();
    lookups.sort_unstable();
    lookups.dedup();
    lookups
}

/// ルックアップの中の表を見る数を数える。壊れた表が同じ表を何度も指しても、決めた数で打ち切る。
struct SubtableBudget {
    visits: usize,
    reads: usize,
}

impl SubtableBudget {
    fn new() -> Self {
        Self {
            visits: SUBTABLE_VISIT_LIMIT,
            reads: SUBTABLE_READ_LIMIT,
        }
    }

    /// 表を 1 つ見る。もう見られないなら `false`。
    fn visit(&mut self) -> bool {
        let ok = self.visits > 0 && self.reads > 0;
        self.visits = self.visits.saturating_sub(1);
        ok
    }

    /// 表を 1 つ、中身まで読む。
    fn read(&mut self) {
        self.reads = self.reads.saturating_sub(1);
    }
}

/// OS/2 の strikeout と post の underline を全角比で読む。
pub(super) type LineMetric = Option<(f32, f32)>;
pub(super) fn read_line_metrics(face: &Face<'_>) -> (LineMetric, LineMetric) {
    let em = face.units_per_em() as f32;
    let conv = |m: ttf_parser::LineMetrics| (m.position as f32 / em, m.thickness as f32 / em);
    (
        face.strikeout_metrics().map(conv),
        face.underline_metrics().map(conv),
    )
}

/// cmap の Unicode の表から、文字 → 字形番号の表を作る。同じ文字が複数の表にあれば先の表。
pub(super) fn read_cmap(face: &Face<'_>) -> HashMap<char, u16> {
    let mut map = HashMap::new();
    let Some(cmap) = face.tables().cmap else {
        return map;
    };
    let mut budget = CMAP_CODEPOINT_BUDGET;
    let mut seen = Vec::new();
    for raw in cmap_subtables(face) {
        // 異体字の表(format 14)は文字 → 字形番号を持たない(`read_variants` が読む)
        if be16(raw.data, 0) == Some(14) {
            continue;
        }
        let Some(sub) = cmap.subtables.get(raw.index) else {
            continue;
        };
        // 同じ表を指すレコード(Unicode と Windows の両方から、など)は 1 度だけ読む
        if !sub.is_unicode() || seen.contains(&raw.offset) {
            continue;
        }
        seen.push(raw.offset);
        // 列挙する文字が多すぎる表は読まない(壊れた表。`cmap_codepoints`)
        let cost = cmap_codepoints(raw.data);
        if cost > budget {
            continue;
        }
        budget -= cost;
        sub.codepoints(|cp| {
            let Some(ch) = char::from_u32(cp) else {
                return;
            };
            if let Some(id) = sub.glyph_index(cp).filter(|id| id.0 != 0) {
                map.entry(ch).or_insert(id.0);
            }
        });
    }
    map.shrink_to_fit();
    map
}

/// 字形ごとの横書きの送り幅(フォントの単位)。
pub(super) fn read_advances(face: &Face<'_>) -> Vec<u16> {
    (0..face.number_of_glyphs())
        .map(|id| face.glyph_hor_advance(ttf_parser::GlyphId(id)).unwrap_or(0))
        .collect()
}

/// OS/2 の typo ascender を全角比で読む。無いか 0 以下なら `None`。
pub(super) fn read_typo_ascender(face: &Face<'_>) -> Option<f32> {
    let a = face.typographic_ascender()?;
    (a > 0).then(|| a as f32 / face.units_per_em() as f32)
}

/// cmap の format 14(異体字の表)のうち、既定と違う字形(non-default UVS)を読む。読めなければ空。
///
/// ttf-parser は format 14 の中身を列挙できないので、cmap の表を直接読む。
///
/// 壊れたフォントでは、レコードの数・対応の数がでたらめになる。表の長さに収まらない数は
/// 読まず、読む対応の合計も表の長さから決まる上限までにする(正しい表は、対応 1 つが 5 バイトなので
/// 表の長さ ÷ 5 を超えない)。上限が無いと、レコードの数が 1 バイト壊れただけで、開くのに
/// 十数秒・メモリが 1 GB かかった。
pub(super) fn read_variants(face: &Face<'_>) -> HashMap<(char, char), u16> {
    let mut map = HashMap::new();
    let mut seen = Vec::new();
    for raw in cmap_subtables(face) {
        let sub = raw.data;
        if raw.platform != 0 || raw.encoding != 5 || be16(sub, 0) != Some(14) {
            continue;
        }
        // 同じ表を指すレコードは 1 度だけ読む(正しいフォントでは異体字の表は 1 つ)
        if seen.contains(&raw.offset) || seen.len() >= 4 {
            continue;
        }
        seen.push(raw.offset);
        // 表の長さ(頭に書いてある長さと、残りのバイト列の短いほう)
        let len = be32(sub, 2).map_or(sub.len(), |l| (l as usize).min(sub.len()));
        let sub = &sub[..len];
        let mut budget = len / 5;
        // レコードの数は `cmap_subtables` が長さに収まることを確かめている
        let records = be32(sub, 6).unwrap_or(0) as usize;
        for r in 0..records {
            let at = 10 + r * 11;
            let (Some(vs), Some(non_default)) = (be24(sub, at), be32(sub, at + 7)) else {
                break;
            };
            let Some(vs) = char::from_u32(vs) else {
                continue;
            };
            if non_default == 0 {
                continue;
            }
            let Ok(base) = usize::try_from(non_default) else {
                continue;
            };
            let count = be32(sub, base).unwrap_or(0) as usize;
            // 対応の並びが表に収まらないレコードは読まない
            let fits = count
                .checked_mul(5)
                .and_then(|n| n.checked_add(4))
                .and_then(|n| n.checked_add(base))
                .is_some_and(|end| end <= len);
            if !fits {
                continue;
            }
            if count > budget {
                return map;
            }
            budget -= count;
            for m in 0..count {
                let at = base + 4 + m * 5;
                let (Some(cp), Some(gid)) = (be24(sub, at), be16(sub, at + 3)) else {
                    break;
                };
                if let Some(c) = char::from_u32(cp) {
                    map.insert((c, vs), gid);
                }
            }
        }
    }
    map
}

/// プロポーショナル詰めをする仮名: ひらがな・カタカナ(小書き・長音・踊り字を含む)と `々` `〆`。
pub(super) fn is_kana(c: char) -> bool {
    matches!(c as u32,
        0x3041..=0x3096 | 0x309D..=0x309F | 0x30A1..=0x30FA | 0x30FC..=0x30FF
        | 0x31F0..=0x31FF | 0x3005 | 0x3006)
}

/// 仮名の字形の、GPOS の `palt`(横書き)と `vpal`(縦書き)の単一調整を読む。読めなければ空。
///
/// 調べるのは仮名の字形(`read_cmap` の表で引いたものと、その縦書き用の字形)だけ。`vpal` の位置は
/// 上向きが正なので、下向きの正に直す。
pub(super) fn read_proportional(
    face: &Face<'_>,
    cmap: &HashMap<char, u16>,
    vert: &HashMap<u16, u16>,
) -> (HashMap<u16, Adjust>, HashMap<u16, Adjust>) {
    use ttf_parser::gpos::{PositioningSubtable, SingleAdjustment};
    use ttf_parser::{GlyphId, Tag};

    let (mut palt, mut vpal) = (HashMap::new(), HashMap::new());
    let Some(gpos) = face.tables().gpos else {
        return (palt, vpal);
    };
    let em = face.units_per_em() as f32;
    let mut glyphs: Vec<u16> = (0x3005..=0x31FF)
        .filter_map(char::from_u32)
        .filter(|&c| is_kana(c))
        .filter_map(|c| cmap.get(&c).copied())
        .collect();
    let verticals: Vec<u16> = glyphs.iter().filter_map(|g| vert.get(g).copied()).collect();
    glyphs.extend(verticals);
    glyphs.sort_unstable();
    glyphs.dedup();
    for (tag, map, vertical) in [
        (Tag::from_bytes(b"palt"), &mut palt, false),
        (Tag::from_bytes(b"vpal"), &mut vpal, true),
    ] {
        let mut budget = SubtableBudget::new();
        for li in feature_lookups(gpos.features, &[tag]) {
            let Some(lookup) = gpos.lookups.get(li) else {
                continue;
            };
            for sub in lookup.subtables.into_iter::<PositioningSubtable>() {
                if !budget.visit() {
                    break;
                }
                let PositioningSubtable::Single(single) = sub else {
                    continue;
                };
                budget.read();
                for &g in &glyphs {
                    if map.contains_key(&g) {
                        continue;
                    }
                    let v = match &single {
                        SingleAdjustment::Format1 { coverage, value } => {
                            coverage.get(GlyphId(g)).map(|_| *value)
                        }
                        SingleAdjustment::Format2 { coverage, values } => {
                            coverage.get(GlyphId(g)).and_then(|i| values.get(i))
                        }
                    };
                    let Some(v) = v else {
                        continue;
                    };
                    let a = if vertical {
                        Adjust {
                            place: -(v.y_placement as f32) / em,
                            advance: v.y_advance as f32 / em,
                        }
                    } else {
                        Adjust {
                            place: v.x_placement as f32 / em,
                            advance: v.x_advance as f32 / em,
                        }
                    };
                    if a != Adjust::default() {
                        map.insert(g, a);
                    }
                }
            }
        }
    }
    (palt, vpal)
}

/// GSUB の `vert`・`vrt2` の単純置換を読む。読めなければ空。
pub(super) fn read_vert(face: &Face<'_>) -> HashMap<u16, u16> {
    use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
    use ttf_parser::{GlyphId, Tag};

    let mut map = HashMap::new();
    let Some(gsub) = face.tables().gsub else {
        return map;
    };
    let tags = [Tag::from_bytes(b"vert"), Tag::from_bytes(b"vrt2")];
    let glyphs = face.number_of_glyphs();
    // 表 1 つごとに全部の字形を調べるので、読む表の数を決めておく
    let mut budget = SubtableBudget::new();
    for li in feature_lookups(gsub.features, &tags) {
        let Some(lookup) = gsub.lookups.get(li) else {
            continue;
        };
        for sub in lookup.subtables.into_iter::<SubstitutionSubtable>() {
            if !budget.visit() {
                break;
            }
            let SubstitutionSubtable::Single(single) = sub else {
                continue;
            };
            budget.read();
            for g in 1..glyphs {
                if map.contains_key(&g) {
                    continue;
                }
                let to = match &single {
                    SingleSubstitution::Format1 { coverage, delta } => coverage
                        .get(GlyphId(g))
                        .map(|_| (g as i32 + *delta as i32) as u16),
                    SingleSubstitution::Format2 {
                        coverage,
                        substitutes,
                    } => coverage
                        .get(GlyphId(g))
                        .and_then(|i| substitutes.get(i))
                        .map(|id| id.0),
                };
                if let Some(to) = to.filter(|&t| t != g) {
                    map.insert(g, to);
                }
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 詰めるのは仮名だけ() {
        for c in ['あ', 'ん', 'ゝ', 'ア', 'ヶ', 'ー', 'ヽ', 'ㇰ', '々', '〆'] {
            assert!(is_kana(c), "{c}");
        }
        for c in ['、', '。', '「', '』', '・', '漢', 'A', 'ｱ', '〜'] {
            assert!(!is_kana(c), "{c}");
        }
    }
}

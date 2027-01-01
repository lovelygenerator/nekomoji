//! 壊れたフォントのテスト: フォントのバイト列を決まった乱数で壊し、`FontSet` に渡してもパニック
//! しないこと(読めないフォントは `Err`、読めたフォントは字形・送り幅・ラスタライズが返ること)を
//! 確かめる。
//!
//! 表が字形の数を超える字形番号を指すフォント(壊れた `vert`・異体字の表・cmap)は、そのまま
//! ラスタライザに渡すと範囲の外でパニックする。ゲームが利用者の選んだフォントを開く使い方では、
//! 描画の途中で落ちることになるので、読み込みで捨てる。
//!
//! リポジトリにあるサブセットのフォントは、cmap が format 4 だけの ttf。それだけでは、数を
//! 32 ビットで持つ表(cmap の format 12・14、ttc の頭)を読む所を通らないので、それらを足した
//! フォントをテストの中で作って、同じように壊す(`with_wide_cmap`・`as_collection`)。CFF の
//! 字形と大きな表は、OS の和文フォントがある環境で確かめる(無ければ飛ばしたことを出力する)。
//!
//! 回数は `NEKOMOJI_BROKEN_FONT_CASES` で増やせる(既定 400)。

mod common;

use common::{system_font, GOTHIC};
use nekomoji::FontMetrics;
use nekomoji_render::{font::Ch, FaceStyle, FontSet};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn subset() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/web-demo/font.ttf"
    );
    std::fs::read(path).expect("web-demo のフォント")
}

fn be32(data: &[u8], at: usize) -> usize {
    u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize
}

/// 表の一覧の場所(ttc なら 1 つめの書体の一覧)。
fn directory(data: &[u8]) -> usize {
    if data.starts_with(b"ttcf") {
        be32(data, 12)
    } else {
        0
    }
}

/// 表の (場所, 長さ)。
fn table(data: &[u8], tag: &[u8; 4]) -> (usize, usize) {
    let dir = directory(data);
    let tables = u16::from_be_bytes([data[dir + 4], data[dir + 5]]) as usize;
    (0..tables)
        .map(|t| dir + 12 + 16 * t)
        .find(|&r| &data[r..r + 4] == tag)
        .map(|r| (be32(data, r + 8), be32(data, r + 12)))
        .expect("表がある")
}

/// cmap の中の、形式が `format` の表の場所(ファイルの頭から)。
fn cmap_subtable(data: &[u8], format: u16) -> usize {
    let (cmap, _) = table(data, b"cmap");
    let tables = u16::from_be_bytes([data[cmap + 2], data[cmap + 3]]) as usize;
    (0..tables)
        .map(|t| cmap + be32(data, cmap + 4 + 8 * t + 4))
        .find(|&at| u16::from_be_bytes([data[at], data[at + 1]]) == format)
        .expect("その形式の表がある")
}

/// 異体字の表(cmap の format 14)を作る。レコードごとに (異体字セレクタ, 対応の表の場所) を
/// 受け取り、対応の表(文字 → 字形番号)は `mappings` の 1 つを共有する。
fn format14(selectors: &[u32], mappings: &[(u32, u16)]) -> Vec<u8> {
    let base = 10 + 11 * selectors.len();
    let mut out = vec![0, 14];
    out.extend(((base + 4 + 5 * mappings.len()) as u32).to_be_bytes());
    out.extend((selectors.len() as u32).to_be_bytes());
    for vs in selectors {
        out.extend(&vs.to_be_bytes()[1..]);
        out.extend(0u32.to_be_bytes());
        out.extend((base as u32).to_be_bytes());
    }
    out.extend((mappings.len() as u32).to_be_bytes());
    for (cp, id) in mappings {
        out.extend(&cp.to_be_bytes()[1..]);
        out.extend(id.to_be_bytes());
    }
    out
}

/// フォントの cmap を、format 12 の表と異体字の表 `uvs` を足したものに置き換える。
/// 足した表は cmap の頭のほうに置く(`broken` が表の頭のほうを壊すので)。
fn with_cmap(good: &[u8], uvs: &[u8]) -> Vec<u8> {
    let (at, len) = table(good, b"cmap");
    let old = &good[at..at + len];
    let old_tables = u16::from_be_bytes([old[2], old[3]]) as usize;
    // format 12: 「あ」〜「う」と猫の絵文字を、小さい字形番号に結び付ける
    let groups: [(u32, u32, u32); 2] = [(0x3042, 0x3044, 1), (0x1F408, 0x1F408, 4)];
    let mut f12 = vec![0, 12, 0, 0];
    f12.extend((16 + 12 * groups.len() as u32).to_be_bytes());
    f12.extend(0u32.to_be_bytes());
    f12.extend((groups.len() as u32).to_be_bytes());
    for (start, end, id) in groups {
        f12.extend(start.to_be_bytes());
        f12.extend(end.to_be_bytes());
        f12.extend(id.to_be_bytes());
    }
    let head = 4 + 8 * (old_tables + 2);
    let mut cmap = vec![0, 0];
    cmap.extend(((old_tables + 2) as u16).to_be_bytes());
    // 元の表は、足した表の後ろへ写す
    let moved = head + f12.len() + uvs.len();
    for t in 0..old_tables {
        let rec = 4 + 8 * t;
        cmap.extend(&old[rec..rec + 4]);
        cmap.extend(((be32(old, rec + 4) + moved) as u32).to_be_bytes());
    }
    cmap.extend([0, 3, 0, 10]);
    cmap.extend((head as u32).to_be_bytes());
    cmap.extend([0, 0, 0, 5]);
    cmap.extend(((head + f12.len()) as u32).to_be_bytes());
    cmap.extend(&f12);
    cmap.extend(uvs);
    cmap.extend(old);
    replace_table(good, b"cmap", &cmap)
}

/// 表 `tag` を `table` に置き換えたフォント(ttc なら 1 つめの書体)。新しい表はファイルの後ろに
/// 足し、表の一覧をそこへ向ける。
fn replace_table(good: &[u8], tag: &[u8; 4], table: &[u8]) -> Vec<u8> {
    let mut data = good.to_vec();
    data.resize(data.len().next_multiple_of(4), 0);
    let new_at = data.len();
    let dir = directory(&data);
    let tables = u16::from_be_bytes([data[dir + 4], data[dir + 5]]) as usize;
    let rec = (0..tables)
        .map(|t| dir + 12 + 16 * t)
        .find(|&r| &data[r..r + 4] == tag)
        .expect("表がある");
    data[rec + 8..rec + 12].copy_from_slice(&(new_at as u32).to_be_bytes());
    data[rec + 12..rec + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
    data.extend(table);
    data
}

/// 中の表を `subtables` だけにした cmap。`records` は (プラットフォーム, エンコーディング,
/// `subtables` の番号)。
fn cmap_of(records: &[(u16, u16, usize)], subtables: &[Vec<u8>]) -> Vec<u8> {
    let mut at = 4 + 8 * records.len();
    let offsets: Vec<usize> = subtables
        .iter()
        .map(|s| {
            at += s.len();
            at - s.len()
        })
        .collect();
    let mut cmap = vec![0, 0];
    cmap.extend((records.len() as u16).to_be_bytes());
    for &(platform, encoding, k) in records {
        cmap.extend(platform.to_be_bytes());
        cmap.extend(encoding.to_be_bytes());
        cmap.extend((offsets[k] as u32).to_be_bytes());
    }
    for s in subtables {
        cmap.extend(s);
    }
    cmap
}

/// cmap の format 12・13 の表。`groups` は (始め, 終わり, 字形番号)。
fn format12(format: u16, groups: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut out = format.to_be_bytes().to_vec();
    out.extend([0, 0]);
    out.extend((16 + 12 * groups.len() as u32).to_be_bytes());
    out.extend(0u32.to_be_bytes());
    out.extend((groups.len() as u32).to_be_bytes());
    for (start, end, id) in groups {
        out.extend(start.to_be_bytes());
        out.extend(end.to_be_bytes());
        out.extend(id.to_be_bytes());
    }
    out
}

/// cmap の format 4 の表。`segments` は (始め, 終わり)。字形番号は 文字 + 1。
fn format4(segments: &[(u16, u16)]) -> Vec<u8> {
    let n = segments.len();
    let mut body = ((n * 2) as u16).to_be_bytes().to_vec();
    body.extend([0; 6]);
    body.extend(segments.iter().flat_map(|s| s.1.to_be_bytes()));
    body.extend([0, 0]);
    body.extend(segments.iter().flat_map(|s| s.0.to_be_bytes()));
    body.extend(segments.iter().flat_map(|_| 1i16.to_be_bytes()));
    body.extend(segments.iter().flat_map(|_| 0u16.to_be_bytes()));
    let mut out = vec![0, 4];
    out.extend(((6 + body.len()) as u16).to_be_bytes());
    out.extend([0, 0]);
    out.extend(body);
    out
}

/// GSUB・GPOS の表。機能 `tag` を `features` 個(どれも同じ `indices` 個のルックアップの番号の
/// 並びを指す)、ルックアップを `lookups` 個(どれも同じルックアップを指し、その中の表は
/// `subtables` 個で、どれも同じ `single` を指す)持つ。
fn layout_table(
    tag: &[u8; 4],
    features: usize,
    indices: usize,
    lookups: usize,
    subtables: usize,
    single: &[u8],
) -> Vec<u8> {
    let be = |v: usize| (v as u16).to_be_bytes();
    let script_list = be(0).to_vec();
    let mut lookup_list = be(lookups).to_vec();
    lookup_list.extend((0..lookups).flat_map(|_| be(2 + 2 * lookups)));
    lookup_list.extend([0, 1, 0, 0]);
    lookup_list.extend(be(subtables));
    lookup_list.extend((0..subtables).flat_map(|_| be(6 + 2 * subtables)));
    lookup_list.extend(single);
    let mut feature_list = be(features).to_vec();
    for _ in 0..features {
        feature_list.extend(tag);
        feature_list.extend(be(2 + 6 * features));
    }
    feature_list.extend(be(0));
    feature_list.extend(be(indices));
    feature_list.extend((0..indices).flat_map(|k| be(k % lookups.max(1))));
    let scripts_at = 10;
    let lookups_at = scripts_at + script_list.len();
    let features_at = lookups_at + lookup_list.len();
    let mut out = vec![0, 1, 0, 0];
    out.extend(be(scripts_at));
    out.extend(be(features_at));
    out.extend(be(lookups_at));
    out.extend(script_list);
    out.extend(lookup_list);
    out.extend(feature_list);
    out
}

/// 字形 1〜65534 を覆う、何も変えない単純置換(GSUB)・単一調整(GPOS)の表。置き換えた先が
/// 同じ字形・調整が 0 なので結果には入らず、表ごとに全部の字形を調べ直すことになる。
const SINGLE_NOOP: &[u8] = &[0, 1, 0, 6, 0, 0, 0, 2, 0, 1, 0, 1, 0xff, 0xfe, 0, 0];

/// `open` が `secs` 秒かからずに終わることを確かめる。
fn opens_within(what: &str, secs: u64, data: &[u8]) {
    let start = std::time::Instant::now();
    if let Ok(font) = FontSet::from_bytes(data, 0, 24.0) {
        let font = font.with_proportional();
        let _ = font.glyph('あ');
        let _ = font.vertical_glyph(Ch::from('「'));
    }
    assert!(
        start.elapsed().as_secs() < secs,
        "{what}: 開くのに {:?} かかった",
        start.elapsed()
    );
}

/// format 12 と、小さな異体字の表(`あ` + U+FE00 → 字形 2 など)を足したフォント。
fn with_wide_cmap(good: &[u8]) -> Vec<u8> {
    with_cmap(
        good,
        &format14(&[0xFE00, 0xE0100], &[(0x3042, 2), (0x3044, 3)]),
    )
}

/// ttf を、書体が 1 つの ttc に包む。
fn as_collection(ttf: &[u8]) -> Vec<u8> {
    const HEAD: usize = 16;
    let mut data = b"ttcf".to_vec();
    data.extend([0, 1, 0, 0]);
    data.extend(1u32.to_be_bytes());
    data.extend((HEAD as u32).to_be_bytes());
    data.extend(ttf);
    let tables = u16::from_be_bytes([ttf[4], ttf[5]]) as usize;
    for t in 0..tables {
        let at = HEAD + 12 + 16 * t + 8;
        let moved = (be32(&data, at) + HEAD) as u32;
        data[at..at + 4].copy_from_slice(&moved.to_be_bytes());
    }
    data
}

/// フォントを壊す: 途中で切る・どこかの数バイトを変える・表を1つ選んで頭のほうを変える。
fn broken(good: &[u8], seed: u64) -> Vec<u8> {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut data = good.to_vec();
    match rng.below(10) {
        0 => data.truncate(rng.below(good.len())),
        1 => {
            for _ in 0..1 + rng.below(8) {
                let i = rng.below(data.len());
                data[i] = rng.below(256) as u8;
            }
        }
        2 => {
            let (i, len) = (rng.below(data.len()), rng.below(64));
            let end = (i + len).min(data.len());
            data[i..end].fill(0xff);
        }
        _ => {
            // 表の一覧から表を1つ選び、その頭のほう(数・位置・形式の入っている所)を変える
            let dir = directory(&data);
            let tables = u16::from_be_bytes([data[dir + 4], data[dir + 5]]) as usize;
            let record = dir + 12 + 16 * rng.below(tables);
            let (offset, len) = (be32(&data, record + 8), be32(&data, record + 12));
            for _ in 0..1 + rng.below(6) {
                let i = offset + rng.below(len.clamp(1, 600));
                if i < data.len() {
                    data[i] = [0, 0xff, 1, 0x7f, 0x80, rng.below(256) as u8][rng.below(6)];
                }
            }
        }
    }
    data
}

/// 壊したフォントを本命・名前つきの書体・太字の書体のどれかとして開き、字形を引いて描く。
fn exercise(good: &[u8], data: &[u8], seed: u64) {
    let font = match seed % 3 {
        0 => FontSet::from_bytes(data, 0, 24.0),
        1 => FontSet::from_bytes(good, 0, 24.0).and_then(|f| f.with_face("hand", data, 0)),
        _ => FontSet::from_bytes(good, 0, 24.0)
            .and_then(|f| f.with_variant(None, FaceStyle::Bold, data, 0)),
    };
    // 読めないフォントは Err でよい(パニックしなければよい)
    let Ok(font) = font else { return };
    let font = font.with_proportional();
    for c in "あ「。Aー漢ぁ、…".chars() {
        for ch in [
            Ch::from(c),
            Ch::from(c).styled(true, false),
            Ch::from(c).in_face(1),
            Ch::new(c, "\u{FE00}"),
        ] {
            let _ = font.glyph(ch);
            let _ = font.rasterize(ch, 24.0);
            let _ = font.rasterize_vertical(ch, 24.0);
            let _ = font.vertical_glyph(ch);
        }
        assert!(font.advance(c, 1.0).is_finite(), "送り幅は有限");
        assert!(font.vertical_advance(c, 1.0).is_finite(), "縦の送りは有限");
    }
}

fn cases() -> u64 {
    std::env::var("NEKOMOJI_BROKEN_FONT_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(400)
}

/// `good` を壊して開く。`known` は見つかった不具合のシード。
fn run(good: &[u8], known: &[u64]) {
    for seed in (1..=cases()).chain(known.iter().copied()) {
        let data = broken(good, seed);
        let result = std::panic::catch_unwind(|| exercise(good, &data, seed));
        if let Err(e) = result {
            eprintln!("失敗したシード: {seed}");
            std::panic::resume_unwind(e);
        }
    }
}

#[test]
fn 壊れたフォントを開いて描いてもパニックしない() {
    // 9015 など: 見つかった不具合のシード(字形の数を超える字形番号でパニックした)
    run(&subset(), &[9015, 11298, 11744, 15647, 16368, 17029]);
}

#[test]
fn 足した表が読める() {
    // 作ったフォントが正しく読めること(壊す前の形が正しくないと、壊すテストが何も試さない)
    let plain = FontSet::from_bytes(&subset(), 0, 24.0).unwrap();
    for data in [
        with_wide_cmap(&subset()),
        as_collection(&with_wide_cmap(&subset())),
    ] {
        let font = FontSet::from_bytes(&data, 0, 24.0).unwrap();
        let id = |ch: Ch| font.glyph(ch).map(|g| g.id);
        assert_eq!(id(Ch::from('あ')), plain.glyph('あ').map(|g| g.id));
        assert_eq!(id(Ch::new('あ', "\u{FE00}")), Some(2), "異体字の表");
        assert_eq!(id(Ch::new('あ', "\u{E0100}")), Some(2), "異体字の表");
        assert_eq!(id(Ch::new('い', "\u{FE00}")), Some(3), "異体字の表");
        assert_eq!(id(Ch::from('🐈')), Some(4), "format 12 の表");
    }
}

#[test]
fn 数を_32_ビットで持つ表を壊してもパニックしない() {
    // cmap の format 12・14 と ttc の頭。数 × 大きさ が 4 GB を超えると、ttf-parser は
    // デバッグビルドでパニックする(`debug_assert`)ので、ttf-parser に渡す前に数を確かめる
    let wide = with_wide_cmap(&subset());
    run(&wide, &[]);
    let ttc = as_collection(&wide);
    run(&ttc, &[]);
    // 数だけを大きくする
    let good = subset();
    for count in [0x00ff_ffffu32, 0x1fff_ffff, 0x4000_0000, 0xffff_ffff] {
        let at = [
            cmap_subtable(&wide, 12) + 12,
            cmap_subtable(&wide, 14) + 6,
            cmap_subtable(&ttc, 12) + 12,
            cmap_subtable(&ttc, 14) + 6,
        ];
        for (k, at) in at.into_iter().enumerate() {
            let mut data = if k < 2 { wide.clone() } else { ttc.clone() };
            data[at..at + 4].copy_from_slice(&count.to_be_bytes());
            exercise(&good, &data, 0);
        }
        // ttc の書体の数
        let mut data = ttc.clone();
        data[8..12].copy_from_slice(&count.to_be_bytes());
        for seed in 0..3 {
            exercise(&good, &data, seed);
        }
    }
}

#[test]
fn 異体字の表のレコードが同じ対応を何度も指しても開くのに時間がかからない() {
    // レコード 2 万 × 対応 2 万(4 億)。数は表の長さに収まるので、合計に上限が無いと全部読む
    // (デバッグビルドで数分、メモリも数 GB)。正しい表は、対応の合計が 表の長さ ÷ 5 を超えない
    let selectors: Vec<u32> = (0..20_000).map(|k| 0xE0100 + k % 240).collect();
    let mappings: Vec<(u32, u16)> = (0..20_000).map(|k| (0x4E00 + k, 1)).collect();
    let data = with_cmap(&subset(), &format14(&selectors, &mappings));
    let start = std::time::Instant::now();
    let font = FontSet::from_bytes(&data, 0, 24.0).unwrap();
    assert!(font.glyph('あ').is_some());
    assert!(
        start.elapsed().as_secs() < 20,
        "開くのに {:?} かかった",
        start.elapsed()
    );
}

#[test]
fn 和文フォントの異体字の表と_ttc_の頭を壊してもパニックせず時間もかからない() {
    // 大きな表での確かめ。異体字の表のレコードの数が 1 バイト壊れただけで、開くのに十数秒・
    // メモリが 1 GB かかった(リリースビルド。デバッグビルドでは ttf-parser がパニックした)
    let Some(good) = system_font(GOTHIC) else {
        return;
    };
    let small = subset();
    let records = cmap_subtable(&good, 14) + 6;
    let groups = cmap_subtable(&good, 12) + 12;
    let start = std::time::Instant::now();
    for at in [records, records + 1, records + 2, groups, groups + 1, 8, 9] {
        for byte in [0x7f, 0xff] {
            let mut data = good.clone();
            data[at] = byte;
            exercise(&small, &data, 0);
        }
    }
    assert!(
        start.elapsed().as_secs() < 120,
        "開くのに {:?} かかった",
        start.elapsed()
    );
}

#[test]
fn 範囲が重なる_cmap_は開くのに時間がかからない() {
    // 範囲で持つ形式(4・12・13)は、範囲の長さの合計だけ文字を列挙する。同じ範囲が何度も並ぶ表・
    // 同じ表を指すレコードが並ぶ cmap では、合計が表の長さと関係なく増える(リリースビルドで
    // 13〜38 秒。細工した 127 KB のフォントで 2 分近く)。列挙する文字の数に上限を付ける
    let good = subset();
    let all = (0, 0x10_ffff, 1);
    let cases = [
        (
            "format 4 の同じ範囲",
            cmap_of(&[(3, 1, 0)], &[format4(&[(0, 0xffff); 30_000])]),
        ),
        (
            "format 12 の同じ範囲",
            cmap_of(&[(3, 10, 0)], &[format12(12, &[all; 2000])]),
        ),
        (
            "format 13 の同じ範囲",
            cmap_of(&[(3, 10, 0)], &[format12(13, &[all; 2000])]),
        ),
        (
            "同じ表を指すレコード",
            cmap_of(&[(3, 10, 0); 3000], &[format12(12, &[all])]),
        ),
        (
            "全部の文字を持つ表がたくさん",
            cmap_of(
                &(0..3000).map(|k| (3, 10, k)).collect::<Vec<_>>(),
                &vec![format12(12, &[all]); 3000],
            ),
        ),
    ];
    for (what, cmap) in cases {
        opens_within(what, 20, &replace_table(&good, b"cmap", &cmap));
    }
    // 終わりの番号が壊れた範囲が 1 つあっても、ほかの表(元の format 4)から文字が引ける
    let wide = with_wide_cmap(&good);
    let mut data = wide.clone();
    let end = cmap_subtable(&wide, 12) + 16 + 4;
    data[end] = 0xff;
    let font = FontSet::from_bytes(&data, 0, 24.0).unwrap();
    assert!(font.glyph('あ').is_some());
}

#[test]
fn 同じルックアップの番号を何度も指す機能があってもメモリを使わない() {
    // 機能 1 万 × 番号 6 万(6 億)。番号を全部集めてから重複を除くと、メモリを 1 GB あまり使う
    let good = subset();
    for (tag, table) in [(b"GSUB", b"vert"), (b"GPOS", b"palt")] {
        let layout = layout_table(table, 10_000, 60_000, 1, 1, SINGLE_NOOP);
        opens_within("機能の並び", 20, &replace_table(&good, tag, &layout));
    }
}

#[test]
fn 和文フォントで同じ置換の表を何度も指すルックアップがあっても開くのに時間がかからない() {
    // 縦書きの字形(GSUB の vert)は、表 1 つごとに全部の字形を調べる。字形が 6 万あるフォントで
    // ルックアップ 3 万・中の表 3 万が同じ表を指すと、リリースビルドでも数秒〜数十秒かかる。
    // 読む表の数に上限を付ける(正しいフォントでは 1〜数個)
    let Some(good) = system_font(GOTHIC) else {
        return;
    };
    for (what, lookups, subtables) in [("ルックアップ", 30_000, 1), ("中の表", 1, 30_000)]
    {
        let gsub = layout_table(b"vert", 1, lookups, lookups, subtables, SINGLE_NOOP);
        opens_within(what, 60, &replace_table(&good, b"GSUB", &gsub));
        let gpos = layout_table(b"palt", 1, lookups, lookups, subtables, SINGLE_NOOP);
        opens_within(what, 60, &replace_table(&good, b"GPOS", &gpos));
    }
    // 直した後も、正しいフォントの縦書きの字形と仮名の詰めは読める
    let font = FontSet::from_bytes(&good, 0, 24.0)
        .unwrap()
        .with_proportional();
    let upright = font.glyph('「').map(|g| g.id);
    let vertical = font.vertical_glyph(Ch::from('「')).map(|g| g.id);
    assert!(vertical.is_some() && vertical != upright, "縦書きの字形");
    assert!(
        font.advance('っ', 1.0) < 0.99,
        "仮名の詰め: {}",
        font.advance('っ', 1.0)
    );
}

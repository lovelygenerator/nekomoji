//! OS のフォントを使うテストの共通部分。
//!
//! 大きな和文フォントはリポジトリに置いていないので、無い環境ではそれが要るテストを飛ばす。
//! 黙って飛ばすと「通った」と見分けがつかないので、飛ばしたことを必ず出力し、
//! `NEKOMOJI_REQUIRE_FONT=1` のときは飛ばさずに失敗させる(フォントのある環境で、全部のテストが
//! 実際に動いたことを確かめるのに使う)。

#![allow(dead_code)]

/// Noto Sans CJK(ゴシック)。`NEKOMOJI_FONT` で別のフォントにできる
pub const GOTHIC: (&str, &str) = (
    "NEKOMOJI_FONT",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
);
/// Noto Sans CJK の太字。`NEKOMOJI_BOLD_FONT` で別のフォントにできる
pub const GOTHIC_BOLD: (&str, &str) = (
    "NEKOMOJI_BOLD_FONT",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
);
/// Noto Serif CJK(明朝)。`NEKOMOJI_SERIF_FONT` で別のフォントにできる
pub const MINCHO: (&str, &str) = (
    "NEKOMOJI_SERIF_FONT",
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
);

/// OS のフォントを読む。環境変数(`font.0`)があればその場所、無ければ決まった場所(`font.1`)。
///
/// 無ければ飛ばしたことを出力して `None` を返す。`NEKOMOJI_REQUIRE_FONT` が `1` などのときは、
/// 飛ばさずに失敗させる。
pub fn system_font(font: (&str, &str)) -> Option<Vec<u8>> {
    let (var, default) = font;
    let path = std::env::var(var).unwrap_or_else(|_| default.into());
    let data = std::fs::read(&path).ok();
    if data.is_none() {
        let require =
            std::env::var("NEKOMOJI_REQUIRE_FONT").is_ok_and(|v| !v.is_empty() && v != "0");
        assert!(
            !require,
            "{path} が無い(NEKOMOJI_REQUIRE_FONT があるので飛ばさない。{var} で場所を渡せる)"
        );
        eprintln!("{path} が無いので、このテストは飛ばす({var} で場所を渡せる)");
    }
    data
}

//! ソースの決まりごとのテスト。仕組みを足したときに、使う所の一部だけ古いままになる取りこぼしを
//! 機械で見つける(「使っている所をすべて grep して確かめる」を、テストにしたもの)。

use std::path::Path;

/// `dir` の下の `.rs` を集める。
fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("ソースのディレクトリ") {
        let path = entry.expect("ディレクトリの項目").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn 描くときの字の大きさは配置から取る() {
    // 四角形の組み立てと重ね描きは、字の大きさを `Placement::base_px(font)` から取る
    // (`Placement::px` で描く大きさを変えられる)。`font.base_px` を直接使うと、その所だけ
    // フォントの大きさで描いてしまう。
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src.join("quads"), &mut files);
    files.push(src.join("overlay.rs"));
    assert!(files.len() > 5, "調べるソースが見つからない");
    let mut found = Vec::new();
    for path in files {
        // 配置そのもの(`base_px` の定義)は除く
        if path.ends_with("quads/placement.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("ソースを読む");
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("font.base_px") {
                found.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "`font.base_px` ではなく `place.base_px(font)` を使う:\n{}",
        found.join("\n")
    );
}

#[test]
fn フォントの解析は数を確かめる入口を通す() {
    // ttf-parser は、数 × 大きさ が 4 GB を超える配列を読むとデバッグビルドでパニックする。
    // 壊れたフォントでもそうならないように、解析は `font/tables.rs` の `parse`(ttc の書体の数を
    // 確かめる)を通し、cmap は `cmap_subtables`(中の数を確かめる)が返した表だけを引く。
    // `Face::parse` を直接呼ぶ・`glyph_index` で cmap を全部引くと、確かめを通らない。
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(files.len() > 10, "調べるソースが見つからない");
    let mut found = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).expect("ソースを読む");
        let entry = path.ends_with("font/tables.rs");
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            // `tables.rs` では、入口の 1 行と、確かめた表を引く `sub.glyph_index` だけ
            let parse = code.contains("Face::parse(") && !(entry && code.contains("map_err"));
            let lookup =
                code.contains("face.glyph_index(") || code.contains(".glyph_variation_index(");
            if parse || lookup {
                found.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "フォントの解析は `tables::parse`、cmap は `cmap_subtables` を通す:\n{}",
        found.join("\n")
    );
}

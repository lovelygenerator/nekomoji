//! 名前つきの書体(`[font 名前]`)。本命は web-demo のサブセット(リポジトリにある)、名前つきの
//! 書体は OS の明朝(Noto Serif CJK)。明朝が見つからない環境では、それが要るテストを飛ばす。

use nekomoji::{
    parse, parse_with, FontMetrics, FontRef, Layout, LayoutOptions, ParseOptions, Reveal,
    RevealOptions, Vars,
};
use nekomoji_render::{atlas::Atlas, build_quads, font::Ch, FontSet, Placement};

mod common;

/// demo.neko の文字だけを持つ Zen Maru Gothic のサブセット
fn subset() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/web-demo/font.ttf"
    );
    std::fs::read(path).expect("web-demo のフォント")
}

/// 明朝(無ければ None)
fn mincho() -> Option<Vec<u8>> {
    common::system_font(common::MINCHO)
}

/// サブセットに無く、明朝にはある文字
const NOT_IN_SUBSET: char = '鬱';

#[test]
fn 名前つきの書体は最初に使うまで開かない() {
    let Some(serif) = mincho() else { return };
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap();
    assert!(font.has_face("mincho"));
    assert_eq!(font.face_names().collect::<Vec<_>>(), ["mincho"]);
    assert!(!font.is_face_loaded("mincho"));
    // 本命の文字を引いても開かない
    font.advance('あ', 1.0);
    assert!(!font.is_face_loaded("mincho"));
    font.advance_in(FontRef::new(Some("mincho")), 'あ', 1.0);
    assert!(font.is_face_loaded("mincho"));
}

#[test]
fn 書体の番号は名前から引き_知らない名前は本命() {
    let Some(serif) = mincho() else { return };
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap()
        .with_face("hand", &subset(), 0)
        .unwrap();
    assert_eq!(font.face_key(None), 0);
    assert_eq!(font.face_key(Some("mincho")), 1);
    assert_eq!(font.face_key(Some("hand")), 2);
    assert_eq!(font.face_key(Some("maru")), 0);
}

#[test]
fn 同じ名前の書体と読めないデータはエラー() {
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("hand", &subset(), 0)
        .unwrap();
    assert!(font.with_face("hand", &subset(), 0).is_err());
    let font = FontSet::from_bytes(&subset(), 0, 32.0).unwrap();
    assert!(font.with_face("broken", b"not a font", 0).is_err());
}

#[test]
fn 書体の文字はその書体で探し_無い文字は本命の連鎖へ落とす() {
    let Some(serif) = mincho() else { return };
    // 本命は明朝(字が多い)、名前つきの書体はサブセット(字が少ない)
    let font = FontSet::from_bytes(&serif, 0, 32.0)
        .unwrap()
        .with_face("maru", &subset(), 0)
        .unwrap();
    let key = font.face_key(Some("maru"));
    let g = font.glyph(Ch::from('迷').in_face(key)).unwrap();
    assert_eq!(g.face, key);
    let g = font.glyph(Ch::from(NOT_IN_SUBSET).in_face(key)).unwrap();
    assert_eq!((g.face, g.font), (0, 0));
    // 書体を決めない文字は本命
    assert_eq!(font.glyph('迷').unwrap().face, 0);
}

#[test]
fn 送り幅は書体ごとに測る() {
    let Some(serif) = mincho() else { return };
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap();
    // 欧文の送り幅は書体でちがう
    let maru = font.advance_in(FontRef::new(None), 'a', 1.0);
    let serif_a = font.advance_in(FontRef::new(Some("mincho")), 'a', 1.0);
    assert!((maru - serif_a).abs() > 0.01, "{maru} {serif_a}");
    // 知らない名前は本命と同じ
    assert_eq!(font.advance_in(FontRef::new(Some("maru")), 'a', 1.0), maru);
    // 組版は [font] の文字をその書体で測る
    let script = parse("a[font mincho]a[/font]").unwrap();
    let layout = Layout::build(&script, &font, &LayoutOptions::default(), &Vars::new());
    let g = &layout.pages[0].glyphs;
    assert!((g[0].width - maru).abs() < 1e-5);
    assert!((g[1].width - serif_a).abs() < 1e-5);
}

#[test]
fn 同じ文字でも書体が違えばアトラスに別に置いて描く() {
    let Some(serif) = mincho() else { return };
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap();
    let names: Vec<&str> = font.face_names().collect();
    let opts = ParseOptions::default().fonts(names);
    let script = parse_with("迷[font mincho]迷[ruby めい]迷[/ruby][/font]", &opts).unwrap();
    for layout_opts in [
        LayoutOptions::default(),
        LayoutOptions::default().vertical(),
    ] {
        let layout = Layout::build(&script, &font, &layout_opts, &Vars::new());
        let mut reveal = Reveal::new(&layout, RevealOptions::default());
        reveal.skip();
        let mut atlas = Atlas::new(1024);
        let built = build_quads(&layout, &reveal, &font, &mut atlas, &Placement::default());
        assert!(!built.overflow);
        // 迷 × 3 と め・い の5つ
        assert_eq!(built.quads.len(), 5);
        // 本命の 迷・明朝の 迷・明朝の め・い(ルビは親文字の書体)
        assert_eq!(atlas.len(), 4);
        // 明朝の 迷 は丸ゴシックの 迷 と形がちがう
        assert_ne!(built.quads[0].size, built.quads[1].size);
    }
}

#[test]
fn 既定の書体で窓ごとに書体を替えられる() {
    let Some(serif) = mincho() else { return };
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap();
    let script = parse("迷").unwrap();
    let opts = LayoutOptions::default().font("mincho");
    let layout = Layout::build(&script, &font, &opts, &Vars::new());
    let mut reveal = Reveal::new(&layout, RevealOptions::default());
    reveal.skip();
    let g = &reveal.glyphs(&layout)[0];
    assert_eq!(layout.font_of_style(g.style), Some("mincho"));
    let mut atlas = Atlas::new(1024);
    let a = build_quads(&layout, &reveal, &font, &mut atlas, &Placement::default());
    let plain = Layout::build(&script, &font, &LayoutOptions::default(), &Vars::new());
    let b = build_quads(&plain, &reveal, &font, &mut atlas, &Placement::default());
    assert_ne!(a.quads[0].size, b.quads[0].size);
}

#[test]
fn 書体は先に開け_閉じてもまた開ける() {
    let Some(serif) = mincho() else { return };
    let mut font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap();
    assert!(!font.load_face("maru"));
    assert!(font.load_face("mincho"));
    assert!(font.is_face_loaded("mincho"));
    let before = font.advance_in(FontRef::new(Some("mincho")), 'a', 1.0);
    assert!(font.unload_face("mincho"));
    assert!(!font.is_face_loaded("mincho"));
    // 閉じた書体を閉じても何もしない
    assert!(!font.unload_face("mincho"));
    // 次に引くとき、また開く
    assert_eq!(
        font.advance_in(FontRef::new(Some("mincho")), 'a', 1.0),
        before
    );
    assert!(font.is_face_loaded("mincho"));
}

#[test]
fn 使わない書体を閉じてアトラスの字形も捨てられる() {
    let Some(serif) = mincho() else { return };
    let mut font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_face("mincho", &serif, 0)
        .unwrap();
    let mut atlas = Atlas::new(1024);
    let show = |src: &str, font: &FontSet, atlas: &mut Atlas| {
        let layout = Layout::build(
            &parse(src).unwrap(),
            font,
            &LayoutOptions::default(),
            &Vars::new(),
        );
        let mut reveal = Reveal::new(&layout, RevealOptions::default());
        reveal.skip();
        build_quads(&layout, &reveal, font, atlas, &Placement::default());
        layout
    };
    show("迷[font mincho]迷[/font]", &font, &mut atlas);
    assert_eq!(atlas.len(), 2);
    // 次の場面は明朝を使わない
    let layout = show("迷", &font, &mut atlas);
    assert!(layout.fonts().is_empty());
    let unused: Vec<String> = font
        .face_names()
        .filter(|n| !layout.fonts().contains(n))
        .map(str::to_owned)
        .collect();
    for name in unused {
        assert_eq!(atlas.remove_face(font.face_key(Some(&name))), 1);
        assert!(font.unload_face(&name));
    }
    assert_eq!(atlas.len(), 1);
    assert!(!font.is_face_loaded("mincho"));
}

/// OS のゴシックの太字(無ければ None)
fn gothic_bold() -> Option<Vec<u8>> {
    common::system_font(common::GOTHIC_BOLD)
}

#[test]
fn 太字の書体があればその送り幅と字形で_無ければ普通の字形を太らせる() {
    let (Some(bold), Some(regular)) = (gothic_bold(), common::system_font(common::GOTHIC)) else {
        return;
    };
    let plain = FontSet::from_bytes(&regular, 0, 32.0).unwrap();
    let font = FontSet::from_bytes(&regular, 0, 32.0)
        .unwrap()
        .with_variant(None, nekomoji_render::FaceStyle::Bold, &bold, 0)
        .unwrap();
    let b = FontRef::new(None).bold(true);
    // 欧文の太字は送り幅が広い。書体が無ければ普通の送り幅のまま
    assert!(font.advance_in(b, 'B', 1.0) > font.advance_in(FontRef::new(None), 'B', 1.0));
    assert_eq!(
        plain.advance_in(b, 'B', 1.0),
        plain.advance_in(FontRef::new(None), 'B', 1.0)
    );
    // 太字の字形は太字の書体から引く
    let g = font.glyph(Ch::from('太').styled(true, false)).unwrap();
    assert_eq!(g.variant, 1);
    assert_eq!(font.glyph('太').unwrap().variant, 0);
    // 書体が無ければ普通の字形を太らせる(幅が広がる)、斜体は傾ける
    let normal = plain.rasterize('太', 32.0);
    let synth = plain.rasterize(Ch::from('太').styled(true, false), 32.0);
    assert!(synth.width > normal.width);
    assert_eq!(synth.advance, normal.advance);
    let slanted = plain.rasterize(Ch::from('太').styled(false, true), 32.0);
    assert!(slanted.width > normal.width);
    // 太字の書体の字形は太らせない(太字のファイルだけで描いた字形と同じ)
    let real = font.rasterize(Ch::from('太').styled(true, false), 32.0);
    let only_bold = FontSet::from_bytes(&bold, 0, 32.0)
        .unwrap()
        .rasterize('太', 32.0);
    assert_eq!(
        (real.width, real.bitmap),
        (only_bold.width, only_bold.bitmap)
    );
}

#[test]
fn 太字斜体の書体を足せる組み合わせと_足せない組み合わせ() {
    let Some(bold) = gothic_bold() else { return };
    let font = FontSet::from_bytes(&subset(), 0, 32.0).unwrap();
    // 足していない書体には結び付けられない
    assert!(font
        .with_variant(Some("hand"), nekomoji_render::FaceStyle::Bold, &bold, 0)
        .is_err());
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_variant(None, nekomoji_render::FaceStyle::Bold, &bold, 0)
        .unwrap();
    // 同じ組み合わせは二度足せない
    assert!(font
        .with_variant(None, nekomoji_render::FaceStyle::Bold, &bold, 0)
        .is_err());
}

/// 縦書き用の字形(`vert`)を持つ和文のフォント。無い環境では飛ばす。
fn vert_font() -> Option<Vec<u8>> {
    common::system_font(common::GOTHIC_BOLD)
}

#[test]
fn 縦書き用の字形を切ると_開いてある太字の書体にも効く() {
    let Some(bold) = vert_font() else { return };
    let ch = Ch::from('「').styled(true, false);
    let font = FontSet::from_bytes(&subset(), 0, 32.0)
        .unwrap()
        .with_variant(None, nekomoji_render::FaceStyle::Bold, &bold, 0)
        .unwrap();
    // 太字の書体を開いてから切る(開く前に切る場合は、開くときに消える)
    assert_eq!(font.glyph(ch).unwrap().variant, 1);
    if font.vertical_glyph(ch).is_none() {
        return; // このフォントは「 の縦書き用の字形を持たない
    }
    let font = font.without_vertical_forms();
    assert_eq!(font.vertical_glyph(ch), None);
}

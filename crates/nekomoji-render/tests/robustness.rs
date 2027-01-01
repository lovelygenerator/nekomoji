//! 頑健さのテスト: でたらめなマークアップ・組版の設定・配置で四角形を組み立て、パニックしないことと、
//! 描画に渡す値の基本の性質(有限の数・アトラスの中の UV・書き込みの範囲)が崩れないことを確かめる。
//!
//! フォントはリポジトリにある Web デモ用のサブセットを使うので、どの環境でも抜けずに動く
//! (サブセットに無い文字は代わりの字形で描かれる)。入力の作り方はコアの頑健さのテストと共有する。
//! 回数は `NEKOMOJI_ROBUST_CASES` で増やせる(既定 300)。

use nekomoji::{
    parse, Layout, Neko, NekoMode, Outline, Reveal, RevealOptions, Shadow, Vars, WaitKind,
};
use nekomoji_render::{
    atlas::Atlas, build_neko_quads_into, build_overlay, build_quads_into, Built, FaceStyle,
    FontSet, Overlay, Placement,
};

#[path = "../../nekomoji/tests/random/mod.rs"]
mod random;
use random::{random_options, random_source, Rng};

fn subset() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/web-demo/font.ttf"
    );
    std::fs::read(path).expect("web-demo のフォント")
}

fn random_placement(rng: &mut Rng) -> Placement {
    let mut place = Placement::default()
        .origin([rng.unit() * 200.0 - 50.0, rng.unit() * 200.0 - 50.0])
        .line_pitch(0.5 + rng.unit() * 2.0)
        .ruby_scale(rng.unit())
        .cursor_size(rng.unit() * 2.0);
    if rng.below(2) == 0 {
        // 描くときの字の大きさ(フォントの大きさと別に決める)
        place = place.px([1.0, 13.5, 24.0, 96.0][rng.below(4)]);
    }
    if rng.below(3) == 0 {
        place = place.outline(Some(Outline::default()));
    }
    if rng.below(3) == 0 {
        place = place.shadow(Some(Shadow::default()));
    }
    match rng.below(4) {
        0 => place.cursor_icon("cursor"),
        1 => place.cursor_icon_for(WaitKind::Page, Some("missing".into())),
        _ => place,
    }
}

/// 1つのシードを試し、作った四角形の数を返す。
fn run_case(seed: u64, font: &FontSet, built: &mut Built) -> usize {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let src = random_source(&mut rng);
    let Ok(script) = parse(&src) else { return 0 };
    let mut total = 0;
    let mut opts = random_options(&mut rng);
    if rng.below(3) == 0 {
        opts = opts.font("hand");
    }
    let place = random_placement(&mut rng);
    let mut vars = Vars::new();
    vars.insert("name".into(), "ミケ[b]".into());
    let layout = Layout::build(&script, font, &opts, &vars);
    let neko = Neko::new(&layout, NekoMode::default().seed(seed).knock_chance(0.5));
    let mut reveal = Reveal::new(&layout, RevealOptions::default());
    // 小さなアトラスで、満杯・置き直し・大きくする道も通す
    let mut atlas = Atlas::new([64, 256, 1024][rng.below(3)]);
    atlas
        .icons_mut()
        .insert("cursor", 2, 2, &[255; 16])
        .expect("アイコンの登録");
    for step in 0..12 {
        match rng.below(6) {
            0 => {
                reveal.proceed();
            }
            1 => {
                reveal.skip();
            }
            _ => {}
        }
        reveal.advance(rng.unit() * 0.8);
        atlas.begin_frame();
        if step % 2 == 0 {
            build_quads_into(&layout, &reveal, font, &mut atlas, &place, built);
        } else {
            build_neko_quads_into(&layout, &reveal, &neko, font, &mut atlas, &place, built);
        }
        if built.overflow {
            atlas.make_room(512);
        }
        let overlay = build_overlay(
            &layout,
            &reveal,
            Some(&neko),
            font,
            &mut atlas,
            &place,
            &Overlay::default(),
        );
        total += built.quads.len();
        for q in built.quads.iter().chain(&overlay) {
            let finite = q
                .pos
                .iter()
                .chain(&q.size)
                .chain(&q.color)
                .chain(&q.extra)
                .all(|v| v.is_finite());
            assert!(finite, "四角形の値は有限: {q:?}");
            assert!(
                q.size[0] >= 0.0 && q.size[1] >= 0.0,
                "大きさは 0 以上: {q:?}"
            );
            let uv = q.uv_min.iter().chain(&q.uv_max);
            assert!(
                uv.clone().all(|v| (0.0..=1.0).contains(v)),
                "UV はテクスチャの中: {q:?}"
            );
        }
        let size = atlas.size();
        for u in atlas.take_uploads() {
            assert!(
                u.x + u.w <= size && u.y + u.h <= size,
                "書き込みはアトラスの中"
            );
            assert_eq!(u.data.len() as u32, u.w * u.h, "書き込みの画素の数");
        }
        // 座標の変換(画面 ⇔ 論理座標)も有限の数を返す
        let page = reveal.page();
        let base = place.base_px(font);
        let p = place.to_logical(&layout, page, base, [12.0, 34.0]);
        assert!(p.iter().all(|v| v.is_finite()), "論理座標は有限: {p:?}");
        let r = place.extent_rect(&layout, page, base);
        assert!(r.iter().all(|v| v.is_finite()), "外寸は有限: {r:?}");
    }
    total
}

#[test]
fn でたらめな入力と配置でもパニックせず四角形の性質が崩れない() {
    let data = subset();
    let font = FontSet::from_bytes(&data, 0, 24.0)
        .unwrap()
        .with_face("hand", &data, 0)
        .unwrap()
        .with_variant(None, FaceStyle::Italic, &data, 0)
        .unwrap()
        .with_proportional();
    let cases: u64 = std::env::var("NEKOMOJI_ROBUST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let mut built = Built::default();
    let mut total = 0;
    for seed in 1..=cases {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_case(seed, &font, &mut built)
        }));
        match result {
            Ok(n) => total += n,
            Err(e) => {
                let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
                let src = random_source(&mut rng);
                eprintln!("失敗したシード: {seed}\n入力: {src:?}");
                std::panic::resume_unwind(e);
            }
        }
    }
    // 試験が空回りしていない(解析を通る入力が十分にあり、字が実際に四角形になっている)
    assert!(total as u64 > cases * 10, "四角形が少なすぎる: {total}");
}

#[test]
fn 端の値や数でない配置でもパニックせず_字の大きさが数でなければ有限のまま何も壊さない() {
    // 窓の大きさから割り算で求めた字の大きさ・行送りは、窓が最小化されると 0・NaN・無限大に
    // なりうる。描画の途中でパニックしないこと(字の大きさについては、四角形が有限のままなこと)
    let data = subset();
    let values = [
        0.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1e-30,
        1e6,
        1e30,
    ];
    let src = "あいう。「え」[b]hello[/b]｜漢《かん》字[em]点[/em][u]線[/u][glow]光[/glow]\
               [outline]縁[/outline][shadow]影[/shadow][icon a]";
    let script = parse(src).unwrap();
    for what in ["px", "font", "window", "pitch", "ruby", "cursor", "origin"] {
        for v in values {
            for vertical in [false, true] {
                let font_px = if what == "font" { v } else { 24.0 };
                let font = FontSet::from_bytes(&data, 0, font_px).unwrap();
                // 線の位置は全角比なので、フォントの大きさが数でなくても有限
                for kind in [nekomoji::LineKind::Strike, nekomoji::LineKind::Underline] {
                    let (y, thickness) = nekomoji::FontMetrics::line_metrics(&font, kind, 1.0);
                    assert!(
                        y.is_finite() && thickness.is_finite(),
                        "{what} {v}: 線の位置"
                    );
                }
                let mut opts = nekomoji::LayoutOptions::default();
                if vertical {
                    opts = opts.vertical();
                }
                let mut place = Placement::default().cursor_icon("a");
                match what {
                    "px" => place = place.px(v),
                    "pitch" => place = place.line_pitch(v),
                    "ruby" => place = place.ruby_scale(v),
                    "cursor" => place = place.cursor_size(v),
                    "origin" => place = place.origin([v, v]),
                    "window" => {
                        let window = nekomoji_render::TextWindow::new([0.0, 0.0, v, v], 24.0);
                        opts = window.layout_options(opts);
                        place = window.placement(place);
                    }
                    _ => {}
                }
                let layout = Layout::build(&script, &font, &opts, &Vars::new());
                let neko = Neko::new(&layout, NekoMode::default().knock_chance(1.0));
                let mut reveal = Reveal::new(&layout, RevealOptions::default());
                let mut atlas = Atlas::new(256);
                atlas.icons_mut().insert("a", 2, 2, &[255; 16]).unwrap();
                let mut built = Built::default();
                for step in 0..6 {
                    reveal.advance(0.4);
                    if step == 4 {
                        reveal.skip();
                    }
                    atlas.begin_frame();
                    for with_neko in [false, true] {
                        if with_neko {
                            build_neko_quads_into(
                                &layout, &reveal, &neko, &font, &mut atlas, &place, &mut built,
                            );
                        } else {
                            build_quads_into(
                                &layout, &reveal, &font, &mut atlas, &place, &mut built,
                            );
                        }
                        // 位置・行送りに数でない値を渡したときは、その値が位置に出るのを許す
                        if !matches!(what, "px" | "font" | "window") {
                            continue;
                        }
                        for q in &built.quads {
                            let all = q.pos.iter().chain(&q.size).chain(&q.uv_min);
                            assert!(
                                all.chain(&q.uv_max).all(|x| x.is_finite()),
                                "{what} = {v}(縦書き {vertical}): {q:?}"
                            );
                        }
                    }
                    if built.overflow {
                        atlas.make_room(1024);
                    }
                }
            }
        }
    }
}

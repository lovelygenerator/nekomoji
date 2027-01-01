//! 頑健さのテスト: でたらめなマークアップと設定で、解析 → レイアウト → 文字送り → 猫モードを
//! 通し、パニックしないことと、出力の基本の性質が崩れないことを確かめる。
//!
//! 乱数はシード付きの xorshift(外部依存なし)。失敗したときはシードと入力が表示されるので、
//! そのまま単体テストにできる。回数は `NEKOMOJI_ROBUST_CASES` で増やせる(既定 5000)。
//! より深く探すときは `fuzz/`(cargo-fuzz)を使う。

use nekomoji::{
    chars::graphemes, parse, parse_all, Blip, CellMetrics, Layout, LayoutOptions, Motion, Neko,
    NekoMode, Reveal, RevealOptions, RevealState, TextEvent, Vars,
};

mod random;
use random::{random_options, random_source, Rng};

fn check_layout(layout: &Layout, src: &str) {
    assert!(!layout.pages.is_empty(), "ページは1つ以上");
    for page in &layout.pages {
        let mut next = 0;
        for (ln, line) in page.lines.iter().enumerate() {
            assert_eq!(line.first_glyph, next, "行のグリフは連続する");
            assert!(line.indent >= 0.0, "字下げは 0 以上");
            assert!(
                line.width >= line.indent - 1e-4,
                "行の幅は字下げ・揃えのアキを含む"
            );
            if let Some(g) = page
                .glyphs
                .get(line.first_glyph)
                .filter(|_| line.glyph_count > 0)
            {
                assert!(g.x >= line.indent - 1e-4, "最初の文字は字下げより後ろ");
            }
            next += line.glyph_count;
            for g in &page.glyphs[line.first_glyph..next] {
                assert_eq!(g.line, ln);
                assert!(g.x.is_finite() && g.width.is_finite() && g.width >= 0.0);
                assert!(g.style < layout.styles.len().max(1));
                assert_eq!(
                    graphemes(&g.text()).len(),
                    1,
                    "グリフは書記素クラスタ1つ: {:?}",
                    g.text()
                );
                // 元の文章の範囲は文字の境界にあり、変数でなければその文字を指す
                let orig = src.get(g.source.clone()).expect("元の範囲は文字の境界");
                assert!(!orig.is_empty(), "元の範囲は空でない");
                assert!(g.var.map_or(true, |v| v < layout.vars.len()));
                // (書記素クラスタの途中に空の範囲タグがあると、その分も範囲に入る)
                if g.var.is_none() && !orig.starts_with(['[', ']', '{', '}']) {
                    assert!(orig.starts_with(g.ch), "元の範囲はその文字から始まる");
                }
            }
        }
        assert_eq!(next, page.glyphs.len(), "すべてのグリフがどこかの行にある");
        // 当たり判定: 幅のある字の枠の中央はそのグリフ(縦中横は塊の最初)に当たる
        for (i, g) in page.glyphs.iter().enumerate() {
            if g.width > 0.0 {
                let hit = page.hit_test(g.x + g.width / 2.0, g.line as f32 + 0.5);
                let hit = hit.expect("字の枠の中は当たる");
                assert!(hit <= i && page.glyphs[hit].line == g.line);
            }
        }
        let extent = page.extent();
        assert_eq!(extent.lines, page.lines.len());
        let page_no = layout
            .pages
            .iter()
            .position(|p| std::ptr::eq(p, page))
            .unwrap();
        for m in layout.marks(page_no) {
            assert!(m.glyph_count > 0 && m.first_glyph + m.glyph_count <= page.glyphs.len());
            let spans = page.spans(m.first_glyph, m.glyph_count);
            let total: usize = spans.iter().map(|s| s.glyph_count).sum();
            assert_eq!(total, m.glyph_count, "矩形は範囲の文字をすべて含む");
        }
        for r in &page.rubies {
            assert!(r.first_glyph + r.glyph_count <= page.glyphs.len());
            assert!(r.line < page.lines.len());
        }
        for d in &page.decorations {
            assert!(d.first_glyph + d.glyph_count <= page.glyphs.len());
            assert!(d.x0 <= d.x1);
        }
        let mut prev = 0;
        for (at, _) in &page.cues {
            assert!(*at >= prev && *at <= page.glyphs.len(), "合図は順に並ぶ");
            prev = *at;
        }
        check_backlog(&page.text());
        let _ = page.speech_text();
    }
}

/// バックログのテキストはマークアップとして読み戻せて、組み直すと同じ文字列になる
/// (行の折り返しは幅で変わるので、改行は除いて比べる)。
fn check_backlog(text: &str) {
    let script = parse(text).unwrap_or_else(|e| panic!("バックログを読み戻せない: {e}\n{text:?}"));
    let wide = LayoutOptions::default().max_width(100_000.0);
    let layout = Layout::build(&script, &CellMetrics, &wide, &Vars::new());
    let back: String = layout.pages.iter().map(|p| p.text()).collect();
    assert_eq!(
        back.replace('\n', ""),
        text.replace('\n', ""),
        "バックログを読み戻すと同じ文字列"
    );
}

/// `parse_all` は `parse` と同じ入力を通し、`parse` のエラーを含み、位置の順に並べる。
fn check_parse_all(src: &str) {
    match (parse(src), parse_all(src)) {
        (Ok(a), Ok(b)) => assert_eq!(a, b, "parse と parse_all の結果が同じ"),
        (Err(first), Err(all)) => {
            assert!(
                all.contains(&first),
                "parse のエラー {first} が parse_all にある"
            );
            assert!(
                all.windows(2)
                    .all(|w| (w[0].line, w[0].col) <= (w[1].line, w[1].col)),
                "位置の順"
            );
            let lines = src.lines().count().max(1);
            for e in &all {
                assert!(e.line >= 1 && e.line <= lines && e.col >= 1, "位置 {e}");
            }
        }
        (a, b) => panic!(
            "parse と parse_all で成否が違う: {:?} / {:?}",
            a.err(),
            b.err()
        ),
    }
}

fn run_case(seed: u64) {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let src = random_source(&mut rng);
    let opts = random_options(&mut rng);
    let result = std::panic::catch_unwind(|| {
        check_parse_all(&src);
        let Ok(script) = parse(&src) else {
            return;
        };
        let mut vars = Vars::new();
        vars.insert("name".into(), "ミケ[b]".into());
        let layout = Layout::build(&script, &CellMetrics, &opts, &vars);
        check_layout(&layout, &src);
        let neko = Neko::new(&layout, NekoMode::default().seed(seed).knock_chance(0.5));
        let blip = (seed % 2 == 0).then(|| Blip::default().every(1 + (seed % 3) as usize));
        let mut reveal = Reveal::new(&layout, RevealOptions::default().blip(blip));
        let mut rng = Rng(seed | 1);
        for _ in 0..60 {
            match rng.below(10) {
                0 => {
                    let ev = reveal.skip();
                    assert!(
                        !ev.iter().any(|e| matches!(e, TextEvent::Blip(_))),
                        "skip では鳴らさない"
                    );
                }
                1 => {
                    reveal.proceed();
                }
                2 => {
                    // ページの始めで一度も進めていない状態は、戻すと advance(0) 後と同じになる
                    reveal.advance(0.0);
                    let saved = reveal.state();
                    let text: RevealState = saved.to_string().parse().expect("読み戻せる");
                    let mut other = Reveal::new(&layout, RevealOptions::default());
                    assert!(other.restore(text));
                    assert_eq!(other.visible_count(), reveal.visible_count());
                    assert_eq!(other.is_waiting(), reveal.is_waiting());
                    assert_eq!(other.wait_kind(), reveal.wait_kind());
                }
                _ => {
                    let ev = reveal.advance(rng.unit() * 0.5);
                    let n = ev
                        .iter()
                        .filter(|e| matches!(e, TextEvent::Blip(_)))
                        .count();
                    assert!(n <= 1, "1回の advance で音は1つまで");
                }
            }
            let page = &layout.pages[reveal.page()];
            assert!(reveal.visible_count() <= page.glyphs.len());
            let wait = reveal.auto_wait(reveal.page(), |id: &str| Some(id.len() as f32 * 0.3));
            assert!(wait.is_finite() && wait >= 0.0, "オートの待ち時間は 0 以上");
            if reveal.auto_due(|_: &str| None) {
                assert!(reveal.is_waiting());
            }
            assert_eq!(
                reveal.cursor(&layout).is_some(),
                reveal.wait_kind().is_some()
            );
            let times = reveal.appear_times(reveal.page());
            for (i, t) in times.iter().enumerate().take(reveal.visible_count()) {
                assert!(
                    *t <= reveal.time() + 1e-3,
                    "表示済みの文字は今より前に出ている {i}"
                );
            }
            for g in reveal.glyphs(&layout) {
                assert!(g.alpha.is_finite() && g.offset.0.is_finite() && g.offset.1.is_finite());
            }
            // 動きなしでは文字は動かず、猫のちょっかいも出ない
            let mut still = reveal.clone();
            still.set_motion(Motion::Off);
            for g in still.glyphs(&layout) {
                assert_eq!((g.offset, g.rotation), ((0.0, 0.0), 0.0), "{g:?}");
            }
            assert!(neko.knocked(&layout, &still).is_empty());
            let _ = reveal.decorations(&layout);
            if let Some(cat) = neko.cat(&layout, &reveal) {
                assert!(cat.x.is_finite(), "{cat:?}");
            }
            let _ = neko.glyphs(&layout, &reveal);
            if reveal.is_finished() {
                break;
            }
        }
    });
    if let Err(e) = result {
        panic!("シード {seed} で失敗\n入力: {src:?}\n設定: {opts:?}\n{e:?}");
    }
}

#[test]
fn 生成した入力の多くは解析を通る() {
    let mut ok = 0;
    for seed in 0..1000u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        if parse(&random_source(&mut rng)).is_ok() {
            ok += 1;
        }
    }
    assert!(ok > 500, "解析を通ったのは {ok}/1000");
}

#[test]
fn でたらめな入力と設定でもパニックせず出力の性質が崩れない() {
    let cases: u64 = std::env::var("NEKOMOJI_ROBUST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000);
    for seed in 0..cases {
        run_case(seed);
    }
}

/// 設定に入りうる端の値・数でない値。窓の大きさから割り算で求めた幅は、窓が最小化されると
/// 0・負・NaN・無限大になりうる。
const HOSTILE: &[f32] = &[
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    0.0,
    -1.0,
    -1e30,
    1e-30,
    1e9,
    1e30,
    f32::MAX,
    f32::MIN_POSITIVE,
];

#[test]
fn 端の値や数でない設定でもパニックせず_配置は有限の数になる() {
    let fixed = "あいう。「え」hello world 1,000[p]｜漢《かん》字[l]かきくけこ[size 3]大[/size]";
    for seed in 1..=1500u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let src = if rng.below(2) == 0 {
            random_source(&mut rng)
        } else {
            fixed.to_string()
        };
        let Ok(script) = parse(&src) else { continue };
        let mut pick = || HOSTILE[rng.below(HOSTILE.len())];
        let (a, b, c, d) = (pick(), pick(), pick(), pick());
        let (speed, comma, period) = (pick(), pick(), pick());
        let base = LayoutOptions::default();
        let (what, mut opts) = match rng.below(6) {
            0 => (format!("幅 {a}"), base.max_width(a)),
            1 => (format!("和欧間 {a}"), base.latin_space(a)),
            2 => (
                format!("字下げ {a} {b} {c} {d}"),
                base.indent(
                    nekomoji::Indent::default()
                        .first(a)
                        .rest(b)
                        .bracket_first(c)
                        .bracket_rest(d),
                ),
            ),
            3 => (
                format!("幅 {a} 字下げ {b} {c} 両端揃え"),
                base.max_width(a)
                    .indent(nekomoji::Indent::default().first(b).rest(c))
                    .justify(true),
            ),
            4 => (
                format!("幅 {a} 行数 0"),
                base.max_width(a).max_lines(Some(0)),
            ),
            _ => (
                format!("幅 {a} 中央 和欧間 {b}"),
                base.max_width(a)
                    .align(nekomoji::Align::Center)
                    .latin_space(b),
            ),
        };
        if rng.below(2) == 0 {
            opts = opts.vertical();
        }
        let context = format!("シード {seed}: {what} / 速さ {speed} {comma} {period}\n{src:?}");
        let layout = Layout::build(&script, &CellMetrics, &opts, &Vars::new());
        assert!(layout.pages.len() < 100_000, "ページが多すぎる: {context}");
        for page in &layout.pages {
            for line in &page.lines {
                assert!(
                    line.width.is_finite() && line.indent.is_finite(),
                    "行は有限: {context}"
                );
            }
            for g in &page.glyphs {
                assert!(
                    g.x.is_finite() && g.width.is_finite(),
                    "字は有限: {context}"
                );
            }
            assert!(page.extent().width.is_finite(), "外寸は有限: {context}");
            let _ = page.hit_test(a, b);
        }
        let options = RevealOptions::default()
            .chars_per_sec(speed)
            .comma_pause(comma)
            .period_pause(period);
        let mut reveal = Reveal::new(&layout, options);
        for _ in 0..20 {
            reveal.advance(0.5);
            reveal.proceed();
            assert!(reveal.time().is_finite(), "時刻は有限: {context}");
            for g in reveal.glyphs(&layout) {
                assert!(
                    g.x.is_finite() && g.alpha.is_finite(),
                    "描画命令は有限: {context}"
                );
            }
        }
    }
}

#[test]
fn 別の_layout_で作った文字送りと猫を渡してもパニックしない() {
    // 画面の大きさが変わると `Layout` を組み直す。そのとき `Reveal`・`Neko` を作り直し忘れても
    // (前の `Layout` で作ったものを渡しても)落ちない。`Neko` は先に決めたちょっかいを文字の番号で
    // 持っているので、ページの文字が減ると範囲の外を引いてパニックしていた
    let cases: u64 = std::env::var("NEKOMOJI_ROBUST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000)
        / 10;
    for seed in 1..=cases {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let src = random_source(&mut rng);
        let (first, second) = (random_options(&mut rng), random_options(&mut rng));
        // 3 回に 1 回は別の本文、ほかは同じ本文を別の設定(幅・行数・縦横)で組み直す
        let other = if seed % 3 == 0 {
            random_source(&mut rng)
        } else {
            src.clone()
        };
        let (Ok(a), Ok(b)) = (parse(&src), parse(&other)) else {
            continue;
        };
        let result = std::panic::catch_unwind(|| {
            let vars = Vars::new();
            let made = Layout::build(&a, &CellMetrics, &first, &vars);
            let given = Layout::build(&b, &CellMetrics, &second, &vars);
            let mode = NekoMode::default().seed(seed).knock_chance(0.6);
            let neko = Neko::new(&made, mode);
            let mut reveal = Reveal::new(&made, RevealOptions::default());
            for step in 0..40 {
                let _ = reveal.cursor(&given);
                let _ = reveal.decorations(&given);
                let _ = neko.cat(&given, &reveal);
                for k in neko.knocked(&given, &reveal) {
                    let page = &given.pages[reveal.page()];
                    assert!(k.glyphs.end <= page.glyphs.len(), "飛ぶ文字がページに無い");
                }
                for g in neko.glyphs(&given, &reveal) {
                    assert!(g.x.is_finite() && g.offset.0.is_finite() && g.offset.1.is_finite());
                }
                for page in 0..given.pages.len() + 1 {
                    let _ = neko.settle_time(&given, &reveal, page);
                    let _ = neko.knock_time(&given, &reveal, page);
                    let _ = neko.quiet_time(&given, &reveal, page);
                }
                match step % 7 {
                    3 => {
                        reveal.proceed();
                    }
                    5 => {
                        reveal.skip();
                    }
                    _ => {
                        reveal.advance(0.6);
                    }
                }
            }
        });
        if let Err(e) = result {
            eprintln!("失敗したシード: {seed}\n本文: {src:?}\n別の本文: {other:?}");
            std::panic::resume_unwind(e);
        }
    }
}

/// 本文の先頭から数えた、表示済みの文字の数。
fn shown_total(layout: &Layout, reveal: &Reveal) -> usize {
    let before: usize = layout.pages[..reveal.page()]
        .iter()
        .map(|p| p.glyphs.len())
        .sum();
    before + reveal.visible_count()
}

#[test]
fn 組み直した_layout_へ引き継ぐと表示済みの文字が同じで_出来事は過不足なく出る() {
    let cases: u64 = std::env::var("NEKOMOJI_ROBUST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000);
    let is_event = |e: &TextEvent| {
        matches!(
            e,
            TextEvent::Voice(_) | TextEvent::Se(_) | TextEvent::Custom { .. }
        )
    };
    for seed in 1..=cases {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let src = random_source(&mut rng);
        let (first, second) = (random_options(&mut rng), random_options(&mut rng));
        let Ok(script) = parse(&src) else { continue };
        let vars = Vars::new();
        let a = Layout::build(&script, &CellMetrics, &first, &vars);
        let b = Layout::build(&script, &CellMetrics, &second, &vars);
        let context = format!("シード {seed}: {src:?}\n{first:?}\n{second:?}");
        // 途中で何度も組み直しながら最後まで読む。出来事は、組み直さないときと同じ順に出る
        let mut plain = Reveal::new(&a, RevealOptions::default());
        let mut expected = Vec::new();
        while !plain.is_finished() {
            expected.extend(plain.skip().into_iter().filter(is_event));
            plain.proceed();
        }
        let layouts = [&a, &b];
        let mut now = 0;
        let mut reveal = Reveal::new(layouts[now], RevealOptions::default());
        let mut seen = Vec::new();
        let mut steps = 0;
        while !reveal.is_finished() {
            steps += 1;
            assert!(steps < 20_000, "終わらない: {context}");
            let ev = match rng.below(8) {
                0 | 1 => reveal.skip(),
                2 | 3 => {
                    reveal.proceed();
                    Vec::new()
                }
                _ => reveal.advance(rng.unit()),
            };
            seen.extend(ev.into_iter().filter(is_event));
            if rng.below(3) == 0 {
                let other = 1 - now;
                let mut next = Reveal::new(layouts[other], RevealOptions::default());
                assert!(next.resume_from(&reveal), "引き継げない: {context}");
                assert_eq!(
                    shown_total(layouts[other], &next),
                    shown_total(layouts[now], &reveal),
                    "表示済みの文字が違う: {context}"
                );
                assert!(next.time().is_finite() && next.time() >= 0.0, "{context}");
                if next.is_finished() {
                    assert!(reveal.is_waiting() || reveal.is_finished(), "{context}");
                }
                // 引き継いだ状態も、保存して戻せる
                let mut saved = Reveal::new(layouts[other], RevealOptions::default());
                assert!(saved.restore(next.state()), "{context}");
                assert_eq!(saved.page(), next.page(), "{context}");
                (reveal, now) = (next, other);
            }
        }
        assert_eq!(seen, expected, "出来事が違う: {context}");
    }
}

/// 最後まで読む間に入力を待った位置(それまでに出した文字の数)。終了は含まない。
fn wait_positions(layout: &Layout) -> Vec<usize> {
    let mut reveal = Reveal::new(layout, RevealOptions::default());
    let mut at = Vec::new();
    while !reveal.is_finished() {
        reveal.skip();
        if reveal.is_waiting() && !reveal.is_finished() {
            at.push(shown_total(layout, &reveal));
        }
        reveal.proceed();
    }
    at
}

#[test]
fn 自動改ページしても同じ所で2度待たず_クリック待ちは無くならない() {
    let cases: u64 = std::env::var("NEKOMOJI_ROBUST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000);
    let mut checked = 0;
    for seed in 1..=cases {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        // `[p]` は書いた人が置いた改ページなので、直後の `[l]` は別に待つ
        let src = random_source(&mut rng).replace("[p]", "[l]");
        let opts = random_options(&mut rng);
        let Ok(script) = parse(&src) else { continue };
        let mut whole = opts.clone();
        whole.max_lines = None;
        let build = |o: &LayoutOptions| Layout::build(&script, &CellMetrics, o, &Vars::new());
        let clicks = wait_positions(&build(&whole));
        for lines in 1..=3 {
            let waits = wait_positions(&build(&opts.clone().max_lines(lines)));
            let context = format!("シード {seed}: {src:?}\n{opts:?}\n{lines} 行: {waits:?}");
            assert!(waits.windows(2).all(|w| w[0] < w[1]), "2度待つ: {context}");
            assert!(
                clicks.iter().all(|c| waits.contains(c)),
                "待たない [l] がある({clicks:?}): {context}"
            );
            checked += usize::from(!clicks.is_empty() && waits.len() > clicks.len());
        }
    }
    assert!(checked > 0, "確かめる入力が無い");
}

/// 最後まで読む間に起きたことを順に並べる。`[l]` などで待った所は、それまでに出した文字の数にする。
fn events_and_waits(layout: &Layout) -> Vec<Result<TextEvent, usize>> {
    let mut reveal = Reveal::new(layout, RevealOptions::default());
    let mut all = Vec::new();
    while !reveal.is_finished() {
        for e in reveal.skip() {
            all.push(match e {
                TextEvent::WaitInput | TextEvent::WaitClick | TextEvent::Finished => {
                    Err(shown_total(layout, &reveal))
                }
                e => Ok(e),
            });
        }
        reveal.proceed();
    }
    all
}

#[test]
fn 自動改ページしても出来事とクリック待ちの順は変わらない() {
    let cases: u64 = std::env::var("NEKOMOJI_ROBUST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000);
    let mut checked = 0;
    for seed in 1..=cases {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        // 段落の終わりの `[l]` と出来事の並びは、断片をでたらめにつなぐだけではめったにできないので、
        // 改行の前に足す
        let src = random_source(&mut rng)
            .replace("[p]", "[l]")
            .replace("[br]", "[l][voice v1]\n");
        let opts = random_options(&mut rng);
        let Ok(script) = parse(&src) else { continue };
        let mut whole = opts.clone();
        whole.max_lines = None;
        let build = |o: &LayoutOptions| Layout::build(&script, &CellMetrics, o, &Vars::new());
        let plain = events_and_waits(&build(&whole));
        for lines in 1..=3 {
            // 自動改ページで増えた待ちを除くと、改ページしないときと同じ並びになる
            let paged = events_and_waits(&build(&opts.clone().max_lines(lines)));
            let same: Vec<_> = paged
                .iter()
                .filter(|e| e.is_ok() || plain.contains(e))
                .cloned()
                .collect();
            assert_eq!(
                same, plain,
                "順が変わる: シード {seed}: {src:?}\n{opts:?}\n{lines} 行"
            );
            checked += usize::from(plain.iter().any(Result::is_ok) && paged.len() > plain.len());
        }
    }
    assert!(checked > 0, "確かめる入力が無い");
}

# nekomoji

English | [日本語](README.md)

[![crates.io](https://img.shields.io/crates/v/nekomoji.svg)](https://crates.io/crates/nekomoji)
[![docs.rs](https://docs.rs/nekomoji/badge.svg)](https://docs.rs/nekomoji)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE-MIT)
[![license: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE-APACHE)
[![MSRV](https://img.shields.io/badge/MSRV-1.75-blue.svg)](https://github.com/lovelygenerator/nekomoji/blob/main/crates/nekomoji/README.md)
[![CI](https://github.com/lovelygenerator/nekomoji/actions/workflows/ci.yml/badge.svg)](https://github.com/lovelygenerator/nekomoji/actions/workflows/ci.yml)

> This is a translation. The Japanese [README.md](README.md) is the authoritative version.

Japanese text layout and reveal effects for games, in Rust.

nekomoji computes how Japanese text should appear in a novel game or RPG — furigana,
kinsoku line breaking, vertical writing, font switching, bold and italic, the typewriter
effect, text effects, and a mischievous cat — and leaves the drawing to you.

![The web demo. Tagged text on the left is revealed character by character on the right; later, in cat mode, characters are knocked away by a cat punch and come back](examples/images/demo.gif)

`examples/readme-demo.neko` running in the [web demo](https://nekomoji-demo.vercel.app/?neko=1) with cat mode on.

| Crate | What it is |
|---|---|
| [`crates/nekomoji`](crates/nekomoji) | The library. No dependencies. Markup parser → layout → reveal. See its [README](crates/nekomoji/README.md) |
| `crates/nekomoji-cli` | CLI and REPL for checking layout and reveal in a terminal (`nekomoji` command). Not published |
| `crates/nekomoji-render` | GPU-independent base shared by the adapters: fonts, dynamic glyph atlas, quads. Use it to write an adapter for your own engine |
| `crates/nekomoji-bevy` | [Bevy](https://bevy.org) 0.20 adapter (2D mesh + custom material). Needs Rust 1.97.1 or later. Not yet published. See its [README](crates/nekomoji-bevy/README.md) (Japanese) |
| `crates/nekomoji-wgpu` | wgpu rendering adapter: dynamic glyph atlas, named fonts with bold / italic variants, inline icons, vertical forms, proportional kana (`palt` / `vpal`), glow, outline and shadow. Includes the `viewer` and `snapshot` examples. Published on crates.io as [`nekomoji-wgpu`](https://crates.io/crates/nekomoji-wgpu). See its [README](crates/nekomoji-wgpu/README.md) (Japanese) for a step-by-step guide |
| `examples/web-demo` | Browser demo (WASM, WebGPU with WebGL2 fallback) |

Horizontal and vertical writing, rendered from `examples/showcase.neko` with the `snapshot` example:

![Horizontal writing](examples/images/showcase-yoko.png)

![Vertical writing](examples/images/showcase-tate.png)

## Live demo

Try it in your browser: <https://nekomoji-demo.vercel.app/>

It opens with a manual for every tag, shown with its actual effect. Edit the text on the left and press "プレビュー" (Preview) to see the result on the right. Append `?tate=1` to the URL for vertical writing, or `?neko=1` for cat mode.

## Try it

The CLI, the viewer and the browser demo need Rust 1.87 or later (the core `nekomoji` library supports 1.75; `nekomoji-bevy` needs 1.97.1, following Bevy).

```sh
# Lay out a scenario in the terminal
cargo run -p nekomoji-cli -- log examples/meikyu.neko --width 12 --set player_name=ミケ
cargo run -p nekomoji-cli -- log examples/meikyu.neko --vertical --width 10 --set player_name=ミケ

# Check scenarios; every error is reported with its line and column (--json for machine-readable output)
cargo run -p nekomoji-cli -- check examples/meikyu.neko examples/showcase.neko

# Interactive REPL (:help for commands)
cargo run -p nekomoji-cli -- repl --neko

# Window viewer. Without a font argument it downloads Zen Maru Gothic (SIL OFL 1.1) on first run
cargo run -p nekomoji-wgpu --example viewer -- examples/meikyu.neko --set player_name=ミケ
```

### Fonts, bold and italic

`[font name]…[/font]` switches the font in the middle of the text, and `[b]` / `[i]` make it bold / italic (they can be combined).

```text
拝啓、[font hand]小鈴様[/font]。[b]太字[/b]と[i]斜体[/i]と[b][i]両方[/i][/b]。
```

The renderer decides the font names (`FontSet::with_face` in `nekomoji-wgpu` and `nekomoji-bevy`). Line breaking, kinsoku, ruby and the reveal work across font boundaries. Without a bold or italic font, the regular glyphs are emboldened or slanted. In the viewer, add fonts with `--face name=font` and `--variant face:bold=font`.

## Use as a library

```toml
[dependencies]
nekomoji = "0.2"
```

```rust
use nekomoji::{parse, CellMetrics, Layout, LayoutOptions, Reveal, RevealOptions, Vars};

let script = parse("[ruby めいきゅう]迷宮[/ruby]の奥で、何かが動いた。")?;
// Options are built from Default with builder methods
let opts = LayoutOptions::default().max_width(18.0).max_lines(3);
let layout = Layout::build(&script, &CellMetrics, &opts, &Vars::new());
let mut reveal = Reveal::new(&layout, RevealOptions::default());

// Every frame
for event in reveal.advance(dt) { /* voice, sound effects, waiting for input, ... */ }
for glyph in reveal.glyphs(&layout) { /* draw it with your renderer */ }
```

- Implement `FontMetrics` (advance widths) for your font; `CellMetrics` is for terminals. To measure each font separately, implement `FontMetrics::advance_in` too.
- Color, outline, shadow and font are looked up from the style index: `layout.style_of(glyph.style)` and `layout.font_of_style(glyph.style)`.
- When the window is resized and the text is laid out again, `reveal.resume_from(&old_reveal)` continues from the same character, even if the automatic page breaks moved.
- For save and load, keep `reveal.state()` and pass it to `reveal.restore(state)`.
- For cat mode, create a `Neko` for each `Layout` and draw `neko.glyphs(&layout, &reveal)` instead of `reveal.glyphs(&layout)`.

The markup specification is [`docs/markup.md`](docs/markup.md) (Japanese). Error messages
and most internal documentation are in Japanese.

## Development

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
BLESS=1 cargo test -p nekomoji-cli --test golden   # only when the change is intended
```

`nekomoji-bevy` is not covered by these commands because Bevy takes long to build; add `-p nekomoji-bevy` to check it.

Changes in each version are listed in [CHANGELOG.md](CHANGELOG.md) (Japanese).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

The demo font in `examples/web-demo/font.ttf` is a subset of Zen Maru Gothic, licensed under the
SIL Open Font License 1.1 ([`examples/web-demo/OFL.txt`](examples/web-demo/OFL.txt)).

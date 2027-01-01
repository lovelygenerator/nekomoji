//! でたらめなマークアップと設定を作る(頑健さのテストの入力)。
//!
//! コアの `tests/robustness.rs` と、`nekomoji-wgpu` の `tests/robustness.rs`(`#[path]` で読む)が
//! 同じ入力を使う。新しいタグを足したら、ここの断片にも足す。
//!
//! 乱数はシード付きの xorshift(外部依存なし)。

#![allow(dead_code)]

use nekomoji::{Align, Indent, Kinsoku, LayoutOptions, Writing};

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
}

/// 文字の断片。禁則に関わる文字・幅の違う文字・単独タグ・変数・エスケープを混ぜる。
pub const ATOMS: &[&str] = &[
    "あ",
    "漢",
    "ア",
    "ｱ",
    "a",
    "Z",
    "1",
    "１",
    "hello",
    "it's",
    " ",
    "　",
    "、",
    "。",
    "！",
    "？",
    "「",
    "」",
    "『",
    "』",
    "（",
    "）",
    "っ",
    "ャ",
    "ー",
    "…",
    "――",
    "〜",
    "🐈",
    "e\u{301}",
    "辻\u{E0100}",
    "葛\u{FE00}",
    "か\u{3099}",
    "\u{3099}",
    "\u{FE0F}",
    "\u{200D}",
    "👨\u{200D}👩\u{200D}👧",
    "👍\u{1F3FD}",
    "\u{1F1EF}\u{1F1F5}",
    "\u{1F1EF}",
    "1\u{FE0F}\u{20E3}",
    "[tcy]1\u{FE0F}\u{20E3}[/tcy]",
    "[ruby つじ]辻\u{E0100}[/ruby]",
    "\t",
    "\n",
    "\n\n",
    "[p]",
    "[l]",
    "[l][l]",
    "[icon a]",
    "[icon btn_b 2.5]",
    "abcdefghijklmnopqrstuvwxyz0123456789",
    "[br]",
    "[wait 0.1]",
    "[wait 0]",
    "[voice v1]",
    "[se s]",
    "[event e a b]",
    "[var name]",
    "[var missing]",
    "[var]",
    "[var a b]",
    "[ruby よ][var x][/ruby]",
    "[tcy][var x][/tcy]",
    "[[",
    "]]",
    "{",
    "}",
    "{name}",
    "[ruby めいきゅう]迷宮[/ruby]",
    "｜迷宮《めいきゅう》",
    "|親《よみ》|",
    "||《》|[b]|a《b》",
    "[ruby ちょうちょう]蝶[/ruby]",
    "[ruby a]bc[/ruby]",
];

/// 範囲タグ(開きと閉じ)。
pub const RANGES: &[(&str, &str)] = &[
    ("[color red]", "[/color]"),
    ("[color #ff00ff]", "[/color]"),
    ("[size 2]", "[/size]"),
    ("[size 0.5]", "[/size]"),
    ("[b]", "[/b]"),
    ("[i]", "[/i]"),
    ("[speed 3]", "[/speed]"),
    ("[speed 0.1]", "[/speed]"),
    ("[shake]", "[/shake]"),
    ("[wave 2]", "[/wave]"),
    ("[shake 1 0.8]", "[/shake]"),
    ("[glow]", "[/glow]"),
    ("[glow flicker 2]", "[/glow]"),
    ("[glow breathe 1 0.5]", "[/glow]"),
    ("[outline]", "[/outline]"),
    ("[outline #ffffff 0.12]", "[/outline]"),
    ("[shadow]", "[/shadow]"),
    ("[shadow gray -0.05 0.1]", "[/shadow]"),
    ("[wave 2 1]", "[/wave]"),
    ("[fade 1]", "[/fade]"),
    ("[neko hop]", "[/neko]"),
    ("[neko hop 2]", "[/neko]"),
    ("[sup]", "[/sup]"),
    ("[sub]", "[/sub]"),
    ("[s]", "[/s]"),
    ("[u]", "[/u]"),
    ("[em]", "[/em]"),
    ("[em ●]", "[/em]"),
    ("[mark a]", "[/mark]"),
    ("[mark 用語_1]", "[/mark]"),
    ("\n[align center]", "[/align]\n"),
    ("[br][align end]", "[/align][br]"),
    ("[blip]", "[/blip]"),
    ("[blip mike]", "[/blip]"),
    ("[blip off]", "[/blip]"),
    ("[font hand]", "[/font]"),
    ("[font 明朝_1]", "[/font]"),
];

/// 壊れた断片(エラーの経路を通す)。
pub const BROKEN: &[&str] = &[
    "[",
    "]",
    "{",
    "}",
    "[unknown]",
    "[/p]",
    "[size]",
    "[size -1]",
    "[speed 0]",
    "[ruby]",
    "[neko jump]",
    "[color]",
    "[/b]",
    "[ruby よみ]",
    "[mark]",
    "[mark a b]",
    "[b]",
    "[i] x",
    "[align]",
    "[align middle]",
    "あ[align center]",
    "[blip a b]",
    "[font]",
    "[font a b]",
];

pub fn random_markup(rng: &mut Rng, depth: usize, out: &mut String) {
    for _ in 0..rng.below(8) {
        match rng.below(20) {
            0 => out.push_str(BROKEN[rng.below(BROKEN.len())]),
            1..=4 if depth < 4 => {
                let (open, close) = RANGES[rng.below(RANGES.len())];
                out.push_str(open);
                random_markup(rng, depth + 1, out);
                out.push_str(close);
            }
            _ => out.push_str(ATOMS[rng.below(ATOMS.len())]),
        }
    }
}

pub fn random_source(rng: &mut Rng) -> String {
    let mut out = String::new();
    random_markup(rng, 0, &mut out);
    out
}

pub fn random_options(rng: &mut Rng) -> LayoutOptions {
    LayoutOptions::default()
        .writing(if rng.below(2) == 0 {
            Writing::Horizontal
        } else {
            Writing::Vertical
        })
        .max_width([0.1, 0.5, 1.0, 2.0, 3.5, 8.0, 40.0][rng.below(7)])
        .kinsoku(if rng.below(4) == 0 {
            Kinsoku::Off
        } else {
            Kinsoku::Standard
        })
        .hanging(rng.below(2) == 0)
        .max_lines([None, Some(1), Some(2), Some(5)][rng.below(4)])
        .punct_squeeze(rng.below(2) == 0)
        .latin_space([0.0, 0.25, 1.0][rng.below(3)])
        .justify(rng.below(2) == 0)
        .indent(
            Indent::default()
                .first([0.0, 1.0, 50.0][rng.below(3)])
                .rest([0.0, 0.5, -1.0][rng.below(3)])
                .bracket_first([0.0, 0.5, 1.0][rng.below(3)])
                .bracket_rest([0.0, 1.0, 3.0][rng.below(3)]),
        )
        .align([Align::Start, Align::Center, Align::End][rng.below(3)])
}

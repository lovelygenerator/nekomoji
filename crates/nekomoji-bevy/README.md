# nekomoji-bevy

*A [Bevy](https://bevy.org) adapter for [nekomoji](https://crates.io/crates/nekomoji), a Japanese text layout and reveal-effects library for games. The documentation is in Japanese.*

[nekomoji](https://crates.io/crates/nekomoji)(日本語テキストの配置と文字送りを計算するライブラリ)の結果を、Bevy の 2D で描くためのアダプタです。

テキストを 1 枚の 2D メッシュ(`Mesh2d`)と専用のマテリアルで描きます。Bevy のカメラ・重なりの順(`Transform` の `z`)・ほかのスプライトやメッシュと一緒に使えます。フォントは同梱しません。お使いの日本語フォントを渡してください。

| nekomoji-bevy | Bevy |
|---|---|
| 0.2 | 0.20 |

Rust 1.97.1 以上が必要です(Bevy 0.20 に合わせています)。

## 全体の流れ

```text
台本(タグ付きの文章)
   │  nekomoji       parse → Layout::build            … 何をどこに出すか(計算だけ)
   ▼
NekoText(Layout と Reveal を持つコンポーネント)
   │  nekomoji-bevy  NekomojiPlugin                   … 毎フレーム時間を進め、メッシュにする
   ▼
Mesh2d + NekoMaterial                                … Bevy の 2D として描かれる
```

| 仕事 | 誰がやるか |
|---|---|
| 窓・カメラ(`Camera2d`)・窓の板や背景・立ち絵 | あなた |
| 入力(クリック・キー)を受けて進める | あなた(`NekoText::press`) |
| ボイス・効果音の再生、場面の進行 | あなた(`NekoTextEvent` で知らせます) |
| 文字の配置・禁則・ルビ・文字送り・エフェクト | nekomoji |
| 時間を進める・字形のアトラス・メッシュ・描画 | nekomoji-bevy |

## 使い方

```toml
[dependencies]
nekomoji = { git = "https://github.com/lovelygenerator/nekomoji" }
nekomoji-bevy = { git = "https://github.com/lovelygenerator/nekomoji" }
bevy = "0.20"
```

crates.io にはまだ出していないので、リポジトリから使います。`nekomoji` も同じリポジトリのものにそろえてください(crates.io の `nekomoji` と混ぜると、型が別のものとして扱われます)。

```rust,ignore
use bevy::prelude::*;
use nekomoji::{parse, Layout, LayoutOptions, RevealOptions, Vars};
use nekomoji_bevy::{FontSet, NekoFonts, NekoScreenSpace, NekoText, NekomojiPlugin, TextWindow};

fn main() {
    // 1. フォントを開く(字の大きさは 32px)。同梱はしないので、バイト列を読んで渡す
    let bytes = std::fs::read("assets/fonts/your-font.ttf").unwrap();
    let fonts = FontSet::from_bytes(&bytes, 0, 32.0).unwrap();

    App::new()
        .add_plugins(DefaultPlugins)
        // 2. プラグインと、フォントのリソースを足す
        .add_plugins(NekomojiPlugin)
        .insert_resource(NekoFonts::new(fonts))
        .add_systems(Startup, setup)
        .add_systems(Update, click)
        .run();
}

fn setup(mut commands: Commands, fonts: Res<NekoFonts>) {
    commands.spawn(Camera2d);
    // 3. 窓(画面の左上が原点の px)から、組版の設定を作る
    let window = TextWindow::bottom([1280.0, 720.0], 200.0, 24.0, 32.0).padding(16.0);
    let opts = window.layout_options(LayoutOptions::default());
    // 4. 台本を配置して、テキストを置く
    let script = parse("[ruby めいきゅう]迷宮[/ruby]に文字を出す。[p]日本語の文字。").unwrap();
    let layout = Layout::build(&script, &fonts.fonts, &opts, &Vars::new());
    commands.spawn((
        NekoText::new(layout, RevealOptions::default()).in_window(&window),
        NekoScreenSpace, // 窓の座標(画面の左上が原点)をそのまま使う
    ));
}

// 5. クリックで、文字送りの途中なら残りを出し、入力待ちなら次へ進める
fn click(mouse: Res<ButtonInput<MouseButton>>, mut texts: Query<&mut NekoText>) {
    if mouse.just_pressed(MouseButton::Left) {
        for mut text in &mut texts {
            text.press();
        }
    }
}
```

窓を開く例は `examples/minimal.rs` にあります(`cargo run -p nekomoji-bevy --example minimal -- <日本語フォント>`)。

## 置くもの

| 型 | 役割 |
|---|---|
| `NekomojiPlugin` | 時間を進め(`Update`)、メッシュとアトラスの画像を作ります(`PostUpdate`) |
| `NekoFonts`(リソース) | フォント(`fonts`)とアトラス(`atlas`)。すべてのテキストが共有します |
| `NekoText`(コンポーネント) | テキスト 1 つ。`layout`・`reveal`・`placement`・`clip`・`paused` |
| `NekoScreenSpace`(コンポーネント) | テキストの位置を、主な窓の左上に合わせる印 |
| `NekoTextEvent`(メッセージ) | 文字送りの出来事(ボイス・効果音・入力待ち・終了など) |

### 座標

- `NekoText` のエンティティの位置が、配置(`Placement::origin`)の `[0, 0]` です。文字はそこから右・下へ並びます(縦書きは `TextWindow` に `.vertical()` を付けると、起点が右上になります)。`Placement` の既定の起点は `[32, 32]` です
- 画面の左上を原点にしたいとき(メッセージ窓など)は `NekoScreenSpace` を付けます。動かしていない既定の `Camera2d` を前提に、毎フレーム窓の左上へ置きます
- 単位は Bevy の論理ピクセルです。高解像度の画面でくっきり出したいときは、フォントを「字の大きさ × 倍率」で作り、`Transform` の大きさを「1 / 倍率」にします
- 重なりの順は `Transform` の `z` で決まります。窓の板より手前にするには、板より大きな `z` を付けます

### 窓の外を切る

`NekoText::in_window(&window)` は、窓の矩形の外を描きません(`NekoText::clip`。`with_clip` で好きな矩形にもできます)。Bevy の 2D メッシュにはシザー矩形が無いので、マテリアルの中で切っています。エンティティを回しているときは、回す前の矩形を囲む範囲で切ります。

### 入力と出来事

```rust,ignore
fn events(mut reader: MessageReader<NekoTextEvent>) {
    for message in reader.read() {
        match &message.event {
            TextEvent::Voice(id) | TextEvent::Se(id) => { /* 音を鳴らす */ }
            TextEvent::WaitInput | TextEvent::WaitClick => { /* 入力待ちの印を出す */ }
            _ => {}
        }
    }
}
```

`NekoText::press` で飛ばしたあいだの出来事は、メッセージにはならず `press` の戻り値で返ります。時間を自分で進めたいときは `NekoText::paused` を真にして、`reveal.advance(dt)` を呼びます。

### 窓の大きさが変わったとき

`WindowResized` を受けて、窓(`TextWindow`)と配置を作り直し、`NekoText::relayout` に渡します。文字送りは、ページ割りが変わっても同じ文字から続き、猫モードは新しい配置で作り直されます。

```rust,ignore
let layout = Layout::build(&script, &fonts.fonts, &window.layout_options(LayoutOptions::default()), &vars);
text.relayout(layout, RevealOptions::default());
text.placement = window.placement(text.placement.clone());
text.clip = Some(window.rect);
```

### 書体・アイコン・カーソル・猫モード

- 書体の切り替え `[font 名前]` と太字・斜体: フォントを開くときに `FontSet::with_face("名前", バイト列, 0)`・`with_variant(None, FaceStyle::Bold, バイト列, 0)` で足します。太字・斜体の書体が無ければ、普通の字形を太らせる・傾けて描きます
- 文中のアイコン `[icon id]`: `fonts.atlas.icons_mut().insert("id", 幅, 高さ, &rgba)` で RGBA の絵を登録します。未登録の ID は `NekoTextRender::missing_icons` で分かります
- 入力待ちのカーソル: `Placement::default().cursor_icon("id")` で、登録したアイコンを描きます
- 猫モード: `NekoText::with_neko(NekoMode::default())`

## nekomoji-wgpu との違い

フォント・アトラス・四角形の組み立ては `nekomoji-wgpu` と同じもの(`nekomoji-render`)を使うので、配置と字形は同じです。違うのは次の点です。

- 色: `#rrggbb` の色はそのまま画面に出ますが、半透明の重なり(フェード・発光・影・字の縁のなめらかな部分)は Bevy の線形の色で合成されるので、`nekomoji-wgpu` より少し明るく見えます
- 確認用の重ね描き(`build_overlay`)は、まだ描けません
- カメラのトーンマッピングを使うと、文字の色にもかかります(`Camera2d` の既定はかかりません)

## うまくいかないとき

| こうなる | 見るところ |
|---|---|
| 何も出ない | `NekoFonts` のリソースを入れたか・`Camera2d` があるか・起点(`Placement::origin`)が画面の中か |
| 画面の中央から始まる | `NekoScreenSpace` を付けると、画面の左上が原点になる |
| 字が豆腐・空白になる | フォントにその字が無い。`FontSet::with_fallback` で代わりのフォントを足す |
| 板の後ろに隠れる | `Transform` の `z` を板より大きくする |
| 字がぼやける | 高解像度の画面。「座標」の倍率の項を見る |

## ライセンス

MIT OR Apache-2.0

# nekomoji-render

*The GPU-independent base shared by the rendering adapters of [nekomoji](https://crates.io/crates/nekomoji) (fonts, glyph atlas, quads). The documentation is in Japanese.*

[nekomoji](https://crates.io/crates/nekomoji)(日本語テキストの配置と文字送りを計算するライブラリ)の結果を画面に出すための、GPU に触れない土台です。描画アダプタ(`nekomoji-wgpu`・`nekomoji-bevy`)が共有します。

ふつうは描画アダプタのほうを使ってください。アダプタがこのクレートの型を同じ名前で再公開しています。自分のエンジン向けのアダプタを書くときに、このクレートを直接使えます。

## 持っているもの

| モジュール | 内容 |
|---|---|
| `font` | フォントを開く(`FontSet`)。送り幅(コアの `FontMetrics`)・字形のラスタライズ・代わりのフォントの連鎖・名前つきの書体・太字と斜体・縦書き用の字形・仮名の詰め |
| `atlas` | 動的なグリフのアトラス(R8。出てきた文字だけを置く)。転送する分は `Atlas::take_uploads` で取り出す |
| `icon` | 文中のアイコン `[icon]` の絵(RGBA)のアトラス |
| `quads` | `Layout` と `Reveal` から画面の四角形 `Quad` を作る(`build_quads_into`・`build_neko_quads_into`)。配置は `Placement` |
| `overlay` | 確認用の重ね描き(行・字の枠・ルビ・カーソル)と、矩形の塗り・枠 |
| `window` | 文字を出す窓 `TextWindow`(画面の矩形から、幅・行数・起点・シザー矩形を作る) |

## アダプタを書くとき

1. `FontSet` と `Atlas` を作り、`Layout`・`Reveal` はコアで作ります
2. 毎フレーム `build_quads_into` で `Built`(`Vec<Quad>`)にします。`Built::overflow` が真なら `Atlas::make_room` で大きくして組み直します
3. `Atlas::take_uploads`(R8)と `Atlas::icons_mut().take_uploads()`(RGBA)を、同じ大きさのテクスチャの同じ位置へ写します。`Atlas::size` が変わったらテクスチャを作り直します
4. `Quad` を描きます。`pos`・`size` は画面の px(左上が原点、y は下向き)、`uv_min`・`uv_max` はアトラスの中の位置、`color` は `#rrggbb` をそのまま 0〜1 にした値と不透明度、`extra[0]` は中心を軸にした回転(ラジアン)、`extra[1]` が 1 ならアイコンの絵です。字形はカバレッジ(R)を不透明度に掛け、後ろから順にアルファ合成します

## ライセンス

MIT OR Apache-2.0

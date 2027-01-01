//! GPU(ソフトウェア実装でも可)があれば、Bevy で画面外の画像へ描いて読み戻す。無ければ抜ける。
//!
//! `NEKOMOJI_BEVY_PNG=<ディレクトリ>` を付けると、描いた画面を PNG に書き出す(目で確かめる用)。
//! GPU が無い環境では飛ばしたことを出力して抜け、`NEKOMOJI_REQUIRE_GPU=1` では失敗する。
//!
//! Bevy は、シェーダーの読み込みとパイプラインのコンパイルを別のスレッドで進め、終わっていない
//! メッシュはそのフレームでは描かない。速い GPU ではフレームのほうが先に進むので、決まった数の
//! フレームを進めただけでは、板や文字が描かれないまま読み戻すことがある。ここでは、コンパイルを
//! その場で行わせ、待っているパイプラインが無くなるまで時間を止めて回してから読み戻す(`settle`)。

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{PipelineCache, TextureFormat, TextureUsages};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use nekomoji::{parse, Layout, LayoutOptions, RevealOptions, Vars};
use nekomoji_bevy::{FontSet, NekoFonts, NekoText, NekomojiPlugin, Placement, TextWindow};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const FONT: &[u8] = include_bytes!("../../../examples/web-demo/font.ttf");
const W: u32 = 320;
const H: u32 = 160;
/// `settle` が待つフレームの数の上限(待ちがあるあいだは 1 フレームごとに 1 ミリ秒休む)。
const SETTLE_LIMIT: usize = 5000;

/// 画面外に描くアプリ。カメラは W×H の画像へ描き、毎フレーム読み戻して `frame` に入れる。
struct Offscreen {
    app: App,
    frame: Arc<Mutex<Option<Vec<u8>>>>,
}

fn require_gpu() -> bool {
    std::env::var("NEKOMOJI_REQUIRE_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// アプリを作る。GPU が無ければ飛ばしたことを出力して `None`。
fn offscreen(background: Color) -> Option<Offscreen> {
    let built = std::panic::catch_unwind(|| {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                // パイプラインをその場でコンパイルする(別のスレッドに任せない)
                .set(RenderPlugin {
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                // 描画を同じスレッドで回す(フレームがずれない。描画側の世界を `settle` から見られる)
                .disable::<PipelinedRenderingPlugin>()
                .disable::<WinitPlugin>(),
        )
        .add_plugins(NekomojiPlugin)
        .insert_resource(ClearColor(background))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .insert_resource(NekoFonts::new(FontSet::from_bytes(FONT, 0, 32.0).unwrap()));
        app.finish();
        app.cleanup();
        app
    });
    let mut app = match built {
        Ok(app) => app,
        Err(_) => {
            assert!(
                !require_gpu(),
                "Bevy の描画を始められない(NEKOMOJI_REQUIRE_GPU があるので飛ばさない)"
            );
            eprintln!("GPU が無いので省略");
            return None;
        }
    };

    let mut target = Image::new_target_texture(W, H, TextureFormat::Rgba8UnormSrgb, None);
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    let frame = Arc::new(Mutex::new(None));
    let sink = frame.clone();
    app.world_mut()
        .spawn((Camera2d, RenderTarget::Image(target.clone().into())));
    app.world_mut()
        .spawn(Readback::texture(target))
        .observe(move |event: On<ReadbackComplete>| {
            *sink.lock().unwrap() = Some(event.data.clone());
        });
    Some(Offscreen { app, frame })
}

impl Offscreen {
    fn layout(&self, source: &str, opts: &LayoutOptions) -> Layout {
        let script = parse(source).unwrap();
        let fonts = self.app.world().resource::<NekoFonts>();
        Layout::build(&script, &fonts.fonts, opts, &Vars::new())
    }

    /// 画面の左上を原点にしてテキストを置く(カメラは画面の中央が原点なので、左上へずらす)。
    fn spawn(&mut self, text: NekoText, z: f32) -> Entity {
        let at = Transform::from_xyz(-(W as f32) * 0.5, H as f32 * 0.5, z);
        self.app.world_mut().spawn((text, at)).id()
    }

    /// 待っているパイプライン(シェーダーの読み込み待ちを含む)の数。
    fn waiting_pipelines(&self) -> usize {
        self.app
            .sub_app(RenderApp)
            .world()
            .resource::<PipelineCache>()
            .waiting_pipelines()
            .count()
    }

    /// 時間を止めたまま、置いたものが全部描けるようになるまで回す。
    /// パイプラインは、メッシュが最初に描画側へ渡ったフレームで並ぶので、何フレームか続けて
    /// 待ちが無いことを確かめる。
    fn settle(&mut self) {
        self.app.world_mut().resource_mut::<Time<Virtual>>().pause();
        let mut quiet = 0;
        for _ in 0..SETTLE_LIMIT {
            self.app.update();
            if self.waiting_pipelines() == 0 {
                quiet += 1;
                if quiet >= 4 {
                    break;
                }
            } else {
                quiet = 0;
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(quiet >= 4, "パイプラインの準備が終わらない");
        self.app
            .world_mut()
            .resource_mut::<Time<Virtual>>()
            .unpause();
    }

    /// `frames` フレーム進め、最後に読み戻した画面(RGBA。行は W×4 バイト)を返す。
    fn run(&mut self, frames: usize, name: &str) -> Vec<u8> {
        self.settle();
        for _ in 0..frames {
            self.app.update();
        }
        // 途中で増えたもの(後から登録した絵など)も描けるようにしてから読み戻す
        self.settle();
        // 読み戻しは描いた後のフレームで届く
        *self.frame.lock().unwrap() = None;
        for _ in 0..8 {
            self.app.update();
        }
        let data = self
            .frame
            .lock()
            .unwrap()
            .take()
            .expect("読み戻しが届かない");
        // 行が詰め物つきで届くことがあるので、W×4 バイトずつに切り出す
        let stride = data.len() / H as usize;
        let mut out = Vec::with_capacity((W * H * 4) as usize);
        for row in data.chunks(stride) {
            out.extend_from_slice(&row[..(W * 4) as usize]);
        }
        if let Ok(dir) = std::env::var("NEKOMOJI_BEVY_PNG") {
            let path = std::path::Path::new(&dir).join(format!("{name}.png"));
            let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
            let mut encoder = png::Encoder::new(file, W, H);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&out)
                .unwrap();
            eprintln!("{} に書き出した", path.display());
        }
        out
    }
}

fn pixel(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

/// 矩形の中で `pred` に合う画素の数。
fn count(frame: &[u8], rect: [u32; 4], pred: impl Fn([u8; 4]) -> bool) -> usize {
    let [x0, y0, w, h] = rect;
    (y0..y0 + h)
        .flat_map(|y| (x0..x0 + w).map(move |x| (x, y)))
        .filter(|&(x, y)| pred(pixel(frame, x, y)))
        .count()
}

#[test]
fn 文字が指定した色のまま画面の左上から描かれる() {
    let Some(mut off) = offscreen(Color::BLACK) else {
        return;
    };
    let layout = off.layout(
        "[color #ff0000]日本語[/color]の[ruby もじ]文字[/ruby]",
        &LayoutOptions::default(),
    );
    off.spawn(
        NekoText::new(layout, RevealOptions::default())
            .with_placement(Placement::default().origin([16.0, 16.0])),
        0.0,
    );
    let frame = off.run(30, "color");
    // 赤い字は #ff0000 のまま出る(線形にして渡し、sRGB の画面へ戻る)。字の芯の画素を数える
    let red = |p: [u8; 4]| p[0] > 250 && p[1] < 5 && p[2] < 5;
    let white = |p: [u8; 4]| p[0] > 250 && p[1] > 250 && p[2] > 250;
    let left = [16, 16, 96, 64];
    let right = [112, 16, 96, 64];
    assert!(count(&frame, left, red) > 150, "赤い字が無い");
    assert_eq!(count(&frame, left, white), 0, "赤い字の所に白がある");
    assert!(count(&frame, right, white) > 150, "白い字が無い");
    assert_eq!(count(&frame, right, red), 0, "白い字の所に赤がある");
    // 字の下の半分と右の端には何も無い
    let ink = |p: [u8; 4]| p[0] > 8 || p[1] > 8 || p[2] > 8;
    assert_eq!(count(&frame, [0, 96, W, H - 96], ink), 0);
    assert_eq!(count(&frame, [240, 0, W - 240, H], ink), 0);
}

#[test]
fn 窓の外へはみ出した字は描かれない() {
    let Some(mut off) = offscreen(Color::BLACK) else {
        return;
    };
    // 幅 4 文字・高さ 1 行ぶんの窓に、2 行になる文を入れる(2 行目は窓の外)
    let window = TextWindow::new([32.0, 24.0, 144.0, 56.0], 32.0).padding(8.0);
    let opts = window
        .layout_options(LayoutOptions::default())
        .max_lines(None);
    let layout = off.layout("日本語の文字を出す。", &opts);
    off.spawn(
        NekoText::new(layout, RevealOptions::default()).in_window(&window),
        0.0,
    );
    let frame = off.run(30, "clip");
    let ink = |p: [u8; 4]| p[0] > 8;
    assert!(
        count(&frame, [32, 24, 144, 56], ink) > 300,
        "窓の中に字が無い"
    );
    // 窓の下・左右には何も無い
    assert_eq!(
        count(&frame, [0, 81, W, H - 81], ink),
        0,
        "窓の下に字がある"
    );
    assert_eq!(count(&frame, [177, 0, W - 177, H], ink), 0);
    assert_eq!(count(&frame, [0, 0, 31, H], ink), 0);
}

#[test]
fn 重なりの順は_z_で決まり背景の上にアルファ合成される() {
    let Some(mut off) = offscreen(Color::srgb_u8(0, 0, 128)) else {
        return;
    };
    let place = Placement::default().origin([16.0, 16.0]);
    let back = off.layout("[color #00ff00]■■■[/color]", &LayoutOptions::default());
    let front = off.layout("[color #ff0000]■[/color]", &LayoutOptions::default());
    off.spawn(
        NekoText::new(back, RevealOptions::default()).with_placement(place.clone()),
        0.0,
    );
    off.spawn(
        NekoText::new(front, RevealOptions::default()).with_placement(place),
        1.0,
    );
    let frame = off.run(30, "order");
    let red = |p: [u8; 4]| p[0] > 250 && p[1] < 5;
    let green = |p: [u8; 4]| p[1] > 250 && p[0] < 5;
    let blue = |p: [u8; 4]| p == [0, 0, 128, 255];
    // 1 文字目は手前の赤、2〜3 文字目は奥の緑、まわりは背景のまま
    assert!(count(&frame, [16, 16, 32, 64], red) > 300);
    assert_eq!(
        count(&frame, [20, 16, 24, 64], green),
        0,
        "奥の字が手前に出ている"
    );
    assert!(count(&frame, [48, 16, 64, 64], green) > 600);
    assert_eq!(count(&frame, [160, 0, 160, H], blue), 160 * H as usize);
}

#[test]
fn 後から登録したアイコンの絵が色のまま出る() {
    let Some(mut off) = offscreen(Color::BLACK) else {
        return;
    };
    let layout = off.layout("日[icon gem]本", &LayoutOptions::default());
    off.spawn(
        NekoText::new(layout, RevealOptions::default())
            .with_placement(Placement::default().origin([16.0, 16.0])),
        0.0,
    );
    // 絵が無いあいだは、場所だけ空く
    let frame = off.run(20, "icon_missing");
    let ink = |p: [u8; 4]| p[0] > 8 || p[1] > 8 || p[2] > 8;
    assert_eq!(count(&frame, [50, 16, 28, 64], ink), 0);
    // 8×8 の 1 色の絵(#0080ff)を登録すると、次のフレームから字の枠に出る
    let rgba: Vec<u8> = [0, 128, 255, 255].repeat(64);
    off.app
        .world_mut()
        .resource_mut::<NekoFonts>()
        .atlas
        .icons_mut()
        .insert("gem", 8, 8, &rgba)
        .unwrap();
    let frame = off.run(5, "icon");
    let gem = |p: [u8; 4]| p[0] < 3 && (126..=130).contains(&p[1]) && p[2] > 252;
    assert!(
        count(&frame, [48, 16, 32, 64], gem) > 400,
        "アイコンの色が出ていない"
    );
    // 字は白のまま
    let white = |p: [u8; 4]| p[0] > 200 && p[1] > 200 && p[2] > 200;
    assert!(count(&frame, [16, 16, 32, 64], white) > 50);
    assert!(count(&frame, [80, 16, 32, 64], white) > 50);
}

#[test]
fn 縦書きと縁取りと影を描ける() {
    let Some(mut off) = offscreen(Color::srgb_u8(40, 40, 60)) else {
        return;
    };
    let window = TextWindow::new([160.0, 8.0, 152.0, 144.0], 32.0)
        .padding(8.0)
        .vertical();
    let layout = off.layout(
        "[outline #ff0000 0.1]日本[/outline][shadow #000000 0.1 0.1]語の[/shadow]文字",
        &window.layout_options(LayoutOptions::default()),
    );
    off.spawn(
        NekoText::new(layout, RevealOptions::default()).in_window(&window),
        0.0,
    );
    let frame = off.run(40, "vertical");
    // 右端の行が上から下へ並ぶ: 窓の右の列に、縁取りの赤・影・字の白がある
    let column = [256, 8, 56, 144];
    let red = |p: [u8; 4]| p[0] > 200 && p[1] < 40 && p[2] < 40;
    // 影は背景(40, 40, 60)より暗い
    let black = |p: [u8; 4]| p[0] < 25 && p[1] < 25 && p[2] < 35;
    let white = |p: [u8; 4]| p[0] > 200 && p[1] > 200 && p[2] > 200;
    assert!(count(&frame, column, red) > 100, "縁取りが無い");
    assert!(count(&frame, column, black) > 30, "影が無い");
    assert!(count(&frame, column, white) > 150, "字が無い");
    // 縁取りは 1〜2 文字目(上)だけ
    assert_eq!(count(&frame, [256, 88, 56, 64], red), 0);
    // 窓の左の外には何も描かれない
    let bg = |p: [u8; 4]| p == [40, 40, 60, 255];
    assert_eq!(count(&frame, [0, 0, 160, H], bg), 160 * H as usize);
}

#[test]
fn 発光と不透明度のある字を描ける() {
    let Some(mut off) = offscreen(Color::srgb_u8(20, 20, 40)) else {
        return;
    };
    let layout = off.layout(
        "[color #40c0ff][glow breathe 1.5]青い光[/glow][/color][fade 3]文字[/fade]",
        &LayoutOptions::default(),
    );
    off.spawn(
        NekoText::new(layout, RevealOptions::default())
            .with_placement(Placement::default().origin([16.0, 16.0])),
        0.0,
    );
    let frame = off.run(12, "glow");
    // 字のまわりに、背景より青く明るい光がにじむ
    let glow = |p: [u8; 4]| p[2] > 70 && p[2] < 250 && p[2] > p[0];
    assert!(count(&frame, [8, 8, 112, 72], glow) > 300, "光が無い");
}

#[test]
fn ほかの_2d_のメッシュの手前に文字が出る() {
    let Some(mut off) = offscreen(Color::BLACK) else {
        return;
    };
    // 窓の板(半透明の青)を z = 0、文字を z = 1 に置く
    let mesh = off
        .app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::default());
    let material = off
        .app
        .world_mut()
        .resource_mut::<Assets<ColorMaterial>>()
        .add(Color::srgba_u8(0, 0, 255, 128));
    off.app.world_mut().spawn((
        Mesh2d(mesh),
        MeshMaterial2d(material),
        Transform::from_xyz(-60.0, 30.0, 0.0).with_scale(Vec3::new(160.0, 80.0, 1.0)),
    ));
    let layout = off.layout("日本語", &LayoutOptions::default());
    off.spawn(
        NekoText::new(layout, RevealOptions::default())
            .with_placement(Placement::default().origin([32.0, 24.0])),
        1.0,
    );
    let frame = off.run(30, "panel");
    // 板は画面の x 20〜180・y 10〜90。その中に、板の色と、板に隠れていない白い字がある
    let panel = |p: [u8; 4]| p[0] < 5 && p[1] < 5 && p[2] > 100;
    let white = |p: [u8; 4]| p[0] > 200 && p[1] > 200 && p[2] > 200;
    assert!(count(&frame, [20, 10, 160, 80], panel) > 8000, "板が無い");
    assert!(
        count(&frame, [32, 24, 96, 64], white) > 150,
        "字が板に隠れている"
    );
    assert_eq!(count(&frame, [190, 0, 130, H], panel), 0);
}

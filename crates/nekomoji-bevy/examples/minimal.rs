//! Bevy で窓を開いて、画面の下のメッセージ窓に文字を出す最小の例。
//!
//! ```text
//! cargo run -p nekomoji-bevy --example minimal [-- <日本語フォント>]
//! ```
//!
//! クリック(か Space・Enter)で、文字送りの途中なら残りを出し、入力待ちなら次へ進む。Esc で終わる。
//! フォントは 引数 → `NEKOMOJI_FONT` → `assets/fonts/ZenMaruGothic-Regular.ttf`
//! (`nekomoji-wgpu` の例が取ってくるフォント)の順に探す。
//!
//! お使いのゲームに組み込むときの出発点にするための短い例。窓の板は Bevy のメッシュで描き、
//! 文字はその手前(`z` が大きいほう)に置いている。

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowResized};
use nekomoji::{parse, Layout, LayoutOptions, RevealOptions, Script, TextEvent, Vars};
use nekomoji_bevy::{
    FontSet, NekoFonts, NekoScreenSpace, NekoText, NekoTextEvent, NekomojiPlugin, TextWindow,
};

/// 字の大きさ(Bevy の論理ピクセル)
const FONT_PX: f32 = 32.0;

const SCENE: &str = "[ruby めいきゅう]迷宮[/ruby]の奥で、[var name]は振り返った。[l]\
[shake 2 1.5]――誰だっ！[/shake][p]\
[speed 0.5]……そこにいるのは、[wave]ミケ[/wave]か。[/speed][p]\
[color #66ccff][glow breathe]青い光[/glow][/color]が灯った。Esc で終わり。";

/// 場面の台本と変数。窓の大きさが変わったら、ここから組み直す。
#[derive(Resource)]
struct Scene {
    script: Script,
    vars: Vars,
}

/// メッセージ窓の板(文字の後ろに描く四角形)。
#[derive(Component)]
struct Panel;

fn main() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("NEKOMOJI_FONT").ok())
        .unwrap_or_else(|| "assets/fonts/ZenMaruGothic-Regular.ttf".into());
    let bytes = std::fs::read(&path).map_err(|e| {
        format!("フォント {path} を読めない: {e}(引数か NEKOMOJI_FONT で日本語フォントを渡す)")
    })?;
    // 1. フォントを開く。字の大きさは、窓(TextWindow)にも同じ値を渡す
    let fonts = FontSet::from_bytes(&bytes, 0, FONT_PX)?;
    let script = parse(SCENE).map_err(|e| e.to_string())?;
    let mut vars = Vars::new();
    vars.insert("name".into(), "ミケ".into());

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "nekomoji-bevy minimal".into(),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        // 2. プラグインと、フォントのリソースを足す
        .add_plugins(NekomojiPlugin)
        .insert_resource(NekoFonts::new(fonts))
        .insert_resource(Scene { script, vars })
        .insert_resource(ClearColor(Color::srgb_u8(24, 24, 40)))
        .add_systems(Startup, setup)
        .add_systems(Update, (input, events, resized))
        .run();
    Ok(())
}

/// 画面の下のメッセージ窓。画面の左上が原点の px(`y` は下向き)で決める。
fn window_for(screen: Vec2) -> TextWindow {
    TextWindow::bottom([screen.x, screen.y], 200.0, 24.0, FONT_PX).padding(16.0)
}

/// 窓の板の位置と大きさ(Bevy の 2D は画面の中央が原点で、`y` は上向き)。
fn panel_transform(window: &TextWindow, screen: Vec2) -> Transform {
    let [x, y, w, h] = window.rect;
    Transform::from_xyz(
        x + w * 0.5 - screen.x * 0.5,
        screen.y * 0.5 - (y + h * 0.5),
        0.0,
    )
    .with_scale(Vec3::new(w, h, 1.0))
}

fn setup(
    mut commands: Commands,
    scene: Res<Scene>,
    fonts: Res<NekoFonts>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn(Camera2d);
    let screen = windows
        .single()
        .map(|w| w.size())
        .unwrap_or(Vec2::new(1280.0, 720.0));
    // 3. 窓から、組版の設定を作る
    let window = window_for(screen);
    let opts = window.layout_options(LayoutOptions::default());
    // 4. 場面を配置して、テキストを置く。NekoScreenSpace で、窓の座標(画面の左上が原点)をそのまま使う
    let layout = Layout::build(&scene.script, &fonts.fonts, &opts, &scene.vars);
    commands.spawn((
        NekoText::new(layout, RevealOptions::default()).in_window(&window),
        NekoScreenSpace,
        // 板(z = 0)より手前
        Transform::from_xyz(0.0, 0.0, 1.0),
    ));
    commands.spawn((
        Panel,
        Mesh2d(meshes.add(Rectangle::default())),
        MeshMaterial2d(materials.add(Color::srgba_u8(0, 0, 0, 160))),
        panel_transform(&window, screen),
    ));
}

/// 5. 時間を進めるのはプラグインがする。ここでは入力だけを受ける。
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut texts: Query<&mut NekoText>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    if mouse.just_pressed(MouseButton::Left)
        || keys.any_just_pressed([KeyCode::Space, KeyCode::Enter])
    {
        for mut text in &mut texts {
            text.press();
        }
    }
}

/// 6. 出てきた出来事はゲーム側で処理する(ここでは表示するだけ)。
fn events(mut reader: MessageReader<NekoTextEvent>) {
    for message in reader.read() {
        match &message.event {
            TextEvent::Voice(id) | TextEvent::Se(id) | TextEvent::Blip(id) => info!("音: {id}"),
            TextEvent::Custom { name, args } => info!("イベント: {name} {args:?}"),
            TextEvent::Finished => info!("すべて表示した"),
            _ => {}
        }
    }
}

/// 7. 窓の大きさが変わったら、窓と配置を作り直す(文字送りは同じところから続く)。
fn resized(
    mut reader: MessageReader<WindowResized>,
    scene: Res<Scene>,
    fonts: Res<NekoFonts>,
    mut texts: Query<&mut NekoText>,
    mut panels: Query<&mut Transform, With<Panel>>,
) {
    let Some(size) = reader.read().last() else {
        return;
    };
    let screen = Vec2::new(size.width, size.height);
    let window = window_for(screen);
    let opts = window.layout_options(LayoutOptions::default());
    for mut text in &mut texts {
        let layout = Layout::build(&scene.script, &fonts.fonts, &opts, &scene.vars);
        text.relayout(layout, RevealOptions::default());
        text.placement = window.placement(text.placement.clone());
        text.clip = Some(window.rect);
    }
    for mut transform in &mut panels {
        *transform = panel_transform(&window, screen);
    }
}

//! README の「使い方」の全体。README の断片はここから抜き出したもので、ここが通れば
//! 手順どおりに組んだものが動く(窓と GPU は使わない)。README を変えたら、ここも同じに直す。

use bevy::asset::AssetPlugin;
use bevy::image::ImagePlugin;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::mesh::MeshPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use nekomoji::{parse, Layout, LayoutOptions, RevealOptions, TextEvent, Vars};
use nekomoji_bevy::{
    FontSet, NekoFonts, NekoScreenSpace, NekoText, NekoTextEvent, NekomojiPlugin, TextWindow,
};
use std::time::Duration;

const FONT: &[u8] = include_bytes!("../../../examples/web-demo/font.ttf");

/// 出来事を数える(README では音を鳴らす・印を出す所)。
#[derive(Resource, Default)]
struct Seen {
    waits: usize,
    finished: bool,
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

fn events(mut reader: MessageReader<NekoTextEvent>, mut seen: ResMut<Seen>) {
    for message in reader.read() {
        match &message.event {
            TextEvent::Voice(_id) | TextEvent::Se(_id) => { /* 音を鳴らす */ }
            TextEvent::WaitInput | TextEvent::WaitClick => seen.waits += 1,
            TextEvent::Finished => seen.finished = true,
            _ => {}
        }
    }
}

/// 窓の大きさが変わったとき(README の「窓の大きさが変わったとき」)。
fn resize(app: &mut App, screen: [f32; 2]) {
    let window = TextWindow::bottom(screen, 200.0, 24.0, 32.0).padding(16.0);
    let script = parse("[ruby めいきゅう]迷宮[/ruby]に文字を出す。[p]日本語の文字。").unwrap();
    let vars = Vars::new();
    let world = app.world_mut();
    let layout = {
        let fonts = world.resource::<NekoFonts>();
        Layout::build(
            &script,
            &fonts.fonts,
            &window.layout_options(LayoutOptions::default()),
            &vars,
        )
    };
    let mut texts = world.query::<&mut NekoText>();
    let mut text = texts.single_mut(world).unwrap();
    text.relayout(layout, RevealOptions::default());
    text.placement = window.placement(text.placement.clone());
    text.clip = Some(window.rect);
}

#[test]
fn 手順どおりに組むと文字が出てクリックで進む() {
    // 1. フォントを開く(字の大きさは 32px)
    let fonts = FontSet::from_bytes(FONT, 0, 32.0).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        TransformPlugin,
        ImagePlugin::default(),
        MeshPlugin,
        InputPlugin,
    ))
    // 2. プラグインと、フォントのリソースを足す
    .add_plugins(NekomojiPlugin)
    .insert_resource(NekoFonts::new(fonts))
    .init_resource::<Seen>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )))
    .add_systems(Startup, setup)
    .add_systems(Update, (click, events));

    let quads = |app: &mut App| {
        let mut q = app.world_mut().query::<&nekomoji_bevy::NekoTextRender>();
        q.single(app.world()).unwrap().quads().len()
    };
    // 窓が無いので、マウスの入力をメッセージで入れる
    let press = |app: &mut App| {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(MouseButtonInput {
                button: MouseButton::Left,
                state,
                window: Entity::PLACEHOLDER,
            });
            app.update();
        }
    };

    app.update();
    app.update();
    let few = quads(&mut app);
    // 文字送りの途中のクリック: 残りを出して入力待ちになる
    press(&mut app);
    assert!(quads(&mut app) > few, "クリックで残りが出ない");
    let mut texts = app.world_mut().query::<&NekoText>();
    assert!(texts.single(app.world()).unwrap().reveal.is_waiting());
    assert_eq!(
        app.world().resource::<Seen>().waits,
        0,
        "飛ばした出来事は press が返す"
    );
    // 入力待ちのクリック: 次のページへ
    press(&mut app);
    for _ in 0..30 {
        app.update();
    }
    let mut texts = app.world_mut().query::<&NekoText>();
    assert_eq!(texts.single(app.world()).unwrap().reveal.page(), 1);
    let seen = app.world().resource::<Seen>();
    assert!(seen.finished, "最後まで出ていない");

    // 窓の大きさが変わっても、同じページのまま組み直せる
    resize(&mut app, [640.0, 360.0]);
    app.update();
    let mut texts = app.world_mut().query::<&NekoText>();
    let text = texts.single(app.world()).unwrap();
    assert_eq!(text.reveal.page(), 1);
    assert_eq!(text.clip, Some([24.0, 136.0, 592.0, 200.0]));
    assert!(quads(&mut app) > 0);
}

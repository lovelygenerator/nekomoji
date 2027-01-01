//! GPU も窓も無しで、プラグインがメッシュ・画像・マテリアル・出来事を作ることを確かめる。
//! フォントはリポジトリのサブセット(`examples/web-demo/font.ttf`)なので、どの環境でも動く。

use bevy::asset::AssetPlugin;
use bevy::image::ImagePlugin;
use bevy::mesh::{MeshPlugin, VertexAttributeValues};
use bevy::prelude::*;
use bevy::sprite_render::MeshMaterial2d;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, WindowResolution};
use nekomoji::{parse, Layout, LayoutOptions, NekoMode, RevealOptions, TextEvent, Vars};
use nekomoji_bevy::material::NO_CLIP;
use nekomoji_bevy::{
    FontSet, NekoFonts, NekoMaterial, NekoScreenSpace, NekoText, NekoTextEvent, NekoTextRender,
    NekomojiPlugin, TextWindow,
};
use std::time::Duration;

const FONT: &[u8] = include_bytes!("../../../examples/web-demo/font.ttf");

/// 窓も GPU も無いアプリ。1 回の `update` で 0.1 秒進む。
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        TransformPlugin,
        ImagePlugin::default(),
        MeshPlugin,
        NekomojiPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )))
    .insert_resource(NekoFonts::new(FontSet::from_bytes(FONT, 0, 32.0).unwrap()));
    app
}

fn layout(app: &App, source: &str, opts: &LayoutOptions) -> Layout {
    let script = parse(source).unwrap();
    let fonts = app.world().resource::<NekoFonts>();
    Layout::build(&script, &fonts.fonts, opts, &Vars::new())
}

fn spawn(app: &mut App, source: &str) -> Entity {
    let layout = layout(app, source, &LayoutOptions::default());
    app.world_mut()
        .spawn(NekoText::new(layout, RevealOptions::default()))
        .id()
}

fn vertex_count(app: &App, entity: Entity) -> usize {
    let handle = &app.world().get::<Mesh2d>(entity).unwrap().0;
    let mesh = app.world().resource::<Assets<Mesh>>().get(handle).unwrap();
    mesh.count_vertices()
}

#[test]
fn テキストを置くとメッシュとマテリアルが付き文字送りで頂点が増える() {
    let mut app = app();
    let e = spawn(&mut app, "日本語の文字を出す。");
    app.update();
    let first = vertex_count(&app, e);
    for _ in 0..30 {
        app.update();
    }
    let all = vertex_count(&app, e);
    assert!(all > first, "文字送りで頂点が増えない: {first} → {all}");
    // 四角形 1 つにつき頂点 4 つ・番号 6 つ
    let render = app.world().get::<NekoTextRender>(e).unwrap();
    assert_eq!(all, render.quads().len() * 4);
    let handle = &app.world().get::<Mesh2d>(e).unwrap().0;
    let mesh = app.world().resource::<Assets<Mesh>>().get(handle).unwrap();
    assert_eq!(mesh.indices().unwrap().len(), render.quads().len() * 6);
    assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
    assert!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some());

    let material = &app
        .world()
        .get::<MeshMaterial2d<NekoMaterial>>(e)
        .unwrap()
        .0;
    let materials = app.world().resource::<Assets<NekoMaterial>>();
    let material = materials.get(material).expect("マテリアルが作られている");
    assert_eq!(material.clip, NO_CLIP);
    let fonts = app.world().resource::<NekoFonts>();
    assert_eq!(Some(&material.atlas), fonts.atlas_image());
    assert_eq!(Some(&material.icons), fonts.icon_image());
}

#[test]
fn 頂点は_y_が上向きでエンティティの位置から右下へ並ぶ() {
    let mut app = app();
    let e = spawn(&mut app, "日本語");
    // 配置の起点(既定は [32, 32])を、エンティティの位置に合わせる
    app.world_mut().get_mut::<NekoText>(e).unwrap().placement =
        nekomoji_bevy::Placement::default().origin([0.0, 0.0]);
    for _ in 0..20 {
        app.update();
    }
    let handle = &app.world().get::<Mesh2d>(e).unwrap().0;
    let mesh = app.world().resource::<Assets<Mesh>>().get(handle).unwrap();
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("位置が無い");
    };
    // 32px の字が 3 つ: 右へ 0〜96、下へはルビの場所と 1 行ぶん(字面は字の枠から少しはみ出しうる)
    for p in pos {
        assert!((-8.0..=104.0).contains(&p[0]), "x が外: {p:?}");
        assert!((-64.0..=8.0).contains(&p[1]), "y が外: {p:?}");
    }
    assert!(pos.iter().any(|p| p[0] > 64.0) && pos.iter().any(|p| p[1] < -16.0));
}

#[test]
fn アトラスの字形が画像に写る() {
    let mut app = app();
    spawn(&mut app, "日本語");
    for _ in 0..20 {
        app.update();
    }
    let fonts = app.world().resource::<NekoFonts>();
    let images = app.world().resource::<Assets<Image>>();
    let atlas = images.get(fonts.atlas_image().unwrap()).unwrap();
    assert_eq!(atlas.width(), fonts.atlas.size());
    let ink = atlas
        .data
        .as_ref()
        .unwrap()
        .iter()
        .filter(|&&v| v > 0)
        .count();
    assert!(ink > 100, "アトラスの画像に字形が無い: {ink}");
}

#[test]
fn 文字送りの出来事がメッセージになる() {
    let mut app = app();
    let e = spawn(&mut app, "あ[se pon]い[p]う");
    let mut seen = Vec::new();
    for _ in 0..30 {
        app.update();
        let mut messages = app.world_mut().resource_mut::<Messages<NekoTextEvent>>();
        seen.extend(messages.drain().map(|m| (m.entity, m.event)));
    }
    assert!(seen.iter().all(|(entity, _)| *entity == e));
    assert!(
        seen.iter()
            .any(|(_, ev)| *ev == TextEvent::Se("pon".into())),
        "{seen:?}"
    );
    assert!(app.world().get::<NekoText>(e).unwrap().reveal.is_waiting());
}

#[test]
fn 止めているあいだは時間を進めない() {
    let mut app = app();
    let e = spawn(&mut app, "日本語の文字を出す。");
    app.world_mut().get_mut::<NekoText>(e).unwrap().paused = true;
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(app.world().get::<NekoText>(e).unwrap().reveal.time(), 0.0);
}

#[test]
fn 決定の入力は途中なら最後まで出し入力待ちなら次のページへ進める() {
    let mut app = app();
    let e = spawn(&mut app, "日本語の文字[p]を出す。");
    app.update();
    let mut text = app.world_mut().get_mut::<NekoText>(e).unwrap();
    assert!(!text.reveal.is_waiting());
    text.press();
    assert!(text.reveal.is_waiting());
    assert_eq!(text.reveal.page(), 0);
    text.press();
    assert_eq!(text.reveal.page(), 1);
}

#[test]
fn 窓に合わせると起点と描く範囲が入る() {
    let mut app = app();
    let window = TextWindow::bottom([640.0, 360.0], 120.0, 16.0, 32.0).padding(8.0);
    let layout = layout(
        &app,
        "日本語",
        &window.layout_options(LayoutOptions::default()),
    );
    let e = app
        .world_mut()
        .spawn((
            NekoText::new(layout, RevealOptions::default()).in_window(&window),
            Transform::from_xyz(-320.0, 180.0, 0.0),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    let text = app.world().get::<NekoText>(e).unwrap();
    assert_eq!(text.placement.origin, [24.0, 232.0]);
    // 窓の矩形 [16, 224, 608, 120](y は下)を、エンティティの位置からワールド座標(y は上)へ
    let material = &app
        .world()
        .get::<MeshMaterial2d<NekoMaterial>>(e)
        .unwrap()
        .0;
    let material = app
        .world()
        .resource::<Assets<NekoMaterial>>()
        .get(material)
        .unwrap();
    assert_eq!(material.clip, Vec4::new(-304.0, -164.0, 304.0, -44.0));
}

#[test]
fn 組み直しても同じところから続き猫も作り直す() {
    let mut app = app();
    let source = "日本語の文字を出す。日本語の文字を出す。";
    let wide = layout(&app, source, &LayoutOptions::default().max_width(20.0));
    let e = app
        .world_mut()
        .spawn(NekoText::new(wide, RevealOptions::default()).with_neko(NekoMode::default()))
        .id();
    for _ in 0..5 {
        app.update();
    }
    let narrow = layout(&app, source, &LayoutOptions::default().max_width(4.0));
    let mut text = app.world_mut().get_mut::<NekoText>(e).unwrap();
    let time = text.reveal.time();
    text.relayout(narrow, RevealOptions::default());
    assert_eq!(text.reveal.time(), time);
    assert!(text.neko().is_some());
    // 幅を狭めた配置でも、猫モードのまま組み立てられる
    for _ in 0..60 {
        app.update();
    }
    assert!(vertex_count(&app, e) > 4);
}

#[test]
fn 組み直してページ割りが変わっても同じ文字から続く() {
    let app = app();
    let source = "日本語の文字を出す。".repeat(8);
    let paged = |w: f32| {
        let opts = LayoutOptions::default().max_width(w).max_lines(2);
        layout(&app, &source, &opts)
    };
    // 表示済みの最後の文字の、元の文章での位置
    let last = |t: &NekoText| {
        let page = &t.layout.pages[t.reveal.page()];
        page.glyphs[t.reveal.visible_count() - 1].source.clone()
    };
    for (from, to) in [(5.0, 20.0), (20.0, 5.0)] {
        let mut text = NekoText::new(paged(from), RevealOptions::default());
        while text.reveal.page() + 1 < text.reveal.page_count() {
            text.press();
        }
        text.press();
        assert!(text.reveal.is_finished());
        let before = last(&text);
        text.relayout(paged(to), RevealOptions::default());
        assert_eq!(last(&text), before, "{from} → {to}");
        assert!(text.reveal.is_finished());
    }
    // 本文の文字の数が違う配置では、ページが無ければ最初から
    let mut text = NekoText::new(paged(5.0), RevealOptions::default());
    text.press();
    text.press();
    text.relayout(
        layout(&app, "日本語", &LayoutOptions::default()),
        RevealOptions::default(),
    );
    assert_eq!((text.reveal.page(), text.reveal.time()), (0, 0.0));
}

#[test]
fn フォントのリソースが無ければ何もしない() {
    let mut app = app();
    let e = spawn(&mut app, "日本語");
    app.world_mut().remove_resource::<NekoFonts>();
    for _ in 0..3 {
        app.update();
    }
    assert!(app
        .world()
        .get::<NekoTextRender>(e)
        .unwrap()
        .quads()
        .is_empty());
}

#[test]
fn アトラスが満杯なら大きくしてすべてのテキストを組み立て直す() {
    let mut app = app();
    // 小さなアトラスから始める(32px の字が 2〜3 個で満杯)
    let mut fonts = NekoFonts::new(FontSet::from_bytes(FONT, 0, 32.0).unwrap());
    fonts.atlas = nekomoji_bevy::atlas::Atlas::new(64);
    app.insert_resource(fonts);
    let a = spawn(&mut app, "日本語の文字を出す。");
    let b = spawn(&mut app, "文字送りと縦書き。");
    for _ in 0..40 {
        app.update();
    }
    let fonts = app.world().resource::<NekoFonts>();
    assert!(fonts.atlas.size() > 64, "アトラスが大きくなっていない");
    let images = app.world().resource::<Assets<Image>>();
    let image = images.get(fonts.atlas_image().unwrap()).unwrap();
    assert_eq!(image.width(), fonts.atlas.size());
    for e in [a, b] {
        let render = app.world().get::<NekoTextRender>(e).unwrap();
        assert!(render.quads().len() >= 8, "{}", render.quads().len());
        // どの四角形の UV も、大きくした後のアトラスの中
        for q in render.quads() {
            assert!(q
                .uv_min
                .iter()
                .chain(&q.uv_max)
                .all(|v| (0.0..=1.0).contains(v)));
        }
    }
}

#[test]
fn 画面の座標の印を付けると主な窓の左上に置かれる() {
    let mut app = app();
    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(640, 360),
            ..default()
        },
        PrimaryWindow,
    ));
    let window = TextWindow::bottom([640.0, 360.0], 120.0, 16.0, 32.0);
    let layout = layout(
        &app,
        "日本語",
        &window.layout_options(LayoutOptions::default()),
    );
    let e = app
        .world_mut()
        .spawn((
            NekoText::new(layout, RevealOptions::default()).in_window(&window),
            NekoScreenSpace,
            Transform::from_xyz(5.0, 5.0, 3.0),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    // x・y は窓の左上(画面の中央が原点・y は上)、z はそのまま
    let at = app.world().get::<Transform>(e).unwrap().translation;
    assert_eq!(at, Vec3::new(-320.0, 180.0, 3.0));
    // 描く範囲は、窓の矩形 [16, 224, 608, 120] をそのまま画面に置いた所
    let material = &app
        .world()
        .get::<MeshMaterial2d<NekoMaterial>>(e)
        .unwrap()
        .0;
    let material = app
        .world()
        .resource::<Assets<NekoMaterial>>()
        .get(material)
        .unwrap();
    assert_eq!(material.clip, Vec4::new(-304.0, -164.0, 304.0, -44.0));
}

#[test]
fn 端の値や数でない配置でもパニックしない() {
    let mut app = app();
    let e = spawn(&mut app, "日本語の[ruby もじ]文字[/ruby]を出す。");
    for (i, v) in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX, 1e-30]
        .into_iter()
        .enumerate()
    {
        let mut text = app.world_mut().get_mut::<NekoText>(e).unwrap();
        text.placement = nekomoji_bevy::Placement::default()
            .origin([v, -v])
            .line_pitch(v)
            .px(v);
        text.clip = Some([v, v, v, -v]);
        let mut transform = app.world_mut().get_mut::<Transform>(e).unwrap();
        transform.translation = Vec3::splat(v);
        transform.scale = Vec3::splat(if i % 2 == 0 { v } else { 1.0 });
        for _ in 0..3 {
            app.update();
        }
        // メッシュの頂点は、いつも有限の数
        let handle = &app.world().get::<Mesh2d>(e).unwrap().0;
        let mesh = app.world().resource::<Assets<Mesh>>().get(handle).unwrap();
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("位置が無い");
        };
        assert!(pos.iter().flatten().all(|x| x.is_finite()), "{v}: {pos:?}");
        // 描く範囲も、数でない値にはしない
        let material = &app
            .world()
            .get::<MeshMaterial2d<NekoMaterial>>(e)
            .unwrap()
            .0;
        let material = app
            .world()
            .resource::<Assets<NekoMaterial>>()
            .get(material)
            .unwrap();
        assert!(!material.clip.is_nan(), "{v}: {:?}", material.clip);
    }
}

#[test]
fn フォントのリソースを入れ替えると表示中のテキストも新しいアトラスで描く() {
    let mut app = app();
    let entity = spawn(&mut app, "あいう");
    for _ in 0..5 {
        app.update();
    }
    let used = |app: &App| {
        let handle = &app
            .world()
            .get::<MeshMaterial2d<NekoMaterial>>(entity)
            .unwrap()
            .0;
        let materials = app.world().resource::<Assets<NekoMaterial>>();
        let m = materials.get(handle).unwrap();
        (m.atlas.clone(), m.icons.clone())
    };
    let old = used(&app);
    app.insert_resource(NekoFonts::new(FontSet::from_bytes(FONT, 0, 48.0).unwrap()));
    app.update();
    let new = used(&app);
    assert_eq!(
        Some(&new.0),
        app.world().resource::<NekoFonts>().atlas_image()
    );
    assert!(new.0 != old.0 && new.1 != old.1);
    // 新しい画像には、表示中の文字の字形が写っている
    let image = app.world().resource::<Assets<Image>>().get(&new.0).unwrap();
    assert!(image.data.as_ref().unwrap().iter().any(|&b| b != 0));
}

//! プラグインの仕事: 時間を進める・四角形をメッシュにする・アトラスを画像に写す。

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite_render::MeshMaterial2d;
use bevy::window::PrimaryWindow;
use nekomoji_render::{build_neko_quads_into, build_quads_into};

use crate::material::{NekoMaterial, NO_CLIP};
use crate::text::{
    AtlasImages, NekoFonts, NekoScreenSpace, NekoText, NekoTextEvent, NekoTextRender,
};

/// 時間を進め、出来事をメッセージにする。
pub(crate) fn advance_texts(
    time: Res<Time>,
    mut texts: Query<(Entity, &mut NekoText)>,
    mut events: MessageWriter<NekoTextEvent>,
) {
    let dt = time.delta_secs();
    for (entity, mut text) in &mut texts {
        if text.paused {
            continue;
        }
        for event in text.reveal.advance(dt) {
            events.write(NekoTextEvent { entity, event });
        }
    }
}

/// [`NekoScreenSpace`] の付いたテキストを、主な窓の左上に置く。
pub(crate) fn anchor_screen_space(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut texts: Query<&mut Transform, With<NekoScreenSpace>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let (x, y) = (-window.width() * 0.5, window.height() * 0.5);
    for mut transform in &mut texts {
        if transform.translation.x != x || transform.translation.y != y {
            transform.translation.x = x;
            transform.translation.y = y;
        }
    }
}

fn atlas_image(size: u32) -> Image {
    let size = size.max(1);
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (size * size) as usize],
        TextureFormat::R8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

fn icon_image(size: u32) -> Image {
    let size = size.max(1);
    // 絵は sRGB の値。引いたときに線形になる形式にする
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (size * size * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

/// 転送待ちの矩形を、画像の画素へ写す。画像からはみ出す分は写さない。
fn blit(image: &mut Image, bpp: usize, x: u32, y: u32, w: u32, h: u32, src: &[u8]) {
    let side = image.width() as usize;
    let Some(dst) = image.data.as_mut() else {
        return;
    };
    let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
    if x + w > side || y + h > side || src.len() < w * h * bpp {
        return;
    }
    for row in 0..h {
        let from = row * w * bpp;
        let to = ((y + row) * side + x) * bpp;
        dst[to..to + w * bpp].copy_from_slice(&src[from..from + w * bpp]);
    }
}

/// 表示済みの文字を四角形にし、変わっていればメッシュを書き直す。アトラスの新しい字形を画像へ写す。
pub(crate) fn build_texts(
    fonts: Option<ResMut<NekoFonts>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<NekoMaterial>>,
    mut texts: Query<(
        &NekoText,
        &GlobalTransform,
        &mut NekoTextRender,
        &mut Mesh2d,
        &mut MeshMaterial2d<NekoMaterial>,
    )>,
) {
    let Some(mut fonts) = fonts else {
        return;
    };
    let fonts = &mut *fonts;
    if texts.is_empty() && fonts.images.is_none() {
        return;
    }

    // 1 フレームに 1 度。前のフレームでしか使っていない字形を、満杯のときに空けられるようにする
    fonts.atlas.begin_frame();
    // アトラスが満杯なら大きくして、すべてのテキストを組み立て直す(置き直すと UV が変わるため)
    for _ in 0..3 {
        let mut overflow = false;
        for (text, _, mut render, _, _) in &mut texts {
            let built = &mut render.bypass_change_detection().built;
            match text.neko() {
                Some(neko) => build_neko_quads_into(
                    &text.layout,
                    &text.reveal,
                    neko,
                    &fonts.fonts,
                    &mut fonts.atlas,
                    &text.placement,
                    built,
                ),
                None => build_quads_into(
                    &text.layout,
                    &text.reveal,
                    &fonts.fonts,
                    &mut fonts.atlas,
                    &text.placement,
                    built,
                ),
            }
            overflow |= built.overflow;
        }
        if !overflow || !fonts.atlas.make_room(fonts.max_atlas_size) {
            break;
        }
    }

    // アトラスを画像へ写す。画像を書き換えると GPU のテクスチャが作り直されるので、
    // マテリアルにも触って結び直させる
    let atlas_size = fonts.atlas.size();
    let icon_size = fonts.atlas.icons().size();
    let created = fonts.images.is_none();
    let handles = fonts.images.get_or_insert_with(|| AtlasImages {
        atlas: images.add(atlas_image(atlas_size)),
        icons: images.add(icon_image(icon_size)),
    });
    let mut touched = created;
    let uploads = fonts.atlas.take_uploads();
    if !uploads.is_empty()
        || images.get(&handles.atlas).map(Image::width) != Some(atlas_size.max(1))
    {
        if let Some(mut image) = images.get_mut(&handles.atlas) {
            if image.width() != atlas_size.max(1) {
                *image = atlas_image(atlas_size);
            }
            for u in &uploads {
                blit(&mut image, 1, u.x, u.y, u.w, u.h, &u.data);
            }
            touched = true;
        }
    }
    let uploads = fonts.atlas.icons_mut().take_uploads();
    if !uploads.is_empty() || images.get(&handles.icons).map(Image::width) != Some(icon_size.max(1))
    {
        if let Some(mut image) = images.get_mut(&handles.icons) {
            if image.width() != icon_size.max(1) {
                *image = icon_image(icon_size);
            }
            for u in &uploads {
                blit(&mut image, 4, u.x, u.y, u.w, u.h, &u.data);
            }
            touched = true;
        }
    }

    for (text, transform, mut render, mut mesh2d, mut material) in &mut texts {
        // メッシュ: 四角形が前と同じなら書き直さない
        let render_ref = render.bypass_change_detection();
        let fresh = !render_ref.ready;
        if fresh || render_ref.built.quads != render_ref.last {
            render_ref.data.fill(&render_ref.built.quads);
            render_ref.last.clear();
            render_ref.last.extend_from_slice(&render_ref.built.quads);
            let data = &render_ref.data;
            let write = |mesh: &mut Mesh| {
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, data.positions.clone());
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs.clone());
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, data.colors.clone());
                mesh.insert_indices(Indices::U32(data.indices.clone()));
            };
            if fresh {
                let mut mesh = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::default(),
                );
                write(&mut mesh);
                mesh2d.0 = meshes.add(mesh);
            } else if let Some(mut mesh) = meshes.get_mut(&mesh2d.0) {
                write(&mut mesh);
            }
        }

        // マテリアル: 描く範囲(ワールド座標)とアトラスの画像
        let clip = clip_rect(text.clip, transform);
        if fresh {
            material.0 = materials.add(NekoMaterial {
                clip,
                atlas: handles.atlas.clone(),
                icons: handles.icons.clone(),
            });
        } else if touched
            || materials.get(&material.0).is_some_and(|m| {
                m.clip != clip || m.atlas != handles.atlas || m.icons != handles.icons
            })
        {
            if let Some(mut m) = materials.get_mut(&material.0) {
                m.clip = clip;
                // `NekoFonts` を入れ替えると、アトラスの画像も別のものになる
                m.atlas = handles.atlas.clone();
                m.icons = handles.icons.clone();
            }
        }
        render_ref.ready = true;
    }
}

/// エンティティの中の矩形 `[左, 上, 幅, 高さ]`(`y` は下向き)を、ワールド座標の `左, 下, 右, 上` にする。
fn clip_rect(clip: Option<[f32; 4]>, transform: &GlobalTransform) -> Vec4 {
    let Some([x, y, w, h]) = clip else {
        return NO_CLIP;
    };
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|(cx, cy)| {
        transform
            .transform_point(Vec3::new(cx, -cy, 0.0))
            .truncate()
    });
    let min = corners
        .iter()
        .copied()
        .reduce(Vec2::min)
        .unwrap_or(Vec2::ZERO);
    let max = corners
        .iter()
        .copied()
        .reduce(Vec2::max)
        .unwrap_or(Vec2::ZERO);
    if !(min.is_finite() && max.is_finite()) {
        return NO_CLIP;
    }
    Vec4::new(min.x, min.y, max.x, max.y)
}

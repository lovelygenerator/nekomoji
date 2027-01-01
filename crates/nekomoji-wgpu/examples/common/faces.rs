//! `--face 名前=フォント` と `--variant 書体:種類=フォント` の読み込み(確認用の道具)。
//!
//! 書体は `FontSet::with_face`、太字・斜体は `FontSet::with_variant` で足す。`--variant` の書体を
//! 空にすると本命(`:bold=…`)、種類は `bold`・`italic`・`bolditalic`。ttc は先頭のフォントを使う。

use nekomoji_wgpu::{FaceStyle, FontSet};

/// 書体と太字・斜体を足す。間違いは文で返す。
pub fn add(mut font: FontSet, faces: &[String], variants: &[String]) -> Result<FontSet, String> {
    for f in faces {
        let (name, path) = f
            .split_once('=')
            .ok_or_else(|| format!("--face は 名前=フォント: {f}"))?;
        let data = std::fs::read(path).map_err(|e| format!("{path} を読めない: {e}"))?;
        font = font
            .with_face(name, &data, 0)
            .map_err(|e| format!("書体 {name} を足せない: {e}"))?;
    }
    for v in variants {
        let (head, path) = v
            .split_once('=')
            .ok_or_else(|| format!("--variant は 書体:種類=フォント: {v}"))?;
        let (name, kind) = head.split_once(':').unwrap_or(("", head));
        let style = match kind {
            "bold" => FaceStyle::Bold,
            "italic" => FaceStyle::Italic,
            "bolditalic" => FaceStyle::BoldItalic,
            _ => return Err(format!("種類は bold・italic・bolditalic: {kind}")),
        };
        let data = std::fs::read(path).map_err(|e| format!("{path} を読めない: {e}"))?;
        let face = (!name.is_empty()).then_some(name);
        font = font
            .with_variant(face, style, &data, 0)
            .map_err(|e| format!("{head} を足せない: {e}"))?;
    }
    Ok(font)
}

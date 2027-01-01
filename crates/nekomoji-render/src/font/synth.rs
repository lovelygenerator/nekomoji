//! 太字・斜体の書体が無いときの合成。ラスタライズしたビットマップを太らせる・傾ける。
//!
//! 送り幅は変えない(組版は普通の字形の送り幅で組む)。太らせた分は右へ、傾けた分は上ほど右へ出る。

use super::Raster;

/// 太らせる幅(文字の大きさに対する比)。小さな字でも 1px は太らせる
const BOLD_RATIO: f32 = 0.035;

/// 傾き(上へ 1 進むごとに右へずらす量)。約 11 度
const SLANT: f32 = 0.2;

/// 字形を横に太らせる(右へ `r` px の最大値をとる)。
pub(super) fn embolden(r: Raster, px: f32) -> Raster {
    if r.width == 0 || r.height == 0 {
        return r;
    }
    let grow = (px * BOLD_RATIO).round().max(1.0) as usize;
    let (w, h) = (r.width as usize, r.height as usize);
    let nw = w + grow;
    let mut out = vec![0u8; nw * h];
    for y in 0..h {
        let src = &r.bitmap[y * w..(y + 1) * w];
        let dst = &mut out[y * nw..(y + 1) * nw];
        for (x, d) in dst.iter_mut().enumerate() {
            // 元の x - grow ..= x のうち最も濃い画素
            let lo = x.saturating_sub(grow);
            let hi = x.min(w - 1);
            if lo <= hi && lo < w {
                *d = src[lo..=hi].iter().copied().max().unwrap_or(0);
            }
        }
    }
    Raster {
        width: nw as u32,
        bitmap: out,
        ..r
    }
}

/// 字形を傾ける(ベースラインより上ほど右へずらす。画素の間は線形に補う)。
pub(super) fn slant(r: Raster) -> Raster {
    if r.width == 0 || r.height == 0 {
        return r;
    }
    let (w, h) = (r.width as usize, r.height as usize);
    // 行 y(0 が上)の中心の、ベースラインからの高さ
    let rise = |y: usize| (h - 1 - y) as f32 + 0.5 + r.ymin as f32;
    let shifts: Vec<f32> = (0..h).map(|y| rise(y) * SLANT).collect();
    let min = shifts.iter().copied().fold(f32::INFINITY, f32::min).floor();
    let max = shifts
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil();
    let nw = w + (max - min) as usize + 1;
    let mut out = vec![0u8; nw * h];
    for (y, shift) in shifts.iter().enumerate() {
        let src = &r.bitmap[y * w..(y + 1) * w];
        let s = shift - min;
        let (whole, frac) = (s.floor() as usize, s.fract());
        for (x, &px) in src.iter().enumerate() {
            let v = f32::from(px);
            let i = y * nw + x + whole;
            out[i] = (f32::from(out[i]) + v * (1.0 - frac)).min(255.0) as u8;
            if frac > 0.0 {
                out[i + 1] = (f32::from(out[i + 1]) + v * frac).min(255.0) as u8;
            }
        }
    }
    Raster {
        width: nw as u32,
        xmin: r.xmin + min as i32,
        bitmap: out,
        ..r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> Raster {
        // 幅 1・高さ 4 の縦棒。下端はベースライン
        Raster {
            width: 1,
            height: 4,
            xmin: 0,
            ymin: 0,
            advance: 10.0,
            bitmap: vec![255; 4],
        }
    }

    #[test]
    fn 太らせると右へ広がり_送り幅と位置は変えない() {
        let r = embolden(bar(), 20.0);
        assert_eq!((r.width, r.height, r.xmin, r.advance), (2, 4, 0, 10.0));
        assert!(r.bitmap.iter().all(|&v| v == 255));
    }

    #[test]
    fn 傾けると上ほど右へずれる() {
        let r = slant(Raster {
            height: 20,
            bitmap: vec![255; 20],
            ..bar()
        });
        let col = |y: usize| {
            let row = &r.bitmap[y * r.width as usize..(y + 1) * r.width as usize];
            row.iter().position(|&v| v > 0).unwrap()
        };
        assert!(col(0) > col(19), "上の行ほど右");
        assert_eq!(r.advance, 10.0);
        // 濃さの合計は変わらない(補っただけ)
        let sum: u32 = r.bitmap.iter().map(|&v| u32::from(v)).sum();
        assert!((sum as i64 - 255 * 20).abs() <= 20);
    }
}

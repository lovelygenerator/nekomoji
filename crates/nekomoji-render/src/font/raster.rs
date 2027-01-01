//! 字形の輪郭をカバレッジ(8bit)のビットマップにする。
//!
//! 輪郭は ttf-parser から受け取り、曲線を線分に分けてから、画素ごとの覆い(符号つきの面積)を
//! 足し込んで塗る。字形は使うときに1つずつ描くので、フォントを開くときに全部の字形を展開しない。

use ttf_parser::OutlineBuilder;

/// 曲線を線分に分けるときに許すずれ(px)。
const TOLERANCE: f32 = 0.05;

/// 1つの曲線を分ける線分の数の上限(とても大きな字でも手間が増えすぎないように)。
const MAX_SEGMENTS: f32 = 64.0;

/// 描いた字形。原点はベースラインの左で、`xmin`・`ymin` はビットマップの左端・下端(`ymin` は上向きが正)。
pub(super) struct Coverage {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) xmin: i32,
    pub(super) ymin: i32,
    pub(super) bitmap: Vec<u8>,
}

impl Coverage {
    /// 輪郭の無い字形(空白など)。
    pub(super) fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            xmin: 0,
            ymin: 0,
            bitmap: Vec::new(),
        }
    }
}

/// 輪郭を集める。座標は px(フォントの単位に `scale` を掛けた値。y は上向き)。
pub(super) struct Outline {
    scale: f32,
    /// 線分(始点, 終点)
    lines: Vec<([f32; 2], [f32; 2])>,
    /// 今の輪郭の始点と、今の位置
    start: [f32; 2],
    at: [f32; 2],
}

impl Outline {
    /// `scale` は「px ÷ フォントの 1em の単位数」。
    pub(super) fn new(scale: f32) -> Self {
        Self {
            scale,
            lines: Vec::new(),
            start: [0.0; 2],
            at: [0.0; 2],
        }
    }

    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.scale, y * self.scale]
    }

    fn line(&mut self, to: [f32; 2]) {
        if to != self.at {
            self.lines.push((self.at, to));
        }
        self.at = to;
    }

    /// 集めた輪郭を塗る。輪郭が無い・大きさが有限でないときは空。
    pub(super) fn fill(&self) -> Coverage {
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for (a, b) in &self.lines {
            for p in [a, b] {
                for k in 0..2 {
                    if !p[k].is_finite() {
                        return Coverage::empty();
                    }
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        if self.lines.is_empty() {
            return Coverage::empty();
        }
        let (xmin, ymin) = (lo[0].floor(), lo[1].floor());
        let (xmax, ymax) = (hi[0].ceil(), hi[1].ceil());
        let (w, h) = ((xmax - xmin) as usize, (ymax - ymin) as usize);
        // 大きすぎる字形は描かない(アトラスの一辺の上限よりずっと大きい)
        if w == 0 || h == 0 || w > 1 << 14 || h > 1 << 14 {
            return Coverage::empty();
        }
        // 行ごとに w + 1 個(右端の画素からあふれた分を受ける1個を足す)
        let stride = w + 1;
        let mut acc = vec![0.0f32; stride * h];
        for (a, b) in &self.lines {
            // ビットマップの座標(左上が原点、y は下向き)
            let a = [a[0] - xmin, ymax - a[1]];
            let b = [b[0] - xmin, ymax - b[1]];
            add_line(&mut acc, stride, h, a, b);
        }
        let mut bitmap = Vec::with_capacity(w * h);
        for row in acc.chunks(stride) {
            let mut sum = 0.0f32;
            for v in &row[..w] {
                sum += v;
                bitmap.push((sum.abs().min(1.0) * 255.0 + 0.5) as u8);
            }
        }
        Coverage {
            width: w as u32,
            height: h as u32,
            xmin: xmin as i32,
            ymin: ymin as i32,
            bitmap,
        }
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = self.point(x, y);
        self.at = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.point(x, y);
        self.line(to);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.at, self.point(x1, y1), self.point(x, y));
        // 2次の曲線を n 本に分けたときのずれは |p0 - 2 p1 + p2| / (4 n²) 以下
        let dev = (p0[0] - 2.0 * p1[0] + p2[0]).hypot(p0[1] - 2.0 * p1[1] + p2[1]);
        let n = segments(dev / (4.0 * TOLERANCE));
        for i in 1..n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let at = |k: usize| u * u * p0[k] + 2.0 * u * t * p1[k] + t * t * p2[k];
            self.line([at(0), at(1)]);
        }
        self.line(p2);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, p1) = (self.at, self.point(x1, y1));
        let (p2, p3) = (self.point(x2, y2), self.point(x, y));
        // 3次の曲線を n 本に分けたときのずれは (3/4) max|2階の差| / n² 以下
        let d1 = (p0[0] - 2.0 * p1[0] + p2[0]).hypot(p0[1] - 2.0 * p1[1] + p2[1]);
        let d2 = (p1[0] - 2.0 * p2[0] + p3[0]).hypot(p1[1] - 2.0 * p2[1] + p3[1]);
        let n = segments(0.75 * d1.max(d2) / TOLERANCE);
        for i in 1..n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let at = |k: usize| {
                u * u * u * p0[k]
                    + 3.0 * u * u * t * p1[k]
                    + 3.0 * u * t * t * p2[k]
                    + t * t * t * p3[k]
            };
            self.line([at(0), at(1)]);
        }
        self.line(p3);
    }

    fn close(&mut self) {
        let start = self.start;
        self.line(start);
    }
}

/// ずれの比 `ratio`(分けないときのずれ ÷ 許すずれ)から、分ける線分の数。
fn segments(ratio: f32) -> usize {
    if ratio.is_finite() {
        ratio.sqrt().ceil().clamp(1.0, MAX_SEGMENTS) as usize
    } else {
        1
    }
}

/// 線分 `a`→`b` の覆いを足し込む。
///
/// 各画素には「その画素より右を塗る量の変化」を入れる。行を左から足していくと画素の覆いになる。
/// 線分を行ごと・画素ごとに切り、1つの画素に収まる切れ端ごとに、画素の中で線分の右にある面積を
/// その画素に、残りを右隣の画素に入れる。
fn add_line(acc: &mut [f32], stride: usize, h: usize, a: [f32; 2], b: [f32; 2]) {
    if a[1] == b[1] {
        return; // 水平な線分は覆いを変えない
    }
    // 上から下へそろえ、向きは符号で持つ
    let (sign, top, bottom) = if a[1] < b[1] {
        (1.0, a, b)
    } else {
        (-1.0, b, a)
    };
    let slope = (bottom[0] - top[0]) / (bottom[1] - top[1]);
    let max_x = (stride - 1) as f32;
    let first = top[1].max(0.0).floor() as usize;
    let last = (bottom[1].ceil().max(0.0) as usize).min(h);
    for row in first..last {
        let y0 = top[1].max(row as f32);
        let y1 = bottom[1].min((row + 1) as f32);
        if y1 <= y0 {
            continue;
        }
        let xa = (top[0] + (y0 - top[1]) * slope).clamp(0.0, max_x);
        let xb = (top[0] + (y1 - top[1]) * slope).clamp(0.0, max_x);
        let cells = &mut acc[row * stride..(row + 1) * stride];
        let cover = (y1 - y0) * sign;
        let (left, right) = if xa <= xb { (xa, xb) } else { (xb, xa) };
        let span = right - left;
        let mut x = left;
        loop {
            let cell = x.floor().min(max_x - 1.0).max(0.0);
            let end = right.min(cell + 1.0);
            // この画素を通る分の覆い(高さの割合)と、画素の中での x の平均
            let part = if span > 0.0 {
                cover * (end - x) / span
            } else {
                cover
            };
            let mid = (x + end) * 0.5 - cell;
            let i = cell as usize;
            cells[i] += part * (1.0 - mid);
            cells[i + 1] += part * mid;
            if end >= right {
                break;
            }
            x = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Outline {
        let mut o = Outline::new(1.0);
        o.move_to(x0, y0);
        o.line_to(x1, y0);
        o.line_to(x1, y1);
        o.line_to(x0, y1);
        o.close();
        o
    }

    #[test]
    fn 画素に合った四角形は中を塗りつぶす() {
        let c = square(1.0, 2.0, 4.0, 4.0).fill();
        assert_eq!((c.width, c.height, c.xmin, c.ymin), (3, 2, 1, 2));
        assert_eq!(c.bitmap, vec![255; 6]);
    }

    #[test]
    fn 画素の途中で終わる縁は覆った割合の濃さになる() {
        // x は 0.5〜2.5、y は 0〜1: 左右の画素は半分、中の画素は全部
        let c = square(0.5, 0.0, 2.5, 1.0).fill();
        assert_eq!((c.width, c.height, c.xmin, c.ymin), (3, 1, 0, 0));
        assert_eq!(c.bitmap, vec![128, 255, 128]);
        // y は 0.25〜1: 高さの 3/4
        let c = square(0.0, 0.25, 2.0, 1.0).fill();
        assert_eq!(c.bitmap, vec![191, 191]);
    }

    #[test]
    fn 輪郭の向きが逆でも同じに塗る() {
        let mut o = Outline::new(1.0);
        o.move_to(0.0, 0.0);
        o.line_to(0.0, 2.0);
        o.line_to(2.0, 2.0);
        o.line_to(2.0, 0.0);
        o.close();
        assert_eq!(o.fill().bitmap, square(0.0, 0.0, 2.0, 2.0).fill().bitmap);
    }

    #[test]
    fn 斜めの辺は面積の割合になり_全体の濃さは図形の面積に合う() {
        // 直角三角形(面積 8)
        let mut o = Outline::new(1.0);
        o.move_to(0.0, 0.0);
        o.line_to(4.0, 0.0);
        o.line_to(0.0, 4.0);
        o.close();
        let c = o.fill();
        assert_eq!((c.width, c.height), (4, 4));
        let total: f32 = c.bitmap.iter().map(|&v| v as f32 / 255.0).sum();
        assert!((total - 8.0).abs() < 0.05, "{total}");
        // 上の行(y は 3〜4)は左端の画素の半分だけ
        assert_eq!(&c.bitmap[..4], &[128, 0, 0, 0]);
    }

    #[test]
    fn 曲線は線分に分けて塗る() {
        // 半径 8 の円に近い形(2次の曲線 8 本)。面積は π r² に近い
        let mut o = Outline::new(1.0);
        let r = 8.0f32;
        let n = 8;
        let p = |i: f32, k: f32| {
            let a = i * std::f32::consts::TAU / n as f32;
            (10.0 + k * a.cos(), 10.0 + k * a.sin())
        };
        let (x, y) = p(0.0, r);
        o.move_to(x, y);
        let ctrl = r / (std::f32::consts::PI / n as f32).cos();
        for i in 0..n {
            let (cx, cy) = p(i as f32 + 0.5, ctrl);
            let (x, y) = p(i as f32 + 1.0, r);
            o.quad_to(cx, cy, x, y);
        }
        o.close();
        let c = o.fill();
        let total: f32 = c.bitmap.iter().map(|&v| v as f32 / 255.0).sum();
        let area = std::f32::consts::PI * r * r;
        assert!((total - area).abs() < area * 0.01, "{total} / {area}");
    }

    #[test]
    fn 輪郭が無ければ空で_有限でない座標でも落ちない() {
        let c = Outline::new(1.0).fill();
        assert_eq!((c.width, c.height), (0, 0));
        let mut o = Outline::new(1.0);
        o.move_to(0.0, 0.0);
        o.line_to(f32::NAN, 1.0);
        o.line_to(2.0, 2.0);
        o.close();
        assert_eq!(o.fill().width, 0);
        let mut o = Outline::new(f32::INFINITY);
        o.move_to(0.0, 0.0);
        o.line_to(1.0, 1.0);
        o.line_to(2.0, 0.0);
        o.close();
        assert_eq!(o.fill().width, 0);
    }
}

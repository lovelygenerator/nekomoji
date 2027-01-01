//! 四角形([`Quad`])を、Bevy のメッシュの頂点の並びにする(GPU にも Bevy の型にも触れない計算)。

use nekomoji_render::Quad;

/// アイコンの絵の四角形は、UV の `u` にこの値を足して渡す(シェーダーが引いてアイコンのテクスチャを引く)。
/// 字形の UV は 0〜1 なので、2 以上ならアイコンと分かる。
pub const ICON_U_OFFSET: f32 = 2.0;

/// メッシュの頂点の並び。毎フレーム [`MeshData::fill`] で書き直して使い回す。
///
/// 座標はテキストのエンティティの中の座標で、[`Placement::origin`](nekomoji_render::Placement) の
/// `[0, 0]` がエンティティの位置、`x` は右、`y` は**上**(Bevy の 2D)。nekomoji の画面の座標
/// (`y` は下)は符号を返して入れる。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshData {
    /// 頂点の位置(四角形 1 つにつき 4 つ。左上・右上・左下・右下)
    pub positions: Vec<[f32; 3]>,
    /// アトラスの中の位置。アイコンの絵は `u` に [`ICON_U_OFFSET`] を足してある
    pub uvs: Vec<[f32; 2]>,
    /// 色(線形の RGB と不透明度)
    pub colors: Vec<[f32; 4]>,
    /// 三角形の頂点の番号(四角形 1 つにつき 6 つ。積んだ順に描くので、後ろの四角形が上になる)
    pub indices: Vec<u32>,
}

impl MeshData {
    /// `quads` を頂点の並びにする。前の中身は空にし、確保済みの領域は使い回す。
    ///
    /// 頂点にできる四角形が 1 つも無いときは、大きさ 0 の透明な四角形を 1 つ入れる
    /// (頂点の無いメッシュを作らない)。
    pub fn fill(&mut self, quads: &[Quad]) {
        self.positions.clear();
        self.uvs.clear();
        self.colors.clear();
        self.indices.clear();
        for q in quads {
            self.push(q);
        }
        if self.positions.is_empty() {
            self.push(&Quad {
                pos: [0.0; 2],
                size: [0.0; 2],
                uv_min: [0.0; 2],
                uv_max: [0.0; 2],
                color: [0.0; 4],
                extra: [0.0; 2],
            });
        }
    }

    fn push(&mut self, q: &Quad) {
        // 数でない値は頂点にしない(メッシュの外寸の計算を壊さない)
        let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
        if !(finite(&q.pos) && finite(&q.size) && finite(&q.extra)) {
            return;
        }
        let base = self.positions.len() as u32;
        let half = [q.size[0] * 0.5, q.size[1] * 0.5];
        let center = [q.pos[0] + half[0], q.pos[1] + half[1]];
        // 中心を軸に回す(画面は y が下向きなので、正の角度は時計回り)
        let (s, c) = q.extra[0].sin_cos();
        let icon = q.extra[1] > 0.5;
        let color = to_linear(q.color);
        for (cx, cy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let (lx, ly) = ((cx - 0.5) * q.size[0], (cy - 0.5) * q.size[1]);
            let x = center[0] + lx * c - ly * s;
            let y = center[1] + lx * s + ly * c;
            self.positions.push([x, -y, 0.0]);
            let u = q.uv_min[0] + (q.uv_max[0] - q.uv_min[0]) * cx;
            let v = q.uv_min[1] + (q.uv_max[1] - q.uv_min[1]) * cy;
            self.uvs.push([if icon { u + ICON_U_OFFSET } else { u }, v]);
            self.colors.push(color);
        }
        // 表が手前(反時計回り)。y を返したので、画面の並びとは逆回りになる
        self.indices
            .extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
}

/// nekomoji の色(`#rrggbb` をそのまま 0〜1 にした値)を、Bevy が頂点の色として扱う線形の値にする。
/// 不透明度はそのまま。
pub fn to_linear(color: [f32; 4]) -> [f32; 4] {
    let f = |v: f32| {
        let v = if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let a = if color[3].is_finite() {
        color[3].clamp(0.0, 1.0)
    } else {
        0.0
    };
    [f(color[0]), f(color[1]), f(color[2]), a]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(pos: [f32; 2], size: [f32; 2]) -> Quad {
        Quad {
            pos,
            size,
            uv_min: [0.25, 0.5],
            uv_max: [0.5, 0.75],
            color: [1.0, 0.5, 0.0, 0.5],
            extra: [0.0; 2],
        }
    }

    #[test]
    fn 四角形は_y_を上向きに返した_4_つの頂点になる() {
        let mut m = MeshData::default();
        m.fill(&[quad([10.0, 20.0], [30.0, 40.0])]);
        assert_eq!(
            m.positions,
            [
                [10.0, -20.0, 0.0],
                [40.0, -20.0, 0.0],
                [10.0, -60.0, 0.0],
                [40.0, -60.0, 0.0]
            ]
        );
        assert_eq!(m.uvs, [[0.25, 0.5], [0.5, 0.5], [0.25, 0.75], [0.5, 0.75]]);
        assert_eq!(m.indices, [0, 2, 1, 1, 2, 3]);
    }

    #[test]
    fn 三角形は反時計回りで表を向く() {
        let mut m = MeshData::default();
        m.fill(&[quad([0.0, 0.0], [2.0, 2.0])]);
        for tri in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.positions[tri[i] as usize]);
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            assert!(cross > 0.0, "{tri:?} が時計回り");
        }
    }

    #[test]
    fn 回転は中心を軸に画面で時計回りに回す() {
        let mut q = quad([-1.0, -1.0], [2.0, 2.0]);
        q.extra[0] = std::f32::consts::FRAC_PI_2;
        let mut m = MeshData::default();
        m.fill(&[q]);
        // 左上の角(-1, -1)は、画面で時計回りに 90 度回ると右上(1, -1)。y を返して (1, 1)
        let p = m.positions[0];
        assert!(
            (p[0] - 1.0).abs() < 1e-5 && (p[1] - 1.0).abs() < 1e-5,
            "{p:?}"
        );
    }

    #[test]
    fn アイコンの絵は_u_をずらして渡す() {
        let mut q = quad([0.0, 0.0], [1.0, 1.0]);
        q.extra[1] = 1.0;
        let mut m = MeshData::default();
        m.fill(&[q]);
        assert!(m.uvs.iter().all(|uv| uv[0] >= ICON_U_OFFSET));
        assert_eq!(m.uvs[0], [0.25 + ICON_U_OFFSET, 0.5]);
    }

    #[test]
    fn 色は線形にし不透明度はそのままにする() {
        let c = to_linear([1.0, 0.5, 0.0, 0.5]);
        assert_eq!((c[0], c[2], c[3]), (1.0, 0.0, 0.5));
        assert!((c[1] - 0.214).abs() < 1e-3, "{}", c[1]);
    }

    #[test]
    fn 四角形が無ければ透明な四角形を_1_つ入れる() {
        let mut m = MeshData::default();
        m.fill(&[quad([0.0, 0.0], [1.0, 1.0]), quad([0.0, 0.0], [1.0, 1.0])]);
        assert_eq!(m.positions.len(), 8);
        m.fill(&[]);
        assert_eq!((m.positions.len(), m.indices.len()), (4, 6));
        assert!(m.colors.iter().all(|c| c[3] == 0.0));
    }

    #[test]
    fn 数でない四角形は頂点にしない() {
        let mut bad = quad([f32::NAN, 0.0], [1.0, 1.0]);
        let mut m = MeshData::default();
        m.fill(&[bad]);
        // 残るのは、空のときの透明な四角形だけ
        assert_eq!(m.positions, [[0.0; 3]; 4]);
        bad = quad([0.0, 0.0], [f32::INFINITY, 1.0]);
        bad.color = [f32::NAN; 4];
        m.fill(&[bad, quad([0.0, 0.0], [1.0, 1.0])]);
        assert_eq!(m.positions.len(), 4);
        assert!(m.positions.iter().flatten().all(|v| v.is_finite()));
    }
}

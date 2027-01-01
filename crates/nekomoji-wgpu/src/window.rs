//! 文字を出す窓(テキストボックス)。中身は `nekomoji-render` の [`TextWindow`] で、
//! ここでは wgpu の描画パスにシザー矩形を設定する [`TextWindowExt`] を足す。

pub use nekomoji_render::window::*;

/// [`TextWindow`] に wgpu の描画パスの操作を足す。`use nekomoji_wgpu::TextWindowExt;` で使える。
pub trait TextWindowExt {
    /// 描く前に呼ぶと、描画を窓の中だけに切る([`TextWindow::scissor`])。
    /// 窓の外にも描きたいときは、描いた後に画面全体へ戻す(`set_scissor_rect(0, 0, w, h)`)。
    fn apply_scissor(&self, pass: &mut wgpu::RenderPass<'_>, surface: [u32; 2]);
}

impl TextWindowExt for TextWindow {
    fn apply_scissor(&self, pass: &mut wgpu::RenderPass<'_>, surface: [u32; 2]) {
        let [x, y, w, h] = self.scissor(surface);
        pass.set_scissor_rect(x, y, w, h);
    }
}

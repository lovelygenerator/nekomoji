#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod renderer;
pub mod window;

// フォント・アトラス・四角形は GPU 非依存の `nekomoji-render` にあり、同じ名前で再公開する
pub use nekomoji_render::{atlas, font, icon, overlay, quads};

pub use nekomoji_render::{
    build_neko_quads, build_neko_quads_into, build_overlay, build_quads, build_quads_into,
    build_rects, Built, CursorIcons, FaceStyle, FontSet, IconEntry, IconError, IconSet, Overlay,
    Placement, Quad, DEFAULT_ATLAS_SIZE,
};
pub use renderer::{surface_config, surface_format, Renderer};
pub use window::{TextWindow, TextWindowExt};

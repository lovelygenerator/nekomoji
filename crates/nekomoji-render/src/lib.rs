#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod atlas;
pub mod font;
pub mod icon;
pub mod overlay;
pub mod quads;
pub mod window;

pub use atlas::DEFAULT_ATLAS_SIZE;
pub use font::{FaceStyle, FontSet};
pub use icon::{IconEntry, IconError, IconSet};
pub use overlay::{build_overlay, build_rects, Overlay};
pub use quads::{
    build_neko_quads, build_neko_quads_into, build_quads, build_quads_into, Built, CursorIcons,
    Placement, Quad,
};
pub use window::TextWindow;

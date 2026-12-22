//! Pure window-layout maths: no macOS dependencies. Owned by HELM-5.
//! Coordinates are AX space: top-left origin, y grows downward.

mod display;
mod plan;
mod rect;

pub use display::{Display, DisplayId, display_for};
pub use plan::{
    Action, Fraction, LastSnap, Plan, Region, RegionKind, SAME_FRAME_TOLERANCE, Side, SnapState,
    plan,
};
pub use rect::Rect;

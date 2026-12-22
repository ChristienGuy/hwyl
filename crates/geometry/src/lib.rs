//! Pure window-layout maths for Helm: no macOS dependencies.
//!
//! Given an [`Action`], a window's frame, the connected [`Display`]s and what
//! Helm remembers about the window ([`LastSnap`]), [`plan`] returns where the
//! window should go and what the HUD should draw.
//!
//! # Coordinates
//!
//! Everything is in Accessibility (AX) space, in points:
//!
//! - The origin is the top-left corner of the main display; y grows **down**.
//! - Displays left of or above the main display have negative origins, e.g.
//!   a display above main might have `frame.y == -1080`.
//! - A [`Rect`]'s `x`/`y` is its top-left corner.
//!
//! Frames returned by [`plan`] are whole points: each edge is rounded, not
//! each size, so neighbouring snaps share an edge with no 1pt seam.

#![warn(missing_docs)]

mod display;
mod plan;
mod rect;

pub use display::{Display, DisplayId, display_for};
pub use plan::{
    Action, Fraction, LastSnap, Plan, Region, RegionKind, SAME_FRAME_TOLERANCE, Side, SnapState,
    display_row, plan, reanchor,
};
pub use rect::Rect;

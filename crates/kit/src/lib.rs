//! Helm's own copy-in components on `gpui-base`. Owned by HELM-8.
//!
//! `gpui-base` supplies behaviour (focus, keyboard activation, a11y roles,
//! motion); every visual decision lives here, read from [`Theme`].

mod button;
mod keycap;
mod mini_screen;
mod row;
mod section_label;
mod segmented;
#[cfg(feature = "snapshot")]
pub mod snapshot;
mod status_dot;
pub mod theme;
mod toggle;
pub mod tooltip;
pub mod window_keys;

pub use button::{Button, ButtonSize};
pub use keycap::{Key, Keycap};
pub use mini_screen::{Direction, DisplayMove, MiniScreen, Region};
pub use row::{Marker, Row};
pub use section_label::SectionLabel;
pub use segmented::Segmented;
pub use status_dot::{Status, StatusDot};
pub use theme::{ActiveTheme, Mode, Theme};
pub use toggle::Toggle;
pub use tooltip::Tooltip;

use gpui::{App, BoxShadow, Hsla, px};

/// Initializes `gpui-base` and sets a [`Theme`] for the current system appearance.
pub fn init(cx: &mut App) {
    gpui_base::init(cx);
    cx.set_global(Theme::for_appearance(cx.window_appearance()));
}

/// Keyboard focus ring: a soft 3pt halo outside the element's edge.
pub(crate) fn focus_ring(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), color).spread_radius(px(3.))]
}

// Pulled in only to switch on the platform's test-support for the gallery's snapshots.
#[cfg(feature = "snapshot")]
use gpui_platform as _;

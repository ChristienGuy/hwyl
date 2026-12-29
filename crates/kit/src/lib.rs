//! Hwyl's own copy-in components on `gpui-base`. Owned by HELM-8.
//!
//! `gpui-base` supplies behaviour (focus, keyboard activation, a11y roles,
//! motion); every visual decision lives here, read from [`Theme`].

mod big_key;
mod button;
#[cfg(test)]
mod control_tests;
mod interaction;
mod keycap;
mod mini_screen;
#[cfg(test)]
mod motion_tests;
mod popover;
mod sea;
mod segmented;
mod shortcut;
mod snap_cycle;
#[cfg(feature = "snapshot")]
pub mod snapshot;
mod status_dot;
#[cfg(feature = "stories")]
pub mod stories;
pub mod theme;
mod toast;
mod toggle;
mod tooltip;
pub mod window_keys;

pub use big_key::BigKey;
pub use button::{Button, ButtonSize, Icon};
pub use keycap::{Key, Keycap};
pub use mini_screen::{Direction, DisplayMove, MiniScreen, Region};
pub use popover::Popover;
pub use sea::Sea;
pub use segmented::Segmented;
pub use shortcut::Shortcut;
pub use snap_cycle::SnapCycle;
pub use status_dot::{Status, StatusDot};
pub use theme::{ActiveTheme, Mode, Theme};
pub use toast::{Toast, dismiss_toast, show_toast, show_toast_then};
pub use toggle::Toggle;
pub use tooltip::{Tooltip, TooltipContent, Trigger as TooltipTrigger, WithTooltip};

use gpui_kit::App;

/// Initializes `gpui-base`, gives every `Root` window toasts and tooltips, and sets a
/// [`Theme`] for the current system appearance.
pub fn init(cx: &mut App) {
    gpui_kit::base::init(cx);
    // Tooltips last, so they draw over a toast's keycaps.
    gpui_kit::base::Root::register_plugin(cx, toast::Layer::new);
    gpui_kit::base::Root::register_plugin(cx, tooltip::Layer::new);
    Theme::for_appearance(cx.window_appearance()).apply(cx);
}

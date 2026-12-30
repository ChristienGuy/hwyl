//! The mouse button, for when GPUI isn't told: AppKit keeps the events of a
//! window being dragged to itself.

use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};

/// Whether the main button is down now, in any app.
pub fn is_down() -> bool {
    CGEventSource::button_state(
        CGEventSourceStateID::CombinedSessionState,
        CGMouseButton::Left,
    )
}

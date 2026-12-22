//! The only objc2 needed: make the HUD panel click-through.
//! GPUI 0.3 has no WindowOptions field for mouse passthrough.

use gpui_kit::Window;
use objc2_app_kit::NSView;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub fn ignore_mouse(window: &Window) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    if let RawWindowHandle::AppKit(h) = handle.as_raw() {
        // SAFETY: GPUI hands out a live NSView pointer for this window.
        let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
        if let Some(ns_window) = view.window() {
            ns_window.setIgnoresMouseEvents(true);
        }
    }
}

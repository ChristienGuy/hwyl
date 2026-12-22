//! The AppKit calls GPUI 0.3 has no API for: click-through, hiding without
//! closing, and placing the panel on a given screen. All main-thread only.

use gpui_kit::Window;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSScreen, NSView, NSWindow, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior,
};
use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, ns_string};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(h) = handle.as_raw() else {
        return None;
    };
    // SAFETY: GPUI hands out a live NSView pointer for this window.
    let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

/// One-off setup for the HUD panel: click-through, no system shadow (its
/// rounded shape is drawn by GPUI), no AppKit show/hide animation (we fade),
/// stays visible on every Space and when another app is active.
pub fn configure(window: &Window) {
    let Some(w) = ns_window(window) else { return };
    w.setIgnoresMouseEvents(true);
    w.setHasShadow(false);
    w.setAnimationBehavior(NSWindowAnimationBehavior::None);
    w.setHidesOnDeactivate(false);
    w.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
}

/// Moves the panel to bottom-centre of the screen whose `NSScreenNumber` is
/// `display` (a `CGDirectDisplayID`), `bottom_offset` points above the
/// visible frame's bottom. Unknown display: the primary screen.
///
/// Takes the bare `NSWindow` so it can run outside any GPUI `App` borrow:
/// AppKit fires GPUI's move callback synchronously, which needs to borrow.
pub fn place(w: &NSWindow, display: u32, bottom_offset: f64) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let screens = NSScreen::screens(mtm);
    let screen = screens
        .iter()
        .find(|s| screen_number(s) == Some(display))
        .or_else(|| screens.firstObject());
    let Some(screen) = screen else { return };
    let visible = screen.visibleFrame();
    let size = w.frame().size;
    let origin = NSPoint::new(
        (visible.origin.x + (visible.size.width - size.width) / 2.).round(),
        (visible.origin.y + bottom_offset).round(),
    );
    w.setFrameOrigin(origin);
}

fn screen_number(screen: &NSScreen) -> Option<u32> {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))?;
    Some(number.downcast::<NSNumber>().ok()?.unsignedIntValue())
}

/// Shows the panel without activating Helm or making the panel key.
pub fn order_front(w: &NSWindow) {
    w.orderFrontRegardless();
}

/// Hides the panel; it stays alive for the next event.
pub fn order_out(window: &Window) {
    if let Some(w) = ns_window(window) {
        w.orderOut(None);
    }
}

/// Focus-test probe: is Helm the active app, and what is its key window (title, level)?
pub fn focus_state() -> String {
    let Some(mtm) = MainThreadMarker::new() else {
        return "off-main".into();
    };
    let app = NSApplication::sharedApplication(mtm);
    let key = app
        .keyWindow()
        .map(|w| format!("{:?}@{}", w.title().to_string(), w.level()));
    format!(
        "app_active={} key={}",
        app.isActive(),
        key.unwrap_or_else(|| "none".into())
    )
}

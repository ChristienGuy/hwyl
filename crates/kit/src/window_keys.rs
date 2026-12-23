//! ⌘Q / ⌘W for accessory apps.
//!
//! An accessory app has no main menu, so AppKit supplies no key equivalents
//! for Quit or Close: bind them in GPUI instead.

use gpui_kit::{App, KeyBinding, actions};

actions!(kit, [Quit, CloseWindow]);

/// Bind ⌘Q to quit the app and ⌘W to close the active window.
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &CloseWindow, cx| {
        let Some(window) = cx.active_window() else {
            log::warn!("⌘W: no active window");
            return;
        };
        // The window is leased out while it dispatches this keystroke, so
        // updating it here fails: close it once dispatch has finished.
        cx.defer(move |cx| {
            if let Err(err) = window.update(cx, |_, window, _| window.remove_window()) {
                log::warn!("⌘W: close failed: {err}");
            }
        });
    });
}

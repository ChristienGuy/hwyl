//! Settings window (HELM-10). Shared contract: the tray's "Settings…" calls
//! `open`; HELM-10 replaces the stub body.

use gpui_kit::App;

/// Open the settings window, or focus it if already open.
pub fn open(_cx: &mut App) {
    log::info!("settings requested");
}

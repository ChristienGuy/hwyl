//! App-wide state shared across modules as a GPUI global.

use gpui_kit::Global;

#[derive(Debug, Default)]
pub struct AppState {
    /// Paused: Hyper + snapping stand down until resumed from the menu bar.
    pub paused: bool,
}

impl Global for AppState {}

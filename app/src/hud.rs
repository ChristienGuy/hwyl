//! HUD panel (HELM-9). Shared contract: HELM-7 calls `show` after every
//! successful window move; HELM-9 replaces the stub body.

use geometry::{Action, Display, Plan};
use gpui_kit::App;

/// What just happened, for the HUD to draw.
#[derive(Debug, Clone)]
pub struct HudEvent {
    pub action: Action,
    pub plan: Plan,
    /// All displays (AX coords), for display-move diagrams.
    pub displays: Vec<Display>,
}

/// Show (or update) the HUD. Must never activate Helm or take key focus.
pub fn show(event: HudEvent, _cx: &mut App) {
    log::debug!("hud: {:?} → {:?}", event.action, event.plan.region);
}

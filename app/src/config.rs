//! Config types (shared contract). Loading + live reload from
//! `~/.config/helm/config.toml`: HELM-7. Read by the settings window (HELM-10)
//! via the `Config` global; HELM-7 replaces the global on reload.

use geometry::Action;
use gpui_kit::Global;
use platform::hyper::HyperKey;

/// One Hyper chord bound to a window action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub action: Action,
    pub key: HyperKey,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Points between snapped windows and screen edges.
    pub gap: f64,
    pub hud_enabled: bool,
    pub bindings: Vec<Binding>,
}

impl Global for Config {}

impl Default for Config {
    fn default() -> Self {
        use Action::*;
        use HyperKey as K;
        let b = |action, key| Binding { action, key };
        Self {
            gap: 0.0,
            hud_enabled: true,
            bindings: vec![
                b(SnapLeft, K::Left),
                b(SnapRight, K::Right),
                b(Maximise, K::Space),
                b(Centre, K::Down),
                b(Restore, K::Up),
                b(PrevDisplay, K::LeftBracket),
                b(NextDisplay, K::RightBracket),
            ],
        }
    }
}

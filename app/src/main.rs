//! Helm: Caps Lock as Hyper + keyboard window management.
//!
//! Module ownership (one issue each, keeps parallel branches apart):
//! - `tray`: menu-bar icon + menu (HELM-4)
//! - `hyper`: wiring platform's Hyper tap into the app (HELM-6)
//! - `actions` + `config`: action loop, AX moves, config file (HELM-7)
//! - `hud`: HUD panel (HELM-9)
//! - `settings`: settings window (HELM-10)

mod config;

fn main() {
    // HELM-4: GPUI app bootstrap (see prototypes/gpui on helm-2 branch), accessory policy, tray.
    let _ = config::Config::default();
}

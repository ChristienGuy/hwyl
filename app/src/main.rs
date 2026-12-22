//! Helm: Caps Lock as Hyper + keyboard window management.
//!
//! Module ownership (one issue each, keeps parallel branches apart):
//! - `tray` + `state`: menu-bar icon + menu, shared app state (HELM-4)
//! - `hyper`: wiring platform's Hyper tap into the app (HELM-6)
//! - `actions` + `config`: action loop, AX moves, config file (HELM-7)
//! - `hud`: HUD panel (HELM-9)
//! - `settings`: settings window (HELM-10)

mod actions;
mod config;
mod hud;
mod hyper;
mod settings;
mod state;
mod tray;

use gpui_kit::{ActivationPolicy, App};

use state::AppState;

fn main() {
    if std::env::args().any(|a| a == hyper::RESTORE_CAPS_FLAG) {
        hyper::restore_caps_and_exit();
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("helm=info")).init();

    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        // Theme tokens for kit components (gpui_kit::init already ran gpui_base::init).
        cx.set_global(kit::Theme::for_appearance(cx.window_appearance()));
        // Menu-bar utility: no Dock icon, no app menu.
        cx.set_activation_policy(ActivationPolicy::Accessory);
        cx.set_global(AppState::default());
        config::init(cx);
        actions::init(cx);

        if let Err(err) = tray::init(cx) {
            log::error!("menu bar item failed: {err:#}");
            cx.quit(); // async: don't remap Caps Lock on the way out
            return;
        }
        let on_chord = actions::chord_handler(cx);
        hyper::init(cx, on_chord);
        actions::run_cli(cx);
        hud::dev::init(cx); // --hud-demo, --focus-log, --hud-snapshot
        log::info!("helm {} running", env!("CARGO_PKG_VERSION"));
    });
}

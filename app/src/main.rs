//! Hwyl: Caps Lock as Hyper + keyboard window management.
//!
//! Module ownership (one issue each, keeps parallel branches apart):
//! - `tray` + `state`: menu-bar icon + menu, shared app state (HELM-4)
//! - `hyper`: wiring platform's Hyper tap into the app (HELM-6)
//! - `actions` + `config`: action loop, AX moves, config file (HELM-7)
//! - `carry_over`: settings from before the rename, when this was Helm (HELM-47)
//! - `catalog`: every action's name, label, drawing and default key
//! - `settings`: settings window (HELM-10)
//! - `setup`: permissions being set up, across a relaunch (HELM-51)
//! - `updates`: whether a newer release is out (HELM-52), and installing it (HELM-59)

mod actions;
mod carry_over;
mod catalog;
mod config;
#[cfg(test)]
mod guide;
mod hyper;
mod settings;
mod setup;
mod state;
mod tray;
mod updates;

use gpui_kit::{ActivationPolicy, App};

use state::AppState;

fn main() {
    if std::env::args().any(|a| a == hyper::RESTORE_CAPS_FLAG) {
        hyper::restore_caps_and_exit();
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("hwyl=info")).init();
    // Pictures of the settings window instead of the app.
    #[cfg(feature = "snapshot")]
    if let Some(done) = settings::snapshot_command() {
        if let Err(err) = done {
            eprintln!("{err:#}");
            std::process::exit(1);
        }
        return;
    }

    gpui_kit::application().run(|cx: &mut App| {
        kit::init(cx); // gpui-base + theme for the system appearance
        // Menu-bar utility: no Dock icon, no app menu.
        cx.set_activation_policy(ActivationPolicy::Accessory);
        kit::window_keys::init(cx); // no app menu, so ⌘Q / ⌘W need binding
        cx.set_global(AppState::default());
        carry_over::run();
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
        updates::init(cx);
        // Settings says what to do, then that shortcuts are on.
        let needs_setup = hyper::needs_setup(setup::in_progress(), cx);
        if needs_setup {
            setup::begin();
        }
        if needs_setup || std::env::args().any(|a| a == "--open-settings") {
            settings::open(cx);
        }
        log::info!("hwyl {} running", env!("CARGO_PKG_VERSION"));
    });
}

//! Hwyl: Caps Lock as Hyper + keyboard window management.
//!
//! Module ownership (one issue each, keeps parallel branches apart):
//! - `tray`: menu-bar icon + menu (HELM-4)
//! - `readiness`: whether shortcuts can work, and what is missing (HELM-65)
//! - `hyper`: wiring platform's Hyper tap into the app (HELM-6)
//! - `actions` + `config`: action loop, AX moves, config file (HELM-7)
//! - `carry_over`: settings from before the rename, when this was Helm (HELM-47)
//! - `catalog`: every action's name, label, drawing and default key
//! - `settings`: settings window (HELM-10)
//! - `setup`: permissions being set up, across a relaunch (HELM-51)
//! - `onboarding`: the first window, which teaches the shortcuts (HELM-77)
//! - `updates`: whether a newer release is out (HELM-52), and installing it (HELM-59)

mod actions;
mod carry_over;
mod catalog;
mod config;
#[cfg(test)]
mod guide;
mod hyper;
mod onboarding;
mod readiness;
mod settings;
mod setup;
mod tray;
mod updates;

use gpui_kit::{ActivationPolicy, App};

use readiness::{Launch, Off};

fn main() {
    if std::env::args().any(|a| a == hyper::RESTORE_CAPS_FLAG) {
        hyper::restore_caps_and_exit();
    }
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("hwyl=info,platform=info,kit=info"),
    )
    .init();
    // Pictures of the settings window instead of the app.
    #[cfg(feature = "snapshot")]
    #[expect(clippy::print_stderr, reason = "a command's answer")]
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
        carry_over::run();
        config::init(cx);
        actions::init(cx);

        if let Err(err) = tray::init(cx) {
            log::error!("menu bar item failed: {err:#}");
            cx.quit(); // async: don't remap Caps Lock on the way out
            return;
        }
        let on_chord = actions::chord_handler(cx);
        readiness::init(cx, on_chord);
        actions::run_cli(cx);
        updates::init(cx);
        let asked = |flag: &str| std::env::args().any(|a| a == flag);
        let launch = match readiness::now(cx).at_launch(setup::in_progress(), setup::onboarded()) {
            _ if asked("--onboarding") => Launch::Onboarding,
            Launch::Quiet if asked("--open-settings") => Launch::Settings,
            launch => launch,
        };
        show(launch, cx);
        log::info!("hwyl {} running", env!("CARGO_PKG_VERSION"));
    });
}

fn show(launch: Launch, cx: &mut App) {
    let ready = readiness::now(cx);
    if launch != Launch::Quiet && !ready.missing.is_empty() && ready.off != Some(Off::Disabled) {
        // Until someone has seen that shortcuts are on.
        setup::begin();
    }
    match launch {
        Launch::Quiet if ready.off.is_none() => {
            // It works already, so there is nothing to teach, nor will there
            // be if a permission is taken away.
            setup::finish_onboarding();
        }
        Launch::Quiet => {}
        Launch::Settings => settings::open(cx),
        Launch::Onboarding => onboarding::open(cx),
    }
}

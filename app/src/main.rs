//! Helm: Caps Lock as Hyper + keyboard window management.
//!
//! Module ownership (one issue each, keeps parallel branches apart):
//! - `tray` + `state`: menu-bar icon + menu, shared app state (HELM-4)
//! - `hyper`: wiring platform's Hyper tap into the app (HELM-6)
//! - `actions` + `config`: action loop, AX moves, config file (HELM-7)
//! - `hud`: HUD panel (HELM-9)
//! - `settings`: settings window (HELM-10)

mod config;
mod hyper;
mod state;
mod tray;

use gpui_kit::{ActivationPolicy, App, Global};

use state::AppState;
use std::time::Duration;

/// Live Hyper tap; `None` if permissions are missing (settings window will surface it, HELM-10).
struct HyperGlobal(Option<hyper::Hyper>);
impl Global for HyperGlobal {}

fn main() {
    if std::env::args().any(|a| a == hyper::RESTORE_CAPS_FLAG) {
        hyper::restore_caps_and_exit();
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("helm=info")).init();
    let _ = config::Config::default();

    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        // Menu-bar utility: no Dock icon, no app menu.
        cx.set_activation_policy(ActivationPolicy::Accessory);
        cx.set_global(AppState::default());

        if let Err(err) = tray::init(cx) {
            log::error!("menu bar item failed: {err:#}");
            cx.quit();
        }
        start_hyper(cx);
        log::info!("helm {} running", env!("CARGO_PKG_VERSION"));
    });
}

/// Start the Hyper tap and keep it in step with Pause. Chords are only logged until HELM-7.
fn start_hyper(cx: &mut App) {
    let mut tap = hyper::Hyper::new(|key| log::info!("hyper chord: {key:?}"));
    if let Err(err) = tap.resume() {
        log::warn!("hyper not started: {err}");
    }
    cx.set_global(HyperGlobal(Some(tap)));
    // Start as soon as permissions are granted in System Settings, without a relaunch.
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let started = cx.update(|cx| {
                if cx.global::<AppState>().paused {
                    return false;
                }
                let Some(tap) = cx.global_mut::<HyperGlobal>().0.as_mut() else {
                    return true; // --no-hyper: nothing to start
                };
                if !tap.is_paused() || !hyper::permissions_ready() {
                    return false;
                }
                match tap.resume() {
                    Ok(()) => log::info!("permissions granted: hyper started"),
                    Err(err) => log::warn!("hyper start after grant failed: {err}"),
                }
                true
            });
            if started {
                break;
            }
        }
    })
    .detach();
    cx.observe_global::<AppState>(|cx| {
        let paused = cx.global::<AppState>().paused;
        let Some(tap) = cx.global_mut::<HyperGlobal>().0.as_mut() else {
            return;
        };
        if paused {
            tap.pause();
        } else if let Err(err) = tap.resume() {
            log::warn!("hyper resume failed: {err}");
        }
    })
    .detach();
}

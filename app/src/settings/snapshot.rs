//! In-process snapshots of the settings window (`--features snapshot`).
//!
//! ```sh
//! cargo run -p helm --features snapshot -- --no-hyper --open-settings --settings-snapshot
//! ```
//!
//! Writes `app/screenshots/settings-{light,dark}.png` with Input Monitoring
//! missing, `settings-granted-{light,dark}.png` with everything granted, then
//! `settings-config-swap.png` after replacing the `Config` global (checks the
//! shortcuts list re-renders; Accessibility missing, launch at login
//! unavailable), calls `open` again (logs the window count: stays 1), then quits.

use std::time::Duration;

use geometry::Action;
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Entity};
use kit::{Mode, Theme};
use platform::hyper::HyperKey;
use platform::login_item;

use super::view::{Settings, Snapshot};
use crate::config::{Binding, Config};

pub fn requested() -> bool {
    std::env::args().any(|a| a == "--settings-snapshot")
}

/// `--login-item-probe`: register then unregister the login item, logging
/// each status, then quit. Run from the signed bundle only.
pub fn probe_requested() -> bool {
    std::env::args().any(|a| a == "--login-item-probe")
}

pub fn start(handle: AnyWindowHandle, view: Entity<Settings>, cx: &mut App) {
    if probe_requested() {
        probe();
        cx.quit();
        return;
    }
    cx.spawn(async move |cx| run(handle, view, cx).await)
        .detach();
}

fn probe() {
    let before = login_item::status();
    log::info!("[probe] status before: {before:?}");
    if before.is_on() {
        // Don't unregister a login item someone set up for real.
        log::warn!("[probe] already registered; leaving it alone");
        return;
    }
    log::info!("[probe] register: {:?}", login_item::register());
    log::info!("[probe] status after register: {:?}", login_item::status());
    log::info!("[probe] unregister: {:?}", login_item::unregister());
    log::info!(
        "[probe] status after unregister: {:?}",
        login_item::status()
    );
}

async fn run(handle: AnyWindowHandle, view: Entity<Settings>, cx: &mut AsyncApp) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots");
    let _ = std::fs::create_dir_all(dir);

    // Frames may not run between shots, so a transition can start in the shot
    // itself. Without motion every shot is the settled state.
    cx.update(|cx| cx.set_reduce_motion(true));

    let missing = Snapshot {
        accessibility: true,
        input_monitoring: false,
        login: login_item::Status::RequiresApproval,
        login_available: true,
    };
    let granted = Snapshot {
        accessibility: true,
        input_monitoring: true,
        login: login_item::Status::Enabled,
        login_available: true,
    };
    for (status, prefix) in [(missing, "settings"), (granted, "settings-granted")] {
        cx.update(|cx| view.update(cx, |v, cx| v.force_status(status, cx)));
        for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
            cx.update(|cx| Theme::new(mode).apply(cx));
            shoot(handle, &format!("{dir}/{prefix}-{name}.png"), cx).await;
        }
    }

    // Live re-render: swap the Config global, as HELM-7's reload will.
    cx.update(|cx| {
        let config = Config {
            bindings: vec![
                Binding {
                    action: Action::Maximise,
                    key: HyperKey::Up,
                },
                Binding {
                    action: Action::NextDisplay,
                    key: HyperKey::Right,
                },
            ],
            ..Config::default()
        };
        cx.set_global(config);
        view.update(cx, |v, cx| {
            v.force_status(
                Snapshot {
                    accessibility: false,
                    input_monitoring: true,
                    login: login_item::Status::NotFound,
                    login_available: false,
                },
                cx,
            )
        });
    });
    shoot(handle, &format!("{dir}/settings-config-swap.png"), cx).await;

    // Single instance: a second `open` focuses rather than opening another.
    cx.update(super::open);
    cx.background_executor()
        .timer(Duration::from_millis(500))
        .await;
    cx.update(|cx| {
        log::info!(
            "[snapshot] windows after second open: {}",
            cx.windows().len()
        )
    });

    cx.update(|cx| cx.quit());
}

async fn shoot(handle: AnyWindowHandle, path: &str, cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(700))
        .await;
    kit::snapshot::capture(handle, path, cx);
}

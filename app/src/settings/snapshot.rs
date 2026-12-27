//! In-process snapshots of the settings window (`--features snapshot`).
//!
//! ```sh
//! cargo run -p hwyl --features snapshot -- --no-hyper --open-settings --settings-snapshot
//! ```
//!
//! Writes `app/screenshots/settings-{light,dark}.png` with Input Monitoring
//! missing, `settings-first-run-{light,dark}.png` with both missing,
//! `settings-partial-{light,dark}.png` the same with Accessibility on for
//! but not for all apps, `settings-reopen-{light,dark}.png` back from being asked for Input
//! Monitoring, `settings-failed-{light,dark}.png` with everything granted but
//! no shortcuts, `settings-ready-{light,dark}.png` just after both were granted,
//! `settings-granted-{light,dark}.png` with everything granted,
//! `settings-app-{light,dark}.png` the same with the app settings open,
//! `settings-approval-{light,dark}.png` open with launch at login waiting for
//! approval, `settings-app-unbundled-light.png` open and not run from Hwyl.app,
//! `settings-app-automatic-{light,dark}.png` open with automatic updates on and
//! one available, `settings-app-no-updates-{light,dark}.png` open with neither
//! checks nor automatic updates, `settings-update-{light,dark}.png` with a new
//! version out, `settings-updating-{light,dark}.png` with it being installed,
//! `settings-update-failed-{light,dark}.png` after that failed, then
//! `settings-config-swap.png` after replacing the `Config` global (checks the
//! shortcuts list re-renders; Accessibility missing), `settings-recording-{light,dark}.png` (a row recording,
//! after a plain key) and `settings-moved-{light,dark}.png` (Maximise took
//! Left: toast with Undo, saved tint, Reset, Left half unbound), calls
//! `open` again (logs the window count: stays 1), then quits.
//!
//! Recording shots don't write the config: the recorder is set directly.

use std::time::Duration;

use geometry::Action;
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Entity};
use kit::{Mode, Theme};
use platform::keys::KeyCode;
use platform::login_item;
use platform::permissions::Accessibility;
use platform::updater::Pretend;

use super::Settings;
use super::recorder::{Hint, Moved, Recorder};
use super::status::Snapshot;
use crate::config::{Binding, Config};
use crate::hyper::Health;
use crate::updates;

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
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        // As in a release.
        updates::pretend(cx);
    });

    let missing = Snapshot {
        accessibility: Accessibility::AllApps,
        input_monitoring: false,
        login: login_item::Status::RequiresApproval,
        login_available: true,
    };
    let granted = Snapshot {
        accessibility: Accessibility::AllApps,
        input_monitoring: true,
        login: login_item::Status::Enabled,
        login_available: true,
    };
    let first_run = Snapshot {
        accessibility: Accessibility::Off,
        input_monitoring: false,
        login: login_item::Status::NotRegistered,
        login_available: true,
    };
    let partial = Snapshot {
        accessibility: Accessibility::Partial,
        ..first_run
    };
    for (status, setup, health, back, prefix) in [
        (missing, true, Health::Off, false, "settings"),
        (first_run, true, Health::Off, false, "settings-first-run"),
        (partial, true, Health::Off, false, "settings-partial"),
        (missing, true, Health::Off, true, "settings-reopen"),
        (granted, true, Health::Stuck, false, "settings-failed"),
        (granted, true, Health::On, false, "settings-ready"),
        (granted, false, Health::On, false, "settings-granted"),
    ] {
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.force_status(status, cx);
                v.force_setup(setup, health, back, cx);
            })
        });
        for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
            cx.update(|cx| Theme::new(mode).apply(cx));
            shoot(handle, &format!("{dir}/{prefix}-{name}.png"), cx).await;
        }
    }

    let approval = Snapshot {
        login: login_item::Status::RequiresApproval,
        ..granted
    };
    for (status, prefix) in [(granted, "settings-app"), (approval, "settings-approval")] {
        cx.update(|cx| {
            view.update(cx, |v, cx| {
                v.force_status(status, cx);
                v.set_app_open(true, cx);
            })
        });
        for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
            cx.update(|cx| Theme::new(mode).apply(cx));
            shoot(handle, &format!("{dir}/{prefix}-{name}.png"), cx).await;
        }
    }

    let unbundled = Snapshot {
        login: login_item::Status::NotFound,
        login_available: false,
        ..granted
    };
    cx.update(|cx| {
        Theme::new(Mode::Light).apply(cx);
        updates::force(None, cx);
        view.update(cx, |v, cx| v.force_status(unbundled, cx));
    });
    shoot(
        handle,
        &format!("{dir}/settings-app-unbundled-light.png"),
        cx,
    )
    .await;

    cx.update(updates::pretend);
    for (open, checks, automatic, prefix) in [
        (true, true, true, "settings-app-automatic"),
        (true, false, false, "settings-app-no-updates"),
        (false, true, false, "settings-update"),
    ] {
        cx.update(|cx| {
            cx.set_global(Config {
                check_for_updates: checks,
                update_automatically: automatic,
                ..Config::default()
            });
            updates::pretend_found("0.10.0", cx);
            view.update(cx, |v, cx| {
                v.force_status(granted, cx);
                v.set_app_open(open, cx);
            });
        });
        for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
            cx.update(|cx| Theme::new(mode).apply(cx));
            shoot(handle, &format!("{dir}/{prefix}-{name}.png"), cx).await;
        }
    }
    cx.update(updates::update);
    for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
        cx.update(|cx| Theme::new(mode).apply(cx));
        shoot(handle, &format!("{dir}/settings-updating-{name}.png"), cx).await;
    }
    cx.update(|cx| {
        updates::pretend_next(Pretend::Failed, cx);
    });
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            // The window may be behind others.
            v.active = true;
            v.tell_failed_update(cx);
        });
    });
    for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
        cx.update(|cx| Theme::new(mode).apply(cx));
        let path = format!("{dir}/settings-update-failed-{name}.png");
        shoot(handle, &path, cx).await;
    }
    cx.update(|cx| {
        updates::force(None, cx);
        view.update(cx, |v, cx| v.toast(None, cx));
    });

    // Live re-render: swap the Config global, as HELM-7's reload will.
    cx.update(|cx| {
        let config = Config {
            bindings: vec![
                Binding {
                    action: Action::Maximise,
                    key: KeyCode::UP,
                },
                Binding {
                    action: Action::NextDisplay,
                    key: KeyCode::RIGHT,
                },
            ],
            ..Config::default()
        };
        cx.set_global(config);
        view.update(cx, |v, cx| {
            v.force_status(
                Snapshot {
                    accessibility: Accessibility::Off,
                    input_monitoring: true,
                    login: login_item::Status::NotFound,
                    login_available: false,
                },
                cx,
            )
        });
    });
    shoot(handle, &format!("{dir}/settings-config-swap.png"), cx).await;

    // Recording, after a plain key.
    cx.update(|cx| {
        cx.set_global(Config::default());
        view.update(cx, |v, cx| {
            v.force_status(granted, cx);
            v.force_recorder(
                Recorder {
                    recording: Some(Action::Centre),
                    hint: Some((Action::Centre, Hint::HoldHyper)),
                    ..Recorder::default()
                },
                cx,
            );
        });
    });
    for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
        cx.update(|cx| Theme::new(mode).apply(cx));
        shoot(handle, &format!("{dir}/settings-recording-{name}.png"), cx).await;
    }

    // Maximise took Left from Left half, just now.
    cx.update(|cx| {
        let config =
            crate::config::parse("[bindings]\nmaximise = \"left\"\nsnap-left = \"none\"\n")
                .expect("valid config");
        cx.set_global(config);
        view.update(cx, |v, cx| {
            v.force_recorder(
                Recorder {
                    moved: Some(Moved {
                        to: Action::Maximise,
                        from: Action::SnapLeft,
                        key: KeyCode::LEFT,
                        previous: Some(KeyCode::SPACE),
                    }),
                    saved: Some(Action::Maximise),
                    ..Recorder::default()
                },
                cx,
            )
        });
    });
    for (mode, name) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
        cx.update(|cx| Theme::new(mode).apply(cx));
        shoot(handle, &format!("{dir}/settings-moved-{name}.png"), cx).await;
    }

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

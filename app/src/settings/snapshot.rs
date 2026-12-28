//! Pictures of the settings window (`--features snapshot`): a list of states,
//! each drawn with no window on screen and compared with its PNGs in
//! `app/screenshots/`.
//!
//! ```sh
//! just settings-check    # every state against its pictures
//! just settings-accept   # keep the new renders
//! ```
//!
//! A state says everything its picture shows, and is drawn in an app of its
//! own, so nothing is left over from another. Nothing is read from this Mac but
//! its fonts and keyboard layout.
//!
//! Also `--login-item-probe`.

use std::path::PathBuf;

use anyhow::{Context as _, Result, anyhow};
use gpui_kit::{App, AppContext as _, Pixels, Size, px, size};
use kit::Mode;
use kit::snapshot::{Baselines, RgbaImage, Shot, Windowless};
use platform::keys::KeyCode;
use platform::login_item;
use platform::permissions::Accessibility;
use platform::updater::Pretend;

use super::Settings;
use super::recorder::{Hint, Moved, Recorder};
use super::status::Snapshot;
use crate::config;
use crate::hyper::Health;
use crate::updates;

const BASELINES: Baselines = Baselines {
    name: "settings",
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots"),
    ours: |name| name.ends_with(".png"),
};

/// The window's size, as macOS makes the 720x740 asked for in `open`.
const SIZE: Size<Pixels> = size(px(720.), px(741.));

/// Nothing can be written here, so no state can reach the real config.
const NO_CONFIG: &str = "/dev/null/config.toml";

/// The version a state's check finds.
const NEWER: &str = "0.10.0";

/// A state's pictures: the end of each file's name, and its theme.
type Modes = &'static [(&'static str, Mode)];
const BOTH: Modes = &[("-light", Mode::Light), ("-dark", Mode::Dark)];

/// Everything one picture shows.
struct State {
    /// The file's name, up to the mode.
    name: &'static str,
    modes: Modes,
    /// Permissions and launch at login.
    status: Snapshot,
    health: Health,
    /// A permission was missing earlier.
    setup: bool,
    /// Someone came back after being asked for Input Monitoring.
    back: bool,
    /// As `config.toml`.
    config: &'static str,
    updates: Updates,
    /// The app settings' pop-over.
    app_open: bool,
    /// A toast has no field: one comes with a moved shortcut here, or with
    /// [`Updates::Failed`].
    recorder: Option<Recorder>,
}

/// What is known of updates.
#[derive(Clone, Copy, PartialEq)]
enum Updates {
    /// A release, which can install them, with nothing newer.
    UpToDate,
    /// A build that can't install them, with nothing newer.
    CantInstall,
    /// A release that found a newer version.
    Found,
    /// Then was asked to install it.
    Updating,
    /// Then failed to.
    Failed,
}

impl Updates {
    /// Sets them up, after the config.
    fn pretend(self, cx: &mut App) {
        if self == Updates::CantInstall {
            updates::force(None, cx);
            return;
        }
        updates::pretend(cx);
        if self == Updates::UpToDate {
            return;
        }
        updates::pretend_found(NEWER, cx);
        if self == Updates::Found {
            return;
        }
        updates::update(cx);
        if self == Updates::Failed {
            updates::pretend_next(Pretend::Failed, cx);
        }
    }
}

const GRANTED: Snapshot = Snapshot {
    accessibility: Accessibility::AllApps,
    input_monitoring: true,
    login: login_item::Status::Enabled,
    login_available: true,
};
const NEEDS_APPROVAL: Snapshot = Snapshot {
    login: login_item::Status::RequiresApproval,
    ..GRANTED
};
const NO_INPUT_MONITORING: Snapshot = Snapshot {
    input_monitoring: false,
    ..NEEDS_APPROVAL
};
const FIRST_RUN: Snapshot = Snapshot {
    accessibility: Accessibility::Off,
    input_monitoring: false,
    login: login_item::Status::NotRegistered,
    login_available: true,
};

/// Every picture. [`State::new`] is the window with nothing to say; each entry
/// says how it differs.
fn states() -> Vec<State> {
    let new = State::new;
    // A permission missing, so Hyper is off.
    let missing = |name, status| State {
        status,
        health: Health::Off,
        setup: true,
        ..new(name)
    };
    let app = |name| State {
        app_open: true,
        ..new(name)
    };
    let update = |name, updates| State {
        updates,
        ..new(name)
    };
    vec![
        missing("settings", NO_INPUT_MONITORING),
        missing("settings-first-run", FIRST_RUN),
        missing(
            "settings-partial",
            Snapshot {
                accessibility: Accessibility::Partial,
                ..FIRST_RUN
            },
        ),
        State {
            back: true,
            ..missing("settings-reopen", NO_INPUT_MONITORING)
        },
        State {
            health: Health::Stuck,
            setup: true,
            ..new("settings-failed")
        },
        State {
            setup: true,
            ..new("settings-ready")
        },
        new("settings-granted"),
        app("settings-app"),
        State {
            status: NEEDS_APPROVAL,
            ..app("settings-approval")
        },
        State {
            modes: &[("-light", Mode::Light)],
            status: Snapshot {
                login: login_item::Status::NotFound,
                login_available: false,
                ..GRANTED
            },
            updates: Updates::CantInstall,
            ..app("settings-app-unbundled")
        },
        State {
            config: "update-automatically = true",
            updates: Updates::Found,
            ..app("settings-app-automatic")
        },
        State {
            config: "check-for-updates = false",
            updates: Updates::Found,
            ..app("settings-app-no-updates")
        },
        update("settings-update", Updates::Found),
        update("settings-updating", Updates::Updating),
        update("settings-update-failed", Updates::Failed),
        // Shortcuts that aren't the defaults, most of them unbound.
        State {
            modes: &[("", Mode::Dark)],
            status: Snapshot {
                accessibility: Accessibility::Off,
                input_monitoring: true,
                login: login_item::Status::NotFound,
                login_available: false,
            },
            config: r#"
                [bindings]
                snap-left = "none"
                snap-right = "none"
                maximise = "up"
                centre = "none"
                restore = "none"
                prev-display = "none"
                next-display = "right"
            "#,
            ..new("settings-config-swap")
        },
        // A row recording, after a plain key.
        State {
            recorder: Some(Recorder {
                recording: Some(geometry::Action::Centre),
                hint: Some((geometry::Action::Centre, Hint::HoldHyper)),
                ..Recorder::default()
            }),
            ..new("settings-recording")
        },
        // Maximise took Left from Left half, just now.
        State {
            config: r#"
                [bindings]
                maximise = "left"
                snap-left = "none"
            "#,
            recorder: Some(Recorder {
                moved: Some(Moved {
                    to: geometry::Action::Maximise,
                    from: geometry::Action::SnapLeft,
                    key: KeyCode::LEFT,
                    previous: Some(KeyCode::SPACE),
                }),
                saved: Some(geometry::Action::Maximise),
                ..Recorder::default()
            }),
            ..new("settings-moved")
        },
    ]
}

impl State {
    /// Everything granted, shortcuts on, the default config and nothing newer.
    fn new(name: &'static str) -> Self {
        Self {
            name,
            modes: BOTH,
            status: GRANTED,
            health: Health::On,
            setup: false,
            back: false,
            config: "",
            updates: Updates::UpToDate,
            app_open: false,
            recorder: None,
        }
    }

    /// The window in this state, in an app of its own.
    fn render(&self, mode: Mode) -> Result<RgbaImage> {
        let config = config::parse(self.config)?;
        Windowless::new().render_in(mode, SIZE, |window, cx| {
            // Without motion a picture is the settled state.
            cx.set_reduce_motion(true);
            cx.set_global(config);
            self.updates.pretend(cx);
            let view = cx.new(|cx| {
                Settings::starting_from(self.status, false, PathBuf::from(NO_CONFIG), window, cx)
            });
            view.update(cx, |view, cx| {
                // Both also stop the window reading this Mac from here on.
                view.force_status(self.status, cx);
                view.force_setup(self.setup, self.health, self.back, cx);
                // Someone is looking, which a toast may wait for.
                view.active = true;
                view.set_app_open(self.app_open, cx);
                if let Some(recorder) = self.recorder {
                    view.force_recorder(recorder, cx);
                }
            });
            cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
        })
    }
}

/// Every state's pictures, by file name.
fn shots() -> Result<Vec<Shot>> {
    let mut shots = Vec::new();
    for state in states() {
        for &(suffix, mode) in state.modes {
            let name = format!("{}{suffix}.png", state.name);
            let image = state.render(mode).with_context(|| name.clone())?;
            shots.push((name, image));
        }
    }
    Ok(shots)
}

/// Runs `--settings-check` or `--settings-accept`, if asked to. The app itself
/// must not start then.
pub fn command() -> Option<Result<()>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--settings-check"] => Baselines::check,
        ["--settings-accept"] => Baselines::accept,
        ref args if args.contains(&"--settings-check") || args.contains(&"--settings-accept") => {
            let why = "--settings-check and --settings-accept take no other arguments";
            return Some(Err(anyhow!(why)));
        }
        _ => return None,
    };
    Some(shots().and_then(|shots| run(&BASELINES, &shots)))
}

/// `--login-item-probe`: register then unregister the login item, logging
/// each status, then quit. Run from the signed bundle only.
pub fn probe_requested() -> bool {
    std::env::args().any(|a| a == "--login-item-probe")
}

pub fn probe() {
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

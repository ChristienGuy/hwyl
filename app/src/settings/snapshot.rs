//! Pictures of the settings window, and of onboarding, which it starts as
//! (`--features snapshot`): a list of states, each drawn with no window on screen and compared with its PNGs in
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
use geometry::Action;
use gpui_kit::{App, AppContext as _, size};
use kit::snapshot::{Baselines, RgbaImage, Shot, Windowless};
use kit::{Mode, Theme};
use platform::keys::KeyCode;
use platform::login_item;
use platform::updater::Pretend;

use super::Settings;
use super::recorder;
use super::status::{InputMonitoringAsked, LoginItem, Strip};
use super::view;
use crate::config;
use crate::readiness::{self, Off, Permission, Readiness};
use crate::updates;

const BASELINES: Baselines = Baselines {
    name: "settings",
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots"),
    ours: |name| name.ends_with(".png"),
};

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
    login: LoginItem,
    /// The permissions missing.
    missing: &'static [Permission],
    off: Option<Off>,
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
    recorder: Option<recorder::Pretend>,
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
            updates::pretend_local(cx);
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

const ENABLED: LoginItem = login(login_item::Status::Enabled);
const NEEDS_APPROVAL: LoginItem = login(login_item::Status::RequiresApproval);
const NOT_REGISTERED: LoginItem = login(login_item::Status::NotRegistered);
const UNBUNDLED: LoginItem = LoginItem {
    available: false,
    ..login(login_item::Status::NotFound)
};

const fn login(status: login_item::Status) -> LoginItem {
    LoginItem {
        status,
        available: true,
    }
}

/// Every picture. [`State::new`] is the window with nothing to say; each entry
/// says how it differs.
fn states() -> Vec<State> {
    use Permission::{Accessibility, AccessibilityForAll, InputMonitoring};
    let new = State::new;
    // A permission missing, so Hyper is off.
    let missing = |name, login, missing| State {
        login,
        missing,
        off: Some(Off::Missing),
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
        missing("settings", NEEDS_APPROVAL, &[InputMonitoring]),
        missing(
            "settings-first-run",
            NOT_REGISTERED,
            &[Accessibility, InputMonitoring],
        ),
        missing(
            "settings-partial",
            NOT_REGISTERED,
            &[AccessibilityForAll, InputMonitoring],
        ),
        State {
            back: true,
            ..missing("settings-reopen", NEEDS_APPROVAL, &[InputMonitoring])
        },
        State {
            off: Some(Off::Stuck),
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
            login: NEEDS_APPROVAL,
            ..app("settings-approval")
        },
        State {
            modes: &[("-light", Mode::Light)],
            login: UNBUNDLED,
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
            login: UNBUNDLED,
            missing: &[Accessibility],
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
            recorder: Some(recorder::Pretend::HoldHyper(Action::Centre)),
            ..new("settings-recording")
        },
        // Maximise took Left from Left half, just now.
        State {
            config: r#"
                [bindings]
                maximise = "left"
                snap-left = "none"
            "#,
            recorder: Some(recorder::Pretend::Took(Action::Maximise, KeyCode::LEFT)),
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
            login: ENABLED,
            missing: &[],
            off: None,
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
        let ready = Readiness {
            missing: self.missing.to_vec(),
            paused: false,
            off: self.off,
        };
        let strip = Strip::of(&ready, self.setup, self.back);
        let size = size(view::WIDTH, view::height(strip.as_ref(), &Theme::new(mode)));
        Windowless::new().render_in(mode, size, |window, cx| {
            // Without motion a picture is the settled state.
            cx.set_reduce_motion(true);
            cx.set_global(config);
            readiness::pretend(ready, cx);
            self.updates.pretend(cx);
            // Known from the start, or the window would change size.
            if self.back {
                cx.set_global(InputMonitoringAsked);
            }
            let view = cx.new(|cx| {
                Settings::starting_from(
                    self.login,
                    self.setup,
                    PathBuf::from(NO_CONFIG),
                    window,
                    cx,
                )
            });
            view.update(cx, |view, cx| {
                // Both also stop the window reading this Mac from here on.
                view.force_login(self.login, cx);
                view.force_setup(self.setup, self.back, cx);
                // Someone is looking, which a toast may wait for.
                view.toasts.force_looking(cx);
                view.set_app_open(self.app_open, cx);
                if let Some(recorder) = self.recorder {
                    view.recorder.pretend(recorder, cx);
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
    let all = || {
        let mut all = shots()?;
        all.extend(crate::onboarding::shots()?);
        run(&BASELINES, &all)
    };
    Some(all())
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

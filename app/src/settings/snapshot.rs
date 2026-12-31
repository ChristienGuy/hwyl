//! The settings window's pictures, a list of states: see `pictures.rs`.

use std::path::PathBuf;

use anyhow::Result;
use geometry::Action;
use gpui_kit::{App, AppContext as _, size};
use kit::snapshot::{RgbaImage, Shot};
use kit::{Mode, Theme};
use platform::keys::KeyCode;
use platform::login_item;
use platform::updater::Pretend;

use super::Settings;
use super::recorder;
use super::status::{LoginItem, Setup, Strip};
use super::view;
use crate::pictures::{self, BOTH, Mac, Modes};
use crate::readiness::{Off, Permission};
use crate::updates;

/// Nothing can be written here, so no state can reach the real config.
const NO_CONFIG: &str = "/dev/null/config.toml";

/// The version a state's check finds.
const NEWER: &str = "0.10.0";

/// Everything one picture shows.
struct State {
    /// The file's name, up to the mode.
    name: &'static str,
    modes: Modes,
    login: LoginItem,
    mac: Mac,
    setup: Setup,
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
        mac: Mac {
            missing,
            off: Some(Off::Missing),
            ..Mac::READY
        },
        setup: Setup::Unseen,
        ..new(name)
    };
    let configured = |config| Mac {
        config,
        ..Mac::READY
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
        {
            let mut reopen = missing("settings-reopen", NEEDS_APPROVAL, &[InputMonitoring]);
            reopen.mac.back = true;
            reopen
        },
        State {
            mac: Mac {
                off: Some(Off::Stuck),
                ..Mac::READY
            },
            setup: Setup::Unseen,
            ..new("settings-failed")
        },
        State {
            setup: Setup::Unseen,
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
            mac: configured("update-automatically = true"),
            updates: Updates::Found,
            ..app("settings-app-automatic")
        },
        State {
            mac: configured("check-for-updates = false"),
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
            mac: Mac {
                missing: &[Accessibility],
                ..configured(
                    r#"
                [bindings]
                snap-left = "none"
                snap-right = "none"
                maximise = "up"
                centre = "none"
                restore = "none"
                prev-display = "none"
                next-display = "right"
            "#,
                )
            },
            ..new("settings-config-swap")
        },
        // A row recording, after a plain key.
        State {
            recorder: Some(recorder::Pretend::HoldHyper(Action::Centre)),
            ..new("settings-recording")
        },
        // Maximise took Left from Left half, just now.
        State {
            mac: configured(
                r#"
                [bindings]
                maximise = "left"
                snap-left = "none"
            "#,
            ),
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
            mac: Mac::READY,
            setup: Setup::NotNeeded,
            updates: Updates::UpToDate,
            app_open: false,
            recorder: None,
        }
    }

    /// The window in this state, in an app of its own.
    fn render(&self, mode: Mode) -> Result<RgbaImage> {
        let strip = Strip::of(&self.mac.readiness(), self.setup, self.mac.back);
        let size = size(view::WIDTH, view::height(strip.as_ref(), &Theme::new(mode)));
        self.mac.draw(mode, size, |window, cx| {
            self.updates.pretend(cx);
            let view = cx.new(|cx| {
                Settings::starting_from(
                    self.login,
                    self.setup != Setup::NotNeeded,
                    PathBuf::from(NO_CONFIG),
                    window,
                    cx,
                )
            });
            view.update(cx, |view, cx| {
                // Both also stop the window reading this Mac from here on.
                view.force_login(self.login, cx);
                view.force_setup(self.setup, self.mac.back, cx);
                // Someone is looking, which a toast may wait for.
                view.toasts.force_looking(cx);
                view.set_app_open(self.app_open, cx);
                if let Some(recorder) = self.recorder {
                    view.recorder.pretend(recorder, cx);
                }
            });
            view
        })
    }
}

/// Every state's pictures, by file name.
pub fn shots() -> Result<Vec<Shot>> {
    let shots = |state: State| pictures::shots(state.name, state.modes, |mode| state.render(mode));
    let shots: Result<Vec<_>> = states().into_iter().map(shots).collect();
    Ok(shots?.concat())
}

//! What the window says about permissions, and launch at login: both re-read
//! while it is open.

use std::time::Duration;

use gpui_kit::{App, Context, Task};
use platform::login_item;

use super::Settings;
use crate::readiness::{self, Off, Permission, Readiness};
use crate::setup;

/// How often permission and login-item status are re-read while open.
const POLL: Duration = Duration::from_secs(1);

/// What macOS says about launch at login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginItem {
    pub status: login_item::Status,
    /// Running from an app bundle, so it can be set.
    pub available: bool,
}

impl LoginItem {
    pub fn read() -> Self {
        Self {
            status: login_item::status(),
            available: login_item::available(),
        }
    }
}

impl Permission {
    /// What is wrong.
    pub fn off(self) -> &'static str {
        match self {
            Permission::Accessibility => "Accessibility is off",
            Permission::AccessibilityForAll => "Accessibility isn't on for all apps",
            Permission::InputMonitoring => "Input Monitoring is off",
        }
    }

    pub fn why(self) -> &'static str {
        match self {
            Permission::Accessibility => "needed to move your windows",
            Permission::AccessibilityForAll => "needed to move windows",
            Permission::InputMonitoring => "needed to see Caps Lock",
        }
    }

    /// The button's text. Names the permission: a screen reader reads only
    /// the button, and there can be two.
    pub fn allow(self) -> &'static str {
        match self {
            Permission::Accessibility => "Allow Accessibility…",
            Permission::AccessibilityForAll => "Allow Accessibility for All…",
            Permission::InputMonitoring => "Allow Input Monitoring…",
        }
    }
}

/// What the strip under the header says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strip {
    Missing {
        permissions: Vec<Permission>,
        /// Also offer to quit and reopen.
        reopen: bool,
    },
    /// Everything is granted, but shortcuts keep failing to start.
    Failed,
    /// Set up in this window, and shortcuts now run.
    Ready,
}

/// Whether a permission was missing at some point while this window was open,
/// or before a relaunch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setup {
    NotNeeded,
    /// May be saved for the next launch: nobody has seen it end.
    Unseen,
    Seen,
}

impl Strip {
    /// `back`: someone came back to the window after being asked for Input
    /// Monitoring.
    pub(super) fn of(ready: &Readiness, setup: Setup, back: bool) -> Option<Self> {
        let missing = &ready.missing;
        if !missing.is_empty() {
            return Some(Strip::Missing {
                permissions: missing.clone(),
                reopen: ready.offers_reopen(back),
            });
        }
        match ready.off {
            Some(Off::Stuck) => Some(Strip::Failed),
            None if setup != Setup::NotNeeded => Some(Strip::Ready),
            _ => None,
        }
    }
}

/// Re-reads both every [`POLL`] until the view is dropped with its
/// window.
pub fn poll(cx: &mut Context<Settings>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                break;
            }
        }
    })
}

impl Settings {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.frozen {
            return;
        }
        readiness::check(cx);
        let login = LoginItem::read();
        if login != self.login {
            self.login = login;
            cx.notify();
        }
        self.finish_setup(cx);
    }

    /// Paused, or a permission came or went. Hyper starts a moment after the
    /// last grant.
    pub(super) fn readiness_changed(&mut self, cx: &mut Context<Self>) {
        if !readiness::now(cx).missing.is_empty() {
            self.setup = Setup::Unseen;
        }
        self.finish_setup(cx);
        cx.notify();
    }

    /// What to show under the header.
    pub(super) fn strip(&self, cx: &App) -> Option<Strip> {
        Strip::of(readiness::now(cx), self.setup, self.back)
    }

    /// Setup is over once someone has seen that shortcuts are on, so not
    /// while the window is behind System Settings: macOS may still offer to
    /// quit and reopen.
    pub(super) fn finish_setup(&mut self, cx: &App) {
        if self.setup == Setup::Unseen
            && self.active
            && !self.frozen
            && self.strip(cx) == Some(Strip::Ready)
        {
            setup::finish();
            self.setup = Setup::Seen;
        }
    }

    /// Pin launch at login (snapshots only).
    #[cfg(any(test, feature = "snapshot"))]
    pub fn force_login(&mut self, login: LoginItem, cx: &mut Context<Self>) {
        self.frozen = true;
        self.login = login;
        cx.notify();
    }

    /// Pin what else [`Strip::of`] goes by (snapshots only).
    #[cfg(any(test, feature = "snapshot"))]
    pub(super) fn force_setup(&mut self, setup: Setup, back: bool, cx: &mut Context<Self>) {
        self.frozen = true;
        self.setup = setup;
        self.back = back;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [Option<Off>; 6] = [
        None,
        Some(Off::Disabled),
        Some(Off::Paused),
        Some(Off::Missing),
        Some(Off::NotStarted),
        Some(Off::Stuck),
    ];

    fn ready(missing: &[Permission], off: Option<Off>) -> Readiness {
        Readiness {
            missing: missing.to_vec(),
            paused: off == Some(Off::Paused),
            off,
        }
    }

    #[test]
    fn access_to_partial_is_missing_and_not_called_off() {
        let for_all = Permission::AccessibilityForAll;
        assert_eq!(
            Strip::of(
                &ready(&[for_all], Some(Off::Missing)),
                Setup::NotNeeded,
                true
            ),
            Some(Strip::Missing {
                permissions: vec![for_all],
                reopen: false
            })
        );
        assert_ne!(for_all.off(), Permission::Accessibility.off());
    }

    #[test]
    fn a_missing_permission_shows_whatever_else_is_true() {
        let missing = [Permission::InputMonitoring];
        for setup in [Setup::NotNeeded, Setup::Unseen, Setup::Seen] {
            for off in EVERY {
                assert_eq!(
                    Strip::of(&ready(&missing, off), setup, false),
                    Some(Strip::Missing {
                        permissions: missing.to_vec(),
                        reopen: false
                    })
                );
            }
        }
    }

    #[test]
    fn reopening_is_offered_once_only_input_monitoring_is_left() {
        use Permission::{Accessibility, InputMonitoring};
        let reopen = |missing: &[Permission], back| match Strip::of(
            &ready(missing, Some(Off::Missing)),
            Setup::Unseen,
            back,
        ) {
            Some(Strip::Missing { reopen, .. }) => reopen,
            other => panic!("{other:?}"),
        };
        assert!(reopen(&[InputMonitoring], true));
        assert!(!reopen(&[InputMonitoring], false));
        assert!(!reopen(&[Accessibility, InputMonitoring], true));
        assert!(!reopen(&[Accessibility], true));
    }

    #[test]
    fn with_nothing_missing_only_ready_after_setup_and_failing_show() {
        for setup in [Setup::NotNeeded, Setup::Unseen, Setup::Seen] {
            for off in EVERY {
                let shown = match off {
                    Some(Off::Stuck) => Some(Strip::Failed),
                    // Not when settings opened with nothing to set up.
                    None if setup != Setup::NotNeeded => Some(Strip::Ready),
                    // Not started yet, or paused.
                    _ => None,
                };
                assert_eq!(Strip::of(&ready(&[], off), setup, true), shown, "{off:?}");
            }
        }
    }
}

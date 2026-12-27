//! Permission and launch-at-login status, re-read while the window is open.

use std::time::Duration;

use gpui_kit::{App, Context, Global, Task};
use platform::login_item;
use platform::permissions::{self, Accessibility};

use super::Settings;
use crate::hyper::{self, Health, Off};
use crate::setup;
use crate::updates::{self, Offer};

/// How often permission and login-item status are re-read while open.
const POLL: Duration = Duration::from_secs(1);

/// Live system state the view reflects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub accessibility: Accessibility,
    pub input_monitoring: bool,
    pub login: login_item::Status,
    /// Running from an app bundle, so launch at login can be set.
    pub login_available: bool,
}

impl Snapshot {
    pub fn read() -> Self {
        Self {
            accessibility: permissions::accessibility(),
            input_monitoring: permissions::input_monitoring_granted(),
            login: login_item::status(),
            login_available: login_item::available(),
        }
    }

    /// The permissions still to grant, in the order to ask for them.
    pub fn missing(self) -> Vec<Permission> {
        let accessibility = match self.accessibility {
            Accessibility::Off => Some(Permission::Accessibility),
            Accessibility::Partial => Some(Permission::AccessibilityForAll),
            Accessibility::AllApps => None,
        };
        let input_monitoring = (!self.input_monitoring).then_some(Permission::InputMonitoring);
        accessibility.into_iter().chain(input_monitoring).collect()
    }
}

/// A permission Hyper and snapping can't work without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    /// Not allowed for all apps. Perhaps for some: macOS doesn't say.
    AccessibilityForAll,
    InputMonitoring,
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

    /// Ask macOS, which adds the app to the pane's list, and open the pane.
    /// Both, as macOS doesn't always show its prompt again once refused.
    pub fn request(self, cx: &mut App) {
        begin_setup(cx);
        let pane = match self {
            Permission::Accessibility | Permission::AccessibilityForAll => {
                permissions::request_accessibility();
                permissions::ACCESSIBILITY_PANE_URL
            }
            Permission::InputMonitoring => {
                permissions::request_input_monitoring();
                cx.set_global(InputMonitoringAsked);
                permissions::INPUT_MONITORING_PANE_URL
            }
        };
        cx.open_url(pane);
    }
}

/// Have the next launch open this window, until shortcuts are seen to be on.
/// Not for `--no-hyper`, where they never are.
fn begin_setup(cx: &App) {
    if hyper::off(cx) != Some(Off::Disabled) {
        setup::begin();
    }
}

/// Quits as the menu does, so Caps Lock is given back on the way. The new
/// launch says in this window how it went.
pub fn quit_and_reopen(cx: &mut App) {
    begin_setup(cx);
    updates::restart(cx);
}

/// Set once this process asked for Input Monitoring. macOS may not tell a
/// running app that it was switched on.
pub struct InputMonitoringAsked;
impl Global for InputMonitoringAsked {}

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

/// What to say about a newer version. Nothing while something is wrong: that
/// comes first, except over an update that is on its way. `strip` reads the
/// permissions, so is asked only if it matters.
pub fn update_to_offer(strip: impl FnOnce() -> Option<Strip>, cx: &App) -> Option<Offer> {
    let offer = updates::offer(cx)?;
    let wrong = || matches!(strip(), Some(Strip::Missing { .. } | Strip::Failed));
    (offer == Offer::Updating || !wrong()).then_some(offer)
}

/// The same for the header and the menu bar, where updates that go in by
/// themselves aren't mentioned.
pub fn update_in_sight(strip: impl FnOnce() -> Option<Strip>, cx: &App) -> Option<Offer> {
    if updates::automatic(cx) {
        return None;
    }
    update_to_offer(strip, cx)
}

impl Strip {
    /// As a window opened now would show, for the menu bar.
    pub fn now(cx: &App) -> Option<Self> {
        Self::of(Snapshot::read(), false, hyper::health(cx), false)
    }

    /// `setup`: a permission was missing at some point while this window was
    /// open, or before a relaunch. `back`: someone came back to it after
    /// being asked for Input Monitoring.
    pub fn of(status: Snapshot, setup: bool, hyper: Health, back: bool) -> Option<Self> {
        let permissions = status.missing();
        if !permissions.is_empty() {
            let reopen = back && permissions == [Permission::InputMonitoring];
            return Some(Strip::Missing {
                permissions,
                reopen,
            });
        }
        match hyper {
            Health::Stuck => Some(Strip::Failed),
            Health::On if setup => Some(Strip::Ready),
            Health::On | Health::Off => None,
        }
    }
}

/// Re-reads the status every [`POLL`] until the view is dropped with its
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
        let status = Snapshot::read();
        // Hyper starts a moment after the last grant.
        let health = hyper::health(cx);
        if (status, health) != (self.status, self.health) {
            self.status = status;
            self.health = health;
            if !status.missing().is_empty() {
                self.setup = true;
                self.unseen = true;
            }
            cx.notify();
        }
        self.finish_setup();
        // A permission taken away while a row records.
        self.hyper_changed(cx);
    }

    /// What to show under the header.
    pub(super) fn strip(&self) -> Option<Strip> {
        Strip::of(self.status, self.setup, self.health, self.back)
    }

    /// Setup is over once someone has seen that shortcuts are on, so not
    /// while the window is behind System Settings: macOS may still offer to
    /// quit and reopen.
    pub(super) fn finish_setup(&mut self) {
        if self.unseen && self.active && !self.frozen && self.strip() == Some(Strip::Ready) {
            setup::finish();
            self.unseen = false;
        }
    }

    /// Pin the displayed status (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_status(&mut self, status: Snapshot, cx: &mut Context<Self>) {
        self.frozen = true;
        self.status = status;
        cx.notify();
    }

    /// Pin what else [`Strip::of`] goes by (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_setup(&mut self, setup: bool, health: Health, back: bool, cx: &mut Context<Self>) {
        self.frozen = true;
        self.setup = setup;
        self.health = health;
        self.back = back;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(accessibility: bool, input_monitoring: bool) -> Snapshot {
        Snapshot {
            accessibility: if accessibility {
                Accessibility::AllApps
            } else {
                Accessibility::Off
            },
            input_monitoring,
            login: login_item::Status::Enabled,
            login_available: true,
        }
    }

    #[test]
    fn missing_lists_accessibility_first() {
        use Permission::{Accessibility, InputMonitoring};
        assert_eq!(
            status(false, false).missing(),
            [Accessibility, InputMonitoring]
        );
        assert_eq!(status(false, true).missing(), [Accessibility]);
        assert_eq!(status(true, false).missing(), [InputMonitoring]);
        assert_eq!(status(true, true).missing(), []);
    }

    #[test]
    fn access_to_partial_is_missing_and_not_called_off() {
        let some = |input_monitoring| Snapshot {
            accessibility: Accessibility::Partial,
            ..status(true, input_monitoring)
        };
        let for_all = Permission::AccessibilityForAll;
        assert_eq!(some(true).missing(), [for_all]);
        assert_eq!(
            some(false).missing(),
            [for_all, Permission::InputMonitoring]
        );
        assert!(matches!(
            Strip::of(some(true), false, Health::Off, true),
            Some(Strip::Missing { reopen: false, .. })
        ));
        assert_ne!(for_all.off(), Permission::Accessibility.off());
    }

    #[test]
    fn a_missing_permission_shows_whatever_else_is_true() {
        for setup in [false, true] {
            for hyper in [Health::On, Health::Off, Health::Stuck] {
                assert_eq!(
                    Strip::of(status(true, false), setup, hyper, false),
                    Some(Strip::Missing {
                        permissions: vec![Permission::InputMonitoring],
                        reopen: false
                    })
                );
            }
        }
    }

    #[test]
    fn reopening_is_offered_once_only_input_monitoring_is_left() {
        let reopen = |status, back| match Strip::of(status, true, Health::Off, back) {
            Some(Strip::Missing { reopen, .. }) => reopen,
            other => panic!("{other:?}"),
        };
        assert!(reopen(status(true, false), true));
        assert!(!reopen(status(true, false), false));
        assert!(!reopen(status(false, false), true));
        assert!(!reopen(status(false, true), true));
    }

    #[test]
    fn ready_shows_only_after_setup_and_once_shortcuts_run() {
        let strip = |setup, hyper| Strip::of(status(true, true), setup, hyper, true);
        assert_eq!(strip(true, Health::On), Some(Strip::Ready));
        // Granted, but not started yet, or paused.
        assert_eq!(strip(true, Health::Off), None);
        // Settings opened with nothing to set up.
        assert_eq!(strip(false, Health::On), None);
    }

    #[test]
    fn failing_to_start_shows_with_or_without_setup() {
        for setup in [false, true] {
            assert_eq!(
                Strip::of(status(true, true), setup, Health::Stuck, false),
                Some(Strip::Failed)
            );
        }
    }
}

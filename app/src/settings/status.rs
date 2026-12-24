//! Permission and launch-at-login status, re-read while the window is open.

use std::time::Duration;

use gpui_kit::{App, Context, Task};
use platform::{login_item, permissions};

use super::Settings;
use crate::hyper;

/// How often permission and login-item status are re-read while open.
const POLL: Duration = Duration::from_secs(1);

/// Live system state the view reflects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub accessibility: bool,
    pub input_monitoring: bool,
    pub login: login_item::Status,
    /// Running from an app bundle, so launch at login can be set.
    pub login_available: bool,
}

impl Snapshot {
    pub fn read() -> Self {
        Self {
            accessibility: permissions::accessibility_trusted(false),
            input_monitoring: permissions::input_monitoring_granted(),
            login: login_item::status(),
            login_available: login_item::available(),
        }
    }

    /// The permissions still to grant, in the order to ask for them.
    pub fn missing(self) -> Vec<Permission> {
        [
            (self.accessibility, Permission::Accessibility),
            (self.input_monitoring, Permission::InputMonitoring),
        ]
        .into_iter()
        .filter_map(|(granted, permission)| (!granted).then_some(permission))
        .collect()
    }
}

/// A permission Hyper and snapping can't work without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    InputMonitoring,
}

impl Permission {
    pub fn off(self) -> &'static str {
        match self {
            Permission::Accessibility => "Accessibility is off",
            Permission::InputMonitoring => "Input Monitoring is off",
        }
    }

    pub fn why(self) -> &'static str {
        match self {
            Permission::Accessibility => "needed to move your windows",
            Permission::InputMonitoring => "needed to see Caps Lock",
        }
    }

    /// The button's text. Names the permission: a screen reader reads only
    /// the button, and there can be two.
    pub fn allow(self) -> &'static str {
        match self {
            Permission::Accessibility => "Allow Accessibility",
            Permission::InputMonitoring => "Allow Input Monitoring",
        }
    }

    /// Ask macOS, which adds the app to the pane's list, and open the pane.
    /// Both, as macOS doesn't always show its prompt again once refused.
    pub fn request(self, cx: &mut App) {
        let pane = match self {
            Permission::Accessibility => {
                permissions::accessibility_trusted(true);
                permissions::ACCESSIBILITY_PANE_URL
            }
            Permission::InputMonitoring => {
                permissions::request_input_monitoring();
                permissions::INPUT_MONITORING_PANE_URL
            }
        };
        cx.open_url(pane);
    }
}

/// What the strip under the header says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strip {
    Missing(Vec<Permission>),
    /// Set up in this window, and shortcuts now run.
    Ready,
}

impl Strip {
    /// `setup`: a permission was missing at some point while this window was
    /// open.
    pub fn of(status: Snapshot, setup: bool, shortcuts_on: bool) -> Option<Self> {
        let missing = status.missing();
        if !missing.is_empty() {
            Some(Strip::Missing(missing))
        } else {
            (setup && shortcuts_on).then_some(Strip::Ready)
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
        let shortcuts_on = hyper::off(cx).is_none();
        if (status, shortcuts_on) != (self.status, self.shortcuts_on) {
            self.status = status;
            self.shortcuts_on = shortcuts_on;
            self.setup |= !status.missing().is_empty();
            cx.notify();
        }
        // A permission taken away while a row records.
        self.hyper_changed(cx);
    }

    /// Pin the displayed status (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_status(&mut self, status: Snapshot, cx: &mut Context<Self>) {
        self.frozen = true;
        self.status = status;
        cx.notify();
    }

    /// Show the end of setting up: both permissions just granted (snapshots
    /// only).
    #[cfg(feature = "snapshot")]
    pub fn force_ready(&mut self, ready: bool, cx: &mut Context<Self>) {
        self.frozen = true;
        self.setup = ready;
        self.shortcuts_on = ready;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(accessibility: bool, input_monitoring: bool) -> Snapshot {
        Snapshot {
            accessibility,
            input_monitoring,
            login: login_item::Status::Enabled,
            login_available: true,
        }
    }

    #[test]
    fn missing_lists_accessibility_first() {
        use Permission::*;
        assert_eq!(
            status(false, false).missing(),
            [Accessibility, InputMonitoring]
        );
        assert_eq!(status(false, true).missing(), [Accessibility]);
        assert_eq!(status(true, false).missing(), [InputMonitoring]);
        assert_eq!(status(true, true).missing(), []);
    }

    #[test]
    fn a_missing_permission_shows_whatever_else_is_true() {
        for (setup, on) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(
                Strip::of(status(true, false), setup, on),
                Some(Strip::Missing(vec![Permission::InputMonitoring]))
            );
        }
    }

    #[test]
    fn ready_shows_only_after_setup_and_once_shortcuts_run() {
        let granted = status(true, true);
        assert_eq!(Strip::of(granted, true, true), Some(Strip::Ready));
        // Granted, but the tap hasn't started (or is paused).
        assert_eq!(Strip::of(granted, true, false), None);
        // Settings opened with nothing to set up.
        assert_eq!(Strip::of(granted, false, true), None);
    }
}

//! Permission and launch-at-login status, re-read while the window is open.

use std::time::Duration;

use gpui_kit::{Context, Task};
use platform::{login_item, permissions};

use super::Settings;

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

    /// The missing permission(s), what breaks, and the pane to open first.
    pub fn missing(self) -> Option<(&'static str, &'static str, &'static str)> {
        match (self.accessibility, self.input_monitoring) {
            (true, true) => None,
            (false, true) => Some((
                "Accessibility is off",
                "Helm can't move windows",
                permissions::ACCESSIBILITY_PANE_URL,
            )),
            (true, false) => Some((
                "Input Monitoring is off",
                "Hyper can't see Caps Lock",
                permissions::INPUT_MONITORING_PANE_URL,
            )),
            (false, false) => Some((
                "Accessibility and Input Monitoring are off",
                "Helm can't see Caps Lock or move windows",
                permissions::ACCESSIBILITY_PANE_URL,
            )),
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
        if status != self.status {
            self.status = status;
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
}

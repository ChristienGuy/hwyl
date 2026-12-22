//! Launch at login via `SMAppService.mainAppService` (macOS 13+).
//!
//! Registers the running app bundle itself, so it only works from an `.app`
//! (see [`available`]). A signed bundle that has never registered also
//! reports [`Status::NotFound`]; treat that as off.

use objc2_service_management::{SMAppService, SMAppServiceStatus};

/// System Settings → General → Login Items.
pub const LOGIN_ITEMS_PANE_URL: &str =
    "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";

/// Registration state of Helm's main-app login item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotRegistered,
    Enabled,
    /// Registered, but the user must allow it in Login Items settings.
    RequiresApproval,
    /// Never registered, or no bundle to register (bare debug binary).
    NotFound,
}

impl Status {
    /// Whether Helm is set to launch at login (approved or awaiting approval).
    pub fn is_on(self) -> bool {
        matches!(self, Status::Enabled | Status::RequiresApproval)
    }
}

/// Whether Helm runs from an app bundle, which `SMAppService` needs.
pub fn available() -> bool {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
        .unwrap_or(false)
}

fn service() -> objc2::rc::Retained<SMAppService> {
    // SAFETY: class method with no arguments; returns a retained singleton.
    unsafe { SMAppService::mainAppService() }
}

/// Current status. Cheap; safe to poll.
pub fn status() -> Status {
    // SAFETY: plain getter on a valid service object.
    match unsafe { service().status() } {
        SMAppServiceStatus::Enabled => Status::Enabled,
        SMAppServiceStatus::RequiresApproval => Status::RequiresApproval,
        SMAppServiceStatus::NotFound => Status::NotFound,
        _ => Status::NotRegistered,
    }
}

/// Register Helm to launch at login.
pub fn register() -> Result<(), String> {
    // SAFETY: valid service object; error is returned, not thrown.
    unsafe { service().registerAndReturnError() }.map_err(|e| e.to_string())
}

/// Stop launching Helm at login.
pub fn unregister() -> Result<(), String> {
    // SAFETY: valid service object; error is returned, not thrown.
    unsafe { service().unregisterAndReturnError() }.map_err(|e| e.to_string())
}

/// Set launch-at-login on or off.
pub fn set_enabled(on: bool) -> Result<(), String> {
    if on { register() } else { unregister() }
}

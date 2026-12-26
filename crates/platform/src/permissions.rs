//! TCC permission checks.
//!
//! The Hyper tap is an active (filtering) keyboard tap, which needs
//! Accessibility; Input Monitoring covers listening. macOS only lists an app
//! under Input Monitoring once it has requested access.

use std::ffi::c_void;

use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString};
use objc2_core_graphics::{CGPreflightListenEventAccess, CGRequestListenEventAccess};

/// System Settings → Privacy & Security → Accessibility.
pub const ACCESSIBILITY_PANE_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
/// System Settings → Privacy & Security → Input Monitoring.
pub const INPUT_MONITORING_PANE_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: &'static CFString;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

/// Whether Hwyl is trusted for Accessibility. With `prompt`, macOS shows its
/// "grant access" dialog when not yet trusted (once per process launch).
pub fn accessibility_trusted(prompt: bool) -> bool {
    // SAFETY: framework-provided static CFString, valid for the process lifetime.
    let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let options: CFRetained<CFDictionary<CFString, CFBoolean>> =
        CFDictionary::from_slices(&[key], &[CFBoolean::new(prompt)]);
    let ptr = CFRetained::as_ptr(&options).as_ptr() as *const c_void;
    // SAFETY: `ptr` is a live CFDictionary for the duration of the call.
    unsafe { AXIsProcessTrustedWithOptions(ptr) }
}

/// Whether Input Monitoring is granted. Never prompts.
pub fn input_monitoring_granted() -> bool {
    CGPreflightListenEventAccess()
}

/// Ask for Input Monitoring; shows the system prompt the first time.
/// Returns whether it's granted now.
pub fn request_input_monitoring() -> bool {
    CGRequestListenEventAccess()
}

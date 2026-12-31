//! Accessibility (AX) window access: find the focused window, read and set
//! its frame. Needs Accessibility trust (see [`crate::permissions`]).
//!
//! Frames are in AX space (top-left of the primary display, y down), the same
//! space as [`geometry`].

use std::ffi::c_void;
use std::fmt;
use std::ptr::{NonNull, null};

use geometry::Rect;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{
    CFBoolean, CFGetTypeID, CFHash, CFRetained, CFString, CFType, CFTypeID,
};

type AXError = i32;
const K_AX_ERROR_SUCCESS: AXError = 0;
const K_AX_ERROR_NO_VALUE: AXError = -25212;
const K_AX_VALUE_CG_POINT: u32 = 1;
const K_AX_VALUE_CG_SIZE: u32 = 2;

/// A `CGPoint` or `CGSize`.
#[repr(C)]
#[derive(Debug, Default, PartialEq)]
struct Pair {
    a: f64,
    b: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *const CFType;
    fn AXUIElementCreateSystemWide() -> *const CFType;
    fn AXUIElementCopyAttributeValue(
        element: &CFType,
        attribute: &CFString,
        value: *mut *const CFType,
    ) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: &CFType,
        attribute: &CFString,
        value: &CFType,
    ) -> AXError;
    fn AXUIElementSetMessagingTimeout(element: &CFType, timeout: f32) -> AXError;
    fn AXUIElementGetPid(element: &CFType, pid: *mut i32) -> AXError;
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueCreate(value_type: u32, value: *const c_void) -> *const CFType;
    fn AXValueGetValue(value: &CFType, value_type: u32, out: *mut c_void) -> bool;
    /// Private but long-stable (used by every window manager): the
    /// `CGWindowID` behind an AX window element.
    fn _AXUIElementGetWindow(element: &CFType, window_id: *mut u32) -> AXError;
}

/// An AX call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No focused window (e.g. Finder desktop, or an app with no windows).
    NoFocusedWindow,
    /// An AX call returned an error code (`AXError`).
    Ax {
        /// What Hwyl was doing.
        op: &'static str,
        /// The `AXError`; -25204 is "cannot complete" (often a hung app or
        /// the messaging timeout), -25211 "API disabled" (no trust).
        code: i32,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoFocusedWindow => f.write_str("no focused window"),
            Error::Ax { op, code } => write!(f, "AX {op} failed (AXError {code})"),
        }
    }
}

impl std::error::Error for Error {}

/// Identifies a window across actions: owning pid plus its `CGWindowID`
/// (or the AX element's `CFHash` when that's unavailable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowKey {
    pub pid: i32,
    pub id: u64,
}

/// An app's window, via AX.
pub struct Window {
    element: CFRetained<CFType>,
    app: CFRetained<CFType>,
    pid: i32,
}

impl fmt::Debug for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Window").field("key", &self.key()).finish()
    }
}

/// Caps how long any AX call waits on an unresponsive app (process-wide).
pub fn set_global_messaging_timeout(seconds: f32) {
    if let Some(system) = system_wide() {
        // SAFETY: live element.
        unsafe { AXUIElementSetMessagingTimeout(&system, seconds) };
    }
}

/// The focused window of the frontmost app; falls back to the system-wide
/// focused application when the frontmost app can't be asked.
pub fn focused_window() -> Result<Window, Error> {
    let frontmost = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier());
    if let Some(pid) = frontmost
        && let Some(app) = application(pid)
        && let Ok(element) = copy_attr(&app, "AXFocusedWindow")
    {
        return Ok(Window { element, app, pid });
    }

    let system = system_wide().ok_or(Error::NoFocusedWindow)?;
    let app = copy_attr(&system, "AXFocusedApplication").map_err(|code| match code {
        K_AX_ERROR_NO_VALUE => Error::NoFocusedWindow,
        code => Error::Ax {
            op: "AXFocusedApplication",
            code,
        },
    })?;
    let element = copy_attr(&app, "AXFocusedWindow").map_err(|code| match code {
        K_AX_ERROR_NO_VALUE => Error::NoFocusedWindow,
        code => Error::Ax {
            op: "AXFocusedWindow",
            code,
        },
    })?;
    let mut pid = 0;
    // SAFETY: live element, valid out pointer.
    let code = unsafe { AXUIElementGetPid(&app, &raw mut pid) };
    check("AXUIElementGetPid", code)?;
    Ok(Window { element, app, pid })
}

impl Window {
    pub fn key(&self) -> WindowKey {
        let mut wid = 0u32;
        // SAFETY: live element, valid out pointer.
        let code = unsafe { _AXUIElementGetWindow(&self.element, &raw mut wid) };
        let id = if code == K_AX_ERROR_SUCCESS && wid != 0 {
            u64::from(wid)
        } else {
            // Tag the fallback so it can't collide with a real window id.
            (1 << 63) | CFHash(Some(&self.element)) as u64
        };
        WindowKey { pid: self.pid, id }
    }

    /// Current frame (AX coordinates).
    pub fn frame(&self) -> Result<Rect, Error> {
        let pos = self.get_pair("AXPosition", K_AX_VALUE_CG_POINT)?;
        let size = self.get_pair("AXSize", K_AX_VALUE_CG_SIZE)?;
        Ok(Rect::new(pos.a, pos.b, size.a, size.b))
    }

    /// Moves and resizes the window. Size, then position, then size again:
    /// apps clamp a size that doesn't fit at the old position (or display),
    /// and some re-clamp after moving between displays. Read the frame back
    /// afterwards for what the app actually accepted.
    ///
    /// A size the window refuses (fixed-size windows) isn't an error as long
    /// as the move works.
    pub fn set_frame(&self, frame: Rect) -> Result<(), Error> {
        // With AXEnhancedUserInterface on (set by assistive tech, e.g. some
        // apps under VoiceOver), apps animate each AX resize; turn it off for
        // the move.
        let enhanced = self.enhanced_ui();
        if enhanced {
            self.set_enhanced_ui(false);
        }
        let size = Pair {
            a: frame.w,
            b: frame.h,
        };
        let pos = Pair {
            a: frame.x,
            b: frame.y,
        };
        // Resize failures are ignored: fixed-size windows still move.
        let _ = self.set_pair("AXSize", K_AX_VALUE_CG_SIZE, &size);
        let moved = self.set_pair("AXPosition", K_AX_VALUE_CG_POINT, &pos);
        let _ = self.set_pair("AXSize", K_AX_VALUE_CG_SIZE, &size);
        if enhanced {
            self.set_enhanced_ui(true);
        }
        moved
    }

    fn get_pair(&self, attr: &'static str, ty: u32) -> Result<Pair, Error> {
        let value = copy_attr(&self.element, attr).map_err(|code| Error::Ax { op: attr, code })?;
        unpack(&value, ty).ok_or(Error::Ax {
            op: attr,
            code: K_AX_ERROR_NO_VALUE,
        })
    }

    fn set_pair(&self, attr: &'static str, ty: u32, value: &Pair) -> Result<(), Error> {
        let value = pack(value, ty).ok_or(Error::Ax {
            op: "AXValueCreate",
            code: K_AX_ERROR_NO_VALUE,
        })?;
        let name = CFString::from_static_str(attr);
        // SAFETY: live element and value.
        let code = unsafe { AXUIElementSetAttributeValue(&self.element, &name, &value) };
        check(attr, code)
    }

    fn enhanced_ui(&self) -> bool {
        copy_attr(&self.app, "AXEnhancedUserInterface")
            .ok()
            .and_then(|v| v.downcast_ref::<CFBoolean>().map(|b| b.value()))
            .unwrap_or(false)
    }

    fn set_enhanced_ui(&self, on: bool) {
        let name = CFString::from_static_str("AXEnhancedUserInterface");
        let value: &CFType = CFBoolean::new(on);
        // SAFETY: live element and value.
        unsafe { AXUIElementSetAttributeValue(&self.app, &name, value) };
    }
}

/// `pair` as an `AXValue` of type `ty`, a point or a size.
fn pack(pair: &Pair, ty: u32) -> Option<CFRetained<CFType>> {
    // SAFETY: `pair` matches the CGPoint/CGSize layout for `ty`; Create rule.
    unsafe { owned(AXValueCreate(ty, (&raw const *pair).cast())) }
}

/// The point or size in `value`, which another app made: `None` if it is
/// anything else.
fn unpack(value: &CFType, ty: u32) -> Option<Pair> {
    // SAFETY: no arguments.
    if CFGetTypeID(Some(value)) != unsafe { AXValueGetTypeID() } {
        return None;
    }
    let mut out = Pair::default();
    // SAFETY: `value` is an AXValue, and `out` matches the CGPoint/CGSize layout for `ty`.
    // One that holds another type gives false.
    let ok = unsafe { AXValueGetValue(value, ty, (&raw mut out).cast()) };
    ok.then_some(out)
}

fn application(pid: i32) -> Option<CFRetained<CFType>> {
    // SAFETY: Create rule; null on failure.
    unsafe { owned(AXUIElementCreateApplication(pid)) }
}

fn system_wide() -> Option<CFRetained<CFType>> {
    // SAFETY: Create rule.
    unsafe { owned(AXUIElementCreateSystemWide()) }
}

/// Takes over `raw`, unless it is null.
///
/// # Safety
/// `raw` is null, or a live object whose retain is ours (Create or Copy rule).
unsafe fn owned(raw: *const CFType) -> Option<CFRetained<CFType>> {
    // SAFETY: the caller's promise.
    NonNull::new(raw.cast_mut()).map(|raw| unsafe { CFRetained::from_raw(raw) })
}

fn copy_attr(element: &CFType, attr: &'static str) -> Result<CFRetained<CFType>, AXError> {
    let name = CFString::from_static_str(attr);
    let mut out: *const CFType = null();
    // SAFETY: live element, valid out pointer.
    let code = unsafe { AXUIElementCopyAttributeValue(element, &name, &raw mut out) };
    if code != K_AX_ERROR_SUCCESS {
        return Err(code);
    }
    // SAFETY: Copy rule; null without a value.
    unsafe { owned(out) }.ok_or(K_AX_ERROR_NO_VALUE)
}

fn check(op: &'static str, code: AXError) -> Result<(), Error> {
    if code == K_AX_ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error::Ax { op, code })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_kind_of_value_is_read() {
        let pair = Pair { a: 3., b: 4. };
        let point = pack(&pair, K_AX_VALUE_CG_POINT).unwrap();
        assert_eq!(unpack(&point, K_AX_VALUE_CG_POINT), Some(pair));
        assert_eq!(unpack(&point, K_AX_VALUE_CG_SIZE), None);
        let text = CFString::from_static_str("not a point");
        assert_eq!(unpack(&text, K_AX_VALUE_CG_POINT), None);
    }
}

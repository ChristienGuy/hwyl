//! TCC permission checks.
//!
//! The Hyper tap is an active (filtering) keyboard tap, which needs
//! Accessibility; Input Monitoring covers listening. macOS only lists an app
//! under Input Monitoring once it has requested access.
//!
//! From macOS 27.3 Accessibility can be allowed for some apps only, and the
//! plain check then says yes. Hwyl moves any app's windows, so it asks about
//! all of them. The constants for that are looked up while running: linked,
//! they would stop Hwyl launching on older systems.

use std::ffi::{CStr, c_char, c_void};

use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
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

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
}

/// `kIOHIDRequestTypeListenEvent` and `kIOHIDAccessTypeUnknown` (`IOHIDLib.h`).
const LISTEN_EVENT: u32 = 1;
const ACCESS_UNKNOWN: u32 = 2;

// In libSystem, which everything links.
unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// Every loaded image (`dlfcn.h`).
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

/// Which apps Hwyl may control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accessibility {
    Off,
    /// Not all apps, and any window may need moving. Perhaps none: macOS
    /// doesn't say. 27.3 and later.
    Partial,
    AllApps,
}

/// What macOS says about Accessibility. Tests fake it.
trait Trust {
    /// Whether it tells all apps from some.
    fn tells_all_from_some(&self) -> bool;
    /// Whether Hwyl may control all apps or, without `all`, any at all. With
    /// `prompt`, macOS asks for that if not.
    fn trusted(&self, all: bool, prompt: bool) -> bool;
}

fn accessibility_from(system: &impl Trust) -> Accessibility {
    let some = system.trusted(false, false);
    if !system.tells_all_from_some() {
        return if some {
            Accessibility::AllApps
        } else {
            Accessibility::Off
        };
    }
    if system.trusted(true, false) {
        Accessibility::AllApps
    } else if some {
        Accessibility::Partial
    } else {
        Accessibility::Off
    }
}

fn request_accessibility_from(system: &impl Trust) {
    system.trusted(system.tells_all_from_some(), true);
}

const TARGET_OPTION: &CStr = c"kAXTrustedCheckOptionTargetBundleIdentifier";
const ALL_APPS: &CStr = c"kAXTrustedCheckTargetAllApplications";

/// [`TARGET_OPTION`] and its value [`ALL_APPS`].
type AllAppsOption = (&'static CFString, &'static CFString);

/// Asks macOS. `None` before 27.3.
struct System(Option<AllAppsOption>);

impl System {
    fn new() -> Self {
        Self(constant(TARGET_OPTION).zip(constant(ALL_APPS)))
    }
}

/// The framework's CFString constant called `symbol`, if this macOS has it.
fn constant(symbol: &CStr) -> Option<&'static CFString> {
    // SAFETY: a NUL-terminated name; looks only at images already loaded.
    let address = unsafe { dlsym(RTLD_DEFAULT, symbol.as_ptr()) };
    let address = address.cast::<Option<&'static CFString>>();
    // SAFETY: null, or the address of a CFStringRef constant, set for as long
    // as the process lives. `Option<&_>` has the layout of a nullable pointer.
    unsafe { address.as_ref() }.copied().flatten()
}

fn trust_options(
    prompt: bool,
    all: Option<AllAppsOption>,
) -> CFRetained<CFDictionary<CFString, CFType>> {
    // SAFETY: framework-provided static CFString, valid for the process lifetime.
    let prompt_key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let prompt: &CFType = CFBoolean::new(prompt);
    match all {
        Some((key, value)) => CFDictionary::from_slices(&[prompt_key, key], &[prompt, value]),
        None => CFDictionary::from_slices(&[prompt_key], &[prompt]),
    }
}

impl Trust for System {
    fn tells_all_from_some(&self) -> bool {
        self.0.is_some()
    }

    fn trusted(&self, all: bool, prompt: bool) -> bool {
        let options = trust_options(prompt, self.0.filter(|_| all));
        let ptr = CFRetained::as_ptr(&options).as_ptr() as *const c_void;
        // SAFETY: `ptr` is a live CFDictionary for the duration of the call.
        unsafe { AXIsProcessTrustedWithOptions(ptr) }
    }
}

/// Which apps Hwyl may control now. Never prompts.
pub fn accessibility() -> Accessibility {
    accessibility_from(&System::new())
}

/// Ask for Accessibility, for all apps. macOS shows its "grant access" dialog
/// if that isn't granted (once per process launch).
pub fn request_accessibility() {
    request_accessibility_from(&System::new());
}

/// Whether Input Monitoring is granted. Never prompts.
pub fn input_monitoring_granted() -> bool {
    CGPreflightListenEventAccess()
}

/// Whether nobody has answered about Input Monitoring yet. Once they have,
/// asking shows nothing. Never prompts.
pub fn input_monitoring_undecided() -> bool {
    // SAFETY: takes and returns plain numbers.
    unsafe { IOHIDCheckAccess(LISTEN_EVENT) == ACCESS_UNKNOWN }
}

/// Ask for Input Monitoring; shows the system prompt the first time.
/// Returns whether it's granted now.
pub fn request_input_monitoring() -> bool {
    CGRequestListenEventAccess()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// macOS with access to `all` or `some` apps, and what it was asked, as
    /// `(all, prompt)`.
    struct Fake {
        tells: bool,
        some: bool,
        all: bool,
        asked: RefCell<Vec<(bool, bool)>>,
    }

    impl Fake {
        fn new(tells: bool, some: bool, all: bool) -> Self {
            Self {
                tells,
                some,
                all,
                asked: RefCell::default(),
            }
        }
    }

    impl Trust for Fake {
        fn tells_all_from_some(&self) -> bool {
            self.tells
        }

        fn trusted(&self, all: bool, prompt: bool) -> bool {
            assert!(self.tells || !all, "asked an old macOS about all apps");
            self.asked.borrow_mut().push((all, prompt));
            if all { self.all } else { self.some }
        }
    }

    #[test]
    fn an_old_macos_has_no_partial_access() {
        let check = |some| accessibility_from(&Fake::new(false, some, false));
        assert_eq!(check(true), Accessibility::AllApps);
        assert_eq!(check(false), Accessibility::Off);
    }

    #[test]
    fn partial_is_neither_off_nor_all() {
        let check = |some, all| accessibility_from(&Fake::new(true, some, all));
        assert_eq!(check(false, false), Accessibility::Off);
        assert_eq!(check(true, false), Accessibility::Partial);
        assert_eq!(check(true, true), Accessibility::AllApps);
    }

    #[test]
    fn checking_never_prompts() {
        for tells in [false, true] {
            let fake = Fake::new(tells, true, false);
            accessibility_from(&fake);
            assert!(fake.asked.borrow().iter().all(|&(_, prompt)| !prompt));
        }
    }

    #[test]
    fn the_prompt_is_for_all_apps_where_macos_can_say_so() {
        for tells in [false, true] {
            let fake = Fake::new(tells, true, false);
            request_accessibility_from(&fake);
            assert_eq!(*fake.asked.borrow(), [(tells, true)]);
        }
    }

    #[test]
    fn constants_are_found_by_name_or_not_at_all() {
        // SAFETY: as in `trust_options`.
        let linked: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
        assert_eq!(constant(c"kAXTrustedCheckOptionPrompt"), Some(linked));
        assert_eq!(constant(c"kAXTrustedCheckOptionNoSuchThing"), None);
    }

    /// A misspelt name would look like an older macOS.
    #[test]
    fn a_macos_that_should_have_the_new_constants_does() {
        let output = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .unwrap();
        let version = String::from_utf8(output.stdout).unwrap();
        let mut parts = version.trim().split('.').map(|n| n.parse::<u32>().unwrap());
        let version = (parts.next().unwrap(), parts.next().unwrap_or(0));
        if version >= (27, 3) {
            for name in [TARGET_OPTION, ALL_APPS] {
                assert!(constant(name).is_some(), "{name:?} on {version:?}");
            }
            assert!(System::new().tells_all_from_some());
        }
    }

    /// Prints which it is: `cargo test -p platform this_mac -- --nocapture`.
    #[test]
    fn this_mac_can_be_checked() {
        println!(
            "tells all from some: {}",
            System::new().tells_all_from_some()
        );
        println!("access: {:?}", accessibility());
        let undecided = input_monitoring_undecided();
        println!("input monitoring undecided: {undecided}");
        assert!(!(undecided && input_monitoring_granted()));
    }

    #[test]
    fn options_name_all_apps_only_when_given() {
        let (key, value) = (
            &*Box::leak(Box::new(CFString::from_static_str("target"))),
            &*Box::leak(Box::new(CFString::from_static_str("all"))),
        );
        let options = trust_options(true, Some((key, value)));
        assert_eq!(options.len(), 2);
        let target = options.get(key).unwrap();
        assert_eq!(target.downcast_ref::<CFString>(), Some(&**value));
        let options = trust_options(false, None);
        assert_eq!(options.len(), 1);
    }
}

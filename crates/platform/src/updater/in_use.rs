//! Whether someone is using this Mac.

use std::time::Duration;

use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};

/// No key, click or movement for this long, before restarting unasked.
pub const UNTOUCHED: Duration = Duration::from_mins(10);

/// Who might notice a restart, as far as can be told.
#[derive(Clone, Copy, Debug)]
pub struct Use {
    /// How long ago the last key, click or movement was.
    pub untouched: Duration,
    /// Hyper is held.
    pub hyper: bool,
    /// An app keeps the screen on, as for a film, a call or a presentation.
    pub screen_on: bool,
}

impl Use {
    pub fn now() -> Self {
        let untouched = [
            CGEventSourceStateID::HIDSystemState,
            // Also what screen sharing sends.
            CGEventSourceStateID::CombinedSessionState,
        ]
        .into_iter()
        .map(|state| {
            // kCGAnyInputEventType
            CGEventSource::seconds_since_last_event_type(state, CGEventType(u32::MAX))
        })
        .fold(f64::INFINITY, f64::min);
        Self {
            // Not a time: as if just now.
            untouched: Duration::try_from_secs_f64(untouched).unwrap_or_default(),
            hyper: CGEventSource::key_state(
                CGEventSourceStateID::HIDSystemState,
                crate::hyper::KVK_F18,
            ),
            screen_on: screen_kept_on(),
        }
    }

    pub fn none(self) -> bool {
        self.untouched >= UNTOUCHED && !self.hyper && !self.screen_on
    }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMCopyAssertionsStatus(status: *mut *const CFDictionary) -> i32;
}

fn screen_kept_on() -> bool {
    let mut status = std::ptr::null();
    // SAFETY: IOKit's signature. On success the dictionary is ours to release.
    let status = unsafe {
        if IOPMCopyAssertionsStatus(&raw mut status) != 0 {
            return true;
        }
        let Some(status) = std::ptr::NonNull::new(status.cast_mut()) else {
            return false;
        };
        CFRetained::from_raw(status)
    };
    // SAFETY: documented as assertion names to counts.
    let status = unsafe { status.cast_unchecked::<CFString, CFNumber>() };
    ["PreventUserIdleDisplaySleep", "NoDisplaySleepAssertion"]
        .iter()
        .filter_map(|name| status.get(&CFString::from_str(name))?.as_i64())
        .any(|count| count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_of_any_kind_counts() {
        let unused = Use {
            untouched: UNTOUCHED,
            hyper: false,
            screen_on: false,
        };
        assert!(unused.none());
        let touched = UNTOUCHED - Duration::from_secs(1);
        for used in [
            Use {
                untouched: touched,
                ..unused
            },
            Use {
                hyper: true,
                ..unused
            },
            Use {
                screen_on: true,
                ..unused
            },
        ] {
            assert!(!used.none(), "{used:?}");
        }
    }

    #[test]
    fn macos_says_whether_it_is_in_use() {
        // Whichever it is: that asking works.
        let _ = Use::now().none();
    }
}

//! Caps Lock → F18 remap via `hidutil property --set`.
//!
//! The mapping lives in the HID system until reset or logout, so it outlives a
//! crashed Helm: `reset()` (or `helm --restore-caps`) puts Caps Lock back.
//! Reset clears *all* user key mappings, not only ours.

use std::fmt;
use std::process::Command;

/// HID usage page 7 (keyboard), usage 0x39: Caps Lock.
pub const CAPS_LOCK_USAGE: u64 = 0x7_0000_0039;
/// HID usage page 7 (keyboard), usage 0x6D: F18.
pub const F18_USAGE: u64 = 0x7_0000_006D;

const HIDUTIL: &str = "/usr/bin/hidutil";

/// `UserKeyMapping` JSON mapping Caps Lock to F18. Decimal usages: hidutil's
/// parser accepts them unambiguously, unlike hex.
pub fn apply_json() -> String {
    format!(
        r#"{{"UserKeyMapping":[{{"HIDKeyboardModifierMappingSrc":{CAPS_LOCK_USAGE},"HIDKeyboardModifierMappingDst":{F18_USAGE}}}]}}"#
    )
}

/// `UserKeyMapping` JSON clearing every user mapping.
pub fn reset_json() -> String {
    r#"{"UserKeyMapping":[]}"#.to_owned()
}

/// Program and arguments for `hidutil property --set <json>`.
pub fn command_args(json: &str) -> (&'static str, Vec<String>) {
    (
        HIDUTIL,
        vec!["property".into(), "--set".into(), json.to_owned()],
    )
}

/// Map Caps Lock → F18.
pub fn apply() -> Result<(), Error> {
    run(&apply_json())
}

/// Clear user key mappings, restoring Caps Lock.
pub fn reset() -> Result<(), Error> {
    run(&reset_json())
}

fn run(json: &str) -> Result<(), Error> {
    let (program, args) = command_args(json);
    let out = Command::new(program)
        .args(&args)
        .output()
        .map_err(Error::Spawn)?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Error::Failed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        })
    }
}

#[derive(Debug)]
pub enum Error {
    Spawn(std::io::Error),
    Failed { code: Option<i32>, stderr: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Spawn(e) => write!(f, "couldn't run {HIDUTIL}: {e}"),
            Error::Failed { code, stderr } => {
                write!(f, "hidutil exited with {code:?}: {stderr}")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_json_maps_caps_to_f18() {
        assert_eq!(
            apply_json(),
            r#"{"UserKeyMapping":[{"HIDKeyboardModifierMappingSrc":30064771129,"HIDKeyboardModifierMappingDst":30064771181}]}"#
        );
    }

    #[test]
    fn usages_match_hid_spec() {
        assert_eq!(CAPS_LOCK_USAGE, 30064771129);
        assert_eq!(F18_USAGE, 30064771181);
    }

    #[test]
    fn reset_json_clears_mappings() {
        assert_eq!(reset_json(), r#"{"UserKeyMapping":[]}"#);
    }

    #[test]
    fn command_is_hidutil_property_set() {
        let (program, args) = command_args(&reset_json());
        assert_eq!(program, "/usr/bin/hidutil");
        assert_eq!(args, ["property", "--set", r#"{"UserKeyMapping":[]}"#]);
    }
}

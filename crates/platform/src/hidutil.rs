//! Caps Lock → F18 remap via `hidutil property --set`.
//!
//! The mapping lives in the HID system until reset or logout, so it outlives a
//! crashed Helm: `reset()` (or `helm --restore-caps`) puts Caps Lock back.
//! Both read the current `UserKeyMapping` first and touch only Helm's entry,
//! so other user remaps survive.

use std::fmt;
use std::process::Command;

/// HID usage page 7 (keyboard), usage 0x39: Caps Lock.
pub const CAPS_LOCK_USAGE: u64 = 0x7_0000_0039;
/// HID usage page 7 (keyboard), usage 0x6D: F18.
pub const F18_USAGE: u64 = 0x7_0000_006D;

const HIDUTIL: &str = "/usr/bin/hidutil";

/// One `UserKeyMapping` entry: HID usage `src` sends `dst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapping {
    pub src: u64,
    pub dst: u64,
}

/// Helm's entry: Caps Lock → F18.
pub const CAPS_TO_F18: Mapping = Mapping {
    src: CAPS_LOCK_USAGE,
    dst: F18_USAGE,
};

/// Parse `hidutil property --get UserKeyMapping` output.
///
/// hidutil prints one row per HID service (`(null)` or a plist-style array of
/// `{ HIDKeyboardModifierMappingDst = …; HIDKeyboardModifierMappingSrc = …; }`),
/// or a bare value on older systems. Returns the distinct entries across all
/// rows, in first-seen order.
pub fn parse_get(output: &str) -> Vec<Mapping> {
    let mut mappings = Vec::new();
    let (mut src, mut dst) = (None, None);
    for line in output.lines() {
        let line = line.trim();
        if line.starts_with('{') {
            (src, dst) = (None, None);
        } else if line.starts_with('}') {
            if let (Some(src), Some(dst)) = (src, dst) {
                let m = Mapping { src, dst };
                if !mappings.contains(&m) {
                    mappings.push(m);
                }
            }
            (src, dst) = (None, None);
        } else if let Some((key, value)) = line.split_once('=') {
            let value = parse_usage(value.trim().trim_end_matches(';').trim());
            match key.trim() {
                "HIDKeyboardModifierMappingSrc" => src = value,
                "HIDKeyboardModifierMappingDst" => dst = value,
                _ => {}
            }
        }
    }
    mappings
}

fn parse_usage(s: &str) -> Option<u64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

/// `current` plus Caps Lock → F18. Any other Caps Lock mapping is dropped:
/// two entries for one key would leave which one wins up to hidutil.
pub fn with_caps(current: &[Mapping]) -> Vec<Mapping> {
    let mut out: Vec<Mapping> = current
        .iter()
        .copied()
        .filter(|m| m.src != CAPS_LOCK_USAGE)
        .collect();
    out.push(CAPS_TO_F18);
    out
}

/// `current` without Caps Lock → F18; everything else kept.
pub fn without_caps(current: &[Mapping]) -> Vec<Mapping> {
    current
        .iter()
        .copied()
        .filter(|&m| m != CAPS_TO_F18)
        .collect()
}

/// `{"UserKeyMapping":[…]}` for `hidutil property --set`. Decimal usages:
/// hidutil's parser accepts them unambiguously, unlike hex.
pub fn set_json(mappings: &[Mapping]) -> String {
    let entries: Vec<String> = mappings
        .iter()
        .map(|m| {
            format!(
                r#"{{"HIDKeyboardModifierMappingSrc":{},"HIDKeyboardModifierMappingDst":{}}}"#,
                m.src, m.dst
            )
        })
        .collect();
    format!(r#"{{"UserKeyMapping":[{}]}}"#, entries.join(","))
}

/// Program and arguments for `hidutil property --set <json>`.
pub fn command_args(json: &str) -> (&'static str, Vec<String>) {
    (
        HIDUTIL,
        vec!["property".into(), "--set".into(), json.to_owned()],
    )
}

/// Program and arguments for `hidutil property --get UserKeyMapping`.
pub fn get_command_args() -> (&'static str, Vec<String>) {
    (
        HIDUTIL,
        vec!["property".into(), "--get".into(), "UserKeyMapping".into()],
    )
}

/// Map Caps Lock → F18, keeping other user mappings. Fails without touching
/// anything if the current mappings can't be read.
pub fn apply() -> Result<(), Error> {
    let current = parse_get(&run(get_command_args())?);
    run(command_args(&set_json(&with_caps(&current)))).map(drop)
}

/// Remove Caps Lock → F18, keeping other user mappings. If the current
/// mappings can't be read, clears them all: getting Caps Lock back matters
/// more than keeping other remaps.
pub fn reset() -> Result<(), Error> {
    let remaining = match run(get_command_args()) {
        Ok(out) => without_caps(&parse_get(&out)),
        Err(_) => Vec::new(),
    };
    run(command_args(&set_json(&remaining))).map(drop)
}

fn run((program, args): (&str, Vec<String>)) -> Result<String, Error> {
    let out = Command::new(program)
        .args(&args)
        .output()
        .map_err(Error::Spawn)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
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

    /// Caps Lock → Escape (usage 0x29), a common user remap.
    const CAPS_TO_ESC: Mapping = Mapping {
        src: CAPS_LOCK_USAGE,
        dst: 0x7_0000_0029,
    };
    /// Right Option (0xE6) → Right Control (0xE4).
    const ROPT_TO_RCTRL: Mapping = Mapping {
        src: 0x7_0000_00E6,
        dst: 0x7_0000_00E4,
    };
    /// Section sign (0x64) → grave (0x35).
    const SECTION_TO_GRAVE: Mapping = Mapping {
        src: 0x7_0000_0064,
        dst: 0x7_0000_0035,
    };

    const GET_ALL_NULL: &str = "\
RegistryID  Key                   Value
1000008e0   UserKeyMapping   (null)
1000008d2   UserKeyMapping   (null)
";

    const GET_EMPTY_ARRAY: &str = "\
RegistryID  Key                   Value
1000008e0   UserKeyMapping   (
)
";

    const GET_HELM_ONLY: &str = "\
RegistryID  Key                   Value
1000008e0   UserKeyMapping   (null)
1000008b8   UserKeyMapping   (
        {
        HIDKeyboardModifierMappingDst = 30064771181;
        HIDKeyboardModifierMappingSrc = 30064771129;
    }
)
100000b57   UserKeyMapping   (
        {
        HIDKeyboardModifierMappingDst = 30064771181;
        HIDKeyboardModifierMappingSrc = 30064771129;
    }
)
";

    const GET_SEVERAL: &str = "\
RegistryID  Key                   Value
1000008e0   UserKeyMapping   (null)
1000008b8   UserKeyMapping   (
        {
        HIDKeyboardModifierMappingDst = 30064771300;
        HIDKeyboardModifierMappingSrc = 30064771302;
    },
        {
        HIDKeyboardModifierMappingDst = 30064771181;
        HIDKeyboardModifierMappingSrc = 30064771129;
    },
        {
        HIDKeyboardModifierMappingDst = 30064771125;
        HIDKeyboardModifierMappingSrc = 30064771172;
    }
)
100000b57   UserKeyMapping   (
        {
        HIDKeyboardModifierMappingDst = 30064771300;
        HIDKeyboardModifierMappingSrc = 30064771302;
    },
        {
        HIDKeyboardModifierMappingDst = 30064771181;
        HIDKeyboardModifierMappingSrc = 30064771129;
    },
        {
        HIDKeyboardModifierMappingDst = 30064771125;
        HIDKeyboardModifierMappingSrc = 30064771172;
    }
)
";

    #[test]
    fn usages_match_hid_spec() {
        assert_eq!(CAPS_LOCK_USAGE, 30064771129);
        assert_eq!(F18_USAGE, 30064771181);
    }

    #[test]
    fn parse_null_and_empty() {
        assert_eq!(parse_get(""), []);
        assert_eq!(parse_get("(null)\n"), []);
        assert_eq!(parse_get(GET_ALL_NULL), []);
        assert_eq!(parse_get(GET_EMPTY_ARRAY), []);
    }

    #[test]
    fn parse_dedups_across_services() {
        assert_eq!(parse_get(GET_HELM_ONLY), [CAPS_TO_F18]);
    }

    #[test]
    fn parse_several_keeps_order() {
        assert_eq!(
            parse_get(GET_SEVERAL),
            [ROPT_TO_RCTRL, CAPS_TO_F18, SECTION_TO_GRAVE]
        );
    }

    #[test]
    fn parse_bare_value_and_hex() {
        let bare = "(\n    {\n    HIDKeyboardModifierMappingDst = 0x700000029;\n    HIDKeyboardModifierMappingSrc = 0x700000039;\n}\n)\n";
        assert_eq!(parse_get(bare), [CAPS_TO_ESC]);
    }

    #[test]
    fn parse_skips_incomplete_entry() {
        let partial = "(\n    {\n    HIDKeyboardModifierMappingSrc = 30064771129;\n}\n)\n";
        assert_eq!(parse_get(partial), []);
    }

    #[test]
    fn with_caps_appends_to_others() {
        assert_eq!(
            with_caps(&[ROPT_TO_RCTRL, SECTION_TO_GRAVE]),
            [ROPT_TO_RCTRL, SECTION_TO_GRAVE, CAPS_TO_F18]
        );
        assert_eq!(with_caps(&[]), [CAPS_TO_F18]);
    }

    #[test]
    fn with_caps_doesnt_duplicate() {
        let current = parse_get(GET_SEVERAL);
        assert_eq!(
            with_caps(&current),
            [ROPT_TO_RCTRL, SECTION_TO_GRAVE, CAPS_TO_F18]
        );
        assert_eq!(with_caps(&with_caps(&current)), with_caps(&current));
    }

    #[test]
    fn with_caps_replaces_other_caps_mapping() {
        assert_eq!(
            with_caps(&[CAPS_TO_ESC, ROPT_TO_RCTRL]),
            [ROPT_TO_RCTRL, CAPS_TO_F18]
        );
    }

    #[test]
    fn without_caps_removes_only_helm_entry() {
        assert_eq!(
            without_caps(&parse_get(GET_SEVERAL)),
            [ROPT_TO_RCTRL, SECTION_TO_GRAVE]
        );
        assert_eq!(without_caps(&parse_get(GET_HELM_ONLY)), []);
        assert_eq!(without_caps(&[CAPS_TO_ESC]), [CAPS_TO_ESC]);
        assert_eq!(without_caps(&[]), []);
    }

    #[test]
    fn apply_then_reset_round_trips() {
        let before = vec![ROPT_TO_RCTRL, SECTION_TO_GRAVE];
        assert_eq!(without_caps(&with_caps(&before)), before);
    }

    #[test]
    fn set_json_formats() {
        assert_eq!(set_json(&[]), r#"{"UserKeyMapping":[]}"#);
        assert_eq!(
            set_json(&[CAPS_TO_F18]),
            r#"{"UserKeyMapping":[{"HIDKeyboardModifierMappingSrc":30064771129,"HIDKeyboardModifierMappingDst":30064771181}]}"#
        );
        assert_eq!(
            set_json(&[ROPT_TO_RCTRL, CAPS_TO_F18]),
            r#"{"UserKeyMapping":[{"HIDKeyboardModifierMappingSrc":30064771302,"HIDKeyboardModifierMappingDst":30064771300},{"HIDKeyboardModifierMappingSrc":30064771129,"HIDKeyboardModifierMappingDst":30064771181}]}"#
        );
    }

    #[test]
    fn command_is_hidutil_property_set() {
        let (program, args) = command_args(&set_json(&[]));
        assert_eq!(program, "/usr/bin/hidutil");
        assert_eq!(args, ["property", "--set", r#"{"UserKeyMapping":[]}"#]);
    }

    #[test]
    fn get_command_is_hidutil_property_get() {
        let (program, args) = get_command_args();
        assert_eq!(program, "/usr/bin/hidutil");
        assert_eq!(args, ["property", "--get", "UserKeyMapping"]);
    }
}

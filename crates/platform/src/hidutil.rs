//! Caps Lock → F18 remap via `hidutil property --set`.
//!
//! The mapping lives in the HID system until reset or logout, so it outlives a
//! crashed Hwyl: `reset()` (or `hwyl --restore-caps`) puts Caps Lock back.
//! Both read the current `UserKeyMapping` of every HID service first and touch
//! only Caps Lock's, so other user remaps survive, per-device ones (set with
//! `--matching`) included: they stay on their own device. Someone's own remap of
//! Caps Lock is dropped and not put back: the user guide says to turn it off first.

use std::collections::HashMap;
use std::fmt;
use std::process::Command;

/// HID usage page 7 (keyboard), usage 0x39: Caps Lock.
const CAPS_LOCK_USAGE: u64 = 0x7_0000_0039;
/// HID usage page 7 (keyboard), usage 0x6D: F18.
const F18_USAGE: u64 = 0x7_0000_006D;

const HIDUTIL: &str = "/usr/bin/hidutil";

/// One `UserKeyMapping` entry: HID usage `src` sends `dst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mapping {
    src: u64,
    dst: u64,
}

/// Hwyl's entry: Caps Lock → F18.
const CAPS_TO_F18: Mapping = Mapping {
    src: CAPS_LOCK_USAGE,
    dst: F18_USAGE,
};

/// One HID service's `UserKeyMapping`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    /// RegistryID; `None` for the bare value older systems print.
    id: Option<u64>,
    /// hidutil printed `(null)`: the service holds no value. Some (sensors,
    /// trackpads) stay that way after a global `--set`.
    null: bool,
    mappings: Vec<Mapping>,
}

/// Parse `hidutil property --get UserKeyMapping` output.
///
/// hidutil prints a `RegistryID  Key  Value` header, then one row per HID
/// service: `<hex id>  UserKeyMapping  (null)` or a plist-style array of
/// `{ HIDKeyboardModifierMappingDst = …; HIDKeyboardModifierMappingSrc = …; }`
/// spread over several lines. Older systems print a bare value: one row with
/// no id.
fn parse_rows(output: &str) -> Vec<Row> {
    let mut rows: Vec<(Option<u64>, String)> = Vec::new();
    for line in output.lines() {
        let mut tokens = line.split_whitespace();
        let (first, second) = (tokens.next(), tokens.next());
        if first == Some("RegistryID") && second == Some("Key") {
            continue;
        }
        let id = (second == Some("UserKeyMapping"))
            .then(|| first.and_then(|t| u64::from_str_radix(t, 16).ok()))
            .flatten();
        match (id, rows.last_mut()) {
            (Some(id), _) => {
                let value = line.split_once("UserKeyMapping").map_or("", |(_, v)| v);
                rows.push((Some(id), format!("{value}\n")));
            }
            (None, Some((_, text))) => {
                text.push_str(line);
                text.push('\n');
            }
            (None, None) if !line.trim().is_empty() => rows.push((None, format!("{line}\n"))),
            (None, None) => {}
        }
    }
    rows.into_iter()
        .map(|(id, text)| Row {
            id,
            null: text.trim_start().starts_with("(null)"),
            mappings: parse_mappings(&text),
        })
        .collect()
}

/// The distinct entries in one service's value, in order.
fn parse_mappings(value: &str) -> Vec<Mapping> {
    let mut mappings = Vec::new();
    let (mut src, mut dst) = (None, None);
    for line in value.lines() {
        let line = line.trim();
        if line.starts_with('{') {
            (src, dst) = (None, None);
        } else if line.starts_with('}') {
            if let (Some(src), Some(dst)) = (src, dst) {
                push_new(&mut mappings, Mapping { src, dst });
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

fn push_new(list: &mut Vec<Mapping>, m: Mapping) {
    if !list.contains(&m) {
        list.push(m);
    }
}

fn parse_usage(s: &str) -> Option<u64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

/// Properties identifying a service in a `--matching` dictionary. hidutil
/// can't match on RegistryID, so services sharing all of these get one write.
const MATCH_KEYS: [&str; 5] = [
    "VendorID",
    "ProductID",
    "LocationID",
    "PrimaryUsagePage",
    "PrimaryUsage",
];

/// Parse `hidutil list --ndjson` into RegistryID → `--matching` JSON for that
/// service, e.g. `{"VendorID":0,"ProductID":0,"LocationID":111,…}`. Device
/// lines and services without `IORegistryEntryID` are skipped.
fn parse_services(ndjson: &str) -> HashMap<u64, String> {
    ndjson
        .lines()
        .filter(|line| line.contains(r#""type":"service""#))
        .filter_map(|line| {
            let id = json_number(line, "IORegistryEntryID")?;
            let fields: Vec<String> = MATCH_KEYS
                .iter()
                .filter_map(|key| json_number(line, key).map(|n| format!(r#""{key}":{n}"#)))
                .collect();
            Some((id, format!("{{{}}}", fields.join(","))))
        })
        .collect()
}

/// The unsigned number after `"key":` in a flat JSON object line.
fn json_number(line: &str, key: &str) -> Option<u64> {
    let rest = &line[line.find(&format!(r#""{key}":"#))? + key.len() + 3..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// One `hidutil property --set`: on every service (`matching: None`) or on
/// those the `--matching` JSON selects.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Write {
    matching: Option<String>,
    mappings: Vec<Mapping>,
}

/// The mappings most services have, `(null)` counting as none; first seen
/// wins a tie. A global write sets this.
fn base(rows: &[Row]) -> Vec<Mapping> {
    let mut counts: Vec<(&[Mapping], usize)> = Vec::new();
    for row in rows {
        match counts.iter_mut().find(|(l, _)| *l == &row.mappings[..]) {
            Some((_, n)) => *n += 1,
            None => counts.push((&row.mappings, 1)),
        }
    }
    let mut best: Option<(&[Mapping], usize)> = None;
    for &(list, n) in &counts {
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((list, n));
        }
    }
    best.map_or_else(Vec::new, |(list, _)| list.to_vec())
}

/// Services with their own mappings: neither `base` nor `(null)`.
fn outliers<'a>(rows: &'a [Row], base: &'a [Mapping]) -> impl Iterator<Item = &'a Row> {
    rows.iter().filter(move |r| !r.null && r.mappings != base)
}

/// Whether [`plan`] needs `services`: some service has its own mappings,
/// e.g. a per-device remap set with `--matching`.
fn needs_services(rows: &[Row]) -> bool {
    outliers(rows, &base(rows)).next().is_some()
}

/// The writes that run `edit` over each service's mappings.
///
/// One global write of `edit(base)`, skipped if that changes nothing (or
/// always, with no rows). Then each group of services with their own
/// mappings and a shared `services` matching gets `edit` of its own, so a
/// per-device remap stays on its device. A group whose services differ
/// (hidutil can't tell them apart) gets `edit` of their merged entries.
/// Services missing from `services` (unplugged since the read) are left
/// alone. `(null)` services only get the global write.
fn plan(
    rows: &[Row],
    services: &HashMap<u64, String>,
    edit: impl Fn(&[Mapping]) -> Vec<Mapping>,
) -> Vec<Write> {
    let base = base(rows);
    let next_base = edit(&base);
    let global = rows.is_empty() || next_base != base;
    let mut writes = Vec::new();
    if global {
        writes.push(Write {
            matching: None,
            mappings: next_base.clone(),
        });
    }
    // Services hidutil matches together, first-seen order.
    struct Group<'a> {
        matching: &'a String,
        merged: Vec<Mapping>,
        lists: Vec<&'a [Mapping]>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for row in outliers(rows, &base) {
        let Some(matching) = row.id.and_then(|id| services.get(&id)) else {
            continue;
        };
        let group = match groups.iter().position(|g| g.matching == matching) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(Group {
                    matching,
                    merged: Vec::new(),
                    lists: Vec::new(),
                });
                groups.last_mut().expect("just pushed")
            }
        };
        for &m in &row.mappings {
            push_new(&mut group.merged, m);
        }
        group.lists.push(&row.mappings);
    }
    writes.extend(groups.into_iter().filter_map(|group| {
        let Group {
            matching,
            merged,
            lists,
        } = group;
        let next = edit(&merged);
        // What each service holds once the global write (if any) ran.
        let stale = if global {
            next != next_base
        } else {
            lists.iter().any(|l| *l != next)
        };
        stale.then(|| Write {
            matching: Some(matching.clone()),
            mappings: next,
        })
    }));
    writes
}

/// `current` plus Caps Lock → F18. Any other Caps Lock mapping is dropped:
/// two entries for one key would leave which one wins up to hidutil.
fn with_caps(current: &[Mapping]) -> Vec<Mapping> {
    let mut out: Vec<Mapping> = current
        .iter()
        .copied()
        .filter(|m| m.src != CAPS_LOCK_USAGE)
        .collect();
    out.push(CAPS_TO_F18);
    out
}

/// `current` without Caps Lock → F18; everything else kept.
fn without_caps(current: &[Mapping]) -> Vec<Mapping> {
    current
        .iter()
        .copied()
        .filter(|&m| m != CAPS_TO_F18)
        .collect()
}

/// `{"UserKeyMapping":[…]}` for `hidutil property --set`. Decimal usages:
/// hidutil's parser accepts them unambiguously, unlike hex.
fn set_json(mappings: &[Mapping]) -> String {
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

/// Program and arguments for `hidutil property [--matching <m>] --set <json>`.
fn command_args(write: &Write) -> (&'static str, Vec<String>) {
    let mut args = vec!["property".to_owned()];
    if let Some(matching) = &write.matching {
        args.extend(["--matching".to_owned(), matching.clone()]);
    }
    args.extend(["--set".to_owned(), set_json(&write.mappings)]);
    (HIDUTIL, args)
}

/// Program and arguments for `hidutil property --get UserKeyMapping`.
fn get_command_args() -> (&'static str, Vec<String>) {
    (
        HIDUTIL,
        vec!["property".into(), "--get".into(), "UserKeyMapping".into()],
    )
}

/// Program and arguments for `hidutil list --ndjson`.
fn list_command_args() -> (&'static str, Vec<String>) {
    (HIDUTIL, vec!["list".into(), "--ndjson".into()])
}

/// Map Caps Lock → F18 on every service, keeping other user mappings where
/// they are. Fails without touching anything if the current mappings, or the
/// services needed to tell them apart, can't be read.
pub fn apply() -> Result<(), Error> {
    let rows = parse_rows(&run(get_command_args())?);
    let services = if needs_services(&rows) {
        parse_services(&run(list_command_args())?)
    } else {
        HashMap::new()
    };
    run_all(&plan(&rows, &services, with_caps))
}

/// Remove Caps Lock → F18, keeping other user mappings where they are.
/// Getting Caps Lock back matters more than keeping other remaps: if the
/// services can't be listed, every service gets the base mappings minus
/// Hwyl's (per-device remaps are lost); if the mappings can't be read, all
/// are cleared.
pub fn reset() -> Result<(), Error> {
    let rows = match run(get_command_args()) {
        Ok(out) => parse_rows(&out),
        Err(_) => return run_all(&plan(&[], &HashMap::new(), without_caps)),
    };
    if !needs_services(&rows) {
        return run_all(&plan(&rows, &HashMap::new(), without_caps));
    }
    match run(list_command_args()) {
        Ok(list) => run_all(&plan(&rows, &parse_services(&list), without_caps)),
        Err(_) => run_all(&[Write {
            matching: None,
            mappings: without_caps(&base(&rows)),
        }]),
    }
}

/// Run each write in order, stopping at the first failure.
fn run_all(writes: &[Write]) -> Result<(), Error> {
    writes
        .iter()
        .try_for_each(|w| run(command_args(w)).map(drop))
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

    const GET_HWYL_ONLY: &str = "\
RegistryID  Key                   Value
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

    /// Two services with the same three entries.
    const GET_SEVERAL: &str = "\
RegistryID  Key                   Value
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

    /// Built-in keyboard and a sensor have nothing; an external keyboard
    /// (`--matching` on its ProductID) has Right Option → Right Control.
    const GET_PER_DEVICE: &str = "\
RegistryID  Key                   Value
100000ca9   UserKeyMapping   (null)
1000008e0   UserKeyMapping   (null)
100000d10   UserKeyMapping   (
        {
        HIDKeyboardModifierMappingDst = 30064771300;
        HIDKeyboardModifierMappingSrc = 30064771302;
    }
)
";

    const LIST: &str = r#"{"Product":"Apple Internal Keyboard / Trackpad","VendorID":0,"Built-In":true,"type":"service","PrimaryUsage":6,"PrimaryUsagePage":1,"IORegistryEntryID":4294970537,"Transport":"FIFO","LocationID":111,"ProductID":0}
{"Product":"Ext","VendorID":1452,"type":"service","PrimaryUsage":6,"PrimaryUsagePage":1,"IORegistryEntryID":4294970640,"LocationID":7,"ProductID":615}
{"Product":"Ext","VendorID":1452,"type":"device","LocationID":7,"ProductID":615}
"#;

    const BUILT_IN: &str =
        r#"{"VendorID":0,"ProductID":0,"LocationID":111,"PrimaryUsagePage":1,"PrimaryUsage":6}"#;
    const EXTERNAL: &str =
        r#"{"VendorID":1452,"ProductID":615,"LocationID":7,"PrimaryUsagePage":1,"PrimaryUsage":6}"#;

    fn row(id: u64, mappings: &[Mapping]) -> Row {
        Row {
            id: Some(id),
            null: false,
            mappings: mappings.to_vec(),
        }
    }

    fn null_row(id: u64) -> Row {
        Row {
            id: Some(id),
            null: true,
            mappings: vec![],
        }
    }

    fn global(mappings: &[Mapping]) -> Write {
        Write {
            matching: None,
            mappings: mappings.to_vec(),
        }
    }

    fn on(matching: &str, mappings: &[Mapping]) -> Write {
        Write {
            matching: Some(matching.to_owned()),
            mappings: mappings.to_vec(),
        }
    }

    #[test]
    fn usages_match_hid_spec() {
        assert_eq!(CAPS_LOCK_USAGE, 30064771129);
        assert_eq!(F18_USAGE, 30064771181);
    }

    #[test]
    fn parse_null_and_empty() {
        assert_eq!(parse_rows(""), []);
        assert_eq!(
            parse_rows("(null)\n"),
            [Row {
                id: None,
                null: true,
                mappings: vec![]
            }]
        );
        assert_eq!(
            parse_rows(GET_ALL_NULL),
            [null_row(0x1000008e0), null_row(0x1000008d2)]
        );
        assert_eq!(parse_rows(GET_EMPTY_ARRAY), [row(0x1000008e0, &[])]);
    }

    #[test]
    fn parse_keeps_rows_apart() {
        assert_eq!(
            parse_rows(GET_HWYL_ONLY),
            [
                row(0x1000008b8, &[CAPS_TO_F18]),
                row(0x100000b57, &[CAPS_TO_F18])
            ]
        );
        assert_eq!(
            parse_rows(GET_PER_DEVICE),
            [
                null_row(0x100000ca9),
                null_row(0x1000008e0),
                row(0x100000d10, &[ROPT_TO_RCTRL])
            ]
        );
    }

    #[test]
    fn parse_several_keeps_order() {
        let several = [ROPT_TO_RCTRL, CAPS_TO_F18, SECTION_TO_GRAVE];
        assert_eq!(
            parse_rows(GET_SEVERAL),
            [row(0x1000008b8, &several), row(0x100000b57, &several)]
        );
    }

    #[test]
    fn parse_bare_value_and_hex() {
        let bare = "(\n    {\n    HIDKeyboardModifierMappingDst = 0x700000029;\n    HIDKeyboardModifierMappingSrc = 0x700000039;\n}\n)\n";
        assert_eq!(
            parse_rows(bare),
            [Row {
                id: None,
                null: false,
                mappings: vec![CAPS_TO_ESC]
            }]
        );
    }

    #[test]
    fn parse_skips_incomplete_entry() {
        let partial = "(\n    {\n    HIDKeyboardModifierMappingSrc = 30064771129;\n}\n)\n";
        assert_eq!(parse_rows(partial)[0].mappings, []);
    }

    #[test]
    fn parse_services_builds_matching() {
        let services = parse_services(LIST);
        assert_eq!(services.len(), 2);
        assert_eq!(services[&0x100000ca9], BUILT_IN);
        assert_eq!(services[&0x100000d10], EXTERNAL);
    }

    #[test]
    fn parse_services_skips_missing_keys() {
        let services = parse_services(
            r#"{"PrimaryUsagePage":65280,"IOClass":"IOHIDSystem","IORegistryEntryID":4294969630,"VendorID":1452,"PrimaryUsage":23,"type":"service"}"#,
        );
        assert_eq!(
            services[&4294969630],
            r#"{"VendorID":1452,"PrimaryUsagePage":65280,"PrimaryUsage":23}"#
        );
    }

    #[test]
    fn base_is_most_common() {
        assert_eq!(base(&[]), []);
        assert_eq!(base(&parse_rows(GET_PER_DEVICE)), []);
        let rows = [
            row(1, &[ROPT_TO_RCTRL]),
            row(2, &[CAPS_TO_F18]),
            null_row(3),
            row(4, &[CAPS_TO_F18]),
        ];
        assert_eq!(base(&rows), [CAPS_TO_F18]);
    }

    #[test]
    fn plan_uniform_is_one_global_write() {
        let none = HashMap::new();
        let rows = parse_rows(GET_ALL_NULL);
        assert!(!needs_services(&rows));
        assert_eq!(plan(&rows, &none, with_caps), [global(&[CAPS_TO_F18])]);
        assert_eq!(plan(&[], &none, with_caps), [global(&[CAPS_TO_F18])]);
        let rows = parse_rows(GET_SEVERAL);
        assert!(!needs_services(&rows));
        assert_eq!(
            plan(&rows, &none, without_caps),
            [global(&[ROPT_TO_RCTRL, SECTION_TO_GRAVE])]
        );
    }

    #[test]
    fn plan_already_done_is_noop() {
        let none = HashMap::new();
        assert_eq!(plan(&parse_rows(GET_HWYL_ONLY), &none, with_caps), []);
        assert_eq!(plan(&parse_rows(GET_ALL_NULL), &none, without_caps), []);
    }

    #[test]
    fn plan_reset_with_nothing_read_clears() {
        assert_eq!(plan(&[], &HashMap::new(), without_caps), [global(&[])]);
    }

    /// Sensors and trackpads stay `(null)` after a global write: they don't
    /// count as per-service mappings.
    #[test]
    fn plan_ignores_services_that_hold_nothing() {
        let rows = [
            row(0x100000ca9, &[CAPS_TO_F18]),
            null_row(0x1000008e0),
            row(0x100000d10, &[CAPS_TO_F18]),
        ];
        assert!(!needs_services(&rows));
        assert_eq!(plan(&rows, &HashMap::new(), with_caps), []);
        assert_eq!(plan(&rows, &HashMap::new(), without_caps), [global(&[])]);
    }

    #[test]
    fn plan_apply_keeps_per_device_remap_on_its_device() {
        let rows = parse_rows(GET_PER_DEVICE);
        assert!(needs_services(&rows));
        assert_eq!(
            plan(&rows, &parse_services(LIST), with_caps),
            [
                global(&[CAPS_TO_F18]),
                on(EXTERNAL, &[ROPT_TO_RCTRL, CAPS_TO_F18]),
            ]
        );
    }

    #[test]
    fn plan_reset_keeps_per_device_remap_on_its_device() {
        let rows = [
            row(0x100000ca9, &[CAPS_TO_F18]),
            row(0x1000008e0, &[CAPS_TO_F18]),
            row(0x100000d10, &[ROPT_TO_RCTRL, CAPS_TO_F18]),
        ];
        assert_eq!(
            plan(&rows, &parse_services(LIST), without_caps),
            [global(&[]), on(EXTERNAL, &[ROPT_TO_RCTRL])]
        );
    }

    #[test]
    fn plan_mixed_already_applied_is_noop() {
        let rows = [
            row(0x100000ca9, &[CAPS_TO_F18]),
            row(0x1000008e0, &[CAPS_TO_F18]),
            row(0x100000d10, &[ROPT_TO_RCTRL, CAPS_TO_F18]),
        ];
        assert_eq!(plan(&rows, &parse_services(LIST), with_caps), []);
    }

    #[test]
    fn plan_mixed_writes_only_stale_services() {
        let rows = [
            row(0x100000ca9, &[CAPS_TO_F18]),
            row(0x1000008e0, &[CAPS_TO_F18]),
            row(0x100000d10, &[ROPT_TO_RCTRL]),
        ];
        let services = parse_services(LIST);
        assert_eq!(
            plan(&rows, &services, with_caps),
            [on(EXTERNAL, &[ROPT_TO_RCTRL, CAPS_TO_F18])]
        );
        // The global write clears the external keyboard too: it gets its own back.
        assert_eq!(
            plan(&rows, &services, without_caps),
            [global(&[]), on(EXTERNAL, &[ROPT_TO_RCTRL])]
        );
    }

    #[test]
    fn plan_skips_unknown_services() {
        let rows = [
            row(0x100000ca9, &[CAPS_TO_F18]),
            row(0x1000008e0, &[CAPS_TO_F18]),
            row(0xdead, &[ROPT_TO_RCTRL, CAPS_TO_F18]),
        ];
        assert_eq!(
            plan(&rows, &parse_services(LIST), without_caps),
            [global(&[])]
        );
    }

    #[test]
    fn plan_merges_services_hidutil_cant_tell_apart() {
        let services: HashMap<u64, String> = [
            (1, EXTERNAL.to_owned()),
            (2, EXTERNAL.to_owned()),
            (3, BUILT_IN.to_owned()),
            (4, BUILT_IN.to_owned()),
        ]
        .into();
        let rows = [
            row(1, &[CAPS_TO_F18]),
            row(2, &[ROPT_TO_RCTRL]),
            row(3, &[]),
            row(4, &[]),
        ];
        assert_eq!(
            plan(&rows, &services, with_caps),
            [
                global(&[CAPS_TO_F18]),
                on(EXTERNAL, &[ROPT_TO_RCTRL, CAPS_TO_F18])
            ]
        );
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
        let current = [ROPT_TO_RCTRL, CAPS_TO_F18, SECTION_TO_GRAVE];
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
    fn without_caps_removes_only_hwyl_entry() {
        assert_eq!(
            without_caps(&[ROPT_TO_RCTRL, CAPS_TO_F18, SECTION_TO_GRAVE]),
            [ROPT_TO_RCTRL, SECTION_TO_GRAVE]
        );
        assert_eq!(without_caps(&[CAPS_TO_F18]), []);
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
        let (program, args) = command_args(&global(&[]));
        assert_eq!(program, "/usr/bin/hidutil");
        assert_eq!(args, ["property", "--set", r#"{"UserKeyMapping":[]}"#]);
    }

    #[test]
    fn command_matches_service() {
        let (_, args) = command_args(&on(BUILT_IN, &[]));
        assert_eq!(
            args,
            [
                "property",
                "--matching",
                BUILT_IN,
                "--set",
                r#"{"UserKeyMapping":[]}"#
            ]
        );
    }

    #[test]
    fn get_and_list_commands() {
        assert_eq!(
            get_command_args(),
            (
                "/usr/bin/hidutil",
                vec!["property".into(), "--get".into(), "UserKeyMapping".into()]
            )
        );
        assert_eq!(
            list_command_args(),
            ("/usr/bin/hidutil", vec!["list".into(), "--ndjson".into()])
        );
    }
}

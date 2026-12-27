//! Keeps the user guide, `public/README.md`, in step with the app.

use platform::keys::{KeyCode, Legend};

use crate::catalog::ACTIONS;
use crate::config::{self, Config, MAX_GAP};

const GUIDE: &str = include_str!("../../public/README.md");
const JUSTFILE: &str = include_str!("../../justfile");

/// The key as the guide writes it: its glyph, but "Space" for ␣.
fn key(key: KeyCode) -> String {
    match key.info().unwrap().legend {
        Legend::Char(c) => c.to_string(),
        Legend::Function(n) => format!("F{n}"),
        Legend::Named {
            name: name @ "Space",
            ..
        } => name.to_owned(),
        Legend::Named { glyph, .. } => glyph.to_owned(),
    }
}

/// The settings file the guide shows.
fn example() -> &'static str {
    let (_, rest) = GUIDE.split_once("```toml\n").unwrap();
    rest.split_once("```").unwrap().0
}

#[test]
fn shortcuts_are_the_defaults() {
    let listed: Vec<(&str, &str)> = GUIDE
        .lines()
        .filter_map(|line| line.strip_prefix("| Caps Lock + "))
        .map(|row| {
            let mut cells = row.split(" | ");
            (cells.next().unwrap(), cells.next().unwrap())
        })
        .collect();
    let keys = ACTIONS.map(|info| key(info.default_key));
    let defaults: Vec<(&str, &str)> = keys
        .iter()
        .zip(&ACTIONS)
        .map(|(key, info)| (key.as_str(), info.label))
        .collect();
    assert_eq!(listed, defaults);
}

#[test]
fn settings_file_shows_every_default() {
    assert_eq!(config::parse(example()).unwrap(), Config::default());
    for info in &ACTIONS {
        let line = format!("{} = \"{}\"", info.name, info.default_key.name().unwrap());
        assert!(example().lines().any(|l| l == line), "{line}");
    }
    for line in ["check-for-updates = true", "update-automatically = false"] {
        assert!(example().lines().any(|l| l == line), "{line}");
    }
    assert!(example().contains(&format!("from 0 to {MAX_GAP}")));
}

#[test]
fn oldest_macos_is_the_one_built_for() {
    let line = |l: &'static str| l.strip_prefix("export MIN_MACOS := ");
    let min = JUSTFILE.lines().find_map(line).unwrap().trim_matches('"');
    let min = min.strip_suffix(".0").unwrap_or(min);
    assert!(GUIDE.contains(&format!("macOS {min} or later")), "{min}");
}

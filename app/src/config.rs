//! Config: `~/.config/helm/config.toml` (or `$HELM_CONFIG`), loaded at
//! startup and reloaded live. Read by the settings window (HELM-10) via the
//! `Config` global, which is replaced on every good reload.
//!
//! ```toml
//! gap = 0
//! [hud]
//! enabled = true
//! [bindings]          # keys: left right up down space [ ]  ("none" unbinds)
//! snap-left = "left"
//! ```
//!
//! Every field is optional; an action missing from `[bindings]` keeps its
//! default key. A missing file means defaults (it isn't created).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use geometry::Action;
use gpui_kit::{App, Global};
use notify::{RecursiveMode, Watcher};
use platform::hyper::HyperKey;
use serde::Deserialize;

/// One Hyper chord bound to a window action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub action: Action,
    pub key: HyperKey,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Points between snapped windows and screen edges.
    pub gap: f64,
    pub hud_enabled: bool,
    pub bindings: Vec<Binding>,
}

impl Global for Config {}

impl Default for Config {
    fn default() -> Self {
        use Action::*;
        use HyperKey as K;
        let b = |action, key| Binding { action, key };
        Self {
            gap: 0.0,
            hud_enabled: true,
            bindings: vec![
                b(SnapLeft, K::Left),
                b(SnapRight, K::Right),
                b(Maximise, K::Space),
                b(Centre, K::Down),
                b(Restore, K::Up),
                b(PrevDisplay, K::LeftBracket),
                b(NextDisplay, K::RightBracket),
            ],
        }
    }
}

impl Config {
    /// The action bound to `key`, if any.
    pub fn action_for(&self, key: HyperKey) -> Option<Action> {
        self.bindings
            .iter()
            .find(|b| b.key == key)
            .map(|b| b.action)
    }
}

/// Every action, in config/default order.
pub const ACTIONS: [Action; 7] = [
    Action::SnapLeft,
    Action::SnapRight,
    Action::Maximise,
    Action::Centre,
    Action::Restore,
    Action::PrevDisplay,
    Action::NextDisplay,
];

/// Config-file / CLI name of an action.
pub fn action_name(action: Action) -> &'static str {
    match action {
        Action::SnapLeft => "snap-left",
        Action::SnapRight => "snap-right",
        Action::Maximise => "maximise",
        Action::Centre => "centre",
        Action::Restore => "restore",
        Action::PrevDisplay => "prev-display",
        Action::NextDisplay => "next-display",
    }
}

pub fn parse_action(name: &str) -> Option<Action> {
    ACTIONS.into_iter().find(|&a| action_name(a) == name)
}

fn parse_key(name: &str) -> Option<HyperKey> {
    Some(match name {
        "left" => HyperKey::Left,
        "right" => HyperKey::Right,
        "up" => HyperKey::Up,
        "down" => HyperKey::Down,
        "space" => HyperKey::Space,
        "[" | "left-bracket" => HyperKey::LeftBracket,
        "]" | "right-bracket" => HyperKey::RightBracket,
        _ => return None,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    gap: Option<f64>,
    hud: Option<HudFile>,
    #[serde(default)]
    bindings: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HudFile {
    enabled: Option<bool>,
}

/// Largest accepted `gap`. Beyond this, ⅓ snaps and Centre on small displays
/// would get zero or negative sizes.
pub const MAX_GAP: f64 = 100.0;

/// Parses a config file's contents; omitted fields take their defaults.
pub fn parse(text: &str) -> anyhow::Result<Config> {
    let file: File = toml::from_str(text)?;
    let mut config = Config::default();

    if let Some(gap) = file.gap {
        anyhow::ensure!(
            gap.is_finite() && (0.0..=MAX_GAP).contains(&gap),
            "gap must be a number from 0 to {MAX_GAP}, got {gap}"
        );
        config.gap = gap;
    }
    if let Some(enabled) = file.hud.and_then(|h| h.enabled) {
        config.hud_enabled = enabled;
    }
    for (action, key) in &file.bindings {
        let action =
            parse_action(action).ok_or_else(|| anyhow::anyhow!("unknown action `{action}`"))?;
        config.bindings.retain(|b| b.action != action);
        if key != "none" {
            let key = parse_key(key).ok_or_else(|| {
                anyhow::anyhow!("unknown key `{key}` (use left right up down space [ ] or none)")
            })?;
            config.bindings.push(Binding { action, key });
        }
    }
    config
        .bindings
        .sort_by_key(|b| ACTIONS.iter().position(|&a| a == b.action));
    for (i, b) in config.bindings.iter().enumerate() {
        if let Some(other) = config.bindings[i + 1..].iter().find(|o| o.key == b.key) {
            anyhow::bail!(
                "`{}` and `{}` are both bound to {:?}",
                action_name(b.action),
                action_name(other.action),
                b.key
            );
        }
    }
    Ok(config)
}

/// `$HELM_CONFIG`, else `~/.config/helm/config.toml`.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("HELM_CONFIG") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/helm/config.toml")
}

/// Loads `path`; a missing file is the defaults.
pub fn load(path: &Path) -> anyhow::Result<Config> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.into()),
    }
}

/// Keeps the file watcher alive.
struct ConfigWatcher(#[allow(dead_code)] notify::RecommendedWatcher);
impl Global for ConfigWatcher {}

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Loads the config into the `Config` global and reloads it on change.
/// A bad file logs an error and keeps the last good config.
pub fn init(cx: &mut App) {
    let path = path();
    let config = load(&path).unwrap_or_else(|e| {
        log::error!("config {}: {e:#}; using defaults", path.display());
        Config::default()
    });
    log::info!("config {}: {config:?}", path.display());
    cx.set_global(config);

    let (tx, mut rx) = mpsc::unbounded::<()>();
    let name = path.file_name().map(ToOwned::to_owned);
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res
            && event.paths.iter().any(|p| p.file_name() == name.as_deref())
        {
            let _ = tx.unbounded_send(());
        }
    });
    // Watch the directory: editors save by replacing the file.
    let dir = path.parent().unwrap_or(Path::new("/")).to_owned();
    // Create the (empty) config dir so a config.toml added later is picked up live.
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("can't create {}: {e}", dir.display());
    }
    let watcher = watcher.and_then(|mut w| w.watch(&dir, RecursiveMode::NonRecursive).map(|()| w));
    match watcher {
        Ok(w) => cx.set_global(ConfigWatcher(w)),
        Err(e) => {
            log::warn!("not watching {}: {e}", dir.display());
            return;
        }
    }

    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            cx.background_executor().timer(DEBOUNCE).await;
            while rx.try_recv().is_ok() {}
            match load(&path) {
                Ok(config) => cx.update(|cx| {
                    if *cx.global::<Config>() != config {
                        log::info!("config reloaded: {config:?}");
                        cx.set_global(config);
                    }
                }),
                Err(e) => log::error!(
                    "config {}: {e:#}; keeping the last good config",
                    path.display()
                ),
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_is_defaults() {
        assert_eq!(parse("").unwrap(), Config::default());
    }

    #[test]
    fn missing_file_is_defaults() {
        let path = Path::new("/nonexistent/helm/config.toml");
        assert_eq!(load(path).unwrap(), Config::default());
    }

    #[test]
    fn full_file() {
        let config = parse(
            r#"
            gap = 8
            [hud]
            enabled = false
            [bindings]
            snap-left = "left"
            snap-right = "right"
            maximise = "up"
            centre = "down"
            restore = "space"
            prev-display = "["
            next-display = "]"
            "#,
        )
        .unwrap();
        assert_eq!(config.gap, 8.0);
        assert!(!config.hud_enabled);
        assert_eq!(config.action_for(HyperKey::Up), Some(Action::Maximise));
        assert_eq!(config.action_for(HyperKey::Space), Some(Action::Restore));
        assert_eq!(config.bindings.len(), 7);
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        assert_eq!(parse("gap = 100").unwrap().gap, MAX_GAP);
        let config = parse("gap = 4.5\n[bindings]\nmaximise = \"none\"\n").unwrap();
        assert_eq!(config.gap, 4.5);
        assert!(config.hud_enabled);
        assert_eq!(config.action_for(HyperKey::Space), None);
        assert_eq!(config.action_for(HyperKey::Left), Some(Action::SnapLeft));
        assert_eq!(config.bindings.len(), 6);
    }

    #[test]
    fn rebinding_keeps_action_order() {
        let config = parse("[bindings]\nmaximise = \"left\"\nsnap-left = \"none\"\n").unwrap();
        let order: Vec<_> = config.bindings.iter().map(|b| b.action).collect();
        assert_eq!(order[0..2], [Action::SnapRight, Action::Maximise]);
    }

    #[test]
    fn invalid_files_are_errors() {
        for bad in [
            "gap = ",                          // TOML syntax
            "gap = \"wide\"",                  // wrong type
            "gap = -1",                        // negative
            "gap = 101",                       // too large
            "colour = \"red\"",                // unknown field
            "[hud]\nopacity = 1",              // unknown hud field
            "[bindings]\nfly = \"left\"",      // unknown action
            "[bindings]\nmaximise = \"f1\"",   // unknown key
            "[bindings]\nmaximise = \"left\"", // clashes with snap-left
        ] {
            assert!(parse(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn action_names_round_trip() {
        for a in ACTIONS {
            assert_eq!(parse_action(action_name(a)), Some(a));
        }
    }
}

//! Config: `~/.config/hwyl/config.toml` (or `$HWYL_CONFIG`), loaded at
//! startup and reloaded live. Read by the settings window (HELM-10) via the
//! `Config` global, which is replaced on every good reload.
//!
//! ```toml
//! gap = 0
//! check-for-updates = true
//! update-automatically = false
//! [bindings]          # Hyper + key: t f5 [ space left …  ("none" unbinds)
//! snap-left = "left"
//! ```
//!
//! Every field is optional; an action missing from `[bindings]` keeps its
//! default key. A missing file means defaults (it isn't created until a
//! binding is written). Key names are [`platform::keys::KEYS`].
//!
//! [`save`] edits with `toml_edit` only the lines a [`Change`] is about
//! (comments and order kept, only non-default bindings written) and applies the
//! result to the global; the watcher's reload then finds nothing new.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use geometry::Action;
use gpui_kit::{App, Global};
use notify::{RecursiveMode, Watcher};
use platform::keys::KeyCode;
use serde::Deserialize;

use crate::catalog::{self, ACTIONS};

/// One Hyper chord bound to a window action: Hyper (and no other modifier)
/// plus a physical key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub action: Action,
    pub key: KeyCode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Points between snapped windows and screen edges.
    pub gap: f64,
    /// Look for a newer release now and then (see `updates`).
    pub check_for_updates: bool,
    /// Install it too, while nobody is using the Mac. Needs `check_for_updates`.
    pub update_automatically: bool,
    pub bindings: Vec<Binding>,
}

impl Global for Config {}

impl Default for Config {
    fn default() -> Self {
        Self {
            gap: 0.0,
            check_for_updates: true,
            update_automatically: false,
            bindings: ACTIONS
                .iter()
                .map(|info| Binding {
                    action: info.action,
                    key: info.default_key,
                })
                .collect(),
        }
    }
}

impl Config {
    /// The action bound to `key`, if any.
    pub fn action_for(&self, key: KeyCode) -> Option<Action> {
        self.bindings
            .iter()
            .find(|b| b.key == key)
            .map(|b| b.action)
    }

    /// The key bound to `action`, if any.
    pub fn key_for(&self, action: Action) -> Option<KeyCode> {
        self.bindings
            .iter()
            .find(|b| b.action == action)
            .map(|b| b.key)
    }

    /// Every bound key, for the Hyper tap.
    pub fn bound_keys(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.bindings.iter().map(|b| b.key)
    }
}

/// The key `action` is bound to when the config doesn't say.
pub fn default_key(action: Action) -> KeyCode {
    catalog::info(action).default_key
}

/// Config-file / CLI name of an action.
pub fn action_name(action: Action) -> &'static str {
    catalog::info(action).name
}

pub fn parse_action(name: &str) -> Option<Action> {
    catalog::parse(name)
}

/// Config value that unbinds an action.
const UNBOUND: &str = "none";

/// A setting that is on or off.
#[derive(Debug, Clone, Copy)]
pub enum Switch {
    /// [`Config::check_for_updates`].
    CheckForUpdates,
    /// [`Config::update_automatically`].
    UpdateAutomatically,
}

impl Switch {
    /// Its name in the file. `File`'s field is the same in snake case.
    fn name(self) -> &'static str {
        match self {
            Self::CheckForUpdates => "check-for-updates",
            Self::UpdateAutomatically => "update-automatically",
        }
    }

    fn is_on(self, config: &Config) -> bool {
        match self {
            Self::CheckForUpdates => config.check_for_updates,
            Self::UpdateAutomatically => config.update_automatically,
        }
    }
}

/// The name in words, for the log.
impl std::fmt::Display for Switch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name().replace('-', " "))
    }
}

/// Config-file name of a bound key (`"t"`, `"f5"`, `"["`, `"left"`).
fn key_name(key: KeyCode) -> &'static str {
    key.name().unwrap_or(UNBOUND)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct File {
    gap: Option<f64>,
    check_for_updates: Option<bool>,
    update_automatically: Option<bool>,
    /// The removed HUD's table (HELM-40): still accepted, so old files load.
    hud: Option<toml::Value>,
    #[serde(default)]
    bindings: BTreeMap<String, String>,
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
    if let Some(check) = file.check_for_updates {
        config.check_for_updates = check;
    }
    if let Some(automatic) = file.update_automatically {
        config.update_automatically = automatic;
    }
    if file.hud.is_some() {
        log::warn!("config: [hud] is ignored; the HUD was removed");
    }
    for (action, key) in &file.bindings {
        let action =
            parse_action(action).ok_or_else(|| anyhow::anyhow!("unknown action `{action}`"))?;
        config.bindings.retain(|b| b.action != action);
        if key != UNBOUND {
            let key = KeyCode::from_name(key).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown key `{key}` (a key name like t, f5, [, space or left; or none)"
                )
            })?;
            config.bindings.push(Binding { action, key });
        }
    }
    config
        .bindings
        .sort_by_key(|b| ACTIONS.iter().position(|i| i.action == b.action));
    for (i, b) in config.bindings.iter().enumerate() {
        if let Some(other) = config.bindings[i + 1..].iter().find(|o| o.key == b.key) {
            anyhow::bail!(
                "`{}` and `{}` are both bound to `{}`",
                action_name(b.action),
                action_name(other.action),
                key_name(b.key)
            );
        }
    }
    Ok(config)
}

/// `$HWYL_CONFIG`, else `~/.config/hwyl/config.toml`.
pub fn path() -> PathBuf {
    explicit_path().map_or_else(
        || default_path(Path::new(&std::env::var_os("HOME").unwrap_or_default())),
        PathBuf::from,
    )
}

/// `$HWYL_CONFIG`: a config path the user chose.
pub fn explicit_path() -> Option<OsString> {
    std::env::var_os("HWYL_CONFIG")
}

pub fn default_path(home: &Path) -> PathBuf {
    home.join(".config/hwyl/config.toml")
}

/// Loads `path`; a missing file is the defaults.
pub fn load(path: &Path) -> anyhow::Result<Config> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.into()),
    }
}

/// What [`save`] changes.
#[derive(Debug, Clone, Copy)]
pub enum Change<'a> {
    /// Binds each action to Hyper + its key (`None` unbinds it), in order and
    /// in one write. Any other action on a key is unbound in the same write, so
    /// this never makes a clash; undoing a steal puts both actions back at once.
    Bindings(&'a [(Action, Option<KeyCode>)]),
    Switch(Switch, bool),
}

/// Writes `change` to the file at `path`, then makes what the file now says the
/// `Config` global: at once, not after the watcher's reload. On an error neither
/// changes.
pub fn save(path: &Path, change: Change, cx: &mut App) -> anyhow::Result<()> {
    let config = write(path, change)?;
    cx.set_global(config);
    Ok(())
}

/// The file half of [`save`]: edits its text (empty if missing) and returns the
/// config as written. Private, so nobody saves without applying.
fn write(path: &Path, change: Change) -> anyhow::Result<Config> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let new = match change {
        Change::Bindings(bindings) => edit_bindings(&text, bindings)?,
        Change::Switch(switch, on) => edit_switch(&text, switch, on)?,
    };
    let config = parse(&new)?;
    if new != text {
        write_replacing(path, &new)?;
    }
    Ok(config)
}

/// Writes `text` to `path` in one step (temp file + rename), through a
/// symlink if `path` is one, so readers never see half a file.
/// Where a write to `path` lands: through symlinks, even to a target that
/// doesn't exist yet, so a dotfiles link is never replaced by a plain file.
fn write_target(path: &Path) -> PathBuf {
    let mut target = path.to_owned();
    // A loop of links gives up and writes over the last one.
    for _ in 0..16 {
        match std::fs::read_link(&target) {
            Ok(next) => {
                let dir = target.parent().unwrap_or(Path::new("/"));
                target = dir.join(next);
            }
            Err(_) => break,
        }
    }
    target
}

fn write_replacing(path: &Path, text: &str) -> anyhow::Result<()> {
    let target = write_target(path);
    let dir = target.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir)?;
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.hwyl-tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &target).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

/// [`edit_binding`] for each pair in order.
pub fn edit_bindings(text: &str, bindings: &[(Action, Option<KeyCode>)]) -> anyhow::Result<String> {
    let mut text = text.to_owned();
    for &(action, key) in bindings {
        text = edit_binding(&text, action, key)?;
    }
    Ok(text)
}

/// `text` with `action` bound to `key` (`None`: unbound). Only lines whose
/// binding changes are touched; a binding equal to the default is removed.
pub fn edit_binding(text: &str, action: Action, key: Option<KeyCode>) -> anyhow::Result<String> {
    let current = parse(text)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;

    let mut wanted: Vec<(Action, Option<KeyCode>)> = vec![(action, key)];
    if let Some(key) = key {
        // Whoever holds `key` now gives it up.
        wanted.extend(
            current
                .bindings
                .iter()
                .filter(|b| b.key == key && b.action != action)
                .map(|b| (b.action, None)),
        );
    }
    wanted.retain(|&(a, k)| current.key_for(a) != k);
    if wanted.is_empty() {
        return Ok(text.to_owned());
    }

    if !doc.contains_key("bindings") {
        doc.insert("bindings", toml_edit::table());
    }
    let table = doc["bindings"]
        .as_table_like_mut()
        .ok_or_else(|| anyhow::anyhow!("`bindings` isn't a table"))?;
    for (a, k) in wanted {
        let name = action_name(a);
        if k == Some(default_key(a)) {
            table.remove(name);
        } else {
            set_value(table, name, k.map_or(UNBOUND, key_name));
        }
    }
    Ok(doc.to_string())
}

/// `text` with `switch` `on`. A line already there stays, even at the default:
/// the comment above it may be the file's own.
fn edit_switch(text: &str, switch: Switch, on: bool) -> anyhow::Result<String> {
    if switch.is_on(&parse(text)?) == on {
        return Ok(text.to_owned());
    }
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    set_value(doc.as_table_mut(), switch.name(), on);
    Ok(doc.to_string())
}

/// Sets `name`, keeping its line's comments and spacing if it has one.
fn set_value(table: &mut dyn toml_edit::TableLike, name: &str, value: impl Into<toml_edit::Value>) {
    match table.get_mut(name).and_then(|item| item.as_value_mut()) {
        Some(old) => {
            let decor = old.decor().clone();
            *old = value.into();
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(name, toml_edit::value(value));
        }
    }
}

/// Keeps the file watcher alive.
struct ConfigWatcher(notify::RecommendedWatcher);
impl Global for ConfigWatcher {}

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Where the config lives: `path` made absolute, plus its resolved target
/// when it's a symlink (dotfiles; a dangling link has none), as `(dir, file name)` pairs. Watch the
/// dirs, not the files: editors save by replacing the file.
fn watch_targets(path: &Path) -> Vec<(PathBuf, OsString)> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let is_link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
    let target = is_link.then(|| std::fs::canonicalize(&path).ok()).flatten();
    let mut targets = Vec::new();
    for p in [Some(path), target].into_iter().flatten() {
        if let (Some(dir), Some(name)) = (p.parent(), p.file_name()) {
            let target = (dir.to_owned(), name.to_owned());
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
    }
    targets
}

/// Whether a changed path is one of the config's files. Matches by name:
/// FSEvents reports resolved paths (`/private/var` for `/var`).
fn is_config_event(changed: &Path, targets: &[(PathBuf, OsString)]) -> bool {
    changed
        .file_name()
        .is_some_and(|n| targets.iter().any(|(_, name)| name == n))
}

/// Watches each target dir not already watched; logs failures.
fn watch_dirs(
    w: &mut notify::RecommendedWatcher,
    targets: &[(PathBuf, OsString)],
    watched: &[(PathBuf, OsString)],
) {
    for (dir, _) in targets {
        if watched.iter().any(|(d, _)| d == dir) {
            continue;
        }
        if let Err(e) = w.watch(dir, RecursiveMode::NonRecursive) {
            log::warn!("not watching {}: {e}", dir.display());
        }
    }
}

/// Loads `path` at launch. A bad file is logged and gives the defaults, but
/// without checking for updates, and so without installing them: it may be
/// trying to turn that off.
fn load_at_launch(path: &Path) -> Config {
    load(path).unwrap_or_else(|e| {
        log::error!("config {}: {e:#}; using defaults", path.display());
        Config {
            check_for_updates: false,
            update_automatically: false,
            ..Config::default()
        }
    })
}

/// Loads the config into the `Config` global and reloads it on change.
/// A bad file logs an error and keeps the last good config.
pub fn init(cx: &mut App) {
    let path = path();
    let path = std::path::absolute(&path).unwrap_or(path);
    let config = load_at_launch(&path);
    log::info!("config {}: {config:?}", path.display());
    cx.set_global(config);

    // Create the (empty) config dir so a config.toml added later is picked up live.
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        log::warn!("can't create {}: {e}", dir.display());
    }

    let targets = Arc::new(Mutex::new(watch_targets(&path)));
    let (tx, mut rx) = mpsc::unbounded::<()>();
    let event_targets = targets.clone();
    let watcher =
        notify::recommended_watcher(move |res: notify::Result<notify::Event>| match res {
            Ok(event) => {
                let targets = event_targets.lock().expect("no holder of this lock panics");
                if event.paths.iter().any(|p| is_config_event(p, &targets)) {
                    let _ = tx.unbounded_send(());
                }
            }
            Err(e) => log::warn!("config watcher: {e}"),
        });
    match watcher {
        Ok(mut w) => {
            // A copy: `watch` may join the event thread, which takes this lock.
            let initial = targets
                .lock()
                .expect("no holder of this lock panics")
                .clone();
            watch_dirs(&mut w, &initial, &[]);
            cx.set_global(ConfigWatcher(w));
        }
        Err(e) => {
            log::warn!("not watching config {}: {e}", path.display());
            return;
        }
    }

    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            cx.background_executor().timer(DEBOUNCE).await;
            while rx.try_recv().is_ok() {}
            // The symlink may now point elsewhere: watch the new target too.
            let fresh = watch_targets(&path);
            // The guard ends with this statement, before `watch_dirs` below.
            let old = std::mem::replace(
                &mut *targets.lock().expect("no holder of this lock panics"),
                fresh.clone(),
            );
            if fresh != old {
                cx.update(|cx| watch_dirs(&mut cx.global_mut::<ConfigWatcher>().0, &fresh, &old));
            }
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
        let path = Path::new("/nonexistent/hwyl/config.toml");
        assert_eq!(load(path).unwrap(), Config::default());
    }

    #[test]
    fn full_file() {
        let config = parse(
            r#"
            gap = 8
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
        assert_eq!(config.action_for(KeyCode::UP), Some(Action::Maximise));
        assert_eq!(config.action_for(KeyCode::SPACE), Some(Action::Restore));
        assert_eq!(config.bindings.len(), 7);
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        assert_eq!(parse("gap = 100").unwrap().gap, MAX_GAP);
        let config = parse("gap = 4.5\n[bindings]\nmaximise = \"none\"\n").unwrap();
        assert_eq!(config.gap, 4.5);
        assert_eq!(config.action_for(KeyCode::SPACE), None);
        assert_eq!(config.action_for(KeyCode::LEFT), Some(Action::SnapLeft));
        assert_eq!(config.bindings.len(), 6);
    }

    #[test]
    fn old_hud_table_is_ignored() {
        let config = parse("gap = 2\n[hud]\nenabled = false\n").unwrap();
        assert_eq!(config.gap, 2.0);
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
            "gap = ",                           // TOML syntax
            "gap = \"wide\"",                   // wrong type
            "gap = -1",                         // negative
            "gap = 101",                        // too large
            "check-for-updates = \"no\"",       // not true or false
            "colour = \"red\"",                 // unknown field
            "[bindings]\nfly = \"left\"",       // unknown action
            "[bindings]\nmaximise = \"hyper\"", // unknown key
            "[bindings]\nmaximise = \"f18\"",   // Caps Lock's F18
            "[bindings]\nmaximise = \"shift\"", // modifier
            "[bindings]\nmaximise = \"\"",      // empty
            "[bindings]\nmaximise = \"left\"",  // clashes with snap-left
        ] {
            assert!(parse(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn any_key_names_parse() {
        let config = parse(
            "[bindings]\nmaximise = \"t\"\ncentre = \"F5\"\nrestore = \"keypad-enter\"\n\
             prev-display = \"left-bracket\"\nnext-display = \"/\"\n",
        )
        .unwrap();
        let key = |n| KeyCode::from_name(n).unwrap();
        assert_eq!(config.action_for(key("t")), Some(Action::Maximise));
        assert_eq!(config.action_for(key("f5")), Some(Action::Centre));
        assert_eq!(
            config.action_for(key("keypad-enter")),
            Some(Action::Restore)
        );
        assert_eq!(config.action_for(key("[")), Some(Action::PrevDisplay));
        assert_eq!(config.action_for(key("slash")), Some(Action::NextDisplay));
        assert_eq!(config.action_for(KeyCode::SPACE), None);
    }

    #[test]
    fn clash_error_names_the_key() {
        let err = parse("[bindings]\nmaximise = \"t\"\ncentre = \"T\"\n").unwrap_err();
        assert_eq!(
            err.to_string(),
            "`maximise` and `centre` are both bound to `t`"
        );
    }

    #[test]
    fn default_config_matches_default_keys() {
        for b in Config::default().bindings {
            assert_eq!(b.key, default_key(b.action));
        }
        assert_eq!(Config::default().bindings.len(), ACTIONS.len());
    }

    const COMMENTED: &str = r#"# My Hwyl config
gap = 4 # points

[bindings]
# window halves
prev-display = "left-bracket" # alias kept
centre = "c"   # spaced comment
"#;

    fn key(name: &str) -> Option<KeyCode> {
        Some(KeyCode::from_name(name).unwrap())
    }

    #[test]
    fn write_adds_a_line_keeping_comments() {
        let out = edit_binding(COMMENTED, Action::Maximise, key("t")).unwrap();
        assert_eq!(
            out,
            r#"# My Hwyl config
gap = 4 # points

[bindings]
# window halves
prev-display = "left-bracket" # alias kept
centre = "c"   # spaced comment
maximise = "t"
"#
        );
    }

    #[test]
    fn write_replaces_a_value_in_place() {
        let out = edit_binding(COMMENTED, Action::Centre, key("f5")).unwrap();
        assert!(
            out.contains("centre = \"f5\"   # spaced comment\n"),
            "{out}"
        );
        assert!(
            out.contains("prev-display = \"left-bracket\" # alias kept"),
            "{out}"
        );
        assert!(
            out.starts_with("# My Hwyl config\ngap = 4 # points\n"),
            "{out}"
        );
    }

    #[test]
    fn write_back_to_default_removes_the_line() {
        let out = edit_binding(COMMENTED, Action::Centre, key("down")).unwrap();
        assert!(!out.contains("centre"), "{out}");
        assert!(out.contains("# window halves"), "{out}");
        let config = parse(&out).unwrap();
        assert_eq!(config.key_for(Action::Centre), Some(KeyCode::DOWN));
    }

    #[test]
    fn write_unbind_writes_none() {
        let out = edit_binding("", Action::Maximise, None).unwrap();
        assert_eq!(out, "[bindings]\nmaximise = \"none\"\n");
        assert_eq!(parse(&out).unwrap().key_for(Action::Maximise), None);
    }

    #[test]
    fn write_unchanged_binding_leaves_text_alone() {
        // Already on `[` via an alias: no rewrite to the canonical name.
        let out = edit_binding(COMMENTED, Action::PrevDisplay, key("[")).unwrap();
        assert_eq!(out, COMMENTED);
        assert_eq!(
            edit_binding("", Action::Maximise, key("space")).unwrap(),
            ""
        );
    }

    #[test]
    fn write_steals_a_default_key() {
        // Left is snap-left's default: snap-left becomes "none".
        let out = edit_binding("gap = 2\n", Action::Maximise, key("left")).unwrap();
        let config = parse(&out).unwrap();
        assert_eq!(config.action_for(KeyCode::LEFT), Some(Action::Maximise));
        assert_eq!(config.key_for(Action::SnapLeft), None);
        assert!(out.starts_with("gap = 2\n"), "{out}");
        // A line already in the file is unbound in place.
        let out = edit_binding(COMMENTED, Action::Maximise, key("c")).unwrap();
        assert!(
            out.contains("centre = \"none\"   # spaced comment\n"),
            "{out}"
        );
        assert!(out.ends_with("maximise = \"c\"\n"), "{out}");
    }

    #[test]
    fn undoing_a_steal_puts_both_back() {
        // Maximise took Left from Left half; undo gives each its key back.
        let stolen = edit_binding(COMMENTED, Action::Maximise, key("left")).unwrap();
        let undone = edit_bindings(
            &stolen,
            &[
                (Action::Maximise, key("space")),
                (Action::SnapLeft, key("left")),
            ],
        )
        .unwrap();
        assert_eq!(undone, COMMENTED);
        // In the other order the second write would steal back: same result.
        let undone = edit_bindings(
            &stolen,
            &[
                (Action::SnapLeft, key("left")),
                (Action::Maximise, key("space")),
            ],
        )
        .unwrap();
        assert_eq!(undone, COMMENTED);
    }

    #[test]
    fn checking_for_updates_is_on_unless_turned_off() {
        assert!(parse("").unwrap().check_for_updates);
        assert!(
            !parse("check-for-updates = false")
                .unwrap()
                .check_for_updates
        );
    }

    #[test]
    fn updating_automatically_is_off_unless_turned_on() {
        assert!(!parse("").unwrap().update_automatically);
        let on = edit_switch(COMMENTED, Switch::UpdateAutomatically, true).unwrap();
        assert_eq!(
            on,
            COMMENTED.replace("# points\n", "# points\nupdate-automatically = true\n")
        );
        assert!(parse(&on).unwrap().update_automatically);
        // The other one is left alone, and this one by it.
        let both = edit_switch(&on, Switch::CheckForUpdates, false).unwrap();
        let config = parse(&both).unwrap();
        assert!(!config.check_for_updates && config.update_automatically);
        // Back off: the line stays, and with it the file's own comment.
        assert_eq!(
            edit_switch(
                "# Mine\nupdate-automatically = true # ok\n",
                Switch::UpdateAutomatically,
                false
            )
            .unwrap(),
            "# Mine\nupdate-automatically = false # ok\n"
        );
        assert_eq!(
            edit_switch("", Switch::UpdateAutomatically, false).unwrap(),
            ""
        );
    }

    #[test]
    fn a_broken_file_at_launch_never_checks_for_updates() {
        let tmp = TempDir::new("broken");
        let path = tmp.0.join("config.toml");
        // No file: nobody turned it off.
        assert_eq!(load_at_launch(&path), Config::default());
        for broken in [
            "check-for-updates = false\ngap = 400\n",
            "check-for-updates = \"no\"\n",
            "check_for_updates = false\n",
            "update-automatically = true\ngap = 400\n",
            "gap = \n",
        ] {
            std::fs::write(&path, broken).unwrap();
            let config = load_at_launch(&path);
            assert!(!config.check_for_updates, "{broken}");
            assert!(!config.update_automatically, "{broken}");
            assert_eq!(config.bindings, Config::default().bindings);
            // The toggle can't turn it on either: it says "Not saved".
            assert!(
                write(&path, Change::Switch(Switch::CheckForUpdates, true)).is_err(),
                "{broken}"
            );
            assert!(
                write(&path, Change::Switch(Switch::UpdateAutomatically, true)).is_err(),
                "{broken}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        }
        // Mended: what the file says.
        std::fs::write(&path, "gap = 4\n").unwrap();
        assert!(load(&path).unwrap().check_for_updates);
        std::fs::write(&path, "check-for-updates = false\n").unwrap();
        assert!(!load_at_launch(&path).check_for_updates);
    }

    #[test]
    fn write_check_for_updates_changes_only_its_line() {
        let off = edit_switch(COMMENTED, Switch::CheckForUpdates, false).unwrap();
        assert_eq!(
            off,
            COMMENTED.replace("# points\n", "# points\ncheck-for-updates = false\n")
        );
        assert!(!parse(&off).unwrap().check_for_updates);
        // Nothing to change.
        assert_eq!(
            edit_switch(COMMENTED, Switch::CheckForUpdates, true).unwrap(),
            COMMENTED
        );
        assert_eq!(edit_switch("", Switch::CheckForUpdates, true).unwrap(), "");
        // Back on: the line stays, and with it the file's own comment.
        assert_eq!(
            edit_switch(
                "# Mine\ncheck-for-updates = false # quiet\n",
                Switch::CheckForUpdates,
                true
            )
            .unwrap(),
            "# Mine\ncheck-for-updates = true # quiet\n"
        );
        assert!(edit_switch("gap = ", Switch::CheckForUpdates, false).is_err());
    }

    #[test]
    fn write_handles_inline_bindings_table() {
        let out =
            edit_binding("bindings = { centre = \"c\" }\n", Action::Centre, key("x")).unwrap();
        assert_eq!(out, "bindings = { centre = \"x\" }\n");
    }

    #[test]
    fn write_rejects_a_broken_file() {
        assert!(edit_binding("gap = ", Action::Maximise, key("t")).is_err());
        assert!(edit_binding("bindings = 3", Action::Maximise, key("t")).is_err());
    }

    #[test]
    fn set_and_reset_round_trip_through_a_file() {
        let dir = std::env::temp_dir().join(format!("hwyl-config-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("hwyl/config.toml");

        // Missing file and dir: created.
        let config = write(&path, Change::Bindings(&[(Action::Maximise, key("t"))])).unwrap();
        assert_eq!(config.action_for(key("t").unwrap()), Some(Action::Maximise));
        assert_eq!(load(&path).unwrap(), config);

        std::fs::write(
            &path,
            format!("# keep me\n{}", std::fs::read_to_string(&path).unwrap()),
        )
        .unwrap();
        let config = write(&path, Change::Bindings(&[(Action::Maximise, key("space"))])).unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# keep me\n[bindings]\n"
        );

        let config = write(&path, Change::Switch(Switch::CheckForUpdates, false)).unwrap();
        assert!(!config.check_for_updates);
        assert_eq!(load(&path).unwrap(), config);

        // Through a symlink: the link stays, its target changes.
        let real = dir.join("real.toml");
        std::fs::write(&real, "").unwrap();
        let link = dir.join("link.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write(&link, Change::Bindings(&[(Action::Centre, None)])).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(
            std::fs::read_to_string(&real).unwrap(),
            "[bindings]\ncentre = \"none\"\n"
        );

        // A link to a file not made yet, relative: the target is created.
        let later = dir.join("dotfiles");
        std::fs::create_dir_all(&later).unwrap();
        let dangling = dir.join("dangling.toml");
        std::os::unix::fs::symlink("dotfiles/hwyl.toml", &dangling).unwrap();
        write(&dangling, Change::Bindings(&[(Action::Centre, None)])).unwrap();
        assert!(std::fs::symlink_metadata(&dangling).unwrap().is_symlink());
        assert_eq!(
            std::fs::read_to_string(later.join("hwyl.toml")).unwrap(),
            "[bindings]\ncentre = \"none\"\n"
        );

        // A clash in the file is an error and nothing is written.
        std::fs::write(&path, "[bindings]\nmaximise = \"left\"\n").unwrap();
        assert!(write(&path, Change::Bindings(&[(Action::Centre, key("t"))])).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[bindings]\nmaximise = \"left\"\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn action_names_round_trip() {
        for a in ACTIONS.map(|i| i.action) {
            assert_eq!(parse_action(action_name(a)), Some(a));
        }
    }

    /// A fresh dir under the system temp dir, removed on drop.
    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("hwyl-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn plain_file_watches_its_dir() {
        let tmp = TempDir::new("plain");
        let file = tmp.0.join("config.toml");
        std::fs::write(&file, "").unwrap();
        let targets = watch_targets(&file);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].1, "config.toml");
    }

    #[test]
    fn missing_file_still_watches_its_dir() {
        let targets = watch_targets(Path::new("/nonexistent/hwyl/config.toml"));
        assert_eq!(
            targets,
            [(PathBuf::from("/nonexistent/hwyl"), "config.toml".into())]
        );
    }

    #[test]
    fn relative_path_is_made_absolute() {
        let targets = watch_targets(Path::new("config.toml"));
        let (dir, name) = &targets[0];
        assert!(dir.is_absolute(), "{dir:?}");
        assert_eq!(dir, &std::env::current_dir().unwrap());
        assert_eq!(name, "config.toml");
    }

    #[test]
    fn symlink_watches_link_and_target_dirs() {
        let tmp = TempDir::new("symlink");
        let (links, dotfiles) = (tmp.0.join("links"), tmp.0.join("dotfiles"));
        std::fs::create_dir_all(&links).unwrap();
        std::fs::create_dir_all(&dotfiles).unwrap();
        std::fs::write(dotfiles.join("hwyl.toml"), "").unwrap();
        let link = links.join("config.toml");
        std::os::unix::fs::symlink(dotfiles.join("hwyl.toml"), &link).unwrap();

        let targets = watch_targets(&link);
        let dotfiles = std::fs::canonicalize(&dotfiles).unwrap();
        assert_eq!(
            targets,
            [
                (links, "config.toml".into()),
                (dotfiles.clone(), "hwyl.toml".into())
            ]
        );
        assert!(is_config_event(&dotfiles.join("hwyl.toml"), &targets));
        assert!(is_config_event(&link, &targets));
        assert!(!is_config_event(&dotfiles.join("other.toml"), &targets));
    }

    #[test]
    fn event_matches_config_name_only() {
        let targets = [(PathBuf::from("/a"), OsString::from("config.toml"))];
        assert!(is_config_event(
            Path::new("/private/a/config.toml"),
            &targets
        ));
        assert!(!is_config_event(Path::new("/a/config.toml~"), &targets));
        assert!(!is_config_event(Path::new("/"), &targets));
    }
}

#[cfg(test)]
mod save_tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn saving_applies_the_file_or_changes_nothing(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("hwyl-save-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let t = KeyCode::from_name("t").unwrap();
        cx.update(|cx| {
            cx.set_global(Config::default());
            let off = Change::Switch(Switch::CheckForUpdates, false);
            save(&path, off, cx).unwrap();
            assert!(!cx.global::<Config>().check_for_updates);

            // An edit made outside meanwhile is kept, and applied too.
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::write(&path, format!("gap = 4\n{text}")).unwrap();
            save(&path, Change::Bindings(&[(Action::Maximise, Some(t))]), cx).unwrap();
            let config = cx.global::<Config>().clone();
            assert_eq!(config, load(&path).unwrap());
            assert_eq!(config.gap, 4.0);
            assert_eq!(config.action_for(t), Some(Action::Maximise));
            assert!(!config.check_for_updates);

            std::fs::write(&path, "gap = ").unwrap();
            let on = Change::Switch(Switch::CheckForUpdates, true);
            assert!(save(&path, on, cx).is_err());
            assert!(save(&path, Change::Bindings(&[(Action::Centre, None)]), cx).is_err());
            assert_eq!(*cx.global::<Config>(), config);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "gap = ");
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

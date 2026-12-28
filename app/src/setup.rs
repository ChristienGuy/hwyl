//! Remembers, across a relaunch, that permissions are being set up.
//!
//! macOS may quit and reopen the app when Input Monitoring is switched on. By
//! then everything is granted, so without this the new launch would be
//! silent. Best effort: a failure is logged and never stops a launch.

use std::io;
use std::path::{Path, PathBuf};

/// The app's folder in Application Support: its bundle id.
const DIR: &str = "me.chrisguy.hwyl";
const MARKER: &str = "setup-in-progress";

fn path() -> Option<PathBuf> {
    if cfg!(test) {
        // The installed app's own.
        return None;
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(
        home.join("Library/Application Support")
            .join(DIR)
            .join(MARKER),
    )
}

/// Setup began and hasn't been seen to finish.
pub fn in_progress() -> bool {
    path().is_some_and(|p| p.exists())
}

pub fn begin() {
    log_failure("save", create);
}

/// Someone saw that shortcuts are on.
pub fn finish() {
    log_failure("clear", remove);
}

fn log_failure(what: &str, change: fn(&Path) -> io::Result<()>) {
    if let Some(path) = path()
        && let Err(err) = change(&path)
    {
        log::warn!("couldn't {what} {}: {err}", path.display());
    }
}

fn create(path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, "")
}

fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_comes_and_goes() {
        let dir = std::env::temp_dir().join(format!("setup-marker-{}", std::process::id()));
        let marker = dir.join("app").join(MARKER);
        // Nothing there yet.
        remove(&marker).unwrap();
        create(&marker).unwrap();
        create(&marker).unwrap();
        assert!(marker.exists());
        remove(&marker).unwrap();
        assert!(!marker.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unwritable_folder_is_an_error_not_a_panic() {
        assert!(create(Path::new("/dev/null/app/marker")).is_err());
    }
}

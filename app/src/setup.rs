//! Remembers, across a relaunch, that permissions are being set up, and for
//! good that onboarding is over.
//!
//! macOS may quit and reopen the app when Input Monitoring is switched on. By
//! then everything is granted, so without the first the new launch would be
//! silent. Without the second, someone who takes a permission away would be
//! taught again what they know. Best effort: a failure is logged and never
//! stops a launch.

use std::io;
use std::path::{Path, PathBuf};

/// The app's folder in Application Support: its bundle id.
const DIR: &str = "me.chrisguy.hwyl";

/// An empty file in there: something is so while it exists.
#[derive(Clone, Copy)]
struct Marker(&'static str);

const IN_PROGRESS: Marker = Marker("setup-in-progress");
const ONBOARDED: Marker = Marker("onboarded");

impl Marker {
    /// None while drawing pictures: they show onboarding finished, and nobody has.
    #[cfg(not(test))]
    fn path(self) -> Option<PathBuf> {
        if cfg!(feature = "snapshot") {
            return None;
        }
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let folder = home.join("Library/Application Support").join(DIR);
        Some(folder.join(self.0))
    }

    /// Never the installed app's own: a folder for each test.
    #[cfg(test)]
    fn path(self) -> Option<PathBuf> {
        Some(tests::FOLDER.with(|folder| folder.0.join(DIR).join(self.0)))
    }

    fn exists(self) -> bool {
        self.path().is_some_and(|path| path.exists())
    }

    fn save(self) {
        self.change("save", create);
    }

    fn clear(self) {
        self.change("clear", remove);
    }

    fn change(self, what: &str, change: fn(&Path) -> io::Result<()>) {
        if let Some(path) = self.path()
            && let Err(err) = change(&path)
        {
            log::warn!("couldn't {what} {}: {err}", path.display());
        }
    }
}

/// Setup began and hasn't been seen to finish.
pub fn in_progress() -> bool {
    IN_PROGRESS.exists()
}

pub fn begin() {
    IN_PROGRESS.save();
}

/// Someone saw that shortcuts are on.
pub fn finish() {
    IN_PROGRESS.clear();
}

/// Onboarding has been finished or skipped, or was never needed.
pub fn onboarded() -> bool {
    ONBOARDED.exists()
}

pub fn finish_onboarding() {
    if !onboarded() {
        ONBOARDED.save();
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Gone with its test, which has a thread of its own.
    pub struct Folder(pub PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    thread_local! {
        pub static FOLDER: Folder = {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let name = format!("hwyl-setup-{}-{n}", std::process::id());
            Folder(std::env::temp_dir().join(name))
        };
    }

    #[test]
    fn markers_come_and_go() {
        assert!(!in_progress() && !onboarded());
        // Nothing there yet.
        finish();
        begin();
        begin();
        assert!(in_progress() && !onboarded());
        finish_onboarding();
        finish_onboarding();
        finish();
        assert!(!in_progress() && onboarded());
    }

    #[test]
    fn an_unwritable_folder_is_an_error_not_a_panic() {
        assert!(create(Path::new("/dev/null/app/marker")).is_err());
    }
}

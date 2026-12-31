//! Setting up: asking for the permissions, and what a launch shows. Both the
//! settings window and onboarding do it.
//!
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

use gpui_kit::{App, Global};
use platform::permissions;

use crate::permission::Permission;
use crate::readiness::{self, Off, Readiness};
use crate::updates;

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

/// What a launch shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// Nothing but the menu bar item.
    Quiet,
    /// Which permission is missing, or that shortcuts are on again.
    Settings,
    Onboarding,
}

/// What one that starts now does.
pub fn at_launch(cx: &App) -> Launch {
    launch(readiness::now(cx), in_progress(), onboarded())
}

/// `in_progress`: a permission was missing until the last launch.
fn launch(ready: &Readiness, in_progress: bool, onboarded: bool) -> Launch {
    let needs_setup = !ready.missing.is_empty() || in_progress;
    if ready.off == Some(Off::Disabled) || !needs_setup {
        Launch::Quiet
    } else if onboarded {
        Launch::Settings
    } else {
        Launch::Onboarding
    }
}

/// What this process has asked macOS for.
#[derive(Default)]
struct Asked {
    accessibility: bool,
    input_monitoring: bool,
}
impl Global for Asked {}

pub fn asked_for_input_monitoring(cx: &App) -> bool {
    cx.try_global::<Asked>()
        .is_some_and(|asked| asked.input_monitoring)
}

/// Pretend that it was (pictures only).
#[cfg(feature = "snapshot")]
pub fn pretend_asked(cx: &mut App) {
    cx.default_global::<Asked>().input_monitoring = true;
}

/// Where a permission is asked for: one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// macOS's own.
    Prompt,
    /// In System Settings.
    Pane,
}

/// Have macOS ask, which also adds the app to the pane's list. Its prompt has
/// a button to the pane, so open that only when there is no prompt.
pub fn request(permission: Permission, cx: &mut App) {
    begin(cx);
    let way = way(permission, permissions::input_monitoring_undecided, cx);
    match (permission, way) {
        (Permission::InputMonitoring, Way::Prompt) => {
            permissions::request_input_monitoring();
        }
        (Permission::InputMonitoring, Way::Pane) => {
            cx.open_url(permissions::INPUT_MONITORING_PANE_URL);
        }
        (_, Way::Prompt) => permissions::request_accessibility(),
        (_, Way::Pane) => cx.open_url(permissions::ACCESSIBILITY_PANE_URL),
    }
}

/// For this press of the button. macOS shows each prompt once per launch, and
/// the one for Input Monitoring never again once it isn't `undecided`.
fn way(permission: Permission, undecided: impl FnOnce() -> bool, cx: &mut App) -> Way {
    let asked = cx.default_global::<Asked>();
    let prompt = match permission {
        Permission::Accessibility | Permission::AccessibilityForAll => {
            !std::mem::replace(&mut asked.accessibility, true)
        }
        Permission::InputMonitoring => {
            !std::mem::replace(&mut asked.input_monitoring, true) && undecided()
        }
    };
    if prompt { Way::Prompt } else { Way::Pane }
}

/// Quits as the menu does, so Caps Lock is given back on the way. The new
/// launch says in its window how it went.
pub fn quit_and_reopen(cx: &mut App) {
    begin(cx);
    updates::restart(cx);
}

/// Setup began and hasn't been seen to finish.
pub fn in_progress() -> bool {
    IN_PROGRESS.exists()
}

/// Have the next launch open a window, until shortcuts are seen to be on. Not
/// for `--no-hyper`, where they never are.
pub fn begin(cx: &App) {
    if readiness::now(cx).off != Some(Off::Disabled) {
        IN_PROGRESS.save();
    }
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
        IN_PROGRESS.save();
        IN_PROGRESS.save();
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

    #[test]
    fn launch_opens_onboarding_once_and_settings_from_then_on() {
        let shown = |off, granted: bool, in_progress, onboarded| {
            let missing = if granted {
                Vec::new()
            } else {
                vec![Permission::InputMonitoring]
            };
            let paused = false;
            let ready = Readiness {
                missing,
                paused,
                off,
            };
            launch(&ready, in_progress, onboarded)
        };
        for (onboarded, wanted) in [(false, Launch::Onboarding), (true, Launch::Settings)] {
            assert_eq!(shown(Some(Off::Missing), false, false, onboarded), wanted);
            assert_eq!(shown(Some(Off::Missing), false, true, onboarded), wanted);
            // Reopened by macOS after the last grant.
            assert_eq!(shown(None, true, true, onboarded), wanted);
            // As on every Mac that had Hwyl before there was onboarding.
            assert_eq!(shown(None, true, false, onboarded), Launch::Quiet);
            // The tap failed for another reason.
            let failed = shown(Some(Off::NotStarted), true, false, onboarded);
            assert_eq!(failed, Launch::Quiet);
            for granted in [false, true] {
                let disabled = shown(Some(Off::Disabled), granted, true, onboarded);
                assert_eq!(disabled, Launch::Quiet);
            }
        }
    }

    /// The prompt the first time, System Settings after that: never both.
    #[gpui_kit::test]
    fn each_permission_is_asked_for_in_one_place(cx: &mut gpui_kit::TestAppContext) {
        let press = |permission: Permission, cx: &mut gpui_kit::TestAppContext| {
            cx.update(|cx| way(permission, || true, cx))
        };
        assert_eq!(press(Permission::Accessibility, cx), Way::Prompt);
        assert_eq!(press(Permission::Accessibility, cx), Way::Pane);
        // The same prompt, so it has been shown.
        assert_eq!(press(Permission::AccessibilityForAll, cx), Way::Pane);
        assert_eq!(press(Permission::InputMonitoring, cx), Way::Prompt);
        assert_eq!(press(Permission::InputMonitoring, cx), Way::Pane);
    }

    #[gpui_kit::test]
    fn refused_input_monitoring_goes_straight_to_its_pane(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            assert!(!asked_for_input_monitoring(cx));
            assert_eq!(way(Permission::InputMonitoring, || false, cx), Way::Pane);
            assert!(asked_for_input_monitoring(cx));
        });
    }
}

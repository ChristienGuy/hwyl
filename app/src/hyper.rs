//! Wires platform's Hyper tap into the app (HELM-6).
//!
//! `main` handles `--restore-caps` via [`restore_caps_and_exit`] before
//! anything else, then calls [`init`] with a callback that forwards chords to
//! the action loop (it runs on the tap thread). The tap's chord keys follow
//! the `Config` global's bindings, updated in place on every reload.

mod run;

use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{App, Global};
use platform::hidutil;
use platform::hyper::{Chord, ChordKeys, HyperTap};
use platform::permissions::{self, Accessibility};

use crate::config::Config;
use crate::settings;
use crate::state::AppState;
use run::{Hyper, Keyboard, POLL, RunningTap, StartError};

/// CLI flag that undoes the Caps Lock remap left behind by a `kill -9`.
pub const RESTORE_CAPS_FLAG: &str = "--restore-caps";

/// The real tap and `hidutil`.
struct SystemKeyboard {
    keys: ChordKeys,
    on_chord: Arc<dyn Fn(Chord) + Send + Sync>,
}

impl Keyboard for SystemKeyboard {
    fn start_tap(&self) -> Result<Box<dyn RunningTap>, platform::hyper::Error> {
        let on_chord = self.on_chord.clone();
        let tap = HyperTap::start(self.keys.clone(), move |chord| on_chord(chord))?;
        Ok(Box::new(tap))
    }

    fn remap(&self) -> Result<(), hidutil::Error> {
        hidutil::apply()
    }

    fn restore(&self) -> Result<(), hidutil::Error> {
        hidutil::reset()
    }
}

impl RunningTap for HyperTap {
    fn enabled(&self) -> bool {
        HyperTap::enabled(self)
    }

    fn check(&self) {
        HyperTap::check(self);
    }
}

/// `None` with `--no-hyper`.
struct HyperGlobal(Option<Hyper>);
impl Global for HyperGlobal {}

/// Start the Hyper tap and keep it in step with Pause, permission grants and quit.
pub fn init(cx: &mut App, on_chord: impl Fn(Chord) + Send + Sync + 'static) {
    // Dev flag: run without touching the keyboard (no hidutil remap, no event tap).
    if std::env::args().any(|a| a == "--no-hyper") {
        log::info!("--no-hyper: Hyper disabled");
        cx.set_global(HyperGlobal(None));
        return;
    }
    let keys = ChordKeys::new(cx.global::<Config>().bound_keys());
    install_restore_hooks();
    let keyboard = SystemKeyboard {
        keys: keys.clone(),
        on_chord: Arc::new(on_chord),
    };
    run(Box::new(keyboard), keys, permitted(), cx);
}

/// Everything about Hyper that isn't the real keyboard.
fn run(
    keyboard: Box<dyn Keyboard>,
    keys: ChordKeys,
    permitted_now: Result<(), StartError>,
    cx: &mut App,
) {
    let mut hyper = Hyper::new(keyboard, keys.clone());
    // A rebind or "none" takes effect without restarting the tap.
    cx.observe_global::<Config>(move |cx| keys.set(cx.global::<Config>().bound_keys()))
        .detach();
    if let Err(err) = hyper.resume(permitted_now, Instant::now()) {
        log::warn!("hyper not started: {err}");
    }
    cx.set_global(HyperGlobal(Some(hyper)));
    give_back_on_quit(cx);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            cx.update(keep_in_step);
        }
    })
    .detach();
    cx.observe_global::<AppState>(|cx| {
        let paused = cx.global::<AppState>().paused;
        let Some(hyper) = cx.global_mut::<HyperGlobal>().0.as_mut() else {
            return;
        };
        if paused {
            hyper.pause(Instant::now());
        } else if let Err(err) = hyper.resume(permitted(), Instant::now()) {
            log::warn!("hyper resume failed: {err}");
            if err.is_permission() {
                settings::open(cx);
            }
        }
    })
    .detach();
}

/// GPUI never drops globals on quit, so `Drop for Hyper` won't run: give Caps
/// Lock back explicitly. macOS says it's quitting for all of these: menu Quit,
/// ⌘Q, logout, `osascript ... quit`, and Sparkle's quit to install an update.
fn give_back_on_quit(cx: &App) {
    cx.on_app_quit(|cx| {
        if let Some(hyper) = cx.global_mut::<HyperGlobal>().0.as_mut() {
            hyper.pause(Instant::now());
        }
        async {}
    })
    .detach();
}

/// One check: permissions come and go in System Settings without a relaunch.
fn keep_in_step(cx: &mut App) {
    let paused = cx.global::<AppState>().paused;
    // Read first: `global_mut` tells observers something changed.
    let Some(hyper) = cx.global::<HyperGlobal>().0.as_ref() else {
        return;
    };
    let now = Instant::now();
    let step = hyper.next(paused, permitted().is_ok(), now);
    if hyper.changes(step)
        && let Some(hyper) = cx.global_mut::<HyperGlobal>().0.as_mut()
    {
        hyper.act(step, now);
    }
}

/// Whether shortcuts work, for the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    On,
    /// Not wanted, not permitted, or only just starting.
    Off,
    /// Permitted, but it keeps failing to start.
    Stuck,
}

pub fn health(cx: &App) -> Health {
    let stuck = || {
        cx.try_global::<HyperGlobal>()
            .and_then(|h| h.0.as_ref())
            .is_some_and(|hyper| hyper.is_stuck(Instant::now()))
    };
    match off(cx) {
        None => Health::On,
        Some(Off::NotStarted) if stuck() => Health::Stuck,
        Some(_) => Health::Off,
    }
}

/// Call `f` when Hyper starts, stops or fails to start.
pub fn observe(cx: &mut App, f: impl FnMut(&mut App) + 'static) {
    cx.observe_global::<HyperGlobal>(f).detach();
}

/// Why Hyper isn't running, so Caps Lock is a plain Caps Lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Off {
    /// `--no-hyper`.
    Disabled,
    /// Paused from the menu bar.
    Paused,
    /// Waiting on permissions, or the tap failed to start.
    NotStarted,
}

/// `None` while the tap runs.
pub fn off(cx: &App) -> Option<Off> {
    let Some(tap) = cx.try_global::<HyperGlobal>().and_then(|h| h.0.as_ref()) else {
        return Some(Off::Disabled);
    };
    // Before the tap: observers of a Pause may run before the tap stops.
    if cx.try_global::<AppState>().is_some_and(|s| s.paused) {
        Some(Off::Paused)
    } else if !tap.is_live() {
        Some(Off::NotStarted)
    } else {
        None
    }
}

/// Whether a launch should open settings: a permission is missing, or was
/// until the last launch (`in_progress`).
pub fn needs_setup(in_progress: bool, cx: &App) -> bool {
    setup_needed(off(cx), permitted().is_ok(), in_progress)
}

fn setup_needed(off: Option<Off>, granted: bool, in_progress: bool) -> bool {
    off != Some(Off::Disabled) && (!granted || in_progress)
}

/// While alive, Hyper + any key is recorded (reported as [`Chord::Record`])
/// instead of run. Dropping it, as a closing settings window does, ends that.
pub struct Recording(Option<ChordKeys>);

impl Recording {
    pub fn start(cx: &App) -> Self {
        let keys = cx
            .try_global::<HyperGlobal>()
            .and_then(|h| h.0.as_ref())
            .map(|h| h.keys.clone());
        if let Some(keys) = &keys {
            keys.set_recording(true);
        }
        Self(keys)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Some(keys) = &self.0 {
            keys.set_recording(false);
        }
    }
}

/// Asks whether a shortcut is being recorded, at any time after [`init`].
pub fn recording(cx: &App) -> impl Fn() -> bool + use<> {
    let keys = cx
        .try_global::<HyperGlobal>()
        .and_then(|h| h.0.as_ref())
        .map(|h| h.keys.clone());
    move || keys.as_ref().is_some_and(|keys| keys.get().recording)
}

/// Both permissions, checked without prompting (safe to poll): settings says
/// why first, then asks on a click.
fn permitted() -> Result<(), StartError> {
    permitted_by(
        permissions::accessibility(),
        permissions::input_monitoring_granted(),
    )
}

fn permitted_by(accessibility: Accessibility, input_monitoring: bool) -> Result<(), StartError> {
    match accessibility {
        Accessibility::Off => Err(StartError::Accessibility),
        Accessibility::Partial => Err(StartError::AccessibilityPartial),
        Accessibility::AllApps if !input_monitoring => Err(StartError::InputMonitoring),
        Accessibility::AllApps => Ok(()),
    }
}

/// `hwyl --restore-caps`: remove Hwyl's Caps Lock remap and exit.
pub fn restore_caps_and_exit() -> ! {
    match hidutil::reset() {
        Ok(()) => {
            println!("hwyl: Caps Lock restored");
            std::process::exit(0)
        }
        Err(e) => {
            eprintln!("hwyl: restoring Caps Lock failed: {e}");
            std::process::exit(1)
        }
    }
}

/// On SIGINT/SIGTERM (and SIGHUP) or a panic, restore Caps Lock before exiting.
/// SIGKILL can't be caught: that's what `--restore-caps` is for.
fn install_restore_hooks() {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::sync::Once;

    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // A panic through AppKit frames aborts or exits without dropping GPUI
        // globals. Also fires for an `on_chord` panic the tap thread catches:
        // Caps then stops being Hyper until Pause/Resume, which beats a dead key.
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = hidutil::reset();
            prev(info);
        }));
        let mut signals = match signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP]) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("hwyl: couldn't install signal handlers: {e}");
                return;
            }
        };
        let spawned = std::thread::Builder::new()
            .name("hwyl-signals".into())
            .spawn(move || {
                if let Some(sig) = signals.forever().next() {
                    let _ = hidutil::reset();
                    std::process::exit(128 + sig);
                }
            });
        if let Err(e) = spawned {
            eprintln!("hwyl: couldn't start signal thread: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_access_permits() {
        use Accessibility::*;
        assert!(permitted_by(AllApps, true).is_ok());
        for (accessibility, input_monitoring) in [
            (Off, false),
            (Off, true),
            (Partial, false),
            (Partial, true),
            (AllApps, false),
        ] {
            let err = permitted_by(accessibility, input_monitoring).unwrap_err();
            assert!(err.is_permission(), "{err}");
        }
        let err = permitted_by(Partial, true).unwrap_err();
        assert!(matches!(err, StartError::AccessibilityPartial));
    }

    #[test]
    fn launch_opens_settings_until_setup_is_finished() {
        let waiting = Some(Off::NotStarted);
        assert!(setup_needed(waiting, false, false));
        assert!(setup_needed(waiting, false, true));
        // Reopened by macOS after the last grant.
        assert!(setup_needed(None, true, true));
        assert!(!setup_needed(None, true, false));
        // The tap failed for another reason.
        assert!(!setup_needed(waiting, true, false));
        for granted in [false, true] {
            assert!(!setup_needed(Some(Off::Disabled), granted, true));
        }
    }
}

/// Needs GPUI's test app: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
pub mod app_tests {
    use gpui_kit::TestAppContext;

    use super::run::tests::Fake;
    use super::*;

    pub fn running(cx: &mut TestAppContext) -> Fake {
        let fake = Fake::default();
        let hyper = fake.running(Instant::now());
        cx.update(|cx| cx.set_global(HyperGlobal(Some(hyper))));
        fake
    }

    /// What GPUI does when macOS says the app is quitting, whoever asked.
    #[gpui_kit::test]
    fn quitting_gives_caps_lock_back(cx: &mut TestAppContext) {
        let fake = Fake::default();
        cx.update(|cx| {
            cx.set_global(Config::default());
            cx.set_global(AppState::default());
            run(Box::new(fake.clone()), ChordKeys::new([]), Ok(()), cx);
        });
        assert_eq!(fake.did(), ["start", "remap"]);
        cx.update(|cx| cx.shutdown());
        assert_eq!(fake.did(), ["stop", "restore"]);
    }

    #[gpui_kit::test]
    fn an_update_waits_only_for_a_recording(cx: &mut TestAppContext) {
        let _fake = running(cx);
        let recording = cx.update(|cx| recording(cx));
        assert!(!recording());
        let row = cx.update(|cx| Recording::start(cx));
        assert!(recording());
        drop(row);
        assert!(!recording());
    }
}

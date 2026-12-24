//! Wires platform's Hyper tap into the app (HELM-6).
//!
//! `main` handles `--restore-caps` via [`restore_caps_and_exit`] before
//! anything else, then calls [`init`] with a callback that forwards chords to
//! the action loop (it runs on the tap thread). The tap's chord keys follow
//! the `Config` global's bindings, updated in place on every reload.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, Global};
use platform::hidutil;
use platform::hyper::{Chord, ChordKeys, HyperTap};
use platform::permissions;

use crate::config::Config;
use crate::settings;
use crate::state::AppState;

/// CLI flag that undoes the Caps Lock remap left behind by a `kill -9`.
pub const RESTORE_CAPS_FLAG: &str = "--restore-caps";

type OnChord = Arc<dyn Fn(Chord) + Send + Sync>;

/// Running Hyper key. Dropping it stops the tap and restores Caps Lock.
pub struct Hyper {
    tap: Option<HyperTap>,
    /// Shared with the running tap.
    keys: ChordKeys,
    on_chord: OnChord,
    retry: Retry,
}

#[derive(Debug)]
pub enum StartError {
    /// Accessibility not granted; open [`permissions::ACCESSIBILITY_PANE_URL`].
    Accessibility,
    /// Input Monitoring not granted; open [`permissions::INPUT_MONITORING_PANE_URL`].
    InputMonitoring,
    Hidutil(hidutil::Error),
    Tap(platform::hyper::Error),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Accessibility => f.write_str("Accessibility permission not granted"),
            StartError::InputMonitoring => f.write_str("Input Monitoring permission not granted"),
            StartError::Hidutil(e) => write!(f, "{e}"),
            StartError::Tap(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StartError {}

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
    let mut tap = Hyper::new(keys.clone(), on_chord);
    // A rebind or "none" takes effect without restarting the tap.
    cx.observe_global::<Config>(move |cx| keys.set(cx.global::<Config>().bound_keys()))
        .detach();
    if let Err(err) = tap.resume() {
        log::warn!("hyper not started: {err}");
    }
    cx.set_global(HyperGlobal(Some(tap)));
    // GPUI never drops globals on quit, so `Drop for Hyper` won't run: give
    // Caps Lock back explicitly (menu Quit, ⌘Q, logout, `osascript ... quit`).
    cx.on_app_quit(|cx| {
        if let Some(tap) = cx.global_mut::<HyperGlobal>().0.as_mut() {
            tap.pause();
        }
        async {}
    })
    .detach();
    cx.spawn(async move |cx| {
        let mut last_err = None;
        loop {
            cx.background_executor().timer(POLL).await;
            cx.update(|cx| keep_in_step(&mut last_err, cx));
        }
    })
    .detach();
    cx.observe_global::<AppState>(|cx| {
        let paused = cx.global::<AppState>().paused;
        let Some(tap) = cx.global_mut::<HyperGlobal>().0.as_mut() else {
            return;
        };
        if paused {
            tap.pause();
        } else if let Err(err) = tap.resume() {
            log::warn!("hyper resume failed: {err}");
            if matches!(err, StartError::Accessibility | StartError::InputMonitoring) {
                settings::open(cx);
            }
        }
    })
    .detach();
}

/// How often permissions and the tap are checked, for as long as the app runs.
const POLL: Duration = Duration::from_secs(2);

/// One check: permissions come and go in System Settings without a relaunch.
fn keep_in_step(last_err: &mut Option<String>, cx: &mut App) {
    let paused = cx.global::<AppState>().paused;
    // Read first: `global_mut` tells observers something changed.
    let Some(hyper) = cx.global::<HyperGlobal>().0.as_ref() else {
        return;
    };
    let due = hyper.retry.due(Instant::now());
    let step = step(paused, hyper.tap(), permissions_ready(), due);
    if step == Step::Wait || (step == Step::Nothing && hyper.retry == Retry::default()) {
        return;
    }
    let Some(hyper) = cx.global_mut::<HyperGlobal>().0.as_mut() else {
        return;
    };
    match step {
        Step::Start => match hyper.resume() {
            Ok(()) => log::info!("hyper started"),
            // TapCreate can fail until a grant propagates.
            Err(err) => {
                let msg = err.to_string();
                if last_err.as_ref() != Some(&msg) {
                    log::warn!("hyper not started: {msg}");
                    *last_err = Some(msg);
                }
            }
        },
        Step::Stop => {
            log::warn!("a permission was taken away, or the tap died: hyper stopped");
            hyper.pause();
        }
        Step::Wait => {}
        Step::Nothing => {
            hyper.retry = Retry::default();
            *last_err = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tap {
    None,
    /// Installed, but macOS switched it off: Caps Lock does nothing.
    Dead,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Start,
    /// Stop the tap and give Caps Lock back.
    Stop,
    /// Until the next try is due.
    Wait,
    /// All as it should be.
    Nothing,
}

fn step(paused: bool, tap: Tap, granted: bool, due: bool) -> Step {
    match (granted && !paused, tap) {
        (true, Tap::Live) | (false, Tap::None) => Step::Nothing,
        (true, _) if due => Step::Start,
        (true, Tap::None) => Step::Wait,
        (true, Tap::Dead) | (false, _) => Step::Stop,
    }
}

/// Attempts to start since Hyper last ran or had to be off. A start counts
/// until the next check finds the tap live.
#[derive(Debug, Default, PartialEq, Eq)]
struct Retry {
    attempts: u32,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Retry {
    const LONGEST: Duration = Duration::from_secs(60);
    /// Failing for this long is worth saying.
    const GRACE: Duration = Duration::from_secs(5);

    fn attempted(&mut self, now: Instant) {
        self.attempts += 1;
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    /// Twice as long after each attempt.
    fn due(&self, now: Instant) -> bool {
        let Some(last) = self.last else { return true };
        let wait = POLL * 2u32.pow((self.attempts - 1).min(5));
        now >= last + wait.min(Self::LONGEST)
    }

    fn stuck(&self, now: Instant) -> bool {
        self.first.is_some_and(|first| now >= first + Self::GRACE)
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
            .is_some_and(|hyper| hyper.retry.stuck(Instant::now()))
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
    } else if tap.tap() != Tap::Live {
        Some(Off::NotStarted)
    } else {
        None
    }
}

/// Whether a launch should open settings: a permission is missing, or was
/// until the last launch (`in_progress`).
pub fn needs_setup(in_progress: bool, cx: &App) -> bool {
    setup_needed(off(cx), permissions_ready(), in_progress)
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

/// Both permissions granted, checked without prompting (safe to poll).
fn permissions_ready() -> bool {
    permissions::accessibility_trusted(false) && permissions::input_monitoring_granted()
}

impl Hyper {
    /// Not yet running; call `resume` to start the tap.
    /// Chords are Hyper + a member of `keys`.
    pub fn new(keys: ChordKeys, on_chord: impl Fn(Chord) + Send + Sync + 'static) -> Self {
        install_restore_hooks();
        Hyper {
            tap: None,
            keys,
            on_chord: Arc::new(on_chord),
            retry: Retry::default(),
        }
    }

    fn tap(&self) -> Tap {
        match &self.tap {
            None => Tap::None,
            Some(tap) if tap.enabled() => Tap::Live,
            Some(_) => Tap::Dead,
        }
    }

    /// Stop the tap and give Caps Lock back.
    pub fn pause(&mut self) {
        if let Some(tap) = self.tap.take() {
            tap.stop();
        }
        if let Err(e) = hidutil::reset() {
            eprintln!("helm: restoring Caps Lock failed: {e}");
        }
    }

    /// Re-check permissions, start the tap and remap Caps Lock. No-op if running.
    pub fn resume(&mut self) -> Result<(), StartError> {
        if self.tap() == Tap::Live {
            return Ok(());
        }
        // Never prompts: settings says why first, then asks on a click.
        if !permissions::accessibility_trusted(false) {
            return Err(StartError::Accessibility);
        }
        if !permissions::input_monitoring_granted() {
            return Err(StartError::InputMonitoring);
        }
        self.retry.attempted(Instant::now());
        // A dead one.
        if let Some(tap) = self.tap.take() {
            tap.stop();
        }
        let on_chord = self.on_chord.clone();
        // The tap first: failing, it leaves Caps Lock as it was.
        let started = HyperTap::start(self.keys.clone(), move |k| on_chord(k))
            .map_err(StartError::Tap)
            .and_then(|tap| {
                hidutil::apply().map_err(StartError::Hidutil)?;
                Ok(tap)
            });
        match started {
            Ok(tap) => {
                self.tap = Some(tap);
                Ok(())
            }
            Err(e) => {
                // Don't leave Caps Lock as a dead F18 without a tap: from a
                // partly applied remap, or an earlier run.
                let _ = hidutil::reset();
                Err(e)
            }
        }
    }
}

impl Drop for Hyper {
    fn drop(&mut self) {
        self.pause();
    }
}

/// `helm --restore-caps`: remove Helm's Caps Lock remap and exit.
pub fn restore_caps_and_exit() -> ! {
    match hidutil::reset() {
        Ok(()) => {
            println!("helm: Caps Lock restored");
            std::process::exit(0)
        }
        Err(e) => {
            eprintln!("helm: restoring Caps Lock failed: {e}");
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
                eprintln!("helm: couldn't install signal handlers: {e}");
                return;
            }
        };
        let spawned = std::thread::Builder::new()
            .name("helm-signals".into())
            .spawn(move || {
                if let Some(sig) = signals.forever().next() {
                    let _ = hidutil::reset();
                    std::process::exit(128 + sig);
                }
            });
        if let Err(e) = spawned {
            eprintln!("helm: couldn't start signal thread: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyper_runs_only_unpaused_and_permitted() {
        use Tap::*;
        for (paused, granted) in [(true, true), (false, false), (true, false)] {
            for due in [true, false] {
                assert_eq!(step(paused, None, granted, due), Step::Nothing);
                // Even a dead tap: Caps Lock is still remapped.
                assert_eq!(step(paused, Dead, granted, due), Step::Stop);
                assert_eq!(step(paused, Live, granted, due), Step::Stop);
            }
        }
        assert_eq!(step(false, None, true, true), Step::Start);
        assert_eq!(step(false, Dead, true, true), Step::Start);
        assert_eq!(step(false, Live, true, true), Step::Nothing);
        assert_eq!(step(false, Live, true, false), Step::Nothing);
    }

    #[test]
    fn between_tries_caps_lock_is_a_plain_caps_lock() {
        assert_eq!(step(false, Tap::None, true, false), Step::Wait);
        assert_eq!(step(false, Tap::Dead, true, false), Step::Stop);
    }

    #[test]
    fn pause_revoke_resume_grant_again() {
        // Paused, then a permission goes, then resumed, then granted again.
        assert_eq!(step(true, Tap::None, true, true), Step::Nothing);
        assert_eq!(step(true, Tap::None, false, true), Step::Nothing);
        assert_eq!(step(false, Tap::None, false, true), Step::Nothing);
        assert_eq!(step(false, Tap::None, true, true), Step::Start);
    }

    #[test]
    fn retries_back_off_to_a_minute() {
        let t0 = Instant::now();
        let after = |s| t0 + Duration::from_secs(s);
        let mut retry = Retry::default();
        assert!(retry.due(t0));
        retry.attempted(t0);
        assert!(!retry.due(after(1)));
        assert!(retry.due(after(2)));
        retry.attempted(after(2));
        assert!(!retry.due(after(5)));
        assert!(retry.due(after(6)));
        for _ in 0..50 {
            retry.attempted(after(6));
        }
        assert!(!retry.due(after(65)));
        assert!(retry.due(after(66)));
    }

    #[test]
    fn stuck_only_after_a_grace_period() {
        let t0 = Instant::now();
        let after = |s| t0 + Duration::from_secs(s);
        let mut retry = Retry::default();
        assert!(!retry.stuck(after(100)));
        retry.attempted(t0);
        assert!(!retry.stuck(after(4)));
        // From the first attempt, not the last.
        retry.attempted(after(4));
        assert!(retry.stuck(after(5)));
        assert!(!Retry::default().stuck(after(5)));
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

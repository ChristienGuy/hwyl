//! Wires platform's Hyper tap into the app (HELM-6).
//!
//! `main` handles `--restore-caps` via [`restore_caps_and_exit`] before
//! anything else, then calls [`init`] with a callback that forwards chords to
//! the action loop (it runs on the tap thread). The tap's chord keys follow
//! the `Config` global's bindings, updated in place on every reload.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, Global};
use platform::hidutil;
use platform::hyper::{Chord, ChordKeys, HyperTap};
use platform::permissions;

use crate::config::Config;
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

/// Live Hyper tap; `None` if permissions are missing (settings window will surface it, HELM-10).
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
    // Start as soon as permissions are granted in System Settings, without a relaunch.
    cx.spawn(async move |cx| {
        let mut last_err = None;
        loop {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let started = cx.update(|cx| {
                if cx.global::<AppState>().paused {
                    return false;
                }
                let Some(tap) = cx.global_mut::<HyperGlobal>().0.as_mut() else {
                    return true; // --no-hyper: nothing to start
                };
                if !tap.is_paused() || !permissions_ready() {
                    return false;
                }
                match tap.resume() {
                    Ok(()) => {
                        log::info!("permissions granted: hyper started");
                        true
                    }
                    // Keep polling: TapCreate can fail until the grant propagates.
                    Err(err) => {
                        let msg = err.to_string();
                        if last_err.as_ref() != Some(&msg) {
                            log::warn!("hyper start after grant failed: {msg}");
                            last_err = Some(msg);
                        }
                        false
                    }
                }
            });
            if started {
                break;
            }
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
        }
    })
    .detach();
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
    } else if tap.is_paused() {
        Some(Off::NotStarted)
    } else {
        None
    }
}

/// Hyper would run but for a missing permission.
pub fn needs_permissions(cx: &App) -> bool {
    waits_on_permissions(off(cx), permissions_ready())
}

fn waits_on_permissions(off: Option<Off>, granted: bool) -> bool {
    off == Some(Off::NotStarted) && !granted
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
        }
    }

    pub fn is_paused(&self) -> bool {
        self.tap.is_none()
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

    /// Re-check permissions, remap Caps Lock and start the tap. No-op if running.
    pub fn resume(&mut self) -> Result<(), StartError> {
        if self.tap.is_some() {
            return Ok(());
        }
        // Never prompts: settings says why first, then asks on a click.
        if !permissions::accessibility_trusted(false) {
            return Err(StartError::Accessibility);
        }
        if !permissions::input_monitoring_granted() {
            return Err(StartError::InputMonitoring);
        }
        hidutil::apply().map_err(StartError::Hidutil)?;
        let on_chord = self.on_chord.clone();
        match HyperTap::start(self.keys.clone(), move |k| on_chord(k)) {
            Ok(tap) => {
                self.tap = Some(tap);
                Ok(())
            }
            Err(e) => {
                // Don't leave Caps Lock as a dead F18 without a tap.
                let _ = hidutil::reset();
                Err(StartError::Tap(e))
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
    fn asks_for_permissions_only_when_hyper_waits_on_them() {
        assert!(waits_on_permissions(Some(Off::NotStarted), false));
        // The tap failed for another reason.
        assert!(!waits_on_permissions(Some(Off::NotStarted), true));
        assert!(!waits_on_permissions(None, true));
        for granted in [false, true] {
            assert!(!waits_on_permissions(Some(Off::Disabled), granted));
            assert!(!waits_on_permissions(Some(Off::Paused), granted));
        }
    }
}

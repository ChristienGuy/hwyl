//! Wires platform's Hyper tap into the app.
//!
//! `main` handles `--restore-caps` via [`restore_caps_and_exit`] before
//! anything else. `readiness` then gets Hyper from [`system`], with a callback
//! that forwards chords to the action loop (it runs on the tap thread), and
//! starts, pauses and checks it from there on. The tap's chord keys follow the
//! `Config` global's bindings, updated in place on every reload.

mod run;

use std::sync::Arc;

use gpui_kit::{App, Global};
use platform::hidutil;
use platform::hyper::{Chord, ChordKeys, HyperTap};

use crate::config::Config;
pub use run::{Hyper, POLL};
use run::{Keyboard, RunningTap};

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

/// What the tap takes. There from the start, and with `--no-hyper` too.
#[derive(Default)]
struct Keys(ChordKeys);
impl Global for Keys {}

fn keys(cx: &mut App) -> ChordKeys {
    cx.default_global::<Keys>().0.clone()
}

/// This Mac's, not yet started. `None` with `--no-hyper`. A signal or a panic
/// gives Caps Lock back; quitting is up to whoever holds it.
pub fn system(cx: &mut App, on_chord: impl Fn(Chord) + Send + Sync + 'static) -> Option<Hyper> {
    // Dev flag: run without touching the keyboard (no hidutil remap, no event tap).
    if std::env::args().any(|a| a == "--no-hyper") {
        log::info!("--no-hyper: Hyper disabled");
        return None;
    }
    install_restore_hooks();
    let keyboard = SystemKeyboard {
        keys: keys(cx),
        on_chord: Arc::new(on_chord),
    };
    Some(on(Box::new(keyboard), cx))
}

/// Hyper on this keyboard, with the config's keys.
fn on(keyboard: Box<dyn Keyboard>, cx: &mut App) -> Hyper {
    let keys = keys(cx);
    keys.set(cx.global::<Config>().bound_keys());
    // A rebind or "none" takes effect without restarting the tap.
    cx.observe_global::<Config>(move |cx| keys.set(cx.global::<Config>().bound_keys()))
        .detach();
    Hyper::new(keyboard)
}

/// While alive, Hyper + any key is recorded (reported as [`Chord::Record`])
/// instead of run. Dropping it, as a closing settings window does, ends that.
/// One at a time: dropping either of two ends it for both.
pub struct Recording(ChordKeys);

impl Recording {
    pub fn start(cx: &mut App) -> Self {
        let keys = keys(cx);
        keys.set_recording(true);
        Self(keys)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.0.set_recording(false);
    }
}

/// Asks whether a shortcut is being recorded.
pub fn recording(cx: &mut App) -> impl Fn() -> bool + use<> {
    let keys = keys(cx);
    move || keys.get().recording
}

/// `hwyl --restore-caps`: remove Hwyl's Caps Lock remap and exit.
#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command's answer"
)]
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
                log::error!("couldn't install signal handlers: {e}");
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
            log::error!("couldn't start signal thread: {e}");
        }
    });
}

#[cfg(test)]
pub mod tests {
    use gpui_kit::TestAppContext;

    pub use super::run::tests::Fake;
    use super::*;
    use crate::actions;

    /// Not yet started. Chords go where they do in the app.
    pub fn set_up(keyboard: Fake, cx: &mut App) -> Hyper {
        keyboard.wire(keys(cx), actions::chord_handler(cx));
        on(Box::new(keyboard), cx)
    }

    #[gpui_kit::test]
    fn an_update_waits_only_for_a_recording(cx: &mut TestAppContext) {
        let recording = cx.update(recording);
        assert!(!recording());
        let row = cx.update(Recording::start);
        assert!(recording());
        drop(row);
        assert!(!recording());
    }
}

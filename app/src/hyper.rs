//! Wires platform's Hyper tap into the app (HELM-6).
//!
//! `main` handles `--restore-caps` via [`restore_caps_and_exit`] before
//! anything else. `readiness` then calls [`init`] with a callback that forwards
//! chords to the action loop (it runs on the tap thread), and starts, pauses
//! and checks Hyper from there on. The tap's chord keys follow the `Config`
//! global's bindings, updated in place on every reload.

mod run;

use std::sync::Arc;
use std::time::Instant;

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

/// `None` with `--no-hyper`.
struct HyperGlobal(Option<Hyper>);
impl Global for HyperGlobal {}

/// Set Hyper up, not yet started. Gives Caps Lock back however the app ends.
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
    set_up(Box::new(keyboard), keys, cx);
}

/// Everything about Hyper that isn't the real keyboard.
fn set_up(keyboard: Box<dyn Keyboard>, keys: ChordKeys, cx: &mut App) {
    let hyper = Hyper::new(keyboard, keys.clone());
    // A rebind or "none" takes effect without restarting the tap.
    cx.observe_global::<Config>(move |cx| keys.set(cx.global::<Config>().bound_keys()))
        .detach();
    cx.set_global(HyperGlobal(Some(hyper)));
    give_back_on_quit(cx);
}

/// `None` with `--no-hyper`, or before [`init`].
pub fn get(cx: &App) -> Option<&Hyper> {
    cx.try_global::<HyperGlobal>()?.0.as_ref()
}

/// For `readiness`, which tells everyone else what came of it.
pub fn get_mut(cx: &mut App) -> Option<&mut Hyper> {
    if !cx.has_global::<HyperGlobal>() {
        return None;
    }
    cx.global_mut::<HyperGlobal>().0.as_mut()
}

/// GPUI never drops globals on quit, so `Drop for Hyper` won't run: give Caps
/// Lock back explicitly. macOS says it's quitting for all of these: menu Quit,
/// ⌘Q, logout, `osascript ... quit`, and Sparkle's quit to install an update.
fn give_back_on_quit(cx: &App) {
    cx.on_app_quit(|cx| {
        if let Some(hyper) = get_mut(cx) {
            hyper.pause(Instant::now());
        }
        async {}
    })
    .detach();
}

/// While alive, Hyper + any key is recorded (reported as [`Chord::Record`])
/// instead of run. Dropping it, as a closing settings window does, ends that.
/// One at a time: dropping either of two ends it for both.
pub struct Recording(Option<ChordKeys>);

impl Recording {
    pub fn start(cx: &App) -> Self {
        let keys = get(cx).map(|hyper| hyper.keys.clone());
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
    let keys = get(cx).map(|hyper| hyper.keys.clone());
    move || keys.as_ref().is_some_and(|keys| keys.get().recording)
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

/// Needs GPUI's test app: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
pub mod app_tests {
    use gpui_kit::TestAppContext;

    pub use super::run::tests::Fake;
    use super::*;
    use crate::actions;
    use crate::readiness::Reading;

    /// Not yet started. Chords go where they do in the app.
    pub fn set_up(keyboard: Fake, cx: &mut App) {
        let keys = ChordKeys::new(cx.global::<Config>().bound_keys());
        keyboard.wire(keys.clone(), actions::chord_handler(cx));
        super::set_up(Box::new(keyboard), keys, cx);
    }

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
            set_up(fake.clone(), cx);
            let hyper = get_mut(cx).unwrap();
            hyper.resume(Reading::fake(&[]), Instant::now()).unwrap();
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

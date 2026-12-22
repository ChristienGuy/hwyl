//! Wires platform's Hyper tap into the app (HELM-6).
//!
//! `main` should: handle `--restore-caps` via [`restore_caps_and_exit`] before
//! anything else, then call [`start`] with a callback that forwards chords to
//! the action loop (send on a channel; it runs on the tap thread).

// Not wired into `main` yet (HELM-4 owns the app bootstrap).
#![allow(dead_code)]

use std::fmt;
use std::sync::Arc;

use platform::hidutil;
use platform::hyper::{HyperKey, HyperTap};
use platform::permissions;

/// CLI flag that undoes the Caps Lock remap left behind by a `kill -9`.
pub const RESTORE_CAPS_FLAG: &str = "--restore-caps";

type OnChord = Arc<dyn Fn(HyperKey) + Send + Sync>;

/// Running Hyper key. Dropping it stops the tap and restores Caps Lock.
pub struct Hyper {
    tap: Option<HyperTap>,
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

/// Check permissions (prompting the first time), remap Caps Lock, start the tap.
pub fn start(on_chord: impl Fn(HyperKey) + Send + Sync + 'static) -> Result<Hyper, StartError> {
    let mut hyper = Hyper::new(on_chord);
    hyper.resume()?;
    Ok(hyper)
}

/// Both permissions granted, checked without prompting (safe to poll).
pub fn permissions_ready() -> bool {
    permissions::accessibility_trusted(false) && permissions::input_monitoring_granted()
}

impl Hyper {
    /// Not yet running; call `resume` to request permissions and start the tap.
    pub fn new(on_chord: impl Fn(HyperKey) + Send + Sync + 'static) -> Self {
        install_signal_handlers();
        Hyper {
            tap: None,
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
        // Ask for both up front: macOS only lists an app under Input Monitoring
        // once it has requested access, so don't bail before requesting it.
        let accessibility = permissions::accessibility_trusted(true);
        let input_monitoring =
            permissions::input_monitoring_granted() || permissions::request_input_monitoring();
        if !accessibility {
            return Err(StartError::Accessibility);
        }
        if !input_monitoring {
            return Err(StartError::InputMonitoring);
        }
        hidutil::apply().map_err(StartError::Hidutil)?;
        let on_chord = self.on_chord.clone();
        match HyperTap::start(&HyperKey::ALL, move |k| on_chord(k)) {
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

/// `helm --restore-caps`: clear the remap and exit.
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

/// On SIGINT/SIGTERM (and SIGHUP), restore Caps Lock before exiting.
/// SIGKILL can't be caught: that's what `--restore-caps` is for.
fn install_signal_handlers() {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::sync::Once;

    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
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

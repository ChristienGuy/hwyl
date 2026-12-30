//! Action loop (HELM-7): Hyper chord → bound action → AX window move.
//!
//! Chords arrive on the tap thread and are forwarded over a channel to a GPUI
//! foreground task; all AX calls run on the main thread, each capped by a
//! short messaging timeout so a hung app can't stall Hwyl.
//!
//! AX calls run between `cx.update`s, never inside one: on Hwyl's own windows
//! (e.g. Settings) `set_frame` resizes the NSWindow synchronously, and GPUI's
//! resize/move callbacks need to borrow `App` to re-layout.
//!
//! Debug CLI (no Hyper needed, pair with `--no-hyper`):
//! `hwyl --no-hyper --action=snap-left,snap-left,restore [--exit-after-actions]`
//! runs the actions in sequence on the focused window, logging frames.

use std::collections::HashMap;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use geometry::{Action, LastSnap, Rect, SnapState};
use gpui_kit::{App, AsyncApp, Global};
use objc2::MainThreadMarker;
use platform::ax::{self, WindowKey};
use platform::displays;
use platform::hyper::Chord;

use crate::config::{self, Config};
use crate::readiness::{self, Permission};
use crate::{onboarding, settings};

/// Longest any AX call waits on an unresponsive app.
const AX_TIMEOUT_SECS: f32 = 0.25;
/// Pause between `--action` steps (and before the first), so each is visible.
const CLI_STEP_DELAY: Duration = Duration::from_millis(400);

const ACTION_FLAG: &str = "--action=";
const EXIT_FLAG: &str = "--exit-after-actions";

/// What Hwyl remembers per window, for cycling and Restore. In memory only.
#[derive(Default)]
struct Snaps(HashMap<WindowKey, LastSnap>);
impl Global for Snaps {}

pub fn init(cx: &mut App) {
    ax::set_global_messaging_timeout(AX_TIMEOUT_SECS);
    cx.set_global(Snaps::default());
}

/// A chord callback for the Hyper tap thread: forwards each chord to the
/// main thread, where it's mapped through `Config.bindings` and run, or,
/// while recording, handed to the settings window.
pub fn chord_handler(cx: &mut App) -> impl Fn(Chord) + Send + Sync + 'static {
    let (tx, mut rx) = mpsc::unbounded::<Chord>();
    cx.spawn(async move |cx| {
        while let Some(chord) = rx.next().await {
            let key = match chord {
                Chord::Run(key) => key,
                Chord::Record(key) => {
                    cx.update(|cx| settings::record(key, cx));
                    continue;
                }
                Chord::Held(down) => {
                    cx.update(|cx| onboarding::held(down, cx));
                    continue;
                }
            };
            match cx.update(|cx| cx.global::<Config>().action_for(key)) {
                Some(action) => perform(action, cx),
                None => log::debug!("hyper {key:?}: unbound"),
            }
        }
    })
    .detach();
    move |chord| {
        let _ = tx.unbounded_send(chord);
    }
}

/// What one action did.
#[derive(Debug)]
enum Outcome {
    Paused,
    /// Nothing to do (e.g. Restore with no history, no display that way).
    NoOp {
        frame: Rect,
    },
    Moved {
        before: Rect,
        target: Rect,
        after: Rect,
        /// `None` once back where it was.
        state: Option<SnapState>,
    },
}

#[cfg(test)]
thread_local! {
    /// What [`perform`] was asked to do.
    pub static PERFORMED: std::cell::RefCell<Vec<Action>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `action` on the focused window and logs the result.
pub fn perform(action: Action, cx: &mut AsyncApp) {
    #[cfg(test)]
    PERFORMED.with_borrow_mut(|performed| performed.push(action));
    if cfg!(test) {
        // It would move a window of whoever runs the tests.
        return;
    }
    let ours = cx.update(|cx| onboarding::in_front(cx));
    let name = config::action_name(action);
    match run(action, cx) {
        Ok(outcome) => match outcome {
            Outcome::Paused => log::debug!("{name}: paused"),
            Outcome::NoOp { frame } => log::info!("{name}: no-op at {}", fmt(frame)),
            Outcome::Moved {
                before,
                target,
                after,
                state,
            } => {
                log::info!(
                    "{name}: {} → {} (target {})",
                    fmt(before),
                    fmt(after),
                    fmt(target)
                );
                if ours {
                    cx.update(|cx| onboarding::moved(action, state, cx));
                }
            }
        },
        Err(err) => log::warn!("{name}: {err}"),
    }
}

fn run(action: Action, cx: &mut AsyncApp) -> Result<Outcome, ax::Error> {
    if cx.update(|cx| readiness::now(cx).paused) {
        return Ok(Outcome::Paused);
    }
    let mtm = MainThreadMarker::new().expect("actions run on the main thread");
    let window = ax::focused_window()?;
    let key = window.key();
    let before = window.frame()?;
    let displays = displays::displays(mtm);
    let (gap, last) = cx.update(|cx| {
        (
            cx.global::<Config>().gap,
            cx.global::<Snaps>().0.get(&key).copied(),
        )
    });

    let Some(plan) = geometry::plan(action, before, &displays, last.as_ref(), gap) else {
        return Ok(Outcome::NoOp { frame: before });
    };
    // Outside any `cx.update`, so GPUI handles the resize if this is ours.
    window.set_frame(plan.target_frame)?;
    // Remember what the app actually accepted (it may clamp), so the next
    // press still recognises the window as Hwyl-placed.
    let mut after = window.frame().unwrap_or(plan.target_frame);
    // A clamped size (e.g. a minimum width) left at the planned origin would
    // spill a right snap past the display edge or put Centre off-centre.
    if let Some(next) = plan.next_last {
        let anchored = geometry::reanchor(next.state, plan.target_frame, after);
        if anchored != after && window.set_frame(anchored).is_ok() {
            after = window.frame().unwrap_or(anchored);
        }
    }
    cx.update(|cx| {
        let snaps = &mut cx.global_mut::<Snaps>().0;
        match plan.next_last {
            Some(next) => {
                snaps.insert(
                    key,
                    LastSnap {
                        frame: after,
                        ..next
                    },
                );
            }
            None => {
                snaps.remove(&key);
            }
        }
    });
    Ok(Outcome::Moved {
        before,
        target: plan.target_frame,
        after,
        state: plan.next_last.map(|last| last.state),
    })
}

fn fmt(r: Rect) -> String {
    // `+ 0.0` turns AX's -0 into 0.
    format!("({}, {}) {}×{}", r.x + 0.0, r.y + 0.0, r.w, r.h)
}

/// Parses `--action=a,b,c` from `args`. `None` when the flag is absent.
pub fn parse_cli(args: &[String]) -> Option<Result<Vec<Action>, String>> {
    let list = args.iter().find_map(|a| a.strip_prefix(ACTION_FLAG))?;
    Some(
        list.split(',')
            .map(|name| {
                config::parse_action(name.trim()).ok_or_else(|| format!("unknown action `{name}`"))
            })
            .collect(),
    )
}

/// Handles `--action=…` / `--exit-after-actions`, if given.
pub fn run_cli(cx: &mut App) {
    let args: Vec<String> = std::env::args().collect();
    let exit = args.iter().any(|a| a == EXIT_FLAG);
    let actions = match parse_cli(&args) {
        None => return,
        Some(Ok(actions)) => actions,
        Some(Err(err)) => {
            log::error!("{err}");
            cx.quit();
            return;
        }
    };
    let missing = &readiness::now(cx).missing;
    if missing.iter().any(|&p| p != Permission::InputMonitoring) {
        log::error!(
            "--action needs Accessibility for all apps; grant it to this binary or its terminal"
        );
    }
    cx.spawn(async move |cx| {
        for action in actions {
            cx.background_executor().timer(CLI_STEP_DELAY).await;
            perform(action, cx);
        }
        if exit {
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cli_absent() {
        assert!(parse_cli(&args(&["hwyl", "--no-hyper"])).is_none());
    }

    #[test]
    fn cli_sequence() {
        let parsed = parse_cli(&args(&["hwyl", "--action=snap-left,maximise, restore"]));
        assert_eq!(
            parsed.unwrap().unwrap(),
            [Action::SnapLeft, Action::Maximise, Action::Restore]
        );
    }

    #[test]
    fn cli_unknown_action() {
        assert!(
            parse_cli(&args(&["hwyl", "--action=snap-left,fly"]))
                .unwrap()
                .is_err()
        );
    }
}

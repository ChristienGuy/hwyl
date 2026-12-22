//! Action loop (HELM-7): Hyper chord → bound action → AX window move → HUD.
//!
//! Chords arrive on the tap thread and are forwarded over a channel to a GPUI
//! foreground task; all AX calls run on the main thread, each capped by a
//! short messaging timeout so a hung app can't stall Helm.
//!
//! Debug CLI (no Hyper needed, pair with `--no-hyper`):
//! `helm --no-hyper --action=snap-left,snap-left,restore [--exit-after-actions]`
//! runs the actions in sequence on the focused window, logging frames.

use std::collections::HashMap;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use geometry::{Action, LastSnap, Rect};
use gpui_kit::{App, Global};
use objc2::MainThreadMarker;
use platform::ax::{self, WindowKey};
use platform::hyper::HyperKey;
use platform::{displays, permissions};

use crate::config::{self, Config};
use crate::hud::{self, HudEvent};
use crate::state::AppState;

/// Longest any AX call waits on an unresponsive app.
const AX_TIMEOUT_SECS: f32 = 0.25;
/// Pause between `--action` steps (and before the first), so each is visible.
const CLI_STEP_DELAY: Duration = Duration::from_millis(400);

const ACTION_FLAG: &str = "--action=";
const EXIT_FLAG: &str = "--exit-after-actions";

/// What Helm remembers per window, for cycling and Restore. In memory only.
#[derive(Default)]
struct Snaps(HashMap<WindowKey, LastSnap>);
impl Global for Snaps {}

pub fn init(cx: &mut App) {
    ax::set_global_messaging_timeout(AX_TIMEOUT_SECS);
    cx.set_global(Snaps::default());
}

/// A chord callback for the Hyper tap thread: forwards each chord to the
/// main thread, where it's mapped through `Config.bindings` and run.
pub fn chord_handler(cx: &mut App) -> impl Fn(HyperKey) + Send + Sync + 'static {
    let (tx, mut rx) = mpsc::unbounded::<HyperKey>();
    cx.spawn(async move |cx| {
        while let Some(key) = rx.next().await {
            cx.update(|cx| on_chord(key, cx));
        }
    })
    .detach();
    move |key| {
        let _ = tx.unbounded_send(key);
    }
}

fn on_chord(key: HyperKey, cx: &mut App) {
    let Some(action) = cx.global::<Config>().action_for(key) else {
        log::debug!("hyper {key:?}: unbound");
        return;
    };
    perform(action, cx);
}

/// What one action did.
#[derive(Debug)]
pub enum Outcome {
    Paused,
    /// Nothing to do (e.g. Restore with no history, no display that way).
    NoOp {
        frame: Rect,
    },
    Moved {
        before: Rect,
        target: Rect,
        after: Rect,
    },
}

/// Runs `action` on the focused window and logs the result.
pub fn perform(action: Action, cx: &mut App) -> Option<Outcome> {
    let name = config::action_name(action);
    match run(action, cx) {
        Ok(outcome) => {
            match &outcome {
                Outcome::Paused => log::debug!("{name}: paused"),
                Outcome::NoOp { frame } => log::info!("{name}: no-op at {}", fmt(frame)),
                Outcome::Moved {
                    before,
                    target,
                    after,
                } => log::info!(
                    "{name}: {} → {} (target {})",
                    fmt(before),
                    fmt(after),
                    fmt(target)
                ),
            }
            Some(outcome)
        }
        Err(err) => {
            log::warn!("{name}: {err}");
            None
        }
    }
}

fn run(action: Action, cx: &mut App) -> Result<Outcome, ax::Error> {
    if cx.global::<AppState>().paused {
        return Ok(Outcome::Paused);
    }
    let mtm = MainThreadMarker::new().expect("actions run on the main thread");
    let window = ax::focused_window()?;
    let key = window.key();
    let before = window.frame()?;
    let displays = displays::displays(mtm);
    let config = cx.global::<Config>();
    let (gap, hud_enabled) = (config.gap, config.hud_enabled);
    let last = cx.global::<Snaps>().0.get(&key);

    let Some(plan) = geometry::plan(action, before, &displays, last, gap) else {
        return Ok(Outcome::NoOp { frame: before });
    };
    window.set_frame(plan.target_frame)?;
    // Remember what the app actually accepted (it may clamp), so the next
    // press still recognises the window as Helm-placed.
    let mut after = window.frame().unwrap_or(plan.target_frame);
    // A clamped size (e.g. a minimum width) left at the planned origin would
    // spill a right snap past the display edge or put Centre off-centre.
    if let Some(next) = plan.next_last {
        let anchored = geometry::reanchor(next.state, plan.target_frame, after);
        if anchored != after && window.set_frame(anchored).is_ok() {
            after = window.frame().unwrap_or(anchored);
        }
    }
    if window.pid() == std::process::id() as i32 {
        sync_own_windows(cx);
    }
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

    if hud_enabled {
        let event = HudEvent {
            action,
            plan,
            displays,
        };
        // Reads `displays` until HELM-9's HUD does (keeps dead_code quiet).
        log::trace!("hud: {} displays", event.displays.len());
        hud::show(event, cx);
    }
    Ok(Outcome::Moved {
        before,
        target: plan.target_frame,
        after,
    })
}

/// AX on one of Helm's own windows (e.g. Settings, frontmost while open)
/// resizes it synchronously, inside this `App` borrow: GPUI's resize/move
/// callbacks fail their re-borrow and drop the update, leaving a stale
/// viewport stretched over the new frame. Replay them now that we hold `cx`.
fn sync_own_windows(cx: &mut App) {
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, cx| window.bounds_changed(cx));
    }
}

fn fmt(r: &Rect) -> String {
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
    if !permissions::accessibility_trusted(false) {
        log::error!("--action needs Accessibility; grant it to this binary or its terminal");
    }
    cx.spawn(async move |cx| {
        for action in actions {
            cx.background_executor().timer(CLI_STEP_DELAY).await;
            cx.update(|cx| perform(action, cx));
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
        assert!(parse_cli(&args(&["helm", "--no-hyper"])).is_none());
    }

    #[test]
    fn cli_sequence() {
        let parsed = parse_cli(&args(&["helm", "--action=snap-left,maximise, restore"]));
        assert_eq!(
            parsed.unwrap().unwrap(),
            [Action::SnapLeft, Action::Maximise, Action::Restore]
        );
    }

    #[test]
    fn cli_unknown_action() {
        assert!(
            parse_cli(&args(&["helm", "--action=snap-left,fly"]))
                .unwrap()
                .is_err()
        );
    }
}

//! Dev flags for the HUD:
//!
//! - `--hud-demo`: fire a run of representative events ~1.2s apart, plus a
//!   rapid pair to show update-in-place, then quit.
//! - `--focus-log`: print Helm's active/key-window state on every change
//!   (focus test: Helm must never become active or key), plus a `[hud]`
//!   line per open / order-front / order-out, all on one clock.
//! - `--hud-snapshot`: (needs `--features snapshot`) render HUD states
//!   in light and dark to `app/screenshots/hud-*.png`, then quit.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use geometry::{Action, Display, DisplayId, LastSnap, Rect, plan};
use gpui_kit::{App, AsyncApp};

use super::{HudEvent, native, show};

/// Starts whichever dev flags were passed. Call once at launch.
pub fn init(cx: &mut App) {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    if has("--focus-log") {
        focus_log(cx);
    }
    if has("--hud-snapshot") {
        snapshot::start(cx);
    } else if has("--hud-demo") {
        demo(cx);
    }
}

static T0: OnceLock<Instant> = OnceLock::new();

/// Seconds since the first dev-log call: one clock for every `[focus]`,
/// `[hud-demo]` and `[hud]` line, so they line up.
fn t() -> f32 {
    T0.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// Logs a HUD lifecycle step with the shared clock, when `--focus-log` is on.
pub(super) fn trace(step: &str) {
    if T0.get().is_some() {
        eprintln!("[hud] t+{:.3} {step} | {}", t(), native::focus_state());
    }
}

fn focus_log(cx: &mut App) {
    t();
    cx.spawn(async move |cx| {
        let mut last = String::new();
        loop {
            let state = cx.update(|_| native::focus_state());
            if state != last {
                eprintln!("[focus] t+{:.3} {state}", t());
                last = state;
            }
            cx.background_executor()
                .timer(Duration::from_millis(20))
                .await;
        }
    })
    .detach();
}

/// Two fake displays: the real primary's id (so the HUD lands on screen)
/// with a MacBook-ish frame, and a larger, higher external to its right.
fn fake_displays(cx: &App) -> Vec<Display> {
    let primary = cx
        .primary_display()
        .map(|d| u64::from(d.id()) as u32)
        .unwrap_or(1);
    vec![
        Display {
            id: DisplayId(primary),
            frame: Rect::new(0., 0., 1512., 982.),
            visible_frame: Rect::new(0., 38., 1512., 944.),
        },
        Display {
            id: DisplayId(u32::MAX),
            frame: Rect::new(1512., -300., 2560., 1440.),
            visible_frame: Rect::new(1512., -275., 2560., 1415.),
        },
    ]
}

/// Plans `actions` in sequence for one window, like the action loop would.
fn events(actions: &[Action], displays: &[Display]) -> Vec<HudEvent> {
    let mut frame = Rect::new(300., 200., 800., 500.);
    let mut last: Option<LastSnap> = None;
    let mut out = Vec::new();
    for &action in actions {
        let Some(p) = plan(action, frame, displays, last.as_ref(), 8.) else {
            log::warn!("demo: {action:?} plans nothing");
            continue;
        };
        frame = p.target_frame;
        last = p.next_last;
        out.push(HudEvent {
            action,
            plan: p,
            displays: displays.to_vec(),
        });
    }
    out
}

fn demo(cx: &mut App) {
    use Action::*;
    let displays = fake_displays(cx);
    let main = events(
        &[
            SnapLeft, SnapLeft, SnapLeft, SnapRight, Maximise, Centre, Restore,
        ],
        &displays,
    );
    let moves = events(&[Maximise, NextDisplay], &displays);
    let rapid = events(&[SnapRight, SnapRight], &displays);
    // (delay before, event)
    let mut script: Vec<(u64, HudEvent)> = main.into_iter().map(|e| (1200, e)).collect();
    script.extend(moves.into_iter().skip(1).map(|e| (1200, e)));
    let mut rapid = rapid.into_iter();
    script.extend(rapid.next().map(|e| (1500, e)));
    script.extend(rapid.next().map(|e| (250, e)));

    cx.spawn(async move |cx: &mut AsyncApp| {
        for (delay, event) in script {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            eprintln!(
                "[hud-demo] t+{:.3} {:?} {:?}",
                t(),
                event.action,
                event.plan.region.kind
            );
            cx.update(|cx| show(event, cx));
        }
        cx.background_executor()
            .timer(Duration::from_millis(1500))
            .await;
        eprintln!("[hud-demo] done");
        cx.update(|cx| cx.quit());
    })
    .detach();
}

#[cfg(feature = "snapshot")]
mod snapshot {
    use std::time::Duration;

    use geometry::Action;
    use gpui_kit::{App, AppContext as _, AsyncApp};
    use kit::{Mode, Theme};

    use super::super::{Hud, show_event};
    use super::{events, fake_displays};

    pub fn start(cx: &mut App) {
        cx.spawn(async move |cx: &mut AsyncApp| run(cx).await)
            .detach();
    }

    async fn run(cx: &mut AsyncApp) {
        use Action::*;
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots");
        let _ = std::fs::create_dir_all(dir);
        let displays = cx.update(|cx| fake_displays(cx));
        let third = events(&[SnapLeft, SnapLeft], &displays).pop();
        let mov = events(&[Maximise, NextDisplay], &displays).pop();
        let centre = events(&[Centre], &displays).pop();
        let shots = [
            (Mode::Light, third.clone(), "hud-left-third-light"),
            (Mode::Dark, third, "hud-left-third-dark"),
            (Mode::Dark, mov.clone(), "hud-next-display-dark"),
            (Mode::Light, mov, "hud-next-display-light"),
            (Mode::Light, centre, "hud-centre-light"),
        ];
        for (mode, event, name) in shots {
            let Some(event) = event else { continue };
            cx.update(|cx| {
                Theme::new(mode).apply(cx);
                show_event(event, cx);
            });
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let Some(window) = cx.update(|cx| cx.global::<Hud>().window) else {
                eprintln!("[snapshot] no HUD window");
                continue;
            };
            let path = format!("{dir}/{name}.png");
            let _ = window.update(cx, |view, _, _| view.pin(true));
            // Draw synchronously; `update_window` doesn't lease the root view.
            let image = cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.render_to_image()
            });
            match image {
                Ok(Ok(img)) => match img.save(&path) {
                    Ok(()) => {
                        eprintln!("[snapshot] wrote {path} ({}x{})", img.width(), img.height())
                    }
                    Err(e) => eprintln!("[snapshot] save {path}: {e}"),
                },
                Ok(Err(e)) | Err(e) => eprintln!("[snapshot] render {path}: {e}"),
            }
            let _ = window.update(cx, |view, _, _| view.pin(false));
        }
        cx.update(|cx| cx.quit());
    }
}

#[cfg(not(feature = "snapshot"))]
mod snapshot {
    pub fn start(_: &mut gpui_kit::App) {
        eprintln!("[snapshot] build with --features snapshot");
    }
}

//! HUD panel (HELM-9): a small click-through card, bottom-centre of the
//! target display, showing where the window went. HELM-7 calls [`show`]
//! after every successful window move.
//!
//! One GPUI `WindowKind::PopUp` window (a non-activating `NSPanel`) is opened
//! on first use and reused: hidden with `orderOut`, shown with
//! `orderFrontRegardless`, so Helm never activates or takes key focus. A new
//! event while visible swaps the content in place and restarts the hold.

mod content;
pub mod dev;
mod native;
mod timeline;
mod view;

use std::time::Duration;

use geometry::{Action, Display, Plan};
use gpui_kit::{
    App, AppContext as _, Bounds, Global, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, px, size,
};

use crate::config::Config;
use content::Content;
use view::{CARD_H, CARD_W, HudView, MARGIN};

/// Gap between the card's bottom edge and the visible frame's bottom.
const BOTTOM_OFFSET: f32 = 140.;
/// After the timeline ends, let one transparent frame land before `orderOut`
/// so a later `orderFront` never flashes the old content.
const HIDE_SETTLE: Duration = Duration::from_millis(50);

/// What just happened, for the HUD to draw.
#[derive(Debug, Clone)]
pub struct HudEvent {
    pub action: Action,
    pub plan: Plan,
    /// All displays (AX coords), for display-move diagrams.
    pub displays: Vec<Display>,
}

#[derive(Default)]
struct Hud {
    window: Option<WindowHandle<HudView>>,
    /// Latest event while the window is still opening.
    queued: Option<(Content, u32)>,
    /// On screen (ordered in), fading or holding.
    visible: bool,
    /// Bumped on every show; a pending hide only runs if it is still current.
    generation: u64,
}

impl Global for Hud {}

/// Show (or update) the HUD. Must never activate Helm or take key focus.
pub fn show(event: HudEvent, cx: &mut App) {
    if !cx.try_global::<Config>().is_none_or(|c| c.hud_enabled) {
        return;
    }
    // No window follows the system appearance while only the HUD is up, so
    // re-sync the theme on every show.
    kit::theme::sync_system(cx);
    show_event(event, cx);
}

/// [`show`] in whatever theme is current: `--hud-snapshot` forces each mode.
fn show_event(event: HudEvent, cx: &mut App) {
    log::debug!("hud: {:?} → {:?}", event.action, event.plan.region);
    let content = Content::from_event(&event);
    let display = event.plan.display.0;
    let hud = cx.default_global::<Hud>();
    match hud.window {
        Some(window) => present(window, content, display, cx),
        None => {
            let opening = hud.queued.is_some();
            hud.queued = Some((content, display));
            if !opening {
                open(display, cx);
            }
        }
    }
}

fn open(display: u32, cx: &mut App) {
    let pad = 2. * MARGIN;
    let options = WindowOptions {
        // Origin is display-local; `native::place` sets the real position.
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(CARD_W + pad), px(CARD_H + pad)),
        ))),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(gpui_kit::DisplayId::new(display.into())),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    dev::trace("open_window: start");
    let task = cx.open_window(options, |window, cx| {
        dev::trace("open_window: build");
        native::configure(window);
        dev::trace("open_window: configured");
        let content = cx
            .global::<Hud>()
            .queued
            .clone()
            .map(|(c, _)| c)
            .expect("queued before open");
        cx.new(|_| HudView::new(content))
    });
    cx.spawn(async move |cx| {
        let window = match task.await {
            Ok(window) => window,
            Err(err) => {
                log::error!("hud window failed: {err:#}");
                cx.update(|cx| cx.global_mut::<Hud>().queued = None);
                return;
            }
        };
        dev::trace("open_window: resolved");
        cx.update(|cx| {
            let hud = cx.global_mut::<Hud>();
            hud.window = Some(window);
            if let Some((content, display)) = hud.queued.take() {
                present(window, content, display, cx);
            }
        });
    })
    .detach();
}

fn present(window: WindowHandle<HudView>, content: Content, display: u32, cx: &mut App) {
    let updated = window.update(cx, |view, win, cx| {
        view.content = content;
        let timeline = view.restart();
        let hud = cx.global_mut::<Hud>();
        let order_front = !hud.visible;
        hud.visible = true;
        hud.generation += 1;
        let generation = hud.generation;
        cx.notify();
        (
            native::ns_window(win),
            order_front,
            generation,
            timeline.total(),
        )
    });
    let Ok((ns_window, order_front, generation, total)) = updated else {
        // Window gone (shouldn't happen: we never close it). Start over next time.
        cx.global_mut::<Hud>().window = None;
        cx.global_mut::<Hud>().visible = false;
        return;
    };
    // AppKit placement runs on the next foreground tick, outside this `App`
    // borrow, so GPUI's synchronous move callback can update the window.
    if let Some(ns_window) = ns_window {
        cx.spawn(async move |_| {
            // Re-place even when visible: the next event may target another display.
            native::place(&ns_window, display, f64::from(BOTTOM_OFFSET - MARGIN));
            if order_front {
                dev::trace("order_front: before");
                native::order_front(&ns_window);
                dev::trace("order_front: after");
            }
        })
        .detach();
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(total + HIDE_SETTLE).await;
        cx.update(|cx| {
            if cx.global::<Hud>().generation != generation {
                return;
            }
            let _ = window.update(cx, |_, win, cx| {
                dev::trace("order_out: before");
                native::order_out(win);
                dev::trace("order_out: after");
                cx.global_mut::<Hud>().visible = false;
            });
        });
    })
    .detach();
}

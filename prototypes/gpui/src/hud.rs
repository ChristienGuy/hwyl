//! Non-activating HUD overlay: WindowKind::PopUp (NSPanel + NonactivatingPanel,
//! popup level), transparent background, focus: false. Opacity is driven by a
//! timer loop so fade-in / hold / fade-out are explicit.

use std::time::{Duration, Instant};

use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;

use crate::{MONO, Palette};

#[derive(Clone, Copy, Debug)]
pub enum HudRegion {
    LeftHalf,
    LeftThird,
    LeftTwoThirds,
    RightHalf,
    Maximise,
    NextDisplay,
}

impl HudRegion {
    fn label(self) -> &'static str {
        match self {
            HudRegion::LeftHalf => "LEFT ½",
            HudRegion::LeftThird => "LEFT ⅓",
            HudRegion::LeftTwoThirds => "LEFT ⅔",
            HudRegion::RightHalf => "RIGHT ½",
            HudRegion::Maximise => "MAXIMISE",
            HudRegion::NextDisplay => "NEXT DISPLAY →",
        }
    }

    /// (x fraction, width fraction)
    fn span(self) -> (f32, f32) {
        match self {
            HudRegion::LeftHalf => (0., 0.5),
            HudRegion::LeftThird => (0., 1. / 3.),
            HudRegion::LeftTwoThirds => (0., 2. / 3.),
            HudRegion::RightHalf => (0.5, 0.5),
            HudRegion::Maximise | HudRegion::NextDisplay => (0., 1.),
        }
    }
}

const FADE_IN: f32 = 120.;
const FADE_OUT: f32 = 200.;
const W: f32 = 220.;
const H: f32 = 150.;

pub struct Hud {
    region: HudRegion,
    dark: bool,
    opacity: f32,
}

impl Render for Hud {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark);
        let fill = match self.region {
            HudRegion::NextDisplay => p.amber,
            _ => p.violet,
        };
        let (x, w) = self.region.span();
        let screen_w = 150.;
        let screen_h = 84.;
        let panel_bg: Hsla = if self.dark { rgba(0x1d1c21f0).into() } else { rgba(0xfffffff2).into() };

        let screen = div()
            .relative()
            .w(px(screen_w))
            .h(px(screen_h))
            .rounded(px(6.))
            .border_1()
            .border_color(p.muted.opacity(0.6))
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .bottom(px(3.))
                    .left(px(3. + x * (screen_w - 8.)))
                    .w(px(w * (screen_w - 8.)))
                    .rounded(px(3.))
                    .bg(fill.opacity(0.85)),
            )
            .when(matches!(self.region, HudRegion::NextDisplay), |d| {
                d.child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(22.))
                        .text_color(p.bg)
                        .child("→"),
                )
            });

        div()
            .size_full()
            .opacity(self.opacity)
            .rounded(px(16.))
            .bg(panel_bg)
            .border_1()
            .border_color(p.line)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .child(screen)
            .child(
                div()
                    .font_family(MONO)
                    .text_size(px(12.))
                    .text_color(p.text)
                    .child(self.region.label()),
            )
    }
}

pub fn show_hud(region: HudRegion, dark: Option<bool>, hold: Duration, cx: &mut App) {
    let Some(display) = cx.primary_display() else { return };
    let db = display.bounds();
    let origin = point(
        db.origin.x + (db.size.width - px(W)) / 2.,
        db.origin.y + db.size.height - px(H) - px(140.),
    );
    let dark = dark.unwrap_or_else(|| {
        matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
    });

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(W), px(H))))),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    let task = cx.open_window(options, move |window, cx| {
        crate::native::ignore_mouse(window);
        cx.new(|_| Hud { region, dark, opacity: 0. })
    });

    cx.spawn(async move |cx| {
        let Ok(handle) = task.await else { return };
        let start = Instant::now();
        let hold_ms = hold.as_millis() as f32;
        loop {
            cx.background_executor().timer(Duration::from_millis(16)).await;
            let t = start.elapsed().as_secs_f32() * 1000.;
            let opacity = if t < FADE_IN {
                t / FADE_IN
            } else if t < FADE_IN + hold_ms {
                1.
            } else if t < FADE_IN + hold_ms + FADE_OUT {
                1. - (t - FADE_IN - hold_ms) / FADE_OUT
            } else {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
                return;
            };
            if handle
                .update(cx, |hud, _, cx| {
                    hud.opacity = opacity;
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
        }
    })
    .detach();
}

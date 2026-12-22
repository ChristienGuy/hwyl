//! Text tooltips with a shared warm-up: the first waits [`DELAY`]; once one is
//! open, neighbours show theirs at once, until [`SKIP_WINDOW`] after the last
//! one closed.
//!
//! ```ignore
//! div().id("x")
//!     .tooltip(kit::tooltip::text("Left Arrow"))
//!     .tooltip_show_delay(kit::tooltip::show_delay(cx))
//! ```
//!
//! GPUI fixes an element's delay at paint, so [`show_delay`] reads the shared
//! state during render, and windows are redrawn when the skip window lapses.

use std::time::{Duration, Instant};

use gpui::{
    AnyView, App, AppContext as _, Context, Global, IntoElement, ParentElement, Render, RenderOnce,
    SharedString, Styled, Window, div, px,
};

use crate::ActiveTheme;

/// Hover time before the first tooltip shows.
pub const DELAY: Duration = Duration::from_millis(500);
/// After the last tooltip closes, others still show without delay for this long.
pub const SKIP_WINDOW: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Warmth {
    open: usize,
    closed_at: Option<Instant>,
}

impl Global for Warmth {}

impl Warmth {
    fn is_warm(&self, now: Instant) -> bool {
        self.open > 0
            || self
                .closed_at
                .is_some_and(|at| now.duration_since(at) < SKIP_WINDOW)
    }
}

/// The show delay to give an element's tooltip right now: [`DELAY`], or zero
/// while another tooltip is open or just closed.
pub fn show_delay(cx: &App) -> Duration {
    match cx.try_global::<Warmth>() {
        Some(w) if w.is_warm(Instant::now()) => Duration::ZERO,
        _ => DELAY,
    }
}

/// A tooltip builder for `.tooltip(…)` that shows `text` in a [`Tooltip`].
pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let view = cx.new(|_| TooltipView(text.clone()));
        cx.default_global::<Warmth>().open += 1;
        cx.observe_release(&view, |_, cx| {
            let w = cx.default_global::<Warmth>();
            w.open = w.open.saturating_sub(1);
            w.closed_at = Some(Instant::now());
            // Delays are fixed at paint: redraw once the skip window lapses so
            // the next hover waits again.
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(SKIP_WINDOW + Duration::from_millis(10))
                    .await;
                cx.update(|cx| cx.refresh_windows());
            })
            .detach();
        })
        .detach();
        view.into()
    }
}

struct TooltipView(SharedString);

impl Render for TooltipView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Tooltip::new(self.0.clone())
    }
}

/// The tooltip surface. [`text`] builds one for hover; render it directly to
/// preview it.
#[derive(IntoElement)]
pub struct Tooltip {
    text: SharedString,
}

impl Tooltip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for Tooltip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        div()
            .px(px(8.))
            .py(px(4.))
            .bg(c.surface_raised)
            .border_1()
            .border_color(c.text.opacity(0.12))
            .rounded(t.radius.md)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.),
                    px(2.),
                    gpui::black().opacity(if t.mode.is_dark() { 0.4 } else { 0.1 }),
                )
                .blur_radius(px(8.)),
            ])
            .font_family(t.fonts.ui.clone())
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(c.text)
            .whitespace_nowrap()
            .child(self.text)
    }
}

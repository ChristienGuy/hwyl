//! The HUD's GPUI view: a rounded translucent card with the diagram and a
//! mono label. Opacity comes from the active [`Timeline`], one frame at a time.

use std::time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, Hsla, IntoElement, ParentElement, Render, Styled, Window, div, px};
use kit::{ActiveTheme, Theme};

use super::content::{Accent, Bounds, Content, DIAGRAM_H, DIAGRAM_W, Diagram, Region01};
use super::timeline::Timeline;

/// Card size; the window is the card plus [`MARGIN`] on every side for its shadow.
pub const CARD_W: f32 = 220.;
pub const CARD_H: f32 = 150.;
pub const MARGIN: f32 = 12.;

pub struct HudView {
    pub content: Content,
    timeline: Timeline,
    started: Instant,
    /// Snapshots: hold at full opacity, no animation.
    pinned: bool,
}

impl HudView {
    pub fn new(content: Content) -> Self {
        Self {
            content,
            timeline: Timeline::new(0.),
            started: Instant::now(),
            pinned: false,
        }
    }

    /// Opacity right now (0 once the timeline has run out).
    pub fn opacity(&self) -> f32 {
        if self.pinned {
            return 1.;
        }
        self.timeline.opacity(self.started.elapsed()).unwrap_or(0.)
    }

    /// Starts a new fade-in/hold/fade-out from the current opacity; returns it.
    pub fn restart(&mut self) -> Timeline {
        self.timeline = Timeline::new(self.opacity());
        self.started = Instant::now();
        self.timeline
    }

    #[cfg_attr(not(feature = "snapshot"), allow(dead_code))]
    pub fn pin(&mut self, pinned: bool) {
        self.pinned = pinned;
    }
}

impl Render for HudView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opacity = self.opacity();
        let animating = !self.pinned && self.timeline.opacity(self.started.elapsed()).is_some();
        if animating {
            window.request_animation_frame();
        }

        let t = cx.theme();
        let c = t.colors;
        let accent = match self.content.accent {
            Accent::Teal => c.teal,
            Accent::Violet => c.violet,
            Accent::Amber => c.amber,
        };
        let shadow = gpui_kit::BoxShadow::new(
            px(0.),
            px(4.),
            gpui_kit::black().opacity(if t.mode.is_dark() { 0.45 } else { 0.14 }),
        )
        .blur_radius(px(10.));

        let card = div()
            .w(px(CARD_W))
            .h(px(CARD_H))
            .rounded(px(14.))
            .bg(c.surface)
            .border_1()
            .border_color(c.border)
            .shadow(vec![shadow])
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .child(diagram(&self.content.diagram, accent, t))
            .child(label(&self.content.label, t));

        div().size_full().p(px(MARGIN)).opacity(opacity).child(card)
    }
}

/// Mono label. Menlo has no ⅓/⅔, and a missing glyph sends the whole run
/// to a fallback font, so vulgar fractions get their own run in the UI font.
fn label(text: &str, t: &Theme) -> Div {
    let is_fraction = |w: &str| w.chars().all(|ch| matches!(ch, '½' | '⅓' | '⅔'));
    div()
        .flex()
        .items_baseline()
        .gap(px(5.))
        .text_size(px(12.))
        .text_color(t.colors.text)
        .children(text.split(' ').map(|word| {
            let family = if is_fraction(word) {
                t.fonts.ui.clone()
            } else {
                t.fonts.mono.clone()
            };
            div()
                .font_family(family)
                .when(is_fraction(word), |d| d.text_size(px(14.)))
                .child(word.to_string())
        }))
}

fn diagram(d: &Diagram, accent: Hsla, t: &Theme) -> Div {
    let area = div().relative().w(px(DIAGRAM_W)).h(px(DIAGRAM_H));
    match *d {
        Diagram::Screen { outline, region } => area.child(screen(
            outline,
            Some(region),
            accent,
            t.colors.border_strong,
            t,
        )),
        Diagram::Move {
            from,
            to,
            region,
            rightward,
        } => {
            let arrow_x = if rightward {
                from.x + from.w
            } else {
                to.x + to.w
            };
            let gap = if rightward {
                to.x - arrow_x
            } else {
                from.x - arrow_x
            };
            area.child(screen(from, None, accent, t.colors.border_strong, t))
                .child(screen(to, Some(region), accent, accent.opacity(0.7), t))
                .child(
                    div()
                        .absolute()
                        .left(px(arrow_x))
                        .w(px(gap))
                        .top(px(0.))
                        .h(px(DIAGRAM_H))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(14.))
                        .text_color(t.colors.text_muted)
                        .child(if rightward { "→" } else { "←" }),
                )
        }
    }
}

/// A display outline, optionally with `region` filled in `accent`.
fn screen(b: Bounds, region: Option<Region01>, accent: Hsla, edge: Hsla, t: &Theme) -> Div {
    const INSET: f32 = 3.;
    let inner_w = (b.w - 2. * INSET).max(0.);
    let inner_h = (b.h - 2. * INSET).max(0.);
    div()
        .absolute()
        .left(px(b.x))
        .top(px(b.y))
        .w(px(b.w))
        .h(px(b.h))
        .rounded(px(6.))
        .border_1()
        .border_color(edge)
        .bg(t.colors.surface_raised.opacity(0.6))
        .when_some(region, |d, r| {
            // Inset is measured from the outline's outer edge; the border sits inside it.
            d.child(
                div()
                    .absolute()
                    .left(px(INSET - 1. + r.x * inner_w))
                    .top(px(INSET - 1. + r.y * inner_h))
                    .w(px((r.w * inner_w).max(2.)))
                    .h(px((r.h * inner_h).max(2.)))
                    .rounded(px(3.))
                    .bg(accent.opacity(0.9)),
            )
        })
}

use gpui_kit::base::{Interpolate, Transition, transition};
use gpui_kit::{
    App, ElementId, Hsla, IntoElement, ParentElement, RenderOnce, Rgba, Styled, Window, div, px,
};

use crate::ActiveTheme;

#[cfg(feature = "stories")]
pub(crate) mod stories;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Error,
}

/// A 7pt status dot with a faint halo: green ok, amber warn, red error.
/// Fades between them when the status changes.
#[derive(IntoElement)]
pub struct StatusDot {
    id: ElementId,
    status: Status,
}

impl StatusDot {
    /// `id` must be unique among its siblings: dots that share one share a
    /// fade, and never settle if their statuses differ.
    pub fn new(id: impl Into<ElementId>, status: Status) -> Self {
        Self {
            id: id.into(),
            status,
        }
    }
}

/// How much of each status colour shows. Fading these and not the colour
/// itself leaves a theme switch instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mix {
    pub ok: f32,
    pub warn: f32,
    pub error: f32,
}

impl Mix {
    pub fn of(id: ElementId, status: Status, window: &mut Window, cx: &mut App) -> Self {
        let share = |of| if status == of { 1. } else { 0. };
        let target = Self {
            ok: share(Status::Ok),
            warn: share(Status::Warn),
            error: share(Status::Error),
        };
        let fade = Transition::new(cx.theme().motion.fade);
        transition((id, "mix"), target, fade, window, cx)
    }

    pub fn color(self, cx: &App) -> Hsla {
        let c = cx.theme().colors;
        // At rest, the token exactly.
        for (share, color) in [
            (self.ok, c.green),
            (self.warn, c.amber),
            (self.error, c.red),
        ] {
            if share == 1. {
                return color;
            }
        }
        let [ok, warn, error] = [c.green, c.amber, c.red].map(Rgba::from);
        let channel = |of: fn(&Rgba) -> f32| {
            of(&ok) * self.ok + of(&warn) * self.warn + of(&error) * self.error
        };
        Rgba {
            r: channel(|c| c.r),
            g: channel(|c| c.g),
            b: channel(|c| c.b),
            a: 1.,
        }
        .into()
    }
}

impl Interpolate for Mix {
    fn interpolate(&self, target: &Self, progress: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * progress;
        Self {
            ok: mix(self.ok, target.ok),
            warn: mix(self.warn, target.warn),
            error: mix(self.error, target.error),
        }
    }
}

impl RenderOnce for StatusDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = Mix::of(self.id, self.status, window, cx).color(cx);
        // Halo as a real circle: a spread shadow on a 7pt dot renders squarish.
        div()
            .size(px(13.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(color.opacity(0.2))
            .child(div().size(px(7.)).rounded_full().bg(color))
    }
}

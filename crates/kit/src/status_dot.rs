use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px};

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
#[derive(IntoElement)]
pub struct StatusDot {
    status: Status,
}

impl StatusDot {
    pub fn new(status: Status) -> Self {
        Self { status }
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors;
        let color = match self.status {
            Status::Ok => c.green,
            Status::Warn => c.amber,
            Status::Error => c.red,
        };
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

use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use crate::ActiveTheme;

/// An outlined key, e.g. `Keycap::hyper()` then `Keycap::new("←")`.
#[derive(IntoElement)]
pub struct Keycap {
    label: SharedString,
    hyper: bool,
}

impl Keycap {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            hyper: false,
        }
    }

    /// The Hyper key (Caps Lock): a violet ✦.
    pub fn hyper() -> Self {
        Self {
            label: "✦".into(),
            hyper: true,
        }
    }
}

impl RenderOnce for Keycap {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        div()
            .min_w(px(24.))
            .h(px(22.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(t.radius.sm)
            .border_1()
            .border_color(if self.hyper {
                c.violet.opacity(0.45)
            } else {
                c.border_strong
            })
            .font_family(t.fonts.mono.clone())
            .text_size(if self.hyper { px(14.) } else { px(12.) })
            .text_color(if self.hyper { c.violet } else { c.text })
            .child(self.label)
    }
}

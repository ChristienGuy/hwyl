use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use crate::ActiveTheme;

/// A mono, upper-case heading with a hairline under it and an optional count.
///
/// `SectionLabel::new("Shortcuts").count(7)`
#[derive(IntoElement)]
pub struct SectionLabel {
    text: SharedString,
    count: Option<usize>,
}

impl SectionLabel {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            count: None,
        }
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
}

impl RenderOnce for SectionLabel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let mono = |s: SharedString| {
            div()
                .font_family(t.fonts.mono.clone())
                .text_size(t.fonts.mono_size)
                .text_color(t.colors.text_muted)
                .child(s)
        };
        div()
            .flex()
            .justify_between()
            .items_end()
            .pb(t.space.sm)
            .mb(t.space.xs)
            .border_b_1()
            .border_color(t.colors.border)
            .child(mono(self.text.to_uppercase().into()))
            .children(self.count.map(|n| mono(n.to_string().into())))
    }
}

use std::rc::Rc;

use gpui::{
    App, Axis, ElementId, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, Window, prelude::FluentBuilder as _, px,
};
use gpui_base::{Radio, RadioGroup};

use crate::{
    ActiveTheme,
    interaction::{Focus, InteractionStyles as _},
};

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A single-choice segmented control (radio-group semantics: one tab stop,
/// arrow keys move and select).
///
/// ```ignore
/// Segmented::new("mode")
///     .option("auto").option("light").option("dark")
///     .selected(1)
///     .label("Theme")
///     .on_select(|ix, _, cx| …)
/// ```
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    options: Vec<SharedString>,
    selected: usize,
    label: Option<SharedString>,
    on_select: Option<SelectHandler>,
}

impl Segmented {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            selected: 0,
            label: None,
            on_select: None,
        }
    }

    pub fn option(mut self, label: impl Into<SharedString>) -> Self {
        self.options.push(label.into());
        self
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected = index;
        self
    }

    /// Accessible name of the whole control. The options name themselves.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        // The checked option is the group's one tab stop.
        let focus: Vec<Focus> = self
            .options
            .iter()
            .map(|label| Focus::of(&(id.clone(), label.clone()).into(), window, cx))
            .collect();
        let t = cx.theme();
        let c = t.colors;
        let n = self.options.len();

        RadioGroup::new(self.id)
            .axis(Axis::Horizontal)
            .when_some(self.label, |g, l| g.aria_label(l))
            .flex()
            .flex_none()
            .p(px(2.))
            .gap(px(2.))
            .rounded(t.radius.md)
            .border_1()
            .border_color(c.border)
            .children(
                self.options
                    .into_iter()
                    .zip(focus)
                    .enumerate()
                    .map(|(i, (label, focus))| {
                        let checked = i == self.selected;
                        let on_select = self.on_select.clone();
                        Radio::new(ElementId::from((id.clone(), label.clone())))
                            .track_focus(&focus.handle)
                            .checked(checked)
                            .accessibility_label(label.clone())
                            .set_position(i + 1, n)
                            .when_some(on_select, |r, f| {
                                r.on_change(move |_, _, w, cx| f(i, w, cx))
                            })
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(t.radius.sm)
                            .font_family(t.fonts.mono.clone())
                            .text_size(t.fonts.mono_size)
                            .cursor_pointer()
                            .text_color(c.text_muted)
                            .relative()
                            .when(!checked, |r| r.hover_style(|s| s.text_color(c.text)))
                            .styles(|s| s.checked(|s| s.text_color(c.violet).bg(c.violet_soft)))
                            .child(label)
                            .children(focus.ring(t.radius.sm, px(0.), cx))
                    }),
            )
    }
}

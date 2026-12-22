use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Styled, Window, div, px,
};
use smallvec::SmallVec;

use crate::ActiveTheme;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A list row: `[leading] label … [trailing]`.
///
/// Children are the label. With [`Row::on_click`] the row is a focusable,
/// keyboard-activatable button; [`Row::selected`] draws a 2pt violet bar on
/// the left and the raised surface.
///
/// ```ignore
/// Row::new("left")
///     .selected(true)
///     .on_click(|_, _, _| {})
///     .leading(Marker::new(cx.theme().colors.teal))
///     .child("Left half / thirds")
///     .trailing(h_flex().gap_1().child(Keycap::hyper()).child(Keycap::new("←")))
/// ```
#[derive(IntoElement)]
pub struct Row {
    id: ElementId,
    selected: bool,
    leading: Option<AnyElement>,
    trailing: Option<AnyElement>,
    children: SmallVec<[AnyElement; 2]>,
    on_click: Option<ClickHandler>,
}

impl Row {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            selected: false,
            leading: None,
            trailing: None,
            children: SmallVec::new(),
            on_click: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Element before the label (a [`Marker`], a [`crate::StatusDot`]).
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    /// Element pinned to the right edge (keycaps, a toggle, a button).
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Makes the row an interactive button (pointer, Enter, Space).
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Row {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Row {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        let selected = self.selected;

        fn layout<E: Styled + ParentElement>(e: E, row: Row, cx: &App) -> E {
            let t = cx.theme();
            let c = t.colors;
            e.h(t.row_height)
                .w_full()
                .flex()
                .items_center()
                .gap(t.space.md)
                .pl(t.space.md)
                .pr(px(10.))
                .border_l_2()
                .border_color(if row.selected {
                    c.violet
                } else {
                    gpui::transparent_black()
                })
                .bg(if row.selected {
                    c.surface_raised
                } else {
                    gpui::transparent_black()
                })
                .children(row.leading)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(t.space.sm)
                        .font_family(t.fonts.ui.clone())
                        .text_size(t.fonts.ui_size)
                        .text_color(c.text)
                        .children(row.children),
                )
                .children(row.trailing)
        }

        match self.on_click.clone() {
            Some(on_click) => {
                let hover_bg = c.surface_raised;
                let ring = c.violet_soft;
                let button = gpui_base::Button::new(self.id.clone())
                    .selected(selected)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .focus_visible(move |s| s.bg(ring))
                    .on_click(move |e, w, cx| on_click(e, w, cx));
                layout(button, self, cx).into_any_element()
            }
            None => layout(div(), self, cx).into_any_element(),
        }
    }
}

/// A 6pt rounded square in an accent colour: the row's category marker.
#[derive(IntoElement)]
pub struct Marker {
    color: Hsla,
}

impl Marker {
    pub fn new(color: impl Into<Hsla>) -> Self {
        Self {
            color: color.into(),
        }
    }
}

impl RenderOnce for Marker {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .size(px(6.))
            .flex_none()
            .rounded(px(1.5))
            .bg(self.color)
    }
}

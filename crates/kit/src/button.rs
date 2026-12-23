use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, Styled, Window, div, prelude::FluentBuilder as _, px, relative,
};
use smallvec::SmallVec;

use crate::{
    ActiveTheme,
    interaction::{Focus, InteractionStyles as _},
};

#[cfg(feature = "stories")]
pub(crate) mod stories;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Primary,
    Outline,
    Ghost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    #[default]
    Medium,
}

/// A push button. Pick the variant by constructor; children are the label, and
/// the text among them its name for screen readers.
///
/// `Button::primary("open").size(ButtonSize::Small).child("Open Settings").on_click(…)`
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    variant: Variant,
    size: ButtonSize,
    disabled: bool,
    children: SmallVec<[AnyElement; 2]>,
    on_click: Option<ClickHandler>,
}

impl Button {
    fn new(id: impl Into<ElementId>, variant: Variant) -> Self {
        Self {
            id: id.into(),
            variant,
            size: ButtonSize::default(),
            disabled: false,
            children: SmallVec::new(),
            on_click: None,
        }
    }

    /// Violet fill: the one main action in a view.
    pub fn primary(id: impl Into<ElementId>) -> Self {
        Self::new(id, Variant::Primary)
    }

    /// Hairline border: secondary actions.
    pub fn outline(id: impl Into<ElementId>) -> Self {
        Self::new(id, Variant::Outline)
    }

    /// Text only until hovered: tertiary actions.
    pub fn ghost(id: impl Into<ElementId>) -> Self {
        Self::new(id, Variant::Ghost)
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Button {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // GPUI keeps plain text out of the accessibility tree.
        let name: Vec<SharedString> = self.children.iter_mut().filter_map(plain_text).collect();
        let focus = Focus::of(&self.id, window, cx);
        let t = cx.theme();
        let c = t.colors;
        let (height, pad, text): (Pixels, Pixels, Pixels) = match self.size {
            ButtonSize::Small => (px(24.), px(10.), px(12.)),
            ButtonSize::Medium => (px(30.), px(14.), px(13.)),
        };
        let (bg, fg, border, hover_bg, hover_fg) = match self.variant {
            Variant::Primary => (
                c.violet,
                c.on_violet,
                // The fill runs under the border, so the edge fades with it.
                gpui::transparent_black(),
                c.violet.opacity(0.88),
                c.on_violet,
            ),
            Variant::Outline => (
                gpui::transparent_black(),
                c.text,
                c.border_strong,
                c.surface_raised,
                c.text,
            ),
            Variant::Ghost => (
                gpui::transparent_black(),
                c.text_muted,
                gpui::transparent_black(),
                c.surface_raised,
                c.text,
            ),
        };

        gpui_base::Button::new(self.id)
            .track_focus(&focus.handle)
            .disabled(self.disabled)
            .when(!name.is_empty(), |b| b.accessibility_label(name.join(" ")))
            .when_some(self.on_click, |b, f| {
                b.on_click(move |e, w, cx| f(e, w, cx))
            })
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .relative()
            .max_w_full()
            .h(height)
            .px(pad)
            .rounded(t.radius.md)
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .font_family(t.fonts.ui.clone())
            .text_size(text)
            .font_weight(gpui::FontWeight::MEDIUM)
            .when(!self.disabled, |b| b.cursor_pointer())
            .hover_style(|s| s.bg(hover_bg).text_color(hover_fg))
            .pressed_style(|s| s.opacity(0.85))
            .styles(|s| s.disabled(|s| s.opacity(0.4)))
            .gap(t.space.xs + px(2.))
            // Text wider than the button ends in "…". Truncating clips, so the
            // line needs room for descenders.
            .line_height(relative(1.4))
            .children(
                self.children
                    .into_iter()
                    .map(|child| div().min_w_0().truncate().child(child)),
            )
            .children(focus.ring(t.radius.md, px(1.), cx))
    }
}

fn plain_text(element: &mut AnyElement) -> Option<SharedString> {
    if let Some(text) = element.downcast_mut::<&'static str>() {
        return Some((*text).into());
    }
    element.downcast_mut::<SharedString>().cloned()
}

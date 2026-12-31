//! A short notice at the bottom of a window, over its content, that goes by
//! itself.
//!
//! [`Toast`] is the surface. [`show_toast`] puts one in a window, replacing any
//! open one, and [`dismiss_toast`] takes it away. A [`Layer`] per window decides
//! how long it stays, as the tooltip's does which tooltip is open.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, BoxShadow, ElementId, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use smallvec::SmallVec;

use crate::{ActiveTheme, Button, ButtonSize};

mod layer;
#[cfg(feature = "stories")]
pub(crate) mod stories;
#[cfg(test)]
mod tests;

pub(crate) use layer::Layer;

/// The widest a toast gets: a longer message ends in "…". About sixty
/// characters of `text.label`, a little over half the settings window.
const MAX_W: Pixels = px(440.);
/// One line of text, or the small button, with room above and below.
const MIN_H: Pixels = px(40.);

type ActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The toast surface: children in a row (text, a [`crate::Keycap`]), then one
/// optional action. Show it with [`show_toast`]; on its own it is only drawn.
///
/// `Toast::new("moved").child("Moved from Left half").action("Undo", |w, cx| …)`
#[derive(IntoElement)]
pub struct Toast {
    id: ElementId,
    children: SmallVec<[AnyElement; 4]>,
    action: Option<(SharedString, ActionHandler)>,
}

impl Toast {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            children: SmallVec::new(),
            action: None,
        }
    }

    /// A button after the message, such as "Undo". Clicking it closes the
    /// toast, then calls `on_click`: once, however often it is clicked.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(on_click)));
        self
    }
}

impl ParentElement for Toast {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Toast {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        let has_action = self.action.is_some();
        let action = self.action.map(|(label, on_click)| {
            Button::ghost((self.id.clone(), "action"))
                .size(ButtonSize::Small)
                .accent()
                .child(label)
                .on_click(move |_, window, cx| {
                    if act(window, cx) {
                        on_click(window, cx);
                    }
                })
        });
        // `Alert`: screen readers read it out when it appears.
        gpui_kit::base::Toast::new(self.id)
            .flex()
            .items_center()
            .gap(t.space.md)
            .max_w(MAX_W)
            .min_h(MIN_H)
            .pl(t.space.lg)
            // The button's own padding spaces it from the edge.
            .pr(if has_action { t.space.sm } else { t.space.lg })
            .bg(c.surface_raised)
            .border_1()
            .border_color(c.border_strong)
            .rounded(t.radius.lg)
            .shadow(shadow(t.mode.is_dark()))
            .font_family(t.fonts.ui.clone())
            .text_size(t.text.label)
            .line_height(px(18.))
            .text_color(c.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.xs)
                    .min_w_0()
                    .overflow_hidden()
                    .children(self.children.into_iter().map(|mut child| {
                        // Text gives way and ends in "…"; keycaps keep their size.
                        if is_text(&mut child) {
                            div().min_w_0().truncate().child(child)
                        } else {
                            div().flex_none().child(child)
                        }
                    })),
            )
            .when_some(action, |toast, action| toast.child(action))
    }
}

fn is_text(element: &mut AnyElement) -> bool {
    element.downcast_mut::<&'static str>().is_some()
        || element.downcast_mut::<SharedString>().is_some()
        || element.downcast_mut::<String>().is_some()
}

/// Deeper than a tooltip's, for a toast or pop-over: it floats further from what it covers.
pub(crate) fn shadow(dark: bool) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(
            px(0.),
            px(4.),
            gpui_kit::black().opacity(if dark { 0.45 } else { 0.12 }),
        )
        .blur_radius(px(16.)),
    ]
}

/// Shows `toast` at the bottom of the window, in place of any open one. It goes
/// by itself after [`layer::LIFETIME`], waiting while the pointer is on it or focus is in it.
/// A closure, as an open toast is built again on every frame.
///
/// The window's root view must be a `gpui_kit::base::Root`; in any other
/// window nothing shows.
pub fn show_toast(window: &Window, cx: &mut App, toast: impl Fn() -> Toast + 'static) {
    if let Some(layer) = layer::of(window, cx) {
        layer.update(cx, |layer, cx| layer.show(Rc::new(toast), None, cx));
    }
}

/// The same, and calls `gone` once it has had its time, or its action was
/// clicked, or [`dismiss_toast`] took it away. Not if another took its place or
/// the window closed: it may not have been read.
pub fn show_toast_then(
    window: &Window,
    cx: &mut App,
    toast: impl Fn() -> Toast + 'static,
    gone: impl FnOnce(&mut App) + 'static,
) {
    if let Some(layer) = layer::of(window, cx) {
        layer.update(cx, |layer, cx| {
            layer.show(Rc::new(toast), Some(Box::new(gone)), cx);
        });
    }
}

/// Fades out the open toast, if there is one.
pub fn dismiss_toast(window: &Window, cx: &mut App) {
    if let Some(layer) = layer::of(window, cx) {
        layer.update(cx, |layer, cx| layer.dismiss(cx));
    }
}

/// Closes the toast whose action was clicked. Whether to run that action.
fn act(window: &Window, cx: &mut App) -> bool {
    layer::of(window, cx).is_none_or(|layer| layer.update(cx, Layer::act))
}

//! Tooltips for any element, shown on hover and on keyboard focus.
//!
//! [`WithTooltip`] marks the element; [`Layer`], one per window, decides which
//! tooltip is open and draws it beside its element. GPUI's own `.tooltip()`
//! needs an element with an id and mouse handling, and opens at the pointer.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, MouseExitEvent, MouseMoveEvent, ParentElement,
    Pixels, RenderOnce, SharedString, Styled, Window, px,
};
use smallvec::SmallVec;

use crate::ActiveTheme;

mod layer;
#[cfg(feature = "stories")]
pub(crate) mod stories;
#[cfg(test)]
mod tests;

pub(crate) use layer::Layer;
use layer::Live;

/// The tooltip surface. Children sit in a row: text, a [`crate::Keycap`], an
/// icon. Attach it with [`WithTooltip`]; on its own it is always visible.
///
/// `Tooltip::new().child("Undo").child(Keycap::new("z", Key::char('z')))`
#[derive(Default, IntoElement)]
pub struct Tooltip {
    children: SmallVec<[AnyElement; 2]>,
}

impl Tooltip {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ParentElement for Tooltip {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Tooltip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        gpui_kit::base::Tooltip::new("tooltip")
            .flex()
            .items_center()
            .gap(t.space.sm)
            .px(px(8.))
            .py(px(4.))
            .bg(c.surface_raised)
            .border_1()
            .border_color(c.text.opacity(0.12))
            .rounded(t.radius.md)
            .shadow(vec![
                gpui_kit::BoxShadow::new(
                    px(0.),
                    px(2.),
                    gpui_kit::black().opacity(if t.mode.is_dark() { 0.4 } else { 0.1 }),
                )
                .blur_radius(px(8.)),
            ])
            .font_family(t.fonts.ui.clone())
            .text_size(t.text.small)
            .line_height(px(16.))
            .text_color(c.text)
            .whitespace_nowrap()
            .children(self.children)
    }
}

/// What a tooltip shows: text, or a closure building a [`Tooltip`]. A closure,
/// because an open tooltip is built again on every frame.
pub trait TooltipContent: 'static {
    fn build(&self) -> Tooltip;
}

impl TooltipContent for &'static str {
    fn build(&self) -> Tooltip {
        Tooltip::new().child(*self)
    }
}

impl TooltipContent for SharedString {
    fn build(&self) -> Tooltip {
        Tooltip::new().child(self.clone())
    }
}

impl TooltipContent for String {
    fn build(&self) -> Tooltip {
        Tooltip::new().child(self.clone())
    }
}

impl<F: Fn() -> Tooltip + 'static> TooltipContent for F {
    fn build(&self) -> Tooltip {
        self()
    }
}

/// Puts a tooltip on any element. The element keeps its place and size: no box
/// is added around it.
///
/// ```ignore
/// Button::outline("undo").child("Undo").with_tooltip("undo-tip", "Put the window back")
/// Button::outline("redo").child("Redo").with_tooltip("redo-tip", || {
///     Tooltip::new().child("Redo").child(Keycap::new("z", Key::char('z')))
/// })
/// ```
///
/// The window's root view must be a `gpui_kit::base::Root`; in any other window
/// nothing shows. Whatever covers part of a window should
/// `.occlude()`, or elements behind it show theirs through it. Inside a
/// tooltip, only the content shows, never a second tooltip.
pub trait WithTooltip: IntoElement + Sized {
    /// `id` must be unique among its siblings, like any GPUI id.
    fn with_tooltip(self, id: impl Into<ElementId>, content: impl TooltipContent) -> Trigger {
        Trigger {
            id: id.into(),
            child: self.into_any_element(),
            content: Rc::new(content),
        }
    }
}

impl<E: IntoElement> WithTooltip for E {}

/// An element with a tooltip, from [`WithTooltip::with_tooltip`].
pub struct Trigger {
    id: ElementId,
    child: AnyElement,
    content: Rc<dyn TooltipContent>,
}

/// Lays out as its child, and only watches the pointer and focus.
impl Element for Trigger {
    type RequestLayoutState = ();
    /// Nothing inside an open tooltip, where it is only its child.
    type PrepaintState = Option<(Rc<Live>, Hitbox)>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        if layer::in_tooltip(window, cx) {
            self.child.prepaint(window, cx);
            return None;
        }
        let id = id.expect("a trigger has an id");
        let live = window.with_element_state(id, |live: Option<Rc<Live>>, window| {
            let live = live.unwrap_or_else(|| Live::new(id.len(), window, cx));
            (live.clone(), live)
        });
        // Marks the child's focus as inside this element. Unlike
        // `track_focus`, a click doesn't focus it.
        window.set_focus_handle(&live.focus, cx);
        let visible = bounds.intersect(&window.content_mask().bounds);
        live.update(visible, self.content.clone(), window, cx);
        self.child.prepaint(window, cx);
        // In front of the child, which may occlude what is behind it. This one
        // hides nothing from the child.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        Some((live, hitbox))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let Some((live, hitbox)) = state else {
            return;
        };
        window.on_mouse_event({
            let (live, hitbox) = (live.clone(), hitbox.clone());
            move |_: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() {
                    let hovered = hitbox.is_hovered(window) && !cx.has_active_drag();
                    live.set_hovered(hovered, window, cx);
                }
            }
        });
        window.on_mouse_event({
            let live = live.clone();
            move |_: &MouseExitEvent, phase, window, cx| {
                if phase.bubble() {
                    live.set_hovered(false, window, cx);
                }
            }
        });
    }
}

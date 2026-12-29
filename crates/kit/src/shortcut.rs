use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, prelude::FluentBuilder as _, px,
};
use smallvec::SmallVec;

use crate::{
    ActiveTheme,
    interaction::{Focus, InteractionStyles as _},
};

#[cfg(feature = "stories")]
pub(crate) mod stories;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Inset around the keycaps, so the hover fill and recording edge frame them.
const INSET: f32 = 3.;

/// A shortcut that can be changed: its keycaps are the children, and a
/// click, Return or Space asks to record a new one. While `recording`, it
/// edges itself in the accent; pass the prompt as its child then. Controlled: the
/// caller keeps whether it records and what keys it shows.
///
/// `Shortcut::new("left").label("Left half shortcut").child(Keycap::hyper("h")).on_click(…)`
#[derive(IntoElement)]
pub struct Shortcut {
    id: ElementId,
    recording: bool,
    label: Option<SharedString>,
    focus: Option<FocusHandle>,
    children: SmallVec<[AnyElement; 2]>,
    on_click: Option<ClickHandler>,
}

impl Shortcut {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            recording: false,
            label: None,
            focus: None,
            children: SmallVec::new(),
            on_click: None,
        }
    }

    /// Waiting for the new shortcut: an accent edge and fill.
    pub fn recording(mut self, recording: bool) -> Self {
        self.recording = recording;
        self
    }

    /// Accessible name, such as "Left half shortcut". Keycaps read as their
    /// keys, so name what the shortcut does.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A handle the caller keeps, to know when this has focus. Without one it
    /// keeps its own.
    pub fn focus_handle(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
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

impl ParentElement for Shortcut {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Shortcut {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = match self.focus {
            Some(handle) => Focus::on(handle, window),
            None => Focus::of(&self.id, window, cx),
        };
        let t = cx.theme();
        let c = t.colors;
        let recording = self.recording;
        gpui_kit::base::Button::new(self.id)
            .track_focus(&focus.handle)
            .when_some(self.label, |b, l| b.accessibility_label(l))
            .when_some(self.on_click, |b, f| {
                b.on_click(move |e, w, cx| f(e, w, cx))
            })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .p(px(INSET))
            // Text, the prompt, needs room from the edge; keycaps don't.
            .when(recording, |b| b.px(t.space.sm))
            .min_h(px(24. + INSET * 2. + 2.))
            .rounded(t.radius.md)
            .border_1()
            .border_color(if recording {
                c.accent
            } else {
                gpui_kit::transparent_black()
            })
            .when(recording, |b| b.bg(c.accent_soft))
            .when(!recording, |b| b.hover_style(|s| s.bg(c.surface_raised)))
            .cursor_pointer()
            .font_family(t.fonts.ui.clone())
            .text_size(t.text.small)
            .text_color(if recording { c.text } else { c.text_muted })
            .children(self.children)
            .children(focus.ring(t.radius.md, px(1.), cx))
    }
}

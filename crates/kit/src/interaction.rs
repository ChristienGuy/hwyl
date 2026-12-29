//! Hover, press and focus for kit components.
//!
//! Components use these instead of GPUI's `hover`, `active` and
//! `focus_visible`, so a story can draw a state without a pointer or keyboard
//! (GPUI has no public way to force one).
//!
//! A real hover draws over a `gpui-base` control's `styles` (checked,
//! disabled); a forced one draws under them. Where both set the same property,
//! give `hover_style` only to the controls it is for.

use gpui_kit::{
    App, Div, ElementId, Entity, FocusHandle, InteractiveElement, MouseButton, Pixels,
    StyleRefinement, Styled, Window, div, px,
};

use crate::ActiveTheme as _;

#[cfg(feature = "stories")]
use crate::stories::{State, is_forced};

pub(crate) trait InteractionStyles: Styled + Sized {
    fn hover_style(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self
    where
        Self: InteractiveElement,
    {
        let style = f(StyleRefinement::default());
        // A pressed control is under the pointer, so it is hovered too.
        #[cfg(feature = "stories")]
        if is_forced(State::Hover) || is_forced(State::Pressed) {
            return refined(self, &style);
        }
        self.hover(|_| style)
    }

    /// The same, while the pointer is over the parent marked `group(name)`.
    fn group_hover_style(
        self,
        name: &'static str,
        f: impl FnOnce(StyleRefinement) -> StyleRefinement,
    ) -> Self
    where
        Self: InteractiveElement,
    {
        #[cfg(feature = "stories")]
        if is_forced(State::Hover) || is_forced(State::Pressed) {
            return refined(self, &f(StyleRefinement::default()));
        }
        self.group_hover(name, f)
    }
}

impl<E: Styled> InteractionStyles for E {}

#[cfg(feature = "stories")]
fn refined<E: Styled>(mut element: E, style: &StyleRefinement) -> E {
    use gpui_kit::Refineable as _;
    element.style().refine(style);
    element
}

/// Whether the mouse button went down on a control and is still held.
pub(crate) struct Press {
    held: Entity<bool>,
    pub is_held: bool,
}

impl Press {
    /// Kept across frames under `id`; pass the control to [`Self::track`].
    pub fn of(id: &ElementId, window: &mut Window, cx: &mut App) -> Self {
        let held = window.use_keyed_state((id.clone(), "press"), cx, |_, _| false);
        let is_held = *held.read(cx);
        #[cfg(feature = "stories")]
        let is_held = is_held || is_forced(State::Pressed);
        Self { held, is_held }
    }

    pub fn track<E: InteractiveElement>(&self, control: E) -> E {
        let set = |to: bool| {
            let held = self.held.clone();
            move |cx: &mut App| {
                if *held.read(cx) != to {
                    held.write(cx, to);
                }
            }
        };
        let (down, up, left_out, right_out) = (set(true), set(false), set(false), set(false));
        control
            .on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
            // Any button, as macOS ends a press as a right one if Ctrl went
            // down meanwhile. Captured, so no handler can keep it from here.
            .capture_any_mouse_up(move |_, _, cx| up(cx))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| left_out(cx))
            .on_mouse_up_out(MouseButton::Right, move |_, _, cx| right_out(cx))
    }
}

/// Width of the focus ring, and the gap that keeps it apart from the
/// control's own fill.
const RING: Pixels = px(2.);
const RING_GAP: Pixels = px(2.);

/// A control's focus handle, and whether the keyboard put focus there.
pub(crate) struct Focus {
    pub handle: FocusHandle,
    visible: bool,
}

impl Focus {
    /// The handle is kept across frames under `id`; pass it to `track_focus`.
    pub fn of(id: &ElementId, window: &mut Window, cx: &mut App) -> Self {
        let handle = window
            .use_keyed_state((id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        Self::on(handle, window)
    }

    /// The same, with a handle the caller keeps.
    pub fn on(handle: FocusHandle, window: &Window) -> Self {
        let visible = handle.is_focused(window) && window.last_input_was_keyboard();
        #[cfg(feature = "stories")]
        let visible = visible || is_forced(State::Focus);
        Self { handle, visible }
    }

    /// The ring, as a child of a `relative()` control with this corner radius
    /// and border. A spread shadow would fill see-through controls: GPUI paints
    /// shadows under the whole element.
    pub fn ring(&self, radius: Pixels, border: Pixels, cx: &App) -> Option<Div> {
        self.visible.then(|| {
            let outset = RING + RING_GAP;
            div()
                .debug_selector(|| "focus-ring".into())
                .absolute()
                .inset(-(outset + border))
                .rounded(radius + outset)
                .border(RING)
                .border_color(cx.theme().colors.accent)
        })
    }
}

#[cfg(all(test, feature = "stories"))]
mod tests {
    use gpui_kit::{Styled as _, div};

    use super::InteractionStyles as _;
    use crate::stories::{State, with_forced};

    /// Opacity the element draws with when nothing touches it.
    fn resting_opacity(state: State) -> Option<f32> {
        with_forced(state, || {
            div().hover_style(|s| s.opacity(0.1)).style().opacity
        })
    }

    #[test]
    fn only_the_forced_state_shows() {
        assert_eq!(resting_opacity(State::Default), None);
        assert_eq!(resting_opacity(State::Hover), Some(0.1));
        // A pressed control is under the pointer.
        assert_eq!(resting_opacity(State::Pressed), Some(0.1));
        assert_eq!(resting_opacity(State::Disabled), None);
    }
}

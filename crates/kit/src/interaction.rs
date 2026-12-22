//! Hover, pressed and focus styles for kit components.
//!
//! Components set these instead of GPUI's `hover` / `active` /
//! `focus_visible`, so a story can draw a state without a pointer or keyboard
//! (GPUI has no public way to force one). Without the `stories` feature they
//! are exactly the GPUI calls.

use gpui::{InteractiveElement, StatefulInteractiveElement, StyleRefinement, Styled};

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

    /// Set after [`Self::hover_style`]: pressed layers on top of hover.
    fn pressed_style(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self
    where
        Self: StatefulInteractiveElement,
    {
        let style = f(StyleRefinement::default());
        #[cfg(feature = "stories")]
        if is_forced(State::Pressed) {
            return refined(self, &style);
        }
        self.active(|_| style)
    }

    /// Keyboard focus only, as `focus_visible`.
    fn focus_style(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self
    where
        Self: InteractiveElement,
    {
        let style = f(StyleRefinement::default());
        #[cfg(feature = "stories")]
        if is_forced(State::Focus) {
            return refined(self, &style);
        }
        self.focus_visible(|_| style)
    }
}

impl<E: Styled> InteractionStyles for E {}

#[cfg(feature = "stories")]
fn refined<E: Styled>(mut element: E, style: &StyleRefinement) -> E {
    use gpui::Refineable as _;
    element.style().refine(style);
    element
}

#[cfg(all(test, feature = "stories"))]
mod tests {
    use gpui::{InteractiveElement as _, Styled as _, div};

    use super::InteractionStyles as _;
    use crate::stories::{State, with_forced};

    /// Opacity the element draws with when nothing touches it.
    fn resting_opacity(state: State) -> Option<f32> {
        with_forced(state, || {
            div()
                .id("x")
                .hover_style(|s| s.opacity(0.1))
                .pressed_style(|s| s.opacity(0.2))
                .focus_style(|s| s.opacity(0.3))
                .style()
                .opacity
        })
    }

    #[test]
    fn only_the_forced_state_shows() {
        assert_eq!(resting_opacity(State::Default), None);
        assert_eq!(resting_opacity(State::Hover), Some(0.1));
        assert_eq!(resting_opacity(State::Pressed), Some(0.2));
        assert_eq!(resting_opacity(State::Focus), Some(0.3));
        assert_eq!(resting_opacity(State::Disabled), None);
    }
}

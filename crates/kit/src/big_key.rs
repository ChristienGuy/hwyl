use std::time::Duration;

use gpui_kit::base::{Transition, transition};
use gpui_kit::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderOnce, Role, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::{
    ActiveTheme as _, Key,
    keycap::{blend, setting},
};

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// As tall as it is, a key is this wide; Caps Lock is wider, as on a keyboard.
const SIZE: Pixels = px(92.);
const CAPS_WIDTH: Pixels = px(196.);
const RADIUS: Pixels = px(20.);
/// A keycap's legend, grown with the key.
const LEGEND: f32 = 2.9;
/// How much of its size a key loses while pressed.
const PRESS: f32 = 0.03;
/// How far a pressed Caps Lock is filled with its own colour.
const LIT: f32 = 0.16;

/// Caps Lock's words, and the ✦ at its other end.
const WORDS: Pixels = px(16.);
const STAR: Pixels = px(42.);
const STAR_WIDTH: Pixels = px(44.);
const CAPS_PAD: Pixels = px(24.);

/// A key as big as a real one, to be told to press. It shows each press.
///
/// `BigKey::caps_lock("caps")` then `BigKey::new("key", Key::LEFT)`.
#[derive(IntoElement)]
pub struct BigKey {
    id: ElementId,
    key: Key,
    pressed: bool,
    learned: bool,
}

impl BigKey {
    pub fn new(id: impl Into<ElementId>, key: Key) -> Self {
        Self {
            id: id.into(),
            key,
            pressed: false,
            learned: false,
        }
    }

    /// Caps Lock, with its name and the ✦ that stands for it.
    pub fn caps_lock(id: impl Into<ElementId>) -> Self {
        Self::new(id, Key::HYPER)
    }

    /// Someone is holding it down.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// Caps Lock only: its name goes and the ✦ takes its place, as keycaps
    /// show it everywhere else.
    pub fn learned(mut self, learned: bool) -> Self {
        self.learned = learned;
        self
    }
}

impl RenderOnce for BigKey {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = cx.theme().motion;
        let is_caps = self.key == Key::HYPER;
        // Down at once, as a button: the quickest tap shows.
        let time = if self.pressed {
            Duration::ZERO
        } else {
            motion.slide
        };
        let mut moved = |part: &'static str, on: bool, time| -> f32 {
            let to = if on { 1. } else { 0. };
            let id = ElementId::from((self.id.clone(), part));
            transition(id, to, Transition::new(time), window, cx)
        };
        let down = moved("press", self.pressed, time);
        let learned = moved("learned", self.learned, motion.fade);
        let t = cx.theme();
        let c = t.colors;
        let width = if is_caps { CAPS_WIDTH } else { SIZE };
        let (edge, bg) = if is_caps {
            (
                blend(c.coral.opacity(0.45), c.coral, down),
                blend(c.background, c.background.blend(c.coral.opacity(LIT)), down),
            )
        } else {
            (c.border_strong, blend(c.background, c.surface_raised, down))
        };
        let lost = SIZE * (PRESS / 2. * down);
        // Inside the key, which keeps its size: nothing around it moves.
        let fill = div()
            .debug_selector(|| "big-key-fill".into())
            .absolute()
            .inset(lost)
            .rounded(RADIUS)
            .border_1()
            .border_color(edge)
            .bg(bg);
        let key = div()
            .id(self.id.clone())
            .role(Role::Label)
            // Like a keycap: macOS reads a label's value.
            .aria_value(self.key.name().clone())
            .relative()
            .flex_none()
            .w(width)
            .h(SIZE)
            .flex()
            .items_center()
            .child(fill);
        if is_caps {
            let (start, end) = (
                CAPS_WIDTH - CAPS_PAD - STAR_WIDTH,
                (CAPS_WIDTH - STAR_WIDTH) / 2.,
            );
            return key
                .child(
                    div()
                        .absolute()
                        .left(CAPS_PAD)
                        .opacity(1. - learned)
                        .font_family(t.fonts.ui.clone())
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(WORDS)
                        .text_color(c.text)
                        .child("caps lock"),
                )
                .child(
                    div()
                        .debug_selector(|| "big-key-star".into())
                        .absolute()
                        .left(start + (end - start) * learned)
                        .w(STAR_WIDTH)
                        .flex()
                        .justify_center()
                        .font_family(t.fonts.ui.clone())
                        .text_size(STAR)
                        .line_height(STAR)
                        .text_color(c.coral)
                        .child("✦"),
                );
        }
        let s = setting(&self.key);
        let size = px(s.size * LEGEND);
        key.justify_center().child(
            div()
                .font_family(if s.mono {
                    t.fonts.mono.clone()
                } else {
                    t.fonts.ui.clone()
                })
                .text_size(size)
                .line_height(size)
                .text_color(c.text)
                .relative()
                .top(px(s.nudge_y * LEGEND))
                .child(self.key.glyph().clone()),
        )
    }
}

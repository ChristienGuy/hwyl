use gpui_kit::base::{Transition, transition};
use gpui_kit::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, Rgba,
    Role, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};

use crate::{ActiveTheme, WithTooltip as _};

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// Every keycap is this square, whatever its legend.
const SIZE: f32 = 24.;

/// What a key is: a one-glyph legend and the full name for tooltips and
/// screen readers. Platform key tables build these with [`Key::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    glyph: SharedString,
    name: SharedString,
}

macro_rules! keys {
    ($($(#[$doc:meta])* $id:ident = $glyph:literal, $name:literal;)*) => {
        $( $(#[$doc])* pub const $id: Key = Key::fixed($glyph, $name); )*
        /// Every named (non-character) key, for the Keycap page and tests.
        pub const NAMED: &[Key] = &[$(Key::$id),*];
    };
}

impl Key {
    pub fn new(glyph: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            glyph: glyph.into(),
            name: name.into(),
        }
    }

    const fn fixed(glyph: &'static str, name: &'static str) -> Self {
        Self {
            glyph: SharedString::new_static(glyph),
            name: SharedString::new_static(name),
        }
    }

    keys! {
        LEFT = "←", "Left Arrow";
        RIGHT = "→", "Right Arrow";
        UP = "↑", "Up Arrow";
        DOWN = "↓", "Down Arrow";
        SPACE = "␣", "Space";
        RETURN = "⏎", "Return";
        TAB = "⇥", "Tab";
        DELETE = "⌫", "Delete";
        FORWARD_DELETE = "⌦", "Forward Delete";
        ESCAPE = "⎋", "Escape";
        PAGE_UP = "⇞", "Page Up";
        PAGE_DOWN = "⇟", "Page Down";
        HOME = "↖", "Home";
        END = "↘", "End";
        /// Caps Lock, remapped to Hyper.
        HYPER = "✦", "Hyper (Caps Lock)";
    }

    /// `F1`…`F20`, drawn smaller to fit the square.
    pub fn function(n: u8) -> Self {
        let label = SharedString::from(format!("F{n}"));
        Self::new(label.clone(), label)
    }

    /// A character key: letters show upper case, unless that takes two (`ß`);
    /// punctuation is named.
    pub fn char(ch: char) -> Self {
        let mut upper = ch.to_uppercase().to_string();
        if upper.chars().count() > 1 {
            upper = ch.into();
        }
        let name = match ch {
            '[' => "Left Bracket",
            ']' => "Right Bracket",
            ';' => "Semicolon",
            '\'' => "Quote",
            ',' => "Comma",
            '.' => "Period",
            '/' => "Slash",
            '\\' => "Backslash",
            '`' => "Backtick",
            '-' => "Minus",
            '=' => "Equals",
            _ => return Self::new(upper.clone(), upper),
        };
        Self::new(upper, name)
    }

    pub fn glyph(&self) -> &SharedString {
        &self.glyph
    }

    pub fn name(&self) -> &SharedString {
        &self.name
    }

    /// Multi-character legends (F-keys) need a smaller size to fit.
    fn is_compact(&self) -> bool {
        self.glyph.chars().count() > 1
    }
}

/// How each legend is set: font, size and an optical nudge (y, in points).
/// Symbols use the UI font.
pub(crate) struct Setting {
    pub mono: bool,
    pub size: f32,
    pub nudge_y: f32,
}

pub(crate) fn setting(key: &Key) -> Setting {
    let (mono, size, nudge_y) = match key.glyph.as_ref() {
        "←" | "→" | "↑" | "↓" | "↖" | "↘" => (false, 13., 0.),
        // ␣ draws on the baseline; lift it to the middle.
        "␣" => (false, 13., -3.5),
        "⏎" => (false, 13., 1.),
        "⇥" | "⌫" | "⌦" | "⎋" | "⇞" | "⇟" | "✦" => (false, 13., 0.),
        // Caps and digits sit above the line box's centre (room for descenders).
        _ if key.is_compact() => (true, 9., 0.5),
        _ => (true, 12., 0.75),
    };
    Setting {
        mono,
        size,
        nudge_y,
    }
}

/// A fixed-size square key with a one-glyph legend. Hovering shows the key's
/// full name in a [`crate::Tooltip`]; the same name is its accessible label.
///
/// `Keycap::hyper("hyper")` then `Keycap::new("key", Key::LEFT)`.
#[derive(IntoElement)]
pub struct Keycap {
    id: ElementId,
    /// `None`: the dashed "Record" cap of a shortcut with no key.
    key: Option<Key>,
    highlighted: bool,
}

impl Keycap {
    pub fn new(id: impl Into<ElementId>, key: Key) -> Self {
        Self {
            id: id.into(),
            key: Some(key),
            highlighted: false,
        }
    }

    /// The Hyper key (Caps Lock): a coral ✦.
    pub fn hyper(id: impl Into<ElementId>) -> Self {
        Self::new(id, Key::HYPER)
    }

    /// Where a shortcut has no key: a dashed cap reading "Record".
    pub fn record(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            key: None,
            highlighted: false,
        }
    }

    /// Tinted in the accent, as just after the shortcut was saved. Fades in and out.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }
}

/// How far a keycap is tinted, 0 to 1, fading (`fade`) towards `highlighted`.
pub(crate) fn tint(id: ElementId, highlighted: bool, window: &mut Window, cx: &mut App) -> f32 {
    let fade = Transition::new(cx.theme().motion.fade);
    let target = if highlighted { 1. } else { 0. };
    transition((id, "tint"), target, fade, window, cx)
}

/// `from` blended towards `to`; exactly each at 0 and 1.
pub(crate) fn blend(from: Hsla, to: Hsla, amount: f32) -> Hsla {
    if amount <= 0. {
        return from;
    }
    if amount >= 1. {
        return to;
    }
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let mix = |x: f32, y: f32| x + (y - x) * amount;
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
    .into()
}

impl RenderOnce for Keycap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(key) = self.key else {
            let t = cx.theme();
            return div()
                .id(self.id)
                .role(Role::Label)
                .aria_value(SharedString::new_static("No shortcut"))
                .flex_none()
                .h(px(SIZE))
                .px(t.space.sm)
                .flex()
                .items_center()
                .rounded(t.radius.sm)
                .border_1()
                .border_dashed()
                .border_color(t.colors.border_strong)
                .text_color(t.colors.text_muted)
                .font_family(t.fonts.ui.clone())
                .text_size(t.text.small)
                .child("Record")
                .into_any_element();
        };
        let tint = tint(self.id.clone(), self.highlighted, window, cx);
        let t = cx.theme();
        let c = t.colors;
        let hyper = key == Key::HYPER;
        let s = setting(&key);
        let name = key.name.clone();
        let (border, text) = if hyper {
            (c.coral.opacity(0.45), c.coral)
        } else {
            (c.border_strong, c.text)
        };
        div()
            .id(self.id.clone())
            .role(Role::Label)
            // As GPUI's own text does: macOS reads a label's value.
            .aria_value(name.clone())
            .flex_none()
            .size(px(SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(t.radius.sm)
            .border_1()
            .border_color(blend(border, c.accent, tint))
            .bg(c.accent_soft.opacity(tint))
            .text_color(blend(text, c.accent, tint))
            .child(
                div()
                    .font_family(if s.mono {
                        t.fonts.mono.clone()
                    } else {
                        t.fonts.ui.clone()
                    })
                    .text_size(px(s.size))
                    .line_height(px(s.size))
                    .relative()
                    .top(px(s.nudge_y))
                    .child(key.glyph),
            )
            .with_tooltip(self.id, name)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_glyph_is_one_char() {
        for key in Key::NAMED {
            assert_eq!(key.glyph.chars().count(), 1, "{}", key.name);
            assert!(!key.is_compact());
        }
    }

    #[test]
    fn char_keys() {
        assert_eq!(Key::char('t'), Key::new("T", "T"));
        assert_eq!(Key::char('é'), Key::new("É", "É"));
        assert_eq!(Key::char('ß'), Key::new("ß", "ß"));
        assert_eq!(Key::char('7'), Key::new("7", "7"));
        assert_eq!(Key::char('['), Key::new("[", "Left Bracket"));
    }

    #[test]
    fn function_keys_are_compact() {
        let f12 = Key::function(12);
        assert_eq!(f12.name().as_ref(), "F12");
        assert!(f12.is_compact());
    }
}

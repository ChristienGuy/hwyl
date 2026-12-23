use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::{Key, Keycap};
use crate::stories::{Page, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "Keycap",
        "One key of a shortcut, always the same square. Hovering shows the key's full name, \
         which screen readers get too.",
    )
    .not_for("something to click", "Button")
    .not_for("a shortcut someone can change", "Shortcut")
    .moves(
        "The key never moves. Highlighted, its violet tint fades in and out (`fade`). Its name \
         fades in like any tooltip.",
    )
    .child(Story::new(
        "Shortcut",
        example! {
            div().flex().gap(px(4.))
                .child(Keycap::hyper("hyper"))
                .child(Keycap::new("left", Key::LEFT)),
        },
    ))
    .child(Story::new(
        "Named keys",
        example! {
            div().flex().flex_wrap().gap(px(6.)).children(
                Key::NAMED.iter().enumerate()
                    .map(|(ix, key)| Keycap::new(ix, key.clone())),
            ),
        },
    ))
    .child(Story::new(
        "Characters and F-keys",
        example! {
            Keycap::new("t", Key::char('t')),
            Keycap::new("7", Key::char('7')),
            Keycap::new("bracket", Key::char('[')),
            Keycap::new("f1", Key::function(1)),
            Keycap::new("f20", Key::function(20)),
        },
    ))
    .child(Story::new(
        "Other layouts",
        example! {
            Keycap::new("w", Key::char('w')),
            Keycap::new("e", Key::char('é')),
            // Its upper case is two letters, so it stays as it is.
            Keycap::new("eszett", Key::char('ß')),
            Keycap::new("ya", Key::char('я')),
            Keycap::new("kanji", Key::char('漢')),
        },
    ))
    .child(Story::new(
        "Highlighted",
        example! { |window, cx|
            {
                let saved = window.use_state(cx, |_, _| true);
                let on = *saved.read(cx);
                div().flex().items_center().gap(px(8.))
                    // Just saved: on for about a second, then off again.
                    .child(Keycap::hyper("hyper").highlighted(on))
                    .child(Keycap::new("key", Key::char('t')).highlighted(on))
                    .child(
                        crate::Button::ghost("again")
                            .child(if on { "Fade back" } else { "Save" })
                            .on_click(move |_, _, cx| saved.write(cx, !on)),
                    )
            },
        },
    ))
    .child(Story::new(
        "No key",
        example! {
            // A shortcut with no key, in a `Shortcut`.
            Keycap::record("record"),
        },
    ))
}

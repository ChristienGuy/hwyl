use gpui::{ParentElement as _, Styled as _, div, px};

use super::{Key, Keycap};
use crate::stories::{Page, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "Keycap",
        "One key of a shortcut, always the same square. Hovering shows the key's full name, \
         which screen readers get too. Not a button: it shows a key, it doesn't press one.",
    )
    .moves("The key never moves, as it never changes. Its name fades in like any tooltip.")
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
}

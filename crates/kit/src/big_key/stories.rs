use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::BigKey;
use crate::stories::{Page, Story, example};
use crate::{Button, Key};

pub(crate) fn page() -> Page {
    Page::new(
        "BigKey",
        "A key as big as the real one, for telling someone to press it. It follows the \
         keyboard: give it `pressed` while the real key is down.",
    )
    .not_for("showing which keys a shortcut has", "Keycap")
    .not_for("something to click", "Button")
    .moves(
        "Pressed, it shrinks and fills at once, and eases back when let go (`slide`). Once \
         `learned`, Caps Lock's name goes and its ✦ slides to the middle (`fade`).",
    )
    .child(Story::new(
        "To press",
        example! {
            div().flex().gap(px(16.))
                .child(BigKey::caps_lock("caps"))
                .child(BigKey::new("left", Key::LEFT)),
        },
    ))
    .child(Story::new(
        "Pressed",
        example! {
            div().flex().gap(px(16.))
                .child(BigKey::caps_lock("caps").pressed(true))
                .child(BigKey::new("left", Key::LEFT).pressed(true)),
        },
    ))
    .child(Story::new(
        "Learned",
        example! { |window, cx|
            {
                let learned = window.use_state(cx, |_, _| true);
                let on = *learned.read(cx);
                div().flex().items_center().gap(px(16.))
                    // From the first time it worked.
                    .child(BigKey::caps_lock("caps").learned(on))
                    .child(BigKey::new("right", Key::RIGHT))
                    .child(
                        Button::ghost("again")
                            .child(if on { "Forget" } else { "Learn" })
                            .on_click(move |_, _, cx| learned.write(cx, !on)),
                    )
            },
        },
    ))
    .child(Story::new(
        "Other keys",
        example! {
            BigKey::new("h", Key::char('h')),
            BigKey::new("bracket", Key::char('[')),
            BigKey::new("return", Key::RETURN),
            BigKey::new("space", Key::SPACE),
            BigKey::new("f20", Key::function(20)),
            BigKey::new("kanji", Key::char('漢')),
        },
    ))
}

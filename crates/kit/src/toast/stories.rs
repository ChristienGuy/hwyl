use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::{Toast, show_toast};
use crate::{
    Button, Key, Keycap,
    stories::{Page, State, States, Story, example},
};

const TOAST_STATES: &[State] = &[State::Default, State::Hover, State::Pressed, State::Focus];

pub(crate) fn page() -> Page {
    Page::new(
        "Toast",
        "Says what just happened, at the bottom of the window, then goes after six seconds: a \
         change made somewhere the eye isn't, with a way to undo it. One at a time; a new one \
         replaces it. The pointer on it, or focus on its action (reached with Tab), holds it open. \
         Screen readers read it out when it appears.",
    )
    .not_for(
        "anything that stays true, like an unbound shortcut",
        "a mark on the thing itself",
    )
    .not_for("a question that needs an answer", "a Button in the view")
    .moves(
        "Fades in and rises (`enter`), fades out where it is (`fade`). With Reduce Motion it \
         appears and goes at once.",
    )
    .child(Story::new(
        "In a window",
        example! {
            Button::outline("show").child("Show a toast").on_click(|_, window, cx| {
                let toast = || Toast::new("saved").child("Shortcut saved");
                show_toast(window, cx, toast, |_| {});
            }),
        },
    ))
    .child(Story::new(
        "Message",
        example! {
            // Drawn on its own to show the look. Use `show_toast` instead.
            Toast::new("not-saved").child("Not saved: config.toml has an error"),
        },
    ))
    .child(Story::new(
        "Action",
        example! {
            // Clicking the action also closes the toast.
            Toast::new("moved")
                .child("Moved")
                .child(Keycap::hyper("hyper"))
                .child(Keycap::new("key", Key::LEFT))
                .child("from Left half")
                .action("Undo", |_, _| {}),
        },
    ))
    // Its action can't be turned off, so it has no Disabled.
    .child(States::new(TOAST_STATES).row("Action", |_| {
        Toast::new("moved").child("Moved").action("Undo", |_, _| {})
    }))
    .child(Story::new(
        "Long message",
        example! {
            // One line: past its widest, the message ends in "…".
            div().w(px(520.)).flex().flex_col().items_start().gap(px(12.))
                .child(
                    Toast::new("long")
                        .child("Not saved: config.toml has an error on line 12, near \"maximise\"")
                        .action("Open config.toml", |_, _| {}),
                )
                .child(
                    Toast::new("long-keys")
                        .child("Moved")
                        .child(Keycap::hyper("hyper"))
                        .child(Keycap::new("key", Key::PAGE_DOWN))
                        .child("from Move to the next display and centre it"),
                ),
        },
    ))
}

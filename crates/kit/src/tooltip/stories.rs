use gpui::{ParentElement as _, Styled as _, div, px};

use super::{Tooltip, WithTooltip as _};
use crate::{
    Button, Key, Keycap, Status, StatusDot,
    stories::{Page, Story, example},
};

pub(crate) fn page() -> Page {
    Page::new(
        "Tooltip",
        "A hint on any element, after half a second's hover. Neighbours then show theirs at \
         once. Keyboard and screen reader users don't get it, so never the only place \
         something is said.",
    )
    .child(Story::new(
        "On any element",
        example! {
            Button::outline("undo").child("Undo")
                .with_tooltip("undo-tip", "Put the window back"),
            // Still says why when the button can't be pressed.
            Button::primary("save").disabled(true).child("Save")
                .with_tooltip("save-tip", "Nothing has changed"),
            StatusDot::new(Status::Warn)
                .with_tooltip("status-tip", "Needs approval"),
            "Plain text"
                .with_tooltip("text-tip", "No wrapper needed"),
        },
    ))
    .child(Story::new(
        "Composed content",
        example! {
            // A closure, as an open tooltip is drawn again on every frame.
            Button::outline("left").child("Left half")
                .with_tooltip("left-tip", || {
                    Tooltip::new()
                        .child("Move left")
                        .child(Keycap::hyper("hyper"))
                        .child(Keycap::new("key", Key::LEFT))
                }),
        },
    ))
    .child(Story::new(
        "Surface",
        example! {
            // Drawn on its own to show the look. Use `with_tooltip` instead.
            Tooltip::new().child("Left Arrow"),
            Tooltip::new()
                .child("Move left")
                .child(Keycap::hyper("hyper"))
                .child(Keycap::new("key", Key::LEFT)),
        },
    ))
    .child(Story::new(
        "Long text",
        example! {
            // One line unless a child sets a width.
            Tooltip::new().child(
                div().w(px(220.)).whitespace_normal()
                    .child("Helm needs Input Monitoring to see Caps Lock. Turn it on in System Settings."),
            ),
        },
    ))
}

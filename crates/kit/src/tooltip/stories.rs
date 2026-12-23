use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::{Tooltip, WithTooltip as _};
use crate::{
    Button, Key, Keycap, Status, StatusDot,
    stories::{Page, Story, example},
};

pub(crate) fn page() -> Page {
    Page::new(
        "Tooltip",
        "A hint on any element: above it, or below when there is no room. Hovering waits half a \
         second, then neighbours show theirs at once. Reaching a control with Tab shows it \
         straight away, and Escape hides it. Text and dots take no focus, so theirs needs a \
         pointer. A screen reader may miss it.",
    )
    .not_for("anything people must know", "text on the page")
    .moves(
        "The first one fades in and rises (`enter`). Neighbours, keyboard focus and closing \
         are instant.",
    )
    .child(Story::new(
        "On any element",
        example! {
            Button::outline("undo").child("Undo")
                .with_tooltip("undo-tip", "Put the window back"),
            // Works on a button that can't be pressed.
            Button::primary("save").disabled(true).child("Save")
                .with_tooltip("save-tip", "Nothing has changed"),
            // The text says what is wrong; the tooltip only adds to it.
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new("status", Status::Warn))
                .child("Needs approval")
                .with_tooltip("status-tip", "In System Settings, under Login Items"),
            "Plain text"
                .with_tooltip("text-tip", "No wrapper needed"),
        },
    ))
    .child(Story::new(
        "Composed content",
        example! {
            // A closure, as an open tooltip is built again on every frame.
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
            // One line, unless a child has a width and wraps.
            Tooltip::new().child(
                div().w(px(220.)).whitespace_normal()
                    .child("Helm needs Input Monitoring to see Caps Lock. Turn it on in System Settings."),
            ),
        },
    ))
}

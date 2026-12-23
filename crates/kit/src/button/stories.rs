use gpui::{ParentElement as _, Styled as _, div, px};

use super::{Button, ButtonSize};
use crate::stories::{Page, State, States, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "Button",
        "Primary for the one main action in a view, outline for the others, ghost for minor \
         ones such as Reset. For an on/off setting, use a toggle.",
    )
    .moves(
        "Shrinks to 98% at once when pressed, and eases back (`slide`). Its space and its \
         neighbours stay put.",
    )
    .child(Story::new(
        "Variants",
        example! {
            Button::primary("open").child("Open Settings"),
            Button::outline("allow").child("Allow…"),
            Button::ghost("reset").child("Reset"),
        },
    ))
    .child(Story::new(
        "Sizes",
        example! {
            Button::outline("medium").child("Allow…"),
            // Beside 12–14pt text, in a row or footer.
            Button::outline("small").size(ButtonSize::Small).child("Allow…"),
        },
    ))
    .child(
        States::new(State::ALL)
            .row("Primary", |state| {
                Button::primary("open")
                    .disabled(state.is_disabled())
                    .child("Open Settings")
            })
            .row("Outline", |state| {
                Button::outline("allow")
                    .disabled(state.is_disabled())
                    .child("Allow…")
            })
            .row("Ghost", |state| {
                Button::ghost("reset")
                    .disabled(state.is_disabled())
                    .child("Reset")
            })
            // At this width, smaller text on its own would lose a letter.
            .row("Cut off", |state| {
                div().w(px(103.)).child(
                    Button::outline("long")
                        .disabled(state.is_disabled())
                        .child("Open Input Monitoring Settings"),
                )
            }),
    )
    .child(Story::new(
        "Long label",
        example! {
            // Wider than the 180pt it is given.
            div().w(px(180.)).child(
                Button::outline("long").child("Open Input Monitoring Settings"),
            ),
        },
    ))
}

use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::Toggle;
use crate::stories::{Page, State, States, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "Toggle",
        "A setting that is on or off and applies at once. It draws no text, so put the \
         setting's name beside it and pass the same name to label for screen readers.",
    )
    .not_for("something that happens once", "Button")
    .moves("The knob slides across (`slide`), and stretches towards the other side while pressed.")
    .child(Story::new(
        "On and off",
        example! { |window, cx|
            {
                let on = window.use_state(cx, |_, _| true);
                div().flex().items_center().gap(px(8.))
                    .child(
                        Toggle::new("login")
                            .label("Launch at login")
                            .checked(*on.read(cx))
                            .on_change(move |now, _, cx| on.write(cx, now)),
                    )
                    .child("Launch at login")
            },
        },
    ))
    .child(
        States::new(&[
            State::Default,
            State::Pressed,
            State::Focus,
            State::Disabled,
        ])
        .row("On", |state| {
            Toggle::new("on")
                .label("On")
                .checked(true)
                .disabled(state.is_disabled())
        })
        .row("Off", |state| {
            Toggle::new("off")
                .label("Off")
                .disabled(state.is_disabled())
        }),
    )
}

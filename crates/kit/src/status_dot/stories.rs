use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::{Status, StatusDot};
use crate::{
    Button,
    stories::{Page, Story, example},
};

pub(crate) fn page() -> Page {
    Page::new(
        "StatusDot",
        "Whether something works, beside text that says so, as red and green look alike \
         to some people.",
    )
    .not_for("showing a status with no words", "a dot beside text")
    .moves("The colour fades when the status changes (`fade`).")
    .child(Story::new(
        "Statuses",
        example! {
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new("accessibility", Status::Ok))
                .child("Accessibility is on"),
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new("login", Status::Warn))
                .child("Launch at login needs approval"),
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new("input", Status::Error))
                .child("Input Monitoring is off"),
        },
    ))
    .child(Story::new(
        "Changing",
        example! { |window, cx|
            {
                // The id is what carries the fade from one status to the next.
                let on = window.use_state(cx, |_, _| false);
                let (status, text) = if *on.read(cx) {
                    (Status::Ok, "Input Monitoring is on")
                } else {
                    (Status::Error, "Input Monitoring is off")
                };
                div().flex().items_center().gap(px(8.))
                    .child(StatusDot::new("status", status))
                    .child(text)
                    .child(Button::outline("switch").child("Switch").on_click(move |_, _, cx| {
                        let now = !*on.read(cx);
                        on.write(cx, now);
                    }))
            },
        },
    ))
}

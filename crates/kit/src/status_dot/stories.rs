use gpui::{ParentElement as _, Styled as _, div, px};

use super::{Status, StatusDot};
use crate::stories::{Page, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "StatusDot",
        "Whether something works, beside text that says so. Never on its own: red and green \
         look alike to some people.",
    )
    .child(Story::new(
        "Statuses",
        example! {
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new(Status::Ok))
                .child("Accessibility is on"),
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new(Status::Warn))
                .child("Launch at login needs approval"),
            div().flex().items_center().gap(px(8.))
                .child(StatusDot::new(Status::Error))
                .child("Input Monitoring is off"),
        },
    ))
}

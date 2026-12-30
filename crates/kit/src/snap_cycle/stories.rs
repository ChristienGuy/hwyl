use gpui_kit::{
    InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
    px,
};

use super::SnapCycle;
use crate::Direction;
use crate::stories::{Page, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "SnapCycle",
        "A snap to one side whose shortcut gives another size each time it is pressed: ½, then \
         ⅓, then ⅔. Each dot is where the window's edge lands; the lit one is the size drawn. \
         A reminder, for people who have been told: it doesn't say to press again, except to \
         screen readers.",
    )
    .not_for("an action that does one thing", "MiniScreen")
    .moves(
        "The window's edge slides to each size once (`slide`) while `playing`, and the lit dot \
         goes with it. It shows a change of size, so it may move, but only when someone points \
         at it: rows at rest stay still. With Reduce Motion on, each size shows at once.",
    )
    .child(Story::new(
        "Sides",
        example! {
            SnapCycle::new("left", Direction::Left),
            SnapCycle::new("right", Direction::Right),
        },
    ))
    .child(Story::new(
        "In a row",
        example! { |window, cx|
            {
                // The whole row starts it: the drawing is small to aim at.
                let on = window.use_state(cx, |_, _| false);
                let playing = *on.read(cx);
                div().id("row").w(px(220.)).h(px(44.)).flex().items_center().gap(px(14.))
                    .on_hover(move |hovered, _, cx| on.write(cx, *hovered))
                    .child(SnapCycle::new("cycle", Direction::Left).playing(playing))
                    .child("Left half")
            },
        },
    ))
}

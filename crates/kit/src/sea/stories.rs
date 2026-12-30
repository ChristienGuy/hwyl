use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::Sea;
use crate::stories::{Page, Story, example};
use crate::{ActiveTheme as _, Button, Segmented};

pub(crate) fn page() -> Page {
    Page::new(
        "Sea",
        "The water in the onboarding window, with the paper boat. It fills whatever it is in, \
         as deep as you say. Keep words and controls above it: it is a picture, and only the \
         text afloat is read out.",
    )
    .not_for(
        "the settings window, or any window seen twice",
        "no decoration",
    )
    .not_for("progress", "words that say what to do next")
    .moves(
        "It finds a new depth with one bob, the boat glides to a new place, and a window that \
         jumps makes both slosh: springs, so no token times them. In one that is dragged the \
         boat only trails a little, if you say so with `carried`. Running out takes `drain`. \
         At rest nothing moves. With Reduce Motion on, all of it lands at once.",
    )
    .child(Story::new(
        "At rest",
        example! { |window, cx|
            div().w(px(480.)).h(px(260.)).border_1().border_color(cx.theme().colors.border)
                .child(
                    Sea::new("sea").depth(px(130.)).boat(0.57)
                        // True while someone drags the window.
                        .carried(false),
                ),
        },
    ))
    .child(Story::new(
        "Afloat",
        example! { |window, cx|
            {
                // The same water in a narrower box stands higher.
                let sizes = [("½", 240.), ("⅓", 160.), ("⅔", 320.)];
                let picked = window.use_state(cx, |_, _| 0);
                let (text, width) = sizes[*picked.read(cx)];
                div().flex().flex_col().items_start().gap(px(12.))
                    .child(
                        Segmented::new("size").option("½").option("⅓").option("⅔")
                            .selected(*picked.read(cx))
                            .on_select(move |ix, _, cx| picked.write(cx, ix)),
                    )
                    .child(
                        div().w(px(width)).h(px(300.))
                            .border_1().border_color(cx.theme().colors.border)
                            .child(
                                Sea::new("sea").depth(px(24000. / width)).boat(0.79)
                                    .floating(text, px(110.)),
                            ),
                    )
            },
        },
    ))
    .child(Story::new(
        "Running out",
        example! { |window, cx|
            {
                let out = window.use_state(cx, |_, _| false);
                let draining = *out.read(cx);
                div().flex().flex_col().items_start().gap(px(12.))
                    .child(
                        div().w(px(480.)).h(px(200.))
                            .border_1().border_color(cx.theme().colors.border)
                            .child(Sea::new("sea").depth(px(110.)).draining(draining)),
                    )
                    .child(
                        Button::outline("drain")
                            .child(if draining { "Fill" } else { "Drain" })
                            .on_click(move |_, _, cx| out.write(cx, !draining)),
                    )
            },
        },
    ))
}

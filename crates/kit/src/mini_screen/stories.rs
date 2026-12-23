use gpui_kit::{ParentElement as _, px, size};

use super::{Direction, DisplayMove, MiniScreen, Region};
use crate::{
    ActiveTheme as _,
    stories::{Page, Story, example},
};

pub(crate) fn mini_screen() -> Page {
    Page::new(
        "MiniScreen",
        "What an action does to a window, drawn on one display: the fill is where the window \
         goes, the dashes where it was or can go next. Teal for halves and thirds, violet for \
         whole-window actions.",
    )
    .not_for("a move to another display", "DisplayMove")
    .moves("Nothing moves. It shows the result, and lists hold many of them.")
    .child(Story::new(
        "Actions",
        example! { |window, cx|
            // Left half; pressing again goes on to thirds.
            MiniScreen::new()
                .accent(cx.theme().colors.teal)
                .region(Region::new(0., 0., 0.5, 1.))
                .ghost(Region::new(0., 0., 2. / 3., 1.)),
            // Maximise.
            MiniScreen::new().region(Region::FULL),
            // Restore.
            MiniScreen::new()
                .ghost(Region::FULL)
                .region(Region::new(0.3, 0.22, 0.48, 0.56)),
        },
    ))
    .child(Story::new(
        "Active",
        example! { |window, cx|
            // The display a window lands on, when two are shown.
            MiniScreen::new(),
            MiniScreen::new()
                .accent(cx.theme().colors.amber)
                .region(Region::FULL)
                .active(),
        },
    ))
    .child(Story::new(
        "Children",
        example! {
            // Centred, on top of any window.
            MiniScreen::new().child("1"),
            MiniScreen::new().active().child("2"),
        },
    ))
    .child(Story::new(
        "Sizes",
        example! { |window, cx|
            MiniScreen::new()
                .size(size(px(20.), px(13.)))
                .accent(cx.theme().colors.teal)
                .region(Region::new(0., 0., 1. / 3., 1.)),
            MiniScreen::new()
                .accent(cx.theme().colors.teal)
                .region(Region::new(0., 0., 1. / 3., 1.)),
            MiniScreen::new()
                .size(size(px(160.), px(100.)))
                .accent(cx.theme().colors.teal)
                .region(Region::new(0., 0., 1. / 3., 1.)),
            // Portrait.
            MiniScreen::new()
                .size(size(px(36.), px(56.)))
                .accent(cx.theme().colors.teal)
                .region(Region::new(0., 0., 1., 0.5)),
        },
    ))
}

pub(crate) fn display_move() -> Page {
    Page::new(
        "DisplayMove",
        "A window going to the display on its left or right. Always amber, so it reads apart \
         from moves within one display.",
    )
    .not_for("a move within one display", "MiniScreen")
    .moves("Nothing moves, as for a mini screen.")
    .child(Story::new(
        "Directions",
        example! {
            DisplayMove::new(Direction::Left),
            DisplayMove::new(Direction::Right),
        },
    ))
}

use super::Segmented;
use crate::stories::{Page, State, States, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "Segmented",
        "One choice from two to four short options, all visible. Arrow keys move the choice. \
         For on or off, use a toggle.",
    )
    .moves(
        "The fill slides to the option you click (`slide`). Arrow keys move it at once, \
         as they repeat.",
    )
    .child(Story::new(
        "Choice",
        example! { |window, cx|
            {
                let theme = window.use_state(cx, |_, _| 2);
                Segmented::new("theme")
                    .label("Theme")
                    .option("light")
                    .option("dark")
                    .option("system")
                    .selected(*theme.read(cx))
                    .on_select(move |ix, _, cx| theme.write(cx, ix))
            },
        },
    ))
    .child(
        States::new(&[State::Default, State::Hover, State::Focus]).row("Theme", |_| {
            Segmented::new("theme")
                .option("light")
                .option("dark")
                .option("system")
                .selected(1)
        }),
    )
    .child(Story::new(
        "Uneven labels",
        example! {
            Segmented::new("position")
                .option("off")
                .option("bottom centre of the active display")
                .option("top")
                .selected(1),
        },
    ))
}

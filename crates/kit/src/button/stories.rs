use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::{Button, ButtonSize, Icon};
use crate::stories::{Page, State, States, Story, example};

pub(crate) fn page() -> Page {
    Page::new(
        "Button",
        "Primary for the one main action in a view, outline for the others, ghost for minor \
         ones such as Reset. Icon where there is no room for words: a tooltip and screen readers \
         give its name.",
    )
    .not_for("an on/off setting", "Toggle")
    .not_for(
        "an icon that people may not recognise",
        "a button with words",
    )
    .moves(
        "Shrinks to 98% at once when pressed, and eases back (`slide`). Its space and its \
         neighbours stay put.",
    )
    .child(Story::new(
        "Variants",
        example! {
            Button::primary("open").child("Open Settings…"),
            Button::outline("allow").child("Allow…"),
            Button::ghost("reset").child("Reset"),
            Button::icon("app", "App settings").child(Icon::sliders()),
        },
    ))
    .child(Story::new(
        "Sizes",
        example! {
            Button::outline("medium").child("Allow…"),
            // Beside 12–14pt text, in a row.
            Button::outline("small").size(ButtonSize::Small).child("Allow…"),
        },
    ))
    .child(Story::new(
        "Warning",
        example! {
            // Screen readers say "App settings, needs approval". What it opens
            // says the same in words.
            Button::icon("app", "App settings")
                .warning("needs approval")
                .child(Icon::sliders()),
            Button::icon("small", "App settings")
                .size(ButtonSize::Small)
                .warning("needs approval")
                .child(Icon::sliders()),
        },
    ))
    .child(Story::new(
        "Clicks",
        example! { |window, cx|
            {
                let clicks = window.use_state(cx, |_, _| 0);
                Button::outline("count")
                    .child(format!("Clicked {} times", clicks.read(cx)))
                    .on_click(move |_, _, cx| clicks.update(cx, |clicks, cx| {
                        *clicks += 1;
                        cx.notify();
                    }))
            },
        },
    ))
    .child(
        States::new(State::ALL)
            .row("Primary", |state| {
                Button::primary("reopen")
                    .disabled(state.is_disabled())
                    .child("Reopen")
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
            .row("Icon", |state| {
                Button::icon("app", "App settings")
                    .disabled(state.is_disabled())
                    .child(Icon::sliders())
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

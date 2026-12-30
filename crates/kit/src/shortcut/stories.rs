use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::Shortcut;
use crate::stories::{Page, State, States, Story, example};
use crate::{Key, Keycap};

pub(crate) fn page() -> Page {
    Page::new(
        "Shortcut",
        "A shortcut someone can change: click it, or press Return on it, to record a new one. \
         It draws only its keycaps, so give it a label naming what the shortcut does.",
    )
    .not_for("a shortcut that can't be changed", "Keycap")
    .moves(
        "Nothing: recording shows at once, as it answers a click. Keycaps fade their own tint \
         once a shortcut is saved.",
    )
    .child(Story::new(
        "Record",
        example! { |window, cx|
            {
                let recording = window.use_state(cx, |_, _| false);
                let on = *recording.read(cx);
                let shortcut = Shortcut::new("left")
                    .label("Left half shortcut")
                    .recording(on)
                    .on_click(move |_, _, cx| recording.write(cx, !on));
                // While recording, the prompt takes the keys' place.
                if on {
                    shortcut.child("Press shortcut…")
                } else {
                    shortcut.child(Keycap::hyper("hyper")).child(Keycap::new("key", Key::LEFT))
                }
            },
        },
    ))
    .child(Story::new(
        "Recording",
        example! {
            Shortcut::new("recording")
                .label("Maximise shortcut")
                .recording(true)
                .child("Press shortcut…"),
        },
    ))
    .child(Story::new(
        "No key",
        example! {
            Shortcut::new("unbound")
                .label("Centre shortcut")
                .child(Keycap::record("record")),
        },
    ))
    .child(Story::new(
        "Own focus handle",
        example! { |window, cx|
            {
                // Something else in the row can answer to the shortcut's focus.
                let focus = window.use_state(cx, |_, cx| cx.focus_handle()).read(cx).clone();
                let focused = focus.is_focused(window) && window.last_input_was_keyboard();
                div().flex().items_center().gap(px(8.))
                    .child(if focused { "Focused" } else { "Tab to it" })
                    .child(
                        Shortcut::new("focus")
                            .label("Left half shortcut")
                            .focus_handle(focus)
                            .child(Keycap::hyper("focus-hyper")),
                    )
            },
        },
    ))
    .child(
        States::new(&[State::Default, State::Hover, State::Focus])
            .row("Keys", |_| {
                Shortcut::new("keys")
                    .label("Left half shortcut")
                    .child(Keycap::hyper("hyper"))
                    .child(Keycap::new("key", Key::LEFT))
            })
            .row("Recording", |_| {
                Shortcut::new("recording")
                    .label("Left half shortcut")
                    .recording(true)
                    .child("Press shortcut…")
            }),
    )
    .child(Story::new(
        "In a narrow row",
        example! {
            // The prompt is wider than the keys: the label gives way, not the prompt.
            div().w(px(220.)).flex().items_center().gap(px(8.))
                .child(div().flex_1().min_w_0().truncate().child("Previous display"))
                .child(
                    Shortcut::new("narrow")
                        .label("Previous display shortcut")
                        .recording(true)
                        .child("Press shortcut…"),
                ),
        },
    ))
}

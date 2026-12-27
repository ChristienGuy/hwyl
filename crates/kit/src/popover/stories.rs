use gpui_kit::{
    AnyElement, App, Div, IntoElement as _, ParentElement as _, Styled as _, Window, div, px,
};

use super::Popover;
use crate::{
    ActiveTheme as _, Button, ButtonSize, Icon, Toggle,
    stories::{Page, State, States, Story, example},
};

pub(crate) fn page() -> Page {
    Page::new(
        "Popover",
        "Controls used now and then, behind a button at the edge of a view. The button, Escape \
         or a press anywhere else closes it, and that press still does what it does. Focus goes \
         to its first control, stays inside on Tab, and goes back to the button. Changes in it \
         happen at once, so it has no OK or Cancel. It hangs from the button's right edge, \
         towards the left.",
    )
    .not_for(
        "anything wrong that people must see",
        "a strip in the view, with a Button",
    )
    .not_for("a hint about one control", "Tooltip")
    .moves(
        "Fades in and drops a little from its button (`enter`). Closing is instant, so it is \
         out of the way.",
    )
    .child(Story::new(
        "In a header",
        example! { |window, cx|
            {
                let open = window.use_state(cx, |_, _| false);
                let on = window.use_state(cx, |_, _| true);
                let (is_open, is_on) = (*open.read(cx), *on.read(cx));
                div().w(px(320.)).flex().justify_end().child(
                    Popover::new("app", Button::icon("button", "App settings").child(Icon::sliders()))
                        .open(is_open)
                        .on_open_change(move |to, _, cx| open.write(cx, to))
                        .child(
                            div().h(px(44.)).flex().items_center().justify_between()
                                .child("Launch at login")
                                .child(
                                    Toggle::new("login").label("Launch at login").checked(is_on)
                                        .on_change(move |to, _, cx| on.write(cx, to)),
                                ),
                        ),
                )
            },
        },
    ))
    .child(
        States::new(&[State::Default])
            .row("Closed", |_| sample(false))
            .row("Open", |_| sample(true)),
    )
    .child(Story::drawn("Notes and buttons", notes))
}

/// Rows with hairlines, as in Hwyl's settings, and text that wraps.
fn notes(_: &mut Window, cx: &mut App) -> AnyElement {
    let t = cx.theme();
    let row = || div().min_h(px(44.)).flex().items_center().gap(t.space.md);
    let line = || row().border_t_1().border_color(t.colors.border);
    let note = div()
        .text_size(t.text.small)
        .text_color(t.colors.text_muted)
        .child("Needs approval");
    div()
        .w(px(320.))
        .h(px(200.))
        .flex()
        .justify_end()
        .items_start()
        .child(
            Popover::new(
                "app",
                Button::icon("button", "App settings").child(Icon::sliders()),
            )
            .open(true)
            .child(
                row()
                    .child(div().flex_1().child("Launch at login").child(note))
                    .child(
                        Button::outline("allow")
                            .size(ButtonSize::Small)
                            .child("Allow…"),
                    )
                    .child(Toggle::new("login").label("Launch at login").checked(true)),
            )
            .child(
                line()
                    .child(div().flex_1().child("Check for updates"))
                    .child(Toggle::new("updates").label("Check for updates")),
            )
            .child(
                line().py(t.space.sm).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child("Open Input Monitoring Settings to turn on Hwyl again"),
                ),
            ),
        )
        .into_any_element()
}

/// Held `open`, with room below it for the picture.
fn sample(open: bool) -> Div {
    let row = div()
        .h(px(44.))
        .flex()
        .items_center()
        .child("Launch at login");
    div()
        .w(px(320.))
        .h(px(if open { 96. } else { 30. }))
        .flex()
        .justify_end()
        .items_start()
        .child(
            Popover::new(
                "app",
                Button::icon("button", "App settings").child(Icon::sliders()),
            )
            .open(open)
            .child(row),
        )
}

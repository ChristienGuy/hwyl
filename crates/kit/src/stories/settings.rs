//! Kit components together, laid out like Hwyl's settings window. Sample
//! content: the real window is `app/src/settings/view.rs`.

use gpui_kit::{
    AnyElement, App, FontWeight, IntoElement as _, ParentElement as _, Styled as _, Window, div, px,
};

use super::{Page, Story};
use crate::{
    ActiveTheme as _, Button, ButtonSize, Direction, DisplayMove, Icon, Key, Keycap, MiniScreen,
    Popover, Region, Status, StatusDot, Theme, Toggle,
};

pub(super) fn page() -> Page {
    Page::new(
        "Settings",
        "The kit together, to check that parts line up and the main action stands out. Sample \
         content, not the real window.",
    )
    .child(Story::drawn("Permission missing", render))
}

fn render(window: &mut Window, cx: &mut App) -> AnyElement {
    let login = window.use_state(cx, |_, _| true);
    let open = window.use_state(cx, |_, _| false);
    let (on, is_open) = (*login.read(cx), *open.read(cx));
    let t = cx.theme();
    let login_row = div()
        .h(px(44.))
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .flex_1()
                .child("Launch at login")
                .child(muted("Needs approval", t)),
        )
        .child(
            Button::outline("allow")
                .size(ButtonSize::Small)
                .child("Allow…"),
        )
        .child(
            Toggle::new("login")
                .label("Launch at login")
                .checked(on)
                .on_change(move |on, _, cx| login.write(cx, on)),
        );
    let rows = [
        (
            MiniScreen::new()
                .accent(t.colors.gold)
                .region(Region::new(0., 0., 0.5, 1.))
                .ghost(Region::new(0., 0., 2. / 3., 1.))
                .into_any_element(),
            "Left half",
            Some("Press again for ⅓, ⅔"),
            Key::LEFT,
        ),
        (
            MiniScreen::new().region(Region::FULL).into_any_element(),
            "Maximise",
            None,
            Key::SPACE,
        ),
        (
            DisplayMove::new(Direction::Right).into_any_element(),
            "Next display",
            None,
            Key::char(']'),
        ),
    ];

    div()
        .flex()
        .flex_col()
        .gap(t.space.lg)
        .child(
            div().flex().justify_end().child(
                Popover::new(
                    "app",
                    Button::icon("app-button", "App settings")
                        .warning("needs approval")
                        .child(Icon::sliders()),
                )
                .open(is_open)
                .on_open_change(move |to, _, cx| open.write(cx, to))
                .child(login_row),
            ),
        )
        .child(permission(t))
        .children(
            rows.into_iter()
                .enumerate()
                .map(|(ix, (drawing, name, note, key))| {
                    div()
                        .flex()
                        .items_center()
                        .gap(t.space.md)
                        .child(drawing)
                        .child(
                            div()
                                .flex_1()
                                .text_size(t.text.body)
                                .child(name)
                                .children(note.map(|note| muted(note, t))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(t.space.xs)
                                .child(Keycap::hyper(("hyper", ix)))
                                .child(Keycap::new(("key", ix), key)),
                        )
                }),
        )
        .into_any_element()
}

fn permission(t: &Theme) -> gpui_kit::Div {
    let red = t.colors.red;
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .p(t.space.sm)
        .pl(t.space.md)
        .rounded(t.radius.lg)
        .border_1()
        .border_color(red.opacity(0.28))
        .bg(red.opacity(if t.mode.is_dark() { 0.10 } else { 0.06 }))
        .text_size(t.text.body)
        .child(StatusDot::new("status", Status::Error))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child("Input Monitoring is off"),
        )
        .child(muted("Hyper can't see Caps Lock", t).flex_1())
        .child(Button::primary("open").child("Open Settings…"))
}

fn muted(text: &'static str, t: &Theme) -> gpui_kit::Div {
    div()
        .text_size(t.text.small)
        .text_color(t.colors.text_muted)
        .child(text)
}

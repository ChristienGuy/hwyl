//! Permissions: a strip under the header while one is missing, and
//! "Permissions granted" in the footer beside launch at login.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, FontWeight, ParentElement, Styled, div, px};
use kit::{ActiveTheme, Button, ButtonSize, Status, StatusDot, Theme, Toggle};
use platform::login_item;

use super::Settings;
use super::view::muted;

impl Settings {
    /// A strip under the header while a permission is missing; the window's
    /// only primary button.
    pub(super) fn attention(&self, t: &Theme) -> Option<Div> {
        let (what, why, pane) = self.status.missing()?;
        let c = t.colors;
        Some(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .flex_none()
                .h(px(48.))
                .pl(t.space.md)
                .pr(px(9.))
                .rounded(t.radius.lg)
                .border_1()
                .border_color(c.red.opacity(0.28))
                .bg(c.red.opacity(if t.mode.is_dark() { 0.10 } else { 0.06 }))
                .child(StatusDot::new("status", Status::Error))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_baseline()
                        .gap(t.space.xs)
                        .text_size(t.text.label)
                        .child(div().font_weight(FontWeight::MEDIUM).child(what))
                        .child(div().text_color(c.text_muted).child(format!("— {why}"))),
                )
                .child(
                    Button::primary("open-settings")
                        .child("Open Settings")
                        .on_click(move |_, _, cx| cx.open_url(pane)),
                ),
        )
    }

    fn set_launch_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(err) = login_item::set_enabled(on) {
            log::error!("launch at login → {on}: {err}");
        }
        // Re-read either way: on error the toggle snaps back to the real state.
        self.status.login = login_item::status();
        log::info!("launch at login: {:?}", self.status.login);
        cx.notify();
    }

    /// Launch at login on the left; "Permissions granted" on the right once
    /// nothing is missing.
    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
        let login = self.status.login;
        let unavailable = !self.status.login_available;
        let view = cx.entity();

        let toggle = Toggle::new("launch-at-login-toggle")
            .label("Launch at login")
            .checked(login.is_on())
            .disabled(unavailable)
            .on_change(move |on, _, cx| {
                view.update(cx, |this, cx| this.set_launch_at_login(on, cx))
            });

        let note = match login {
            login_item::Status::RequiresApproval => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.sm)
                    .child(muted("needs approval", &t))
                    .child(
                        Button::outline("open-login-items")
                            .size(ButtonSize::Small)
                            .child("Allow…")
                            .on_click(|_, _, cx| cx.open_url(login_item::LOGIN_ITEMS_PANE_URL)),
                    ),
            ),
            _ if unavailable => Some(muted("only from Helm.app", &t)),
            _ => None,
        };

        let granted = self.status.accessibility && self.status.input_monitoring;
        div()
            .flex()
            .items_center()
            .h(px(28.))
            .gap(t.space.md)
            .child(toggle)
            .child(div().text_size(t.text.label).child("Launch at login"))
            .children(note)
            .child(div().flex_1())
            .when(granted, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().size(px(6.)).rounded_full().bg(t.colors.green))
                        .child(muted("Permissions granted", &t)),
                )
            })
    }
}

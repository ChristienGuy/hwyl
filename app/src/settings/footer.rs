//! Permissions: a strip under the header while they are being set up, and
//! "Permissions granted" in the footer beside launch at login.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, FontWeight, ParentElement, Pixels, Styled, div, px};
use kit::{ActiveTheme, Button, ButtonSize, Keycap, Status, StatusDot, Theme, Toggle};
use platform::login_item;

use super::Settings;
use super::shortcuts::key;
use super::status::{Permission, Strip};
use super::view::{column, muted};
use crate::catalog::ACTIONS;
use crate::config::Config;

/// Row height in the strip.
const STRIP_ROW: Pixels = px(40.);

/// "**What** — why", on one line.
fn sentence(what: &'static str, why: &'static str, t: &Theme) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap(t.space.xs)
        .text_size(t.text.label)
        .child(div().font_weight(FontWeight::MEDIUM).child(what))
        .child(
            div()
                .text_color(t.colors.text_muted)
                .child(format!("— {why}")),
        )
}

/// A row per missing permission. The first has the window's only primary
/// button.
fn attention(missing: &[Permission], t: &Theme) -> Div {
    let red = t.colors.red;
    let rows = missing.iter().enumerate().map(|(ix, &permission)| {
        let id = ("allow", permission as usize);
        let button = if ix == 0 {
            Button::primary(id)
        } else {
            Button::outline(id)
        };
        div()
            .flex()
            .items_center()
            .gap(t.space.md)
            .h(STRIP_ROW)
            .child(StatusDot::new(
                ("status", permission as usize),
                Status::Error,
            ))
            .child(
                sentence(permission.off(), permission.why(), t)
                    .flex_1()
                    .min_w_0(),
            )
            .child(
                button
                    .child(permission.allow())
                    .on_click(move |_, _, cx| permission.request(cx)),
            )
    });
    column()
        .flex_none()
        .py(px(3.))
        .pl(t.space.md)
        .pr(px(9.))
        .rounded(t.radius.lg)
        .border_1()
        .border_color(red.opacity(0.28))
        .bg(red.opacity(if t.mode.is_dark() { 0.10 } else { 0.06 }))
        .children(rows)
}

/// Shortcuts are on, and one to try. No box: nothing is wrong.
fn ready(config: &Config, t: &Theme) -> Div {
    let first = ACTIONS.iter().find_map(|info| config.key_for(info.action));
    let row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .h(STRIP_ROW)
        .child(StatusDot::new("ready", Status::Ok));
    match first {
        Some(bound) => row
            .child(sentence("Shortcuts are on", "hold Caps Lock and press", t))
            .child(Keycap::new("try", key(bound))),
        None => row.child(
            div()
                .text_size(t.text.label)
                .font_weight(FontWeight::MEDIUM)
                .child("Shortcuts are on"),
        ),
    }
}

impl Settings {
    /// Under the header: each missing permission, or that shortcuts are on
    /// once the last is granted.
    pub(super) fn strip(&self, cx: &Context<Self>) -> Option<Div> {
        let t = cx.theme();
        Some(
            match Strip::of(self.status, self.setup, self.shortcuts_on)? {
                Strip::Missing(missing) => attention(&missing, t),
                Strip::Ready => ready(cx.global::<Config>(), t),
            },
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

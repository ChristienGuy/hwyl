//! Permissions: a strip under the header while they are being set up, and
//! "Permissions granted" in the footer beside launch at login.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement,
    Pixels, Role, Stateful, StatefulInteractiveElement as _, Styled, div, px,
};
use kit::{ActiveTheme, Button, ButtonSize, Keycap, Status, StatusDot, Theme, Toggle};
use platform::login_item;

use super::Settings;
use super::shortcuts::key;
use super::status::{Permission, Strip};
use super::view::{column, muted};
use crate::catalog::ACTIONS;
use crate::config::Config;
use crate::hyper::Health;

/// Row height in the strip.
const STRIP_ROW: Pixels = px(40.);
/// A status dot's width, for a row without one.
const DOT: Pixels = px(13.);

/// "**What** — why", on one line and read out as one: GPUI keeps plain text
/// from screen readers.
fn sentence(
    id: impl Into<ElementId>,
    what: &'static str,
    why: Option<&'static str>,
    t: &Theme,
) -> Stateful<Div> {
    let why = why.map(|why| format!("— {why}"));
    let read = match &why {
        Some(why) => format!("{what} {why}"),
        None => what.to_owned(),
    };
    div()
        .id(id)
        .role(Role::Label)
        // Like a keycap: macOS reads a label's value.
        .aria_value(read)
        .flex()
        .items_baseline()
        .gap(t.space.xs)
        .text_size(t.text.label)
        .child(div().font_weight(FontWeight::MEDIUM).child(what))
        .children(why.map(|why| div().text_color(t.colors.text_muted).child(why)))
}

/// The strip's box: something is wrong.
fn trouble(t: &Theme) -> Div {
    let red = t.colors.red;
    column()
        .flex_none()
        .py(px(3.))
        .pl(t.space.md)
        .pr(px(9.))
        .rounded(t.radius.lg)
        .border_1()
        .border_color(red.opacity(0.28))
        .bg(red.opacity(if t.mode.is_dark() { 0.10 } else { 0.06 }))
}

fn trouble_row(
    id: &'static str,
    status: Option<Status>,
    what: &'static str,
    why: &'static str,
    button: Button,
    t: &Theme,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .h(STRIP_ROW)
        .child(match status {
            Some(status) => StatusDot::new((id, 0usize), status).into_any_element(),
            None => div().w(DOT).into_any_element(),
        })
        .child(sentence(id, what, Some(why), t).flex_1().min_w_0())
        .child(button)
}

/// A row per missing permission. The first has the window's only primary
/// button.
fn missing(permissions: &[Permission], reopen: bool, t: &Theme) -> Div {
    let rows = permissions.iter().enumerate().map(|(ix, &permission)| {
        let id = ("allow", permission as usize);
        let button = if ix == 0 {
            Button::primary(id)
        } else {
            Button::outline(id)
        };
        let button = button
            .child(permission.allow())
            .on_click(move |_, _, cx| permission.request(cx));
        trouble_row(
            permission.off(),
            Some(Status::Error),
            permission.off(),
            permission.why(),
            button,
            t,
        )
    });
    trouble(t).children(rows).when(reopen, |strip| {
        strip.child(trouble_row(
            "reopen",
            // A hint, not a fault.
            None,
            "Already on?",
            "quit and reopen to finish",
            reopen_button(Button::outline("quit-and-reopen")),
            t,
        ))
    })
}

fn failed(t: &Theme) -> Div {
    trouble(t).child(trouble_row(
        "failed",
        Some(Status::Error),
        "Shortcuts didn't start",
        "quit and reopen to try again",
        reopen_button(Button::primary("quit-and-reopen")),
        t,
    ))
}

/// Quits as the menu does, so Caps Lock is given back on the way.
fn reopen_button(button: Button) -> Button {
    button
        .child("Quit & Reopen")
        .on_click(|_, _, cx| cx.restart())
}

/// Shortcuts are on, and one to try. No box: nothing is wrong.
fn ready(config: &Config, t: &Theme) -> Div {
    let first = ACTIONS.iter().find_map(|info| config.key_for(info.action));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .h(STRIP_ROW)
        .child(StatusDot::new("ready-dot", Status::Ok))
        .child(sentence(
            "ready",
            "Shortcuts are on",
            first.map(|_| "hold Caps Lock and press"),
            t,
        ))
        .children(first.map(|bound| Keycap::new("try", key(bound))))
}

impl Settings {
    /// Under the header: what is still to do, or that shortcuts are on once
    /// it is done.
    pub(super) fn notice(&self, cx: &Context<Self>) -> Option<Div> {
        let t = cx.theme();
        Some(match self.strip()? {
            Strip::Missing {
                permissions,
                reopen,
            } => missing(&permissions, reopen, t),
            Strip::Failed => failed(t),
            Strip::Ready => ready(cx.global::<Config>(), t),
        })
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

        // Not beside "Shortcuts didn't start".
        let granted = self.status.missing().is_empty() && self.health != Health::Stuck;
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

/// Needs GPUI's test window: `cargo test -p helm --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, TestAppContext, VisualTestContext, Window,
    };

    use super::*;

    struct Stage(fn(&Theme) -> Div);

    impl Render for Stage {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child((self.0)(cx.theme()))
        }
    }

    /// Everything a screen reader finds in `strip`.
    fn read(cx: &mut TestAppContext, strip: fn(&Theme) -> Div) -> String {
        cx.update(kit::init);
        let (_, cx): (_, &mut VisualTestContext) = cx.add_window_view(|window, cx| {
            let stage = cx.new(|_| Stage(strip));
            gpui_kit::base::Root::new(stage, window, cx)
        });
        cx.run_until_parked();
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, _| window.debug_a11y_tree_json())
            .unwrap()
    }

    #[gpui_kit::test]
    fn why_each_permission_is_needed_is_read_out(cx: &mut TestAppContext) {
        let tree = read(cx, |t| {
            missing(
                &[Permission::Accessibility, Permission::InputMonitoring],
                true,
                t,
            )
        });
        for text in [
            "Accessibility is off — needed to move your windows",
            "Allow Accessibility",
            "Input Monitoring is off — needed to see Caps Lock",
            "Allow Input Monitoring",
            "Already on? — quit and reopen to finish",
            "Quit & Reopen",
        ] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
    }

    #[gpui_kit::test]
    fn ready_and_failed_are_read_out(cx: &mut TestAppContext) {
        let tree = read(cx, |t| ready(&Config::default(), t));
        for text in ["Shortcuts are on — hold Caps Lock and press", "Left Arrow"] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
        let tree = read(cx, failed);
        assert!(
            tree.contains("Shortcuts didn't start — quit and reopen to try again"),
            "{tree}"
        );
    }
}

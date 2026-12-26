//! Permissions: a strip under the header while they are being set up, and
//! "Permissions granted" in the footer beside launch at login and checking for
//! updates.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement,
    Pixels, Role, Stateful, StatefulInteractiveElement as _, Styled, div, px,
};
use kit::{ActiveTheme, Button, ButtonSize, Keycap, Status, StatusDot, Theme, Toggle};
use platform::login_item;

use super::Settings;
use super::shortcuts::{key, not_saved};
use super::status::{Permission, Strip, quit_and_reopen};
use super::view::{column, muted};
use crate::catalog::ACTIONS;
use crate::config::{self, Config};
use crate::hyper::Health;

/// Row height in the strip.
const STRIP_ROW: Pixels = px(40.);
/// A status dot's width, for a row without one.
const DOT: Pixels = px(13.);

/// "**What** — why", on one line and read out as one: GPUI keeps plain text
/// from screen readers.
pub(super) fn sentence(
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

fn reopen_button(button: Button) -> Button {
    button
        .child("Quit & Reopen")
        .on_click(|_, _, cx| quit_and_reopen(cx))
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

    fn set_check_for_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        match config::set_check_for_updates(&config::path(), on) {
            Ok(config) => {
                log::info!("check for updates: {on}");
                // At once, not after the watcher's reload.
                cx.set_global(config);
            }
            Err(err) => {
                log::error!("check for updates → {on} not saved: {err:#}");
                self.toast(Some(Rc::new(not_saved)), cx);
            }
        }
    }

    /// Launch at login and checking for updates on the left; "Permissions
    /// granted" on the right once nothing is missing.
    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
        let login = self.status.login;
        let unavailable = !self.status.login_available;
        let view = cx.entity();
        let updates_view = view.clone();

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
            _ if unavailable => Some(muted("only from Hwyl.app", &t)),
            _ => None,
        };

        let updates = Toggle::new("check-for-updates-toggle")
            .label("Check for updates")
            .checked(cx.global::<Config>().check_for_updates)
            .on_change(move |on, _, cx| {
                updates_view.update(cx, |this, cx| this.set_check_for_updates(on, cx))
            });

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
            .child(div().ml(t.space.md).child(updates))
            .child(div().text_size(t.text.label).child("Check for updates"))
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

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use std::cell::Cell;

    use gpui_kit::{
        AppContext as _, Context, IntoElement, Modifiers, MouseButton, Render, TestAppContext,
        VisualTestContext, Window, point,
    };

    use super::super::view::new_version;
    use super::*;
    use crate::updates::Version;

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
            "Allow Accessibility…",
            "Input Monitoring is off — needed to see Caps Lock",
            "Allow Input Monitoring…",
            "Already on? — quit and reopen to finish",
            "Quit & Reopen",
        ] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
    }

    #[gpui_kit::test]
    fn access_to_partial_only_is_read_out(cx: &mut TestAppContext) {
        let tree = read(cx, |t| {
            missing(&[Permission::AccessibilityForAll], false, t)
        });
        for text in [
            "Accessibility isn't on for all apps — needed to move windows",
            "Allow Accessibility for All…",
        ] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
        assert!(!tree.contains("Accessibility is off"), "{tree}");
    }

    #[gpui_kit::test]
    fn ready_new_version_and_failed_are_read_out(cx: &mut TestAppContext) {
        let tree = read(cx, |t| ready(&Config::default(), t));
        for text in ["Shortcuts are on — hold Caps Lock and press", "Left Arrow"] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
        let tree = read(cx, |t| new_version(Version::parse("0.10.0").unwrap(), t));
        for text in [
            "New version available — update with brew upgrade",
            "View 0.10.0",
        ] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
        let tree = read(cx, failed);
        assert!(
            tree.contains("Shortcuts didn't start — quit and reopen to try again"),
            "{tree}"
        );
    }

    thread_local! {
        static DRAGS: Cell<usize> = const { Cell::new(0) };
    }

    /// In a header that drags the window, like the real one.
    fn header(t: &Theme) -> Div {
        let notice = new_version(Version::parse("0.10.0").unwrap(), t);
        div().flex().child(
            div()
                .debug_selector(|| "header".into())
                .on_mouse_down(MouseButton::Left, |_, _, _| DRAGS.set(DRAGS.get() + 1))
                .child(notice),
        )
    }

    #[gpui_kit::test]
    fn view_opens_the_release_and_drags_nothing(cx: &mut TestAppContext) {
        cx.update(kit::init);
        let (_, cx): (_, &mut VisualTestContext) = cx.add_window_view(|window, cx| {
            let stage = cx.new(|_| Stage(header));
            gpui_kit::base::Root::new(stage, window, cx)
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("header").unwrap();
        let y = bounds.center().y;
        cx.simulate_click(point(bounds.right() - px(20.), y), Modifiers::default());
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/ChristienGuy/homebrew-tap/releases/tag/v0.10.0")
        );
        assert_eq!(DRAGS.get(), 0);
        // The words drag, as the rest of the header does.
        cx.simulate_click(point(bounds.left() + px(5.), y), Modifiers::default());
        assert_eq!(DRAGS.get(), 1);
    }
}

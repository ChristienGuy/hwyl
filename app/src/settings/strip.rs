//! The strip under the header: permissions still to grant, or shortcuts that
//! didn't start.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement,
    Pixels, Role, Stateful, StatefulInteractiveElement as _, Styled, div, px,
};
use kit::{ActiveTheme, Button, Keycap, Status, StatusDot, Theme};

use super::Settings;
use super::shortcuts::key;
use super::status::{Strip, quit_and_reopen};
use super::view::{column, muted};
use crate::catalog::ACTIONS;
use crate::config::Config;
use crate::readiness::Permission;

/// Height of a row that says what is wrong, on two lines.
const TROUBLE_ROW: Pixels = px(46.);
/// Around those rows, and the box's edge.
const TROUBLE_PAD: Pixels = px(3.);
const TROUBLE_EDGE: Pixels = px(1.);
/// Height of the line that says shortcuts are on.
const READY_ROW: Pixels = px(40.);
/// What comes before the key to try.
const TRY: &str = "hold Caps Lock and press";
/// A status dot's width, for a row without one.
const DOT: Pixels = px(13.);

/// The height of [`Settings::notice`].
pub(super) fn height(strip: &Strip) -> Pixels {
    let trouble = |rows: usize| TROUBLE_ROW * rows as f32 + (TROUBLE_PAD + TROUBLE_EDGE) * 2.;
    match strip {
        Strip::Missing {
            permissions,
            reopen,
        } => trouble(permissions.len() + usize::from(*reopen)),
        Strip::Failed => trouble(1),
        Strip::Ready => READY_ROW,
    }
}

/// What a screen reader finds as "what — why": GPUI keeps plain text from it.
fn sentence(
    id: impl Into<ElementId>,
    what: &'static str,
    why: Option<&'static str>,
    t: &Theme,
) -> Stateful<Div> {
    let read = match why {
        Some(why) => format!("{what} — {why}"),
        None => what.to_owned(),
    };
    div()
        .id(id)
        .role(Role::Label)
        // Like a keycap: macOS reads a label's value.
        .aria_value(read)
        .text_size(t.text.label)
        .child(div().font_weight(FontWeight::MEDIUM).child(what))
}

/// `why` as a line of its own: "Needed to see Caps Lock".
fn capitalised(why: &str) -> String {
    let mut chars = why.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The strip's box: something is wrong.
fn trouble(t: &Theme) -> Div {
    let red = t.colors.red;
    column()
        .flex_none()
        .py(TROUBLE_PAD)
        .pl(t.space.md)
        .pr(px(9.))
        .rounded(t.radius.lg)
        .border(TROUBLE_EDGE)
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
        .h(TROUBLE_ROW)
        .child(match status {
            Some(status) => StatusDot::new((id, 0usize), status).into_any_element(),
            None => div().w(DOT).into_any_element(),
        })
        .child(
            sentence(id, what, Some(why), t)
                .flex_1()
                .min_w_0()
                .line_height(px(17.))
                .child(muted(capitalised(why), t).line_height(px(15.))),
        )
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
        .h(READY_ROW)
        .child(StatusDot::new("ready-dot", Status::Ok))
        .child(
            sentence("ready", "Shortcuts are on", first.map(|_| TRY), t)
                .flex()
                .gap(t.space.xs)
                .children(first.map(|_| {
                    div()
                        .text_color(t.colors.text_muted)
                        .child(format!("— {TRY}"))
                })),
        )
        .children(first.map(|bound| Keycap::new("try", key(bound))))
}

impl Settings {
    /// Under the header: what is still to do, or that shortcuts are on once
    /// it is done.
    pub(super) fn notice(&self, cx: &Context<Self>) -> Option<Div> {
        let t = cx.theme();
        Some(match self.strip(cx)? {
            Strip::Missing {
                permissions,
                reopen,
            } => missing(&permissions, reopen, t),
            Strip::Failed => failed(t),
            Strip::Ready => ready(cx.global::<Config>(), t),
        })
    }
}

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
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

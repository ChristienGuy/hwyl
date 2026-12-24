//! The settings view: header, a permissions strip when one is missing,
//! shortcuts grouped Snap / Window / Display, and a footer.

use std::time::Duration;

use geometry::Action;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, div,
    point, px,
};
use kit::{
    ActiveTheme, Button, ButtonSize, Direction, DisplayMove, Key, Keycap, MiniScreen, Region,
    Status, StatusDot, Theme, Toggle,
};
use platform::keys::{KeyCode, Legend};
use platform::{login_item, permissions};

use crate::config::Config;

/// Traffic lights' inset from the window's top-left corner. AppKit sizes its
/// titlebar container to `button height (16pt) + 2 * y`, centring the lights.
pub const TRAFFIC_LIGHTS: Point<Pixels> = point(px(16.), px(12.));

/// Transparent titlebar strip above the header: matches AppKit's container
/// (`16 + 2 * TRAFFIC_LIGHTS.y`) so the header starts just below the lights.
const TITLEBAR: Pixels = px(40.);

/// How often permission and login-item status are re-read while open.
const POLL: Duration = Duration::from_secs(1);

/// Live system state the view reflects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub accessibility: bool,
    pub input_monitoring: bool,
    pub login: login_item::Status,
    /// Running from an app bundle, so launch at login can be set.
    pub login_available: bool,
}

impl Snapshot {
    fn read() -> Self {
        Self {
            accessibility: permissions::accessibility_trusted(false),
            input_monitoring: permissions::input_monitoring_granted(),
            login: login_item::status(),
            login_available: login_item::available(),
        }
    }
}

pub struct Settings {
    status: Snapshot,
    /// Snapshot mode pins `status` so polling doesn't overwrite it.
    #[cfg_attr(not(feature = "snapshot"), allow(dead_code))]
    frozen: bool,
    _subscriptions: Vec<Subscription>,
    /// Dropped with the view when the window closes, which stops polling.
    _poll: Task<()>,
}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            kit::theme::follow_system(window, cx),
            cx.observe_global::<Config>(|_, cx| cx.notify()),
        ];
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            status: Snapshot::read(),
            frozen: false,
            _subscriptions: subscriptions,
            _poll: poll,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.frozen {
            return;
        }
        let status = Snapshot::read();
        if status != self.status {
            self.status = status;
            cx.notify();
        }
    }

    /// Pin the displayed status (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_status(&mut self, status: Snapshot, cx: &mut Context<Self>) {
        self.frozen = true;
        self.status = status;
        cx.notify();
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
}

/// Row height of a shortcut.
const ROW_H: Pixels = px(48.);
/// Illustration slot at the start of a shortcut row.
const ILLO_W: Pixels = px(56.);
/// Space between the illustration and the label.
const ILLO_GAP: Pixels = px(14.);

/// How the shortcuts list groups actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Snap,
    Window,
    Display,
}

impl Group {
    const ALL: [Group; 3] = [Group::Snap, Group::Window, Group::Display];

    fn of(action: Action) -> Self {
        match action {
            Action::SnapLeft | Action::SnapRight => Group::Snap,
            Action::Maximise | Action::Centre | Action::Restore => Group::Window,
            Action::PrevDisplay | Action::NextDisplay => Group::Display,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Group::Snap => "Snap",
            Group::Window => "Window",
            Group::Display => "Display",
        }
    }

    /// Teal snaps, violet whole-window, amber display moves.
    fn accent(self, t: &Theme) -> Hsla {
        match self {
            Group::Snap => t.colors.teal,
            Group::Window => t.colors.violet,
            Group::Display => t.colors.amber,
        }
    }
}

fn label(action: Action) -> &'static str {
    match action {
        Action::SnapLeft => "Left half",
        Action::SnapRight => "Right half",
        Action::Maximise => "Maximise",
        Action::Centre => "Centre",
        Action::Restore => "Restore",
        Action::PrevDisplay => "Previous display",
        Action::NextDisplay => "Next display",
    }
}

/// A second, muted line where the label alone undersells the action.
fn note(action: Action) -> Option<&'static str> {
    match action {
        Action::SnapLeft | Action::SnapRight => Some("Press again for ⅓, ⅔"),
        _ => None,
    }
}

/// The keycap for a bound key, from the key table: character keys show the
/// active layout's legend. Main thread only.
pub fn key(key: KeyCode) -> Key {
    match key.legend() {
        Some(Legend::Char(c)) => Key::char(c),
        Some(Legend::Function(n)) => Key::function(n),
        Some(Legend::Named { glyph, name }) => Key::new(glyph, name),
        // Not in the table: config parsing never binds one.
        None => Key::new("?", format!("Key {}", key.0)),
    }
}

/// What the action does to a window, drawn on a mini screen.
fn illustration(action: Action, t: &Theme) -> gpui_kit::AnyElement {
    let accent = Group::of(action).accent(t);
    let half = Region::new(0., 0., 0.5, 1.);
    let two_thirds = Region::new(0., 0., 2. / 3., 1.);
    let screen = MiniScreen::new().accent(accent);
    match action {
        Action::SnapLeft => screen.region(half).ghost(two_thirds).into_any_element(),
        Action::SnapRight => screen
            .region(half.mirrored())
            .ghost(two_thirds.mirrored())
            .into_any_element(),
        Action::Maximise => screen.region(Region::FULL).into_any_element(),
        Action::Centre => screen
            .region(Region::new(0.2, 0.14, 0.6, 0.72))
            .into_any_element(),
        Action::Restore => screen
            .ghost(Region::FULL)
            .region(Region::new(0.3, 0.22, 0.48, 0.56))
            .into_any_element(),
        Action::PrevDisplay => DisplayMove::new(Direction::Left).into_any_element(),
        Action::NextDisplay => DisplayMove::new(Direction::Right).into_any_element(),
    }
}

fn mono(text: impl Into<SharedString>, color: Hsla, t: &Theme) -> Div {
    div()
        .font_family(t.fonts.mono.clone())
        .text_size(t.text.caption)
        .text_color(color)
        .child(text.into())
}

/// Small muted UI-font text (labels, notes, hints).
fn muted(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .text_size(t.text.small)
        .text_color(t.colors.text_muted)
        .child(text.into())
}

fn column() -> Div {
    div().flex().flex_col()
}

/// The missing permission(s), what breaks, and the pane to open first.
fn missing(status: Snapshot) -> Option<(&'static str, &'static str, &'static str)> {
    match (status.accessibility, status.input_monitoring) {
        (true, true) => None,
        (false, true) => Some((
            "Accessibility is off",
            "Helm can't move windows",
            permissions::ACCESSIBILITY_PANE_URL,
        )),
        (true, false) => Some((
            "Input Monitoring is off",
            "Hyper can't see Caps Lock",
            permissions::INPUT_MONITORING_PANE_URL,
        )),
        (false, false) => Some((
            "Accessibility and Input Monitoring are off",
            "Helm can't see Caps Lock or move windows",
            permissions::ACCESSIBILITY_PANE_URL,
        )),
    }
}

impl Settings {
    fn header(&self, t: &Theme) -> Div {
        let c = t.colors;
        div()
            .flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.sm)
                    .child(
                        div()
                            .text_size(t.text.display)
                            .text_color(c.violet)
                            .child("✦"),
                    )
                    .child(
                        div()
                            .text_size(t.text.title)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Helm"),
                    ),
            )
            .child(mono(
                concat!("v", env!("CARGO_PKG_VERSION")),
                c.text_muted,
                t,
            ))
    }

    /// A strip under the header while a permission is missing; the window's
    /// only primary button.
    fn attention(&self, t: &Theme) -> Option<Div> {
        let (what, why, pane) = missing(self.status)?;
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

    fn shortcut_row(action: Action, key: KeyCode, t: &Theme) -> Div {
        div()
            .h(ROW_H)
            .flex()
            .items_center()
            .gap(ILLO_GAP)
            .child(illustration(action, t))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(t.text.body)
                            .line_height(px(18.))
                            .child(label(action)),
                    )
                    .when_some(note(action), |d, n| {
                        d.child(muted(n, t).line_height(px(15.)))
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .child(Keycap::hyper(("hyper-keycap", key.0 as usize)))
                    .child(Keycap::new(("keycap", key.0 as usize), self::key(key))),
            )
    }

    /// Shortcuts from the live `Config`, grouped; empty groups are skipped.
    /// The first group's label line carries the Hyper hint.
    fn shortcuts(&self, cx: &App) -> Div {
        let t = cx.theme();
        let bindings = &cx.global::<Config>().bindings;
        let hint = || {
            div()
                .flex()
                .gap(px(4.))
                .child(div().text_color(t.colors.violet).child("✦"))
                .child("Hyper = Caps Lock")
        };
        let mut groups = column().gap(px(26.));
        let mut first = true;
        for group in Group::ALL {
            let mut members = bindings.iter().filter(|b| Group::of(b.action) == group);
            let Some(head) = members.next() else {
                continue;
            };
            let mut rows = column().child(Self::shortcut_row(head.action, head.key, t));
            for b in members {
                // Hairline from where the label text starts.
                rows = rows
                    .child(div().h(px(1.)).ml(ILLO_W + ILLO_GAP).bg(t.colors.border))
                    .child(Self::shortcut_row(b.action, b.key, t));
            }
            groups = groups.child(
                column()
                    .gap(px(4.))
                    .child(
                        muted(group.name(), t)
                            .flex()
                            .justify_between()
                            .when(first, |d| d.child(hint())),
                    )
                    .child(rows),
            );
            first = false;
        }
        groups
    }

    /// Launch at login on the left; "Permissions granted" on the right once
    /// nothing is missing.
    fn footer(&self, cx: &mut Context<Self>) -> Div {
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

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let c = t.colors;
        div()
            .size_full()
            .bg(c.background)
            .text_color(c.text)
            .font_family(t.fonts.ui.clone())
            .px(t.space.margin)
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                // Titlebar strip + header: the window's drag handle. The app owns
                // titlebar drags (`app_owns_titlebar_drag`), so AppKit won't move it.
                div()
                    .id("titlebar")
                    // Run the strip to the window's side edges so it drags too.
                    .mx(-t.space.margin)
                    .px(t.space.margin)
                    .pt(TITLEBAR)
                    // Owning the drag also stops AppKit's titlebar double-click
                    // (zoom/minimise per System Settings), so forward it.
                    .on_mouse_down(MouseButton::Left, |ev, window, _| {
                        if ev.click_count == 2 {
                            window.titlebar_double_click()
                        } else {
                            window.start_window_move()
                        }
                    })
                    .child(self.header(&t)),
            )
            .children(self.attention(&t))
            .child(self.shortcuts(cx))
            .child(div().flex_1())
            .child(self.footer(cx))
    }
}

#[cfg(test)]
mod tests {
    use platform::keys::{KEYS, Legend};

    use super::*;

    #[test]
    fn named_keys_match_the_kit() {
        // Same glyph and name as the kit's constants, so they're set alike.
        let named = |code| match code {
            Some(Legend::Named { glyph, name }) => Key::new(glyph, name),
            other => panic!("{other:?}"),
        };
        let info = |k: KeyCode| Some(k.info().unwrap().legend);
        assert_eq!(named(info(KeyCode::LEFT)), Key::LEFT);
        assert_eq!(named(info(KeyCode::RIGHT)), Key::RIGHT);
        assert_eq!(named(info(KeyCode::UP)), Key::UP);
        assert_eq!(named(info(KeyCode::DOWN)), Key::DOWN);
        assert_eq!(named(info(KeyCode::SPACE)), Key::SPACE);
        for k in KEYS {
            if let Legend::Named { glyph, .. } = k.legend
                && let Some(kit) = Key::NAMED.iter().find(|n| n.glyph().as_ref() == glyph)
            {
                assert_eq!(&named(Some(k.legend)), kit, "{}", k.name);
            }
        }
    }
}

//! The settings view: header, shortcuts, permissions, general.

use std::time::Duration;

use geometry::Action;
use gpui_kit::{
    App, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, div, point, px,
};
use kit::{
    ActiveTheme, Button, ButtonSize, Keycap, Marker, Row, SectionLabel, Status, StatusDot, Toggle,
};
use platform::hyper::HyperKey;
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
}

impl Snapshot {
    fn read() -> Self {
        Self {
            accessibility: permissions::accessibility_trusted(false),
            input_monitoring: permissions::input_monitoring_granted(),
            login: login_item::status(),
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

fn label(action: Action) -> &'static str {
    match action {
        Action::SnapLeft => "Left half / thirds",
        Action::SnapRight => "Right half / thirds",
        Action::Maximise => "Maximise",
        Action::Centre => "Centre",
        Action::Restore => "Restore",
        Action::PrevDisplay => "Previous display",
        Action::NextDisplay => "Next display",
    }
}

fn key_label(key: HyperKey) -> &'static str {
    match key {
        HyperKey::Left => "←",
        HyperKey::Right => "→",
        HyperKey::Down => "↓",
        HyperKey::Up => "↑",
        HyperKey::Space => "Space",
        HyperKey::LeftBracket => "[",
        HyperKey::RightBracket => "]",
    }
}

/// Category colour: teal snaps, violet whole-window, amber display moves.
fn accent(action: Action, cx: &App) -> Hsla {
    let c = cx.theme().colors;
    match action {
        Action::SnapLeft | Action::SnapRight => c.teal,
        Action::Maximise | Action::Centre | Action::Restore => c.violet,
        Action::PrevDisplay | Action::NextDisplay => c.amber,
    }
}

fn mono(text: impl Into<SharedString>, color: Hsla, cx: &App) -> gpui_kit::Div {
    let t = cx.theme();
    div()
        .font_family(t.fonts.mono.clone())
        .text_size(t.fonts.mono_size)
        .text_color(color)
        .child(text.into())
}

fn column() -> gpui_kit::Div {
    div().flex().flex_col()
}

impl Settings {
    fn header(&self, cx: &App) -> impl IntoElement {
        let t = cx.theme();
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
                    .child(div().text_size(px(18.)).text_color(c.violet).child("✦"))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Helm"),
                    )
                    .child(mono("caps lock → hyper", c.text_muted, cx)),
            )
            .child(mono(
                concat!("v", env!("CARGO_PKG_VERSION")),
                c.text_muted,
                cx,
            ))
    }

    fn shortcuts(&self, cx: &App) -> impl IntoElement {
        let bindings = &cx.global::<Config>().bindings;
        column()
            .child(SectionLabel::new("Shortcuts").count(bindings.len()))
            .children(bindings.iter().enumerate().map(|(i, b)| {
                Row::new(("shortcut", i))
                    .leading(Marker::new(accent(b.action, cx)))
                    .child(label(b.action))
                    .trailing(
                        div()
                            .flex()
                            .gap(px(4.))
                            .child(Keycap::hyper())
                            .child(Keycap::new(key_label(b.key))),
                    )
            }))
    }

    fn permission_row(
        id: &'static str,
        name: &'static str,
        granted: bool,
        pane: &'static str,
        cx: &App,
    ) -> Row {
        let c = cx.theme().colors;
        let row = Row::new(id)
            .leading(StatusDot::new(if granted {
                Status::Ok
            } else {
                Status::Error
            }))
            .child(name)
            .child(if granted {
                mono("granted", c.text_muted, cx)
            } else {
                mono("not granted", c.red, cx)
            });
        if granted {
            return row;
        }
        row.trailing(
            Button::primary(SharedString::from(format!("{id}-open")))
                .size(ButtonSize::Small)
                .child("Open Settings")
                .on_click(move |_, _, cx| cx.open_url(pane)),
        )
    }

    fn permissions(&self, cx: &App) -> impl IntoElement {
        column()
            .flex_1()
            .min_w_0()
            .child(SectionLabel::new("Permissions"))
            .child(Self::permission_row(
                "accessibility",
                "Accessibility",
                self.status.accessibility,
                permissions::ACCESSIBILITY_PANE_URL,
                cx,
            ))
            .child(Self::permission_row(
                "input-monitoring",
                "Input Monitoring",
                self.status.input_monitoring,
                permissions::INPUT_MONITORING_PANE_URL,
                cx,
            ))
    }

    fn general(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors;
        let login = self.status.login;
        let unavailable = !login_item::available();
        let view = cx.entity();

        let toggle = Toggle::new("launch-at-login-toggle")
            .label("Launch at login")
            .checked(login.is_on())
            .disabled(unavailable)
            .on_change(move |on, _, cx| {
                view.update(cx, |this, cx| this.set_launch_at_login(on, cx))
            });

        let mut col = column()
            .w(px(232.))
            .flex_none()
            .child(SectionLabel::new("General"))
            .child(
                Row::new("launch-at-login")
                    .child("Launch at login")
                    .trailing(toggle),
            );

        match login {
            login_item::Status::RequiresApproval => {
                col = col.child(
                    Row::new("login-approval")
                        .leading(StatusDot::new(Status::Warn))
                        .child(mono("needs approval", c.text_muted, cx))
                        .trailing(
                            Button::outline("open-login-items")
                                .size(ButtonSize::Small)
                                .child("Allow…")
                                .on_click(|_, _, cx| cx.open_url(login_item::LOGIN_ITEMS_PANE_URL)),
                        ),
                );
            }
            _ if unavailable => {
                col = col.child(
                    div()
                        // Row's 2pt selection bar + its left padding.
                        .pl(cx.theme().space.md + px(2.))
                        .child(mono("only from Helm.app", c.text_muted, cx)),
                );
            }
            _ => {}
        }
        col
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
            .gap(px(22.))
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
                    .child(self.header(cx)),
            )
            .child(self.shortcuts(cx))
            .child(
                div()
                    .flex()
                    .gap(t.space.xxl)
                    .child(self.permissions(cx))
                    .child(self.general(cx)),
            )
    }
}

//! The settings view: header, a strip while permissions are being set up,
//! shortcuts grouped Snap / Window / Display, and a footer.

use std::rc::Rc;

use gpui_kit::{
    AnyWindowHandle, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, div,
    point, px,
};
use kit::{ActiveTheme, Theme, Toast};

use super::recorder::{Plain, Recorder};
use super::status::{self, InputMonitoringAsked, Snapshot};
use crate::config::Config;
use crate::hyper::{self, Health, Recording};
use crate::setup;
use crate::state::AppState;

/// Traffic lights' inset from the window's top-left corner. AppKit sizes its
/// titlebar container to `button height (16pt) + 2 * y`, centring the lights.
pub const TRAFFIC_LIGHTS: Point<Pixels> = point(px(16.), px(12.));

/// Transparent titlebar strip above the header: matches AppKit's container
/// (`16 + 2 * TRAFFIC_LIGHTS.y`) so the header starts just below the lights.
const TITLEBAR: Pixels = px(40.);

pub struct Settings {
    pub(super) status: Snapshot,
    /// A permission was missing at some point while this window was open, or
    /// before a relaunch.
    pub(super) setup: bool,
    /// `setup` may be saved for the next launch: nobody has seen it end.
    pub(super) unseen: bool,
    /// As of the last poll.
    pub(super) health: Health,
    /// Someone came back to the window after being asked for Input Monitoring.
    pub(super) back: bool,
    pub(super) active: bool,
    /// Snapshot mode pins `status` and the recorder.
    pub(super) frozen: bool,
    pub(super) recorder: Recorder,
    /// The tap records instead of running chords while this is held.
    pub(super) capture: Option<Recording>,
    /// The row a press in the window just stopped recording, so its own
    /// click doesn't start it again.
    pub(super) stopped_by_press: Option<geometry::Action>,
    /// Clears the saved tint.
    pub(super) untint: Option<Task<()>>,
    /// For the toast layer, which belongs to the window rather than the view.
    window: AnyWindowHandle,
    _subscriptions: Vec<Subscription>,
    /// Dropped with the view when the window closes, which stops polling.
    _poll: Task<()>,
}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let view = cx.entity().downgrade();
        let this_window = window.window_handle();
        let subscriptions = vec![
            kit::theme::follow_system(window, cx),
            cx.observe_global::<Config>(|_, cx| cx.notify()),
            // Pause stops Hyper, and with it recording.
            cx.observe_global::<AppState>(|this, cx| this.hyper_changed(cx)),
            // Window blur stops recording. Coming back may be from System Settings.
            cx.observe_window_activation(window, |this, window, cx| {
                this.active = window.is_window_active();
                if this.active {
                    this.back = cx.has_global::<InputMonitoringAsked>();
                    this.finish_setup();
                    cx.notify();
                } else {
                    this.cancel(cx);
                }
            }),
            // Before key bindings, so Return, Space and Tab are keys to
            // record rather than presses of the focused control.
            cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() != this_window {
                    return;
                }
                let Some(key) = Plain::of(&event.keystroke) else {
                    return;
                };
                let taken = view
                    .update(cx, |this, cx| this.plain(key, cx))
                    .unwrap_or(false);
                if taken {
                    cx.stop_propagation();
                }
            }),
        ];
        let status = Snapshot::read();
        let setup = !status.missing().is_empty() || setup::in_progress();
        Self {
            status,
            setup,
            unseen: setup,
            health: hyper::health(cx),
            back: cx.has_global::<InputMonitoringAsked>(),
            active: window.is_window_active(),
            frozen: false,
            recorder: Recorder::default(),
            capture: None,
            stopped_by_press: None,
            untint: None,
            window: this_window,
            _subscriptions: subscriptions,
            _poll: status::poll(cx),
        }
    }

    /// Show the recorder in this state (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_recorder(&mut self, recorder: Recorder, cx: &mut Context<Self>) {
        self.frozen = true;
        self.recorder = recorder;
        self.announce(cx);
        cx.notify();
    }

    /// Shows `toast`, in place of any open one; `None` takes it away. After
    /// this update, as the window may be mid-update.
    pub(super) fn toast(&self, toast: Option<Rc<dyn Fn() -> Toast>>, cx: &mut Context<Self>) {
        let window = self.window;
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| match toast {
                Some(toast) => kit::show_toast(window, cx, move || toast()),
                None => kit::dismiss_toast(window, cx),
            });
        });
    }
}

pub(super) fn mono(text: impl Into<SharedString>, color: Hsla, t: &Theme) -> Div {
    div()
        .font_family(t.fonts.mono.clone())
        .text_size(t.text.caption)
        .text_color(color)
        .child(text.into())
}

/// Small muted UI-font text (labels, notes, hints).
pub(super) fn muted(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .text_size(t.text.small)
        .text_color(t.colors.text_muted)
        .child(text.into())
}

pub(super) fn column() -> Div {
    div().flex().flex_col()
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
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let c = t.colors;
        div()
            .id("settings")
            .size_full()
            .bg(c.background)
            .text_color(c.text)
            .font_family(t.fonts.ui.clone())
            .px(t.space.margin)
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(16.))
            // A press anywhere stops recording; a row's own click follows.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.pressed(cx)),
            )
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
            .children(self.notice(cx))
            .child(self.shortcuts(cx))
            .child(div().flex_1())
            .child(self.footer(cx))
    }
}

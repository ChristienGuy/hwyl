//! The onboarding view: big keys and one line on what to do with them, over
//! water that the window seems to hold. Then settings, under both.

use std::time::Duration;

use geometry::{Action, Fraction, Side, SnapState};
use gpui_kit::base::{Transition, transition};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px, size,
};
use kit::{ActiveTheme as _, BigKey, Button, Sea, Status, StatusDot, Theme};
use platform::keys::KeyCode;

use super::progress::{Ask, Progress};
use crate::actions;
use crate::config::Config;
use crate::readiness::{self, Off, Permission};
use crate::settings::{self, InputMonitoringAsked, Settings};
use crate::setup;

/// How often the permissions are read.
const POLL: Duration = Duration::from_secs(1);

/// How long the key just pressed stays before the next one takes its place.
const TURN: Duration = Duration::from_millis(140);
/// How long after the first snap Caps Lock becomes ✦: once the window's own
/// jump has been seen.
const LEARN: Duration = Duration::from_millis(450);

/// Clear of the traffic lights and the window's sides.
const TOP: Pixels = px(48.);
const SIDE: Pixels = px(32.);
const KEY_GAP: Pixels = px(16.);
/// Room for a name, why, and a button.
const ROWS: Pixels = px(464.);
const ROW: Pixels = px(56.);
/// From the window's corner to Skip.
const SKIP: (Pixels, Pixels) = (px(20.), px(18.));

/// The water, and where the boat is on it: lower while there are rows to read,
/// and the boat out of their way.
const LOW: (Pixels, f32) = (px(88.), 0.15);
const CALM: (Pixels, f32) = (px(130.), 0.57);
/// How much of a snapped window's area is water. The same at every size, so a
/// narrower window stands deeper.
const WATER: f32 = 0.15;
/// Clear of the size, which floats left of the middle.
const SNAPPED_BOAT: f32 = 0.79;
/// The size as text: to the window's width, within reason, and how much of it
/// is above water.
const AFLOAT: f32 = 0.42;
const AFLOAT_MIN: f32 = 170.;
const AFLOAT_MAX: f32 = 300.;
const ABOVE_WATER: f32 = 0.74;

/// What there is to do.
#[derive(Debug, Clone, PartialEq)]
enum Stage {
    /// Turn on what is missing. Nothing is, for a moment, until Hyper runs.
    Permissions {
        missing: Vec<Permission>,
        /// Also offer to quit and reopen.
        reopen: bool,
    },
    /// Everything is on, but shortcuts keep failing to start.
    Stuck,
    /// From the menu bar.
    Paused,
    Press(Side, Ask),
    /// Every size has been seen.
    Done,
}

pub struct Onboarding {
    progress: Progress,
    /// Caps Lock is.
    held: bool,
    /// The key that was just pressed.
    down: Option<KeyCode>,
    _turn: Option<Task<()>>,
    /// Caps Lock has worked, so it is ✦ now.
    learned: bool,
    _learn: Option<Task<()>>,
    /// Someone came back after being asked for Input Monitoring.
    back: bool,
    /// Moved by Hwyl, and not put back.
    away: bool,
    /// Once it is over: what it turns into.
    settings: Option<Entity<Settings>>,
    /// Nothing but settings is left.
    gone: bool,
    /// The window goes because the app does.
    quitting: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _poll: Task<()>,
}

impl Onboarding {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        readiness::check(cx);
        let focus = cx.focus_handle();
        // For Return.
        focus.focus(window, cx);
        let subscriptions = vec![
            kit::theme::follow_system(window, cx),
            cx.observe_global::<Config>(|_, cx| cx.notify()),
            readiness::observe(cx, |this, cx| {
                if readiness::now(cx).off.is_some() {
                    // Nobody will say when it comes up.
                    this.held = false;
                }
                cx.notify();
            }),
            // Coming back may be from System Settings.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.back = cx.has_global::<InputMonitoringAsked>();
                    cx.notify();
                }
            }),
            // macOS quits the app to turn Input Monitoring on: not over yet.
            cx.on_app_quit(|this, _| {
                this.quitting = true;
                async {}
            }),
            cx.on_release(|this, cx| {
                let granted = readiness::now(cx).missing.is_empty();
                if this.settings.is_none() && !this.quitting && granted {
                    finish(cx);
                }
            }),
        ];
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let more = this.update(cx, |this, cx| {
                    let more = this.settings.is_none();
                    // From then on settings reads them.
                    if more {
                        readiness::check(cx);
                    }
                    more
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        });
        Self {
            progress: Progress::default(),
            held: false,
            down: None,
            _turn: None,
            learned: false,
            _learn: None,
            back: cx.has_global::<InputMonitoringAsked>(),
            away: false,
            settings: None,
            gone: false,
            quitting: false,
            focus,
            _subscriptions: subscriptions,
            _poll: poll,
        }
    }

    fn stage(&self, cx: &gpui_kit::App) -> Stage {
        let ready = readiness::now(cx);
        let permissions = || Stage::Permissions {
            missing: ready.missing.clone(),
            reopen: self.back && ready.missing == [Permission::InputMonitoring],
        };
        if !ready.missing.is_empty() {
            return permissions();
        }
        match ready.off {
            Some(Off::Stuck) => return Stage::Stuck,
            Some(Off::Paused) => return Stage::Paused,
            // About to.
            Some(Off::NotStarted | Off::Missing) if !self.progress.started() => {
                return permissions();
            }
            _ => {}
        }
        let config = cx.global::<Config>();
        match self
            .progress
            .next(|side| config.key_for(snap(side)).is_some())
        {
            Some((side, ask)) => Stage::Press(side, ask),
            None => Stage::Done,
        }
    }

    pub fn held(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            return;
        }
        self.held = down;
        // Doing as told, but still in System Settings, which would be the
        // window to move.
        let first = matches!(self.stage(cx), Stage::Press(_, Ask::Hold));
        if down && first && !window.is_window_active() {
            cx.activate(true);
            window.activate_window();
        }
        cx.notify();
    }

    pub fn moved(&mut self, action: Action, state: Option<SnapState>, cx: &mut Context<Self>) {
        self.away = state.is_some();
        if self.settings.is_some() {
            return;
        }
        self.progress.moved(state);
        if self.progress.place().is_some() {
            self.press(action, cx);
        }
        cx.notify();
    }

    /// Shows its key go down, then lets the next one take its place.
    fn press(&mut self, action: Action, cx: &mut Context<Self>) {
        self.down = cx.global::<Config>().key_for(action);
        self._turn = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TURN).await;
            let _ = this.update(cx, |this, cx| {
                this.down = None;
                cx.notify();
            });
        }));
        if self._learn.is_none() {
            self._learn = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LEARN).await;
                let _ = this.update(cx, |this, cx| {
                    this.learned = true;
                    cx.notify();
                });
            }));
        }
    }

    /// Pin the keys as after a press (pictures only).
    #[cfg(feature = "snapshot")]
    pub fn settle(&mut self) {
        (self.down, self.learned) = (None, true);
    }

    /// Pin them during the first one (pictures only).
    #[cfg(feature = "snapshot")]
    pub fn press_now(&mut self, action: Action, cx: &gpui_kit::App) {
        // Or it would be over by the time it is drawn.
        (self._turn, self._learn) = (None, None);
        self.held = true;
        self.learned = false;
        self.down = cx.global::<Config>().key_for(action);
    }

    #[cfg(all(test, feature = "snapshot"))]
    pub fn is_gone(&self) -> bool {
        self.gone
    }

    /// Turns into settings: finished, or skipped.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            return;
        }
        // Before settings reads what is saved.
        finish(cx);
        let size = size(settings::WIDTH, Settings::opening_height(cx));
        self.settings = Some(settings::build(window, cx));
        // Only in front is it the window that would be put back.
        let put_back = self.away && window.is_window_active();
        let drain = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            cx.theme().motion.drain
        };
        cx.spawn_in(window, async move |this, cx| {
            if put_back {
                // Outside any `cx.update`, like every action.
                actions::perform(Action::Restore, cx);
            }
            let _ = cx.update(|window, _| {
                if window.viewport_size() != size && !window.is_fullscreen() {
                    window.resize(size);
                }
            });
            cx.background_executor().timer(drain).await;
            let _ = this.update(cx, |this, cx| {
                this.gone = true;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

/// Never again. With shortcuts on there is nothing left for settings to say
/// either.
fn finish(cx: &gpui_kit::App) {
    setup::finish_onboarding();
    if !readiness::now(cx).is_wrong() {
        setup::finish();
    }
}

fn snap(side: Side) -> Action {
    match side {
        Side::Left => Action::SnapLeft,
        Side::Right => Action::SnapRight,
    }
}

fn fraction(size: Fraction) -> &'static str {
    match size {
        Fraction::Half => "½",
        Fraction::Third => "⅓",
        Fraction::TwoThirds => "⅔",
    }
}

/// The key as written in a line of text.
fn written(key: &kit::Key) -> SharedString {
    if *key == kit::Key::SPACE {
        key.name().clone()
    } else {
        key.glyph().clone()
    }
}

/// Text that screen readers find: GPUI keeps plain text from them.
fn said(id: &'static str, text: impl Into<SharedString>) -> gpui_kit::Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Label)
        // Like a keycap: macOS reads a label's value.
        .aria_value(text.clone())
        .child(text)
}

fn row(what: &'static str, why: &'static str, end: AnyElement, t: &Theme) -> Div {
    div()
        .h(ROW)
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .id(what)
                .role(Role::Label)
                .aria_value(format!("{what} — {why}"))
                .flex_1()
                .min_w_0()
                .text_size(t.text.body)
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .child(what)
                .child(
                    div()
                        .text_size(t.text.small)
                        .line_height(px(16.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(t.colors.text_muted)
                        .child(why),
                ),
        )
        .child(end)
}

fn permissions(missing: &[Permission], reopen: bool, t: &Theme) -> Div {
    let accessibility = missing.iter().find(|&&p| p != Permission::InputMonitoring);
    let input_monitoring = missing.iter().find(|&&p| p == Permission::InputMonitoring);
    let end = |missing: Option<&Permission>| match missing {
        Some(&permission) => {
            let id = ("allow", permission as usize);
            // The first to do.
            if missing == accessibility.or(input_monitoring) {
                Button::primary(id)
            } else {
                Button::outline(id)
            }
            .child(permission.allow())
            .on_click(move |_, _, cx| permission.request(cx))
            .into_any_element()
        }
        None => div()
            .flex()
            .items_center()
            .gap(t.space.sm)
            .text_size(t.text.label)
            .child(StatusDot::new("on", Status::Ok))
            .child("On")
            .into_any_element(),
    };
    let why = match accessibility {
        Some(Permission::AccessibilityForAll) => "On for some apps only",
        _ => "Moves your windows",
    };
    let line = || div().h(px(1.)).bg(t.colors.border);
    div()
        .w_full()
        .max_w(ROWS)
        .flex()
        .flex_col()
        .child(row("Accessibility", why, end(accessibility), t))
        .child(line())
        .child(row(
            "Input Monitoring",
            "Sees Caps Lock, and the key you press with it",
            end(input_monitoring),
            t,
        ))
        .when(reopen, |rows| {
            rows.child(line()).child(row(
                "Already on?",
                "Quit and reopen to finish",
                reopen_button(Button::outline("quit-and-reopen")).into_any_element(),
                t,
            ))
        })
}

fn reopen_button(button: Button) -> Button {
    button
        .child("Quit & Reopen")
        .on_click(|_, _, cx| settings::quit_and_reopen(cx))
}

impl Onboarding {
    /// The key to show beside Caps Lock.
    fn key(&self, stage: &Stage, cx: &gpui_kit::App) -> Option<kit::Key> {
        let side = match stage {
            Stage::Press(side, _) => Some(*side),
            Stage::Done => self.progress.place().map(|(side, _)| side),
            _ => return None,
        };
        let config = cx.global::<Config>();
        let next = side.and_then(|side| config.key_for(snap(side)));
        self.down.or(next).map(settings::key)
    }

    fn line(&self, stage: &Stage, cx: &gpui_kit::App) -> String {
        let key = |side: Side| {
            let key = cx.global::<Config>().key_for(snap(side));
            key.map(|key| written(&settings::key(key)))
                .unwrap_or_default()
        };
        match stage {
            Stage::Permissions { .. } => "Turn on two permissions".into(),
            Stage::Stuck => "Shortcuts didn't start".into(),
            Stage::Paused => "Hwyl is paused".into(),
            Stage::Press(side, Ask::Hold) => format!("Hold Caps Lock, press {}", key(*side)),
            Stage::Press(side, Ask::Again) => format!("Press {} again", key(*side)),
            Stage::Press(side, Ask::Now) => format!("Now press {}", key(*side)),
            Stage::Done => "Hwyl!".into(),
        }
    }

    /// The keys, and what to do.
    fn talk(&self, stage: &Stage, t: &Theme, cx: &mut Context<Self>) -> Div {
        let key = self.key(stage, cx);
        let snapped = self.progress.place().is_some();
        let (text, line, above) = if snapped {
            (t.text.hero, px(40.), px(28.))
        } else {
            (t.text.heading, px(32.), px(24.))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .gap(KEY_GAP)
                    .child(
                        BigKey::caps_lock("caps")
                            .pressed(self.held)
                            .learned(self.learned),
                    )
                    .children(key.map(|key| BigKey::new("key", key).pressed(self.down.is_some()))),
            )
            .child(
                said("line", self.line(stage, cx))
                    .mt(above)
                    .text_size(text)
                    .line_height(line)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_align(gpui_kit::TextAlign::Center),
            )
            .map(|talk| match stage {
                Stage::Permissions { missing, reopen } => talk
                    .child(permissions(missing, *reopen, t).mt(t.space.md))
                    .child(
                        said("promise", "Nothing you type is saved or sent anywhere.")
                            .mt(t.space.sm)
                            .text_size(t.text.small)
                            .line_height(px(16.))
                            .text_color(t.colors.text_muted),
                    ),
                Stage::Stuck => talk.child(
                    div()
                        .mt(t.space.lg)
                        .child(reopen_button(Button::primary("quit-and-reopen"))),
                ),
                Stage::Paused => talk.child(
                    div().mt(t.space.lg).child(
                        Button::primary("resume")
                            .child("Resume")
                            .on_click(|_, _, cx| readiness::set_paused(false, cx)),
                    ),
                ),
                Stage::Press(..) => talk,
                Stage::Done => talk.child(
                    div().mt(t.space.lg).child(
                        Button::primary("open")
                            .child("Open Settings")
                            .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
                    ),
                ),
            })
    }
}

impl Render for Onboarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let leaving = self.settings.is_some();
        // Both from the start, so there is something to change from.
        let motion = t.motion;
        let going = transition(
            "going",
            if leaving { 0. } else { 1. },
            Transition::new(motion.enter),
            window,
            cx,
        );
        let coming = transition(
            "coming",
            if leaving { 1. } else { 0. },
            // While the water is still high, or the window would look empty.
            Transition::new(motion.drain / 2).delay(motion.drain / 8),
            window,
            cx,
        );
        let root = div()
            .id("onboarding")
            .relative()
            .size_full()
            .bg(t.colors.background)
            .text_color(t.colors.text)
            .font_family(t.fonts.ui.clone())
            .track_focus(&self.focus)
            .children(self.settings.clone().map(|settings| {
                div()
                    .absolute()
                    .inset_0()
                    .opacity(if self.gone { 1. } else { coming })
                    .child(settings)
            }));
        if self.gone {
            return root;
        }

        let stage = self.stage(cx);
        let view = window.viewport_size();
        let (width, height) = (f32::from(view.width), f32::from(view.height));
        let place = self.progress.place().filter(|_| !leaving);
        let afloat = place.map(|(_, size)| {
            let text = (width * AFLOAT).clamp(AFLOAT_MIN, AFLOAT_MAX);
            (fraction(size), text)
        });
        let (depth, boat) = match place {
            Some((_, size)) => (px(height * WATER / size.value() as f32), SNAPPED_BOAT),
            None if matches!(stage, Stage::Permissions { .. }) => LOW,
            None => CALM,
        };
        let under = depth + px(afloat.map_or(0., |(_, text)| text * ABOVE_WATER));
        let sea = Sea::new("sea").depth(depth).boat(boat).draining(leaving);
        let sea = match afloat {
            Some((text, size)) => sea.floating(text, px(size)),
            None => sea,
        };
        let skippable = stage != Stage::Done;
        root.child(div().absolute().inset_0().child(sea))
            .when(going > 0., |root| {
                root.child(
                    div()
                        .absolute()
                        .top(TOP)
                        .left(SIDE)
                        .right(SIDE)
                        .bottom(under)
                        .opacity(going)
                        .child(self.talk(&stage, &t, cx)),
                )
                .when(skippable, |root| {
                    root.child(
                        div()
                            .absolute()
                            .debug_selector(|| "skip".into())
                            .right(SKIP.0)
                            .bottom(SKIP.1)
                            .opacity(going)
                            .child(Button::outline("skip").child("Skip").on_click(
                                cx.listener(|this, _, window, cx| this.leave(window, cx)),
                            )),
                    )
                })
            })
            .when(!leaving, |root| {
                root.child(
                    settings::drag_handle("titlebar")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(TOP),
                )
                .on_key_down(cx.listener(
                    |this, event: &KeyDownEvent, window, cx| {
                        let bare = !event.keystroke.modifiers.modified();
                        if bare && event.keystroke.key == "enter" && this.stage(cx) == Stage::Done {
                            this.leave(window, cx);
                        }
                    },
                ))
            })
    }
}

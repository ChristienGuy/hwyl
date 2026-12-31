//! The open toast in a window, how long it stays, and drawing it.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::base::{Presence, Root, RootPlugin, Transition};
use gpui_kit::{
    App, Context, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, StatefulInteractiveElement as _, Styled as _, Subscription,
    Task, Window, deferred, div, px,
};

use super::Toast;
use crate::ActiveTheme as _;

/// How long a toast stays. Long enough to read a line and reach its action.
pub(crate) const LIFETIME: Duration = Duration::from_secs(6);
/// How far a toast rises as it fades in.
pub(super) const RISE: Pixels = px(8.);
/// From the window's bottom edge: the same as its sides.
pub(crate) const BOTTOM: Pixels = px(20.);
/// Over the window's content and its popups, under tooltips, so its own
/// keycaps and button can show theirs.
const PRIORITY: usize = gpui_kit::base::TOP_PRIORITY;

pub(super) fn of(window: &Window, cx: &App) -> Option<Entity<Layer>> {
    window.root::<Root>()??.read(cx).plugin::<Layer>()
}

type Gone = Box<dyn FnOnce(&mut App)>;

struct Shown {
    build: Rc<dyn Fn() -> Toast>,
    gone: Option<Gone>,
    /// Tells one toast's motion from the one it replaced.
    serial: usize,
    /// The pointer is over it.
    hovered: bool,
    /// Its action was clicked. It runs once: the button is still there as the
    /// toast fades.
    acted: bool,
    phase: Phase,
}

/// Dropping a task ends it, so each phase takes its own with it.
enum Phase {
    /// The pointer is over it, or focus is in its action: the countdown waits,
    /// with this much of [`LIFETIME`] left.
    Held {
        left: Duration,
    },
    Counting {
        ends: Instant,
        _end: Task<()>,
    },
    /// Fading out.
    Leaving {
        _removal: Task<()>,
    },
}

impl Shown {
    fn leaving(&self) -> bool {
        matches!(self.phase, Phase::Leaving { .. })
    }
}

/// A window's toast. Registered in [`crate::init`]; every `Root` has one.
pub(crate) struct Layer {
    shown: Option<Shown>,
    serial: usize,
    /// Focus is in the open toast's action. Stays when another replaces it.
    focused: bool,
    /// The toast's host. Clicking anywhere on the toast focuses it, which
    /// holds nothing: only focus inside it, on its action, does.
    focus: FocusHandle,
    _focus_watch: [Subscription; 4],
}

impl RootPlugin for Layer {
    fn has_open_layers(&self, _: &App) -> bool {
        self.shown.is_some()
    }
}

impl Layer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        // Every change of focus into, out of or within the host.
        let _focus_watch = [
            cx.on_focus_in(&focus, window, |this, window, cx| {
                this.sync_focus(window, cx);
            }),
            cx.on_focus_out(&focus, window, |this, _, window, cx| {
                this.sync_focus(window, cx);
            }),
            cx.on_focus(&focus, window, |this, window, cx| {
                this.sync_focus(window, cx);
            }),
            cx.on_blur(&focus, window, |this, window, cx| {
                this.sync_focus(window, cx);
            }),
        ];
        Self {
            shown: None,
            serial: 0,
            focused: false,
            focus,
            _focus_watch,
        }
    }

    pub fn show(
        &mut self,
        build: Rc<dyn Fn() -> Toast>,
        gone: Option<Gone>,
        cx: &mut Context<Self>,
    ) {
        self.serial += 1;
        self.shown = Some(Shown {
            build,
            gone,
            serial: self.serial,
            // The pointer may be where the old one was; the next move says.
            hovered: false,
            acted: false,
            phase: Phase::Held { left: LIFETIME },
        });
        self.hold_or_count(cx);
        cx.notify();
    }

    /// Its action was clicked: closes it, and says whether to run the action.
    pub fn act(&mut self, cx: &mut Context<Self>) -> bool {
        let first = match &mut self.shown {
            Some(shown) => !std::mem::replace(&mut shown.acted, true),
            // Only drawn, not shown.
            None => true,
        };
        self.dismiss(cx);
        first
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_mut().filter(|shown| !shown.leaving()) else {
            return;
        };
        if let Some(gone) = shown.gone.take() {
            // It may show another, here.
            cx.defer(gone);
        }
        let fade = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            cx.theme().motion.fade
        };
        let removal = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(fade).await;
            this.update(cx, |this, cx| {
                this.shown = None;
                // Its action went with it, and focus with that.
                this.focused = false;
                cx.notify();
            })
            .ok();
        });
        shown.phase = Phase::Leaving { _removal: removal };
        cx.notify();
    }

    /// Holds the countdown or lets it go on, after what decides it changed.
    fn hold_or_count(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        let held = shown.hovered || self.focused;
        let now = cx.background_executor().now();
        shown.phase = match shown.phase {
            Phase::Counting { ends, .. } if held => Phase::Held {
                left: ends.saturating_duration_since(now),
            },
            Phase::Held { left } if !held => Phase::Counting {
                ends: now + left,
                _end: cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(left).await;
                    this.update(cx, |this, cx| this.dismiss(cx)).ok();
                }),
            },
            _ => return,
        };
    }

    /// Held while focus is on something inside the host (its action), not on
    /// the host itself.
    fn sync_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.focused = self.focus.contains_focused(window, cx) && !self.focus.is_focused(window);
        self.hold_or_count(cx);
    }

    fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if let Some(shown) = &mut self.shown {
            shown.hovered = hovered;
        }
        self.hold_or_count(cx);
    }
}

impl Render for Layer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let host = div()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .items_center()
            .px(cx.theme().space.margin)
            .pb(BOTTOM);
        let Some(shown) = &self.shown else {
            return host;
        };
        let motion = cx.theme().motion;
        // In over `enter`, as a tooltip; out over `fade`, standing still.
        let sample = Presence::new(ElementId::from(("toast", shown.serial)), !shown.leaving())
            .transition(Transition::new(if shown.leaving() {
                motion.fade
            } else {
                motion.enter
            }))
            .sample(window, cx);
        if !sample.should_render() {
            return host;
        }
        let progress = sample.progress;
        let rise = if shown.leaving() {
            px(0.)
        } else {
            RISE * (1. - progress)
        };
        let this = cx.weak_entity();
        host.child(
            deferred(
                div()
                    .id(("toast-host", shown.serial))
                    .debug_selector(|| "toast".into())
                    // Nothing behind it takes the pointer.
                    .occlude()
                    // Focus on its action holds it open, as the pointer does.
                    // Focus on the host itself, from a click on its text, doesn't.
                    .track_focus(&self.focus)
                    .on_hover(move |hovered, _, cx| {
                        this.update(cx, |this, cx| this.hover(*hovered, cx)).ok();
                    })
                    .relative()
                    .top(rise)
                    .opacity(progress)
                    .child((shown.build)()),
            )
            .with_priority(PRIORITY),
        )
    }
}

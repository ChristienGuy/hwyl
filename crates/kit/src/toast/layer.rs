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
pub(crate) const BOTTOM: Pixels = px(36.);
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
    leaving: bool,
}

/// A window's toast. Registered in [`crate::init`]; every `Root` has one.
pub(crate) struct Layer {
    shown: Option<Shown>,
    serial: usize,
    /// Of [`LIFETIME`], what the open toast has left.
    left: Duration,
    /// When the countdown last started; `None` while it waits.
    since: Option<Instant>,
    /// The pointer is over it, or focus is in its action: the countdown waits.
    hovered: bool,
    focused: bool,
    /// The toast's host. Clicking anywhere on the toast focuses it, which
    /// holds nothing: only focus inside it, on its action, does.
    focus: FocusHandle,
    _focus_watch: [Subscription; 4],
    /// Ends the countdown, or removes a toast once it has faded.
    timer: Option<Task<()>>,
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
                this.sync_focus(window, cx)
            }),
            cx.on_focus_out(&focus, window, |this, _, window, cx| {
                this.sync_focus(window, cx)
            }),
            cx.on_focus(&focus, window, |this, window, cx| {
                this.sync_focus(window, cx)
            }),
            cx.on_blur(&focus, window, |this, window, cx| {
                this.sync_focus(window, cx)
            }),
        ];
        Self {
            shown: None,
            serial: 0,
            left: LIFETIME,
            since: None,
            hovered: false,
            focused: false,
            focus,
            _focus_watch,
            timer: None,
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
            leaving: false,
        });
        self.left = LIFETIME;
        // The pointer may be where the old one was; the next move says.
        self.hovered = false;
        // Focus stays where it is: a new toast keeps waiting if it is inside.
        self.count_down(cx);
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_mut().filter(|s| !s.leaving) else {
            return;
        };
        shown.leaving = true;
        if let Some(gone) = shown.gone.take() {
            // It may show another, here.
            cx.defer(gone);
        }
        let serial = shown.serial;
        let fade = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            cx.theme().motion.fade
        };
        self.since = None;
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(fade).await;
            this.update(cx, |this, cx| {
                if this.shown.as_ref().is_some_and(|s| s.serial == serial) {
                    this.shown = None;
                    // Its action went with it, and focus with that.
                    this.focused = false;
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn count_down(&mut self, cx: &mut Context<Self>) {
        let running = self.shown.as_ref().is_some_and(|s| !s.leaving) && !self.held();
        if !running {
            self.since = None;
            self.timer = None;
            return;
        }
        self.since = Some(cx.background_executor().now());
        let left = self.left;
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(left).await;
            this.update(cx, |this, cx| this.dismiss(cx)).ok();
        }));
    }

    /// Held while focus is on something inside the host (its action), not on
    /// the host itself.
    fn sync_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        let inside = self.focus.contains_focused(window, cx) && !self.focus.is_focused(window);
        self.set_held(Hold::Focus, inside, cx);
    }

    fn held(&self) -> bool {
        self.hovered || self.focused
    }

    fn set_held(&mut self, hold: Hold, on: bool, cx: &mut Context<Self>) {
        let was = self.held();
        match hold {
            Hold::Hover => self.hovered = on,
            Hold::Focus => self.focused = on,
        }
        if was == self.held() || self.shown.as_ref().is_none_or(|s| s.leaving) {
            return;
        }
        if self.held() {
            if let Some(since) = self.since.take() {
                let now = cx.background_executor().now();
                self.left = self.left.saturating_sub(now.duration_since(since));
            }
            self.timer = None;
        } else {
            self.count_down(cx);
        }
    }
}

#[derive(Clone, Copy)]
enum Hold {
    Hover,
    Focus,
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
        let sample = Presence::new(ElementId::from(("toast", shown.serial)), !shown.leaving)
            .transition(Transition::new(if shown.leaving {
                motion.fade
            } else {
                motion.enter
            }))
            .sample(window, cx);
        if !sample.should_render() {
            return host;
        }
        let progress = sample.progress;
        let rise = if shown.leaving {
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
                        this.update(cx, |this, cx| this.set_held(Hold::Hover, *hovered, cx))
                            .ok();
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

//! Which tooltip is open in a window, and drawing it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui_kit::base::{Placement, Positioner, Root, RootPlugin};
use gpui_kit::{
    Animation, AnimationExt as _, App, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeystrokeEvent, MouseDownEvent, ParentElement as _,
    Pixels, Point, Render, ScrollEvent, Styled as _, Subscription, Task, Window, canvas, deferred,
    div, px,
};

use super::TooltipContent;
use crate::ActiveTheme as _;

/// Hover time before the first tooltip shows.
pub(super) const DELAY: Duration = Duration::from_millis(500);
/// After the last tooltip closes, others still show without delay for this long.
pub(super) const SKIP_WINDOW: Duration = Duration::from_millis(300);
/// How far the first tooltip rises as it fades in.
const RISE: Pixels = px(4.);
/// Between the element and its tooltip, clear of the focus ring.
pub(super) const GAP: Pixels = px(6.);
/// Above every other layer.
const PRIORITY: usize = gpui_kit::base::TOP_PRIORITY + 1;

/// A trigger on screen. The window keeps it for as long as the element is
/// drawn, so a dead [`Weak`] means the element has gone.
pub struct Live {
    /// How many ids lead to it: of two nested triggers, the inner has more.
    depth: usize,
    /// Focus is on or inside the element while this contains it.
    pub focus: FocusHandle,
    bounds: Cell<Bounds<Pixels>>,
    content: RefCell<Option<Rc<dyn TooltipContent>>>,
    hovered: Cell<bool>,
    _focus: RefCell<Vec<Subscription>>,
}

impl Live {
    pub fn new(depth: usize, window: &mut Window, cx: &mut App) -> Rc<Self> {
        let live = Rc::new(Self {
            depth,
            focus: cx.focus_handle(),
            bounds: Cell::default(),
            content: RefCell::default(),
            hovered: Cell::default(),
            _focus: RefCell::default(),
        });
        // Weak: the subscriptions belong to `live`.
        let (to, from) = (Rc::downgrade(&live), Rc::downgrade(&live));
        let subscriptions = vec![
            window.on_focus_in(&live.focus, cx, move |window, cx| {
                after_draw(window, cx, &to, Layer::focus);
            }),
            window.on_focus_out(&live.focus, cx, move |_, window, cx| {
                after_draw(window, cx, &from, Layer::blur);
            }),
        ];
        live._focus.replace(subscriptions);
        live
    }

    /// Takes this frame's position and content.
    pub fn update(
        self: &Rc<Self>,
        bounds: Bounds<Pixels>,
        content: Rc<dyn TooltipContent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.replace(Some(content));
        // The layer was laid out before this element was placed, so its
        // tooltip catches up on the next frame.
        if self.bounds.replace(bounds) != bounds
            && let Some(layer) = layer(window, cx)
            && layer.read(cx).follows(self)
        {
            cx.defer(move |cx| layer.update(cx, |_, cx| cx.notify()));
        }
    }

    pub fn set_hovered(self: &Rc<Self>, hovered: bool, window: &mut Window, cx: &mut App) {
        if self.hovered.replace(hovered) != hovered {
            with_layer(window, cx, |layer, window, cx| {
                layer.hover(self, hovered, window, cx);
            });
        }
    }
}

fn layer(window: &Window, cx: &App) -> Option<Entity<Layer>> {
    window.root::<Root>()??.read(cx).plugin::<Layer>()
}

/// Whether an open tooltip is being drawn, rather than the window's content.
/// Only while drawing.
pub fn in_tooltip(window: &Window, cx: &App) -> bool {
    layer(window, cx).is_some_and(|layer| layer.entity_id() == window.current_view())
}

fn with_layer(
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut Layer, &mut Window, &mut Context<Layer>),
) {
    if let Some(layer) = layer(window, cx) {
        layer.update(cx, |layer, cx| f(layer, window, cx));
    }
}

/// GPUI reports focus at the end of a draw, when asking for another one does
/// nothing.
fn after_draw(
    window: &Window,
    cx: &mut App,
    trigger: &Weak<Live>,
    f: fn(&mut Layer, Weak<Live>, &mut Window, &mut Context<Layer>),
) {
    let trigger = trigger.clone();
    window.defer(cx, move |window, cx| {
        with_layer(window, cx, |layer, window, cx| {
            f(layer, trigger, window, cx);
        });
    });
}

struct Open {
    trigger: Weak<Live>,
    /// Fades in; otherwise it is simply there.
    animated: bool,
    /// The side it went to, for the direction of the rise.
    side: Rc<Cell<Placement>>,
}

/// A window's tooltips. Registered in [`crate::init`]; every `Root` has one.
pub(crate) struct Layer {
    hovered: Vec<Weak<Live>>,
    focused: Vec<Weak<Live>>,
    open: Option<Open>,
    /// The trigger being hovered, and its [`DELAY`].
    waiting: Option<(Weak<Live>, Task<()>)>,
    closed_at: Option<Instant>,
    /// Closed by a press, a scroll, Escape or leaving the window: stays so
    /// until the pointer or focus reaches a trigger again.
    dismissed: bool,
    /// A key press just closed a hovered element's tooltip. GPUI draws between
    /// switching to the keyboard and handing out the key, so an Escape finds
    /// nothing open, though the tooltip was what it was for.
    yielded: bool,
    /// The window came to the front and no key has been pressed since. Focus
    /// returning by itself is not the user moving it.
    resumed: bool,
    _subscriptions: [Subscription; 2],
}

impl RootPlugin for Layer {
    fn has_open_layers(&self, _: &App) -> bool {
        self.open.is_some()
    }
}

impl Layer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (this, handle) = (cx.weak_entity(), window.window_handle());
        let keys = cx.intercept_keystrokes(move |event: &KeystrokeEvent, window, cx| {
            if window.window_handle() != handle {
                return;
            }
            let escape = event.keystroke.key == "escape";
            this.update(cx, |this, cx| {
                this.resumed = false;
                let yielded = std::mem::take(&mut this.yielded);
                if escape && (this.open.is_some() || yielded) {
                    // Closes the tooltip and nothing under it.
                    this.dismiss(cx);
                    cx.stop_propagation();
                }
            })
            .ok();
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.resumed = window.is_window_active();
            if !this.resumed {
                this.dismiss(cx);
            }
        });
        Self {
            hovered: Vec::new(),
            focused: Vec::new(),
            open: None,
            waiting: None,
            closed_at: None,
            dismissed: false,
            yielded: false,
            resumed: false,
            _subscriptions: [keys, activation],
        }
    }

    fn is_open(&self, trigger: &Rc<Live>) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| is(&open.trigger, trigger))
    }

    /// Whether where `trigger` is matters to what is drawn: its tooltip is
    /// open, or would be if it weren't scrolled out of sight.
    fn follows(&self, trigger: &Rc<Live>) -> bool {
        self.is_open(trigger) || self.focused.iter().any(|t| is(t, trigger))
    }

    fn hover(
        &mut self,
        trigger: &Rc<Live>,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hovered.retain(|other| !is(other, trigger));
        if hovered {
            self.hovered.push(Rc::downgrade(trigger));
            self.dismissed = false;
        }
        self.settle(window, cx);
    }

    fn focus(&mut self, trigger: Weak<Live>, window: &mut Window, cx: &mut Context<Self>) {
        if window.last_input_was_keyboard() && !self.resumed {
            self.focused.push(trigger);
            self.dismissed = false;
            self.settle(window, cx);
        }
    }

    fn blur(&mut self, trigger: Weak<Live>, window: &mut Window, cx: &mut Context<Self>) {
        self.focused.retain(|other| !other.ptr_eq(&trigger));
        self.settle(window, cx);
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.dismissed = true;
        self.close(cx);
    }

    /// The trigger whose tooltip should show: the innermost one with focus
    /// while the keyboard is in use, else the innermost under the pointer.
    fn target(&mut self, window: &Window) -> Option<Rc<Live>> {
        let pointer = window.mouse_position();
        self.focused.retain(|t| t.strong_count() > 0);
        // The element may have moved from under a still pointer.
        self.hovered.retain(|t| {
            t.upgrade().is_some_and(|t| {
                let over = t.bounds.get().contains(&pointer);
                t.hovered.set(over);
                over
            })
        });
        if self.dismissed {
            return None;
        }
        let candidates = if window.last_input_was_keyboard() {
            &self.focused
        } else {
            &self.hovered
        };
        candidates
            .iter()
            .filter_map(Weak::upgrade)
            // Focus can be on something scrolled out of sight.
            .filter(|t| !t.bounds.get().is_empty())
            .max_by_key(|t| t.depth)
    }

    /// Opens, swaps or closes to match [`Self::target`].
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target(window) else {
            self.close(cx);
            return;
        };
        if self.is_open(&target) {
            return;
        }
        let now = cx.background_executor().now();
        let warm = self.open.is_some()
            || self
                .closed_at
                .is_some_and(|at| now.duration_since(at) < SKIP_WINDOW);
        if warm || window.last_input_was_keyboard() {
            self.show(&target, false, cx);
        } else if !matches!(&self.waiting, Some((other, _)) if is(other, &target)) {
            let trigger = Rc::downgrade(&target);
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DELAY).await;
                this.update(cx, |this, cx| {
                    if let Some(target) = this.waiting.take().and_then(|(t, _)| t.upgrade()) {
                        this.show(&target, true, cx);
                    }
                })
                .ok();
            });
            self.waiting = Some((trigger, task));
        }
    }

    fn show(&mut self, target: &Rc<Live>, animated: bool, cx: &mut Context<Self>) {
        self.waiting = None;
        self.open = Some(Open {
            trigger: Rc::downgrade(target),
            animated,
            side: Rc::new(Cell::new(Placement::Top)),
        });
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.waiting = None;
        if self.open.take().is_some() {
            self.closed_at = Some(cx.background_executor().now());
            cx.notify();
        }
    }
}

fn is(weak: &Weak<Live>, trigger: &Rc<Live>) -> bool {
    std::ptr::eq(weak.as_ptr(), Rc::as_ptr(trigger))
}

impl Render for Layer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Input may have moved between pointer and keyboard.
        let was_open = self.open.as_ref().map(|open| open.trigger.clone());
        self.settle(window, cx);
        if let Some(was) = was_open
            && self.open.is_none()
            && window.last_input_was_keyboard()
        {
            self.yielded = self.hovered.iter().any(|t| t.ptr_eq(&was));
        }
        let this = cx.weak_entity();
        let tooltip = self.open.as_ref().and_then(|open| {
            let trigger = open.trigger.upgrade()?;
            let tooltip = trigger.content.borrow().as_ref()?.build();
            let side = open.side.clone();
            let tooltip = if open.animated {
                let side = side.clone();
                div()
                    .debug_selector(|| "tooltip".into())
                    .relative()
                    .child(tooltip)
                    .with_animation(
                        ("enter", open.trigger.as_ptr() as usize),
                        Animation::new(cx.theme().motion.enter)
                            .with_easing(gpui_kit::base::animation::ease_out_cubic),
                        move |tooltip, progress| {
                            // Rises away from its element. The side is known a
                            // frame late, while the tooltip is still clear.
                            let from = match side.get() {
                                Placement::Bottom => -RISE,
                                _ => RISE,
                            };
                            tooltip.opacity(progress).top(from * (1. - progress))
                        },
                    )
                    .into_any_element()
            } else {
                tooltip.into_any_element()
            };
            Some(
                deferred(
                    Positioner::side(trigger.bounds.get())
                        .placement(Placement::Top)
                        .offset(GAP)
                        .on_position(move |position| {
                            if let Some(placement) = position.placement {
                                side.set(placement);
                            }
                        })
                        .child(tooltip),
                )
                .with_priority(PRIORITY),
            )
        });
        let open = self.open.as_ref().map(|open| open.trigger.clone());
        div().children(tooltip).child(
            canvas(
                |_, _, _| {},
                move |_, _, window, cx| {
                    // A press or a scroll closes it, before anything reacts.
                    window.on_mouse_event({
                        let this = this.clone();
                        move |_: &MouseDownEvent, phase, _, cx| {
                            if phase.capture() {
                                this.update(cx, Self::dismiss).ok();
                            }
                        }
                    });
                    window.on_mouse_event({
                        let this = this.clone();
                        move |event: &ScrollEvent, phase, _, cx| {
                            // Fingers resting on a trackpad send empty ones.
                            let moved = event.delta.pixel_delta(px(1.)) != Point::default();
                            if phase.capture() && moved {
                                this.update(cx, Self::dismiss).ok();
                            }
                        }
                    });
                    // An element that has gone is only let go of after the
                    // frame without it.
                    if let Some(open) = open {
                        cx.defer(move |cx| {
                            if open.strong_count() == 0 {
                                this.update(cx, |_, cx| cx.notify()).ok();
                            }
                        });
                    }
                },
            )
            .size_0(),
        )
    }
}

//! Tooltips for any element, with a shared warm-up: the first waits [`DELAY`];
//! once one is open, neighbours show theirs at once, until [`SKIP_WINDOW`]
//! after the last one closed.
//!
//! GPUI's own `.tooltip()` needs an element with an id and mouse handling.
//! [`WithTooltip`] works on anything, including kit components and plain text.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Element, ElementId, Global, GlobalElementId,
    Hitbox, InspectorElementId, Interactivity, IntoElement, LayoutId, ParentElement, Pixels,
    Render, RenderOnce, SharedString, Styled, Window, px,
};
use smallvec::SmallVec;

use crate::ActiveTheme;

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// Hover time before the first tooltip shows.
const DELAY: Duration = Duration::from_millis(500);
/// After the last tooltip closes, others still show without delay for this long.
const SKIP_WINDOW: Duration = Duration::from_millis(300);

/// The tooltip surface. Children sit in a row: text, a [`crate::Keycap`], an
/// icon. Attach it with [`WithTooltip`]; on its own it is always visible.
///
/// `Tooltip::new().child("Undo").child(Keycap::new("z", Key::char('z')))`
#[derive(Default, IntoElement)]
pub struct Tooltip {
    children: SmallVec<[AnyElement; 2]>,
}

impl Tooltip {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ParentElement for Tooltip {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Tooltip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let c = t.colors;
        gpui_base::Tooltip::new("tooltip")
            .flex()
            .items_center()
            .gap(t.space.sm)
            .px(px(8.))
            .py(px(4.))
            .bg(c.surface_raised)
            .border_1()
            .border_color(c.text.opacity(0.12))
            .rounded(t.radius.md)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.),
                    px(2.),
                    gpui::black().opacity(if t.mode.is_dark() { 0.4 } else { 0.1 }),
                )
                .blur_radius(px(8.)),
            ])
            .font_family(t.fonts.ui.clone())
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(c.text)
            // GPUI lays tooltips out as narrow as they go.
            .whitespace_nowrap()
            .children(self.children)
    }
}

/// What a tooltip shows: text, or a closure building a [`Tooltip`]. A closure,
/// because GPUI draws an open tooltip again on every frame.
pub trait TooltipContent: 'static {
    fn build(&self) -> Tooltip;
}

impl TooltipContent for &'static str {
    fn build(&self) -> Tooltip {
        Tooltip::new().child(*self)
    }
}

impl TooltipContent for SharedString {
    fn build(&self) -> Tooltip {
        Tooltip::new().child(self.clone())
    }
}

impl TooltipContent for String {
    fn build(&self) -> Tooltip {
        Tooltip::new().child(self.clone())
    }
}

impl<F: Fn() -> Tooltip + 'static> TooltipContent for F {
    fn build(&self) -> Tooltip {
        self()
    }
}

/// Puts a tooltip on any element. The element keeps its place and size: no box
/// is added around it.
///
/// ```ignore
/// Button::outline("undo").child("Undo").with_tooltip("undo-tip", "Put the window back")
/// Button::outline("redo").child("Redo").with_tooltip("redo-tip", || {
///     Tooltip::new().child("Redo").child(Keycap::new("z", Key::char('z')))
/// })
/// ```
///
/// Hover only, so it can't be the only place something is said.
pub trait WithTooltip: IntoElement + Sized {
    /// `id` must be unique among its siblings, like any GPUI id.
    fn with_tooltip(self, id: impl Into<ElementId>, content: impl TooltipContent) -> Trigger {
        Trigger {
            id: id.into(),
            child: self.into_any_element(),
            content: Rc::new(content),
            interactivity: Interactivity::new(),
        }
    }
}

impl<E: IntoElement> WithTooltip for E {}

/// An element with a tooltip, from [`WithTooltip::with_tooltip`].
pub struct Trigger {
    id: ElementId,
    child: AnyElement,
    content: Rc<dyn TooltipContent>,
    interactivity: Interactivity,
}

/// Lays out as its child, and adds only the hover handling.
impl Element for Trigger {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.interactivity.source_location()
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let content = self.content.clone();
        self.interactivity.tooltip(move |_, cx| {
            let content = content.clone();
            let view = cx.new(|_| Open(content));
            keep_warm(&view, cx);
            view.into()
        });
        // GPUI fixes the delay at paint, so it is read on every render.
        self.interactivity.tooltip_show_delay(show_delay(cx));
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        let child = &mut self.child;
        self.interactivity.prepaint(
            id,
            inspector_id,
            bounds,
            bounds.size,
            window,
            cx,
            |_, _, hitbox, window, cx| {
                child.prepaint(window, cx);
                hitbox
            },
        )
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let child = &mut self.child;
        self.interactivity.paint(
            id,
            inspector_id,
            bounds,
            hitbox.as_ref(),
            window,
            cx,
            |_, window, cx| child.paint(window, cx),
        );
    }
}

/// A tooltip on screen; dropped when it closes.
struct Open(Rc<dyn TooltipContent>);

impl Render for Open {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.build()
    }
}

#[derive(Default)]
struct Warmth {
    open: usize,
    closed_at: Option<Instant>,
}

impl Global for Warmth {}

impl Warmth {
    fn is_warm(&self, now: Instant) -> bool {
        self.open > 0
            || self
                .closed_at
                .is_some_and(|at| now.duration_since(at) < SKIP_WINDOW)
    }
}

/// [`DELAY`], or zero while another tooltip is open or just closed.
fn show_delay(cx: &App) -> Duration {
    match cx.try_global::<Warmth>() {
        Some(w) if w.is_warm(Instant::now()) => Duration::ZERO,
        _ => DELAY,
    }
}

/// Counts `view` as open until it is dropped.
fn keep_warm(view: &gpui::Entity<Open>, cx: &mut App) {
    cx.default_global::<Warmth>().open += 1;
    cx.observe_release(view, |_, cx| {
        let w = cx.default_global::<Warmth>();
        w.open = w.open.saturating_sub(1);
        w.closed_at = Some(Instant::now());
        // Redraw once the skip window lapses, so the next hover waits again.
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(SKIP_WINDOW + Duration::from_millis(10))
                .await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use gpui::{InteractiveElement as _, Modifiers, TestAppContext, VisualTestContext, div, point};

    use super::*;
    use crate::{Button, Status, StatusDot};

    type Build = fn() -> AnyElement;

    /// Draws `Build`, 200pt wide, at the window's top left.
    struct Stage(Build);

    impl Render for Stage {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().items_start().w(px(200.)).child((self.0)())
        }
    }

    fn stage(cx: &mut TestAppContext, build: Build) -> &mut VisualTestContext {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, _| Stage(build));
        cx.run_until_parked();
        cx
    }

    fn hover(cx: &mut VisualTestContext, x: f32, y: f32) {
        cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
    }

    fn wait(cx: &mut VisualTestContext, time: Duration) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn tip(name: &'static str) -> impl Fn() -> Tooltip {
        move || Tooltip::new().child(div().debug_selector(|| name.into()).child(name))
    }

    #[gpui::test]
    fn any_element_shows_one_after_the_delay(cx: &mut TestAppContext) {
        let triggers: [(&str, Build); 4] = [
            ("button", || {
                Button::primary("b")
                    .child("Save")
                    .with_tooltip("t", tip("tip"))
                    .into_any_element()
            }),
            ("disabled button", || {
                Button::primary("b")
                    .disabled(true)
                    .child("Save")
                    .with_tooltip("t", tip("tip"))
                    .into_any_element()
            }),
            ("status dot", || {
                StatusDot::new(Status::Ok)
                    .with_tooltip("t", tip("tip"))
                    .into_any_element()
            }),
            ("text", || {
                "Plain text"
                    .with_tooltip("t", tip("tip"))
                    .into_any_element()
            }),
        ];
        for (name, build) in triggers {
            let cx = stage(cx, build);
            hover(cx, 4., 4.);
            wait(cx, DELAY - Duration::from_millis(1));
            assert!(cx.debug_bounds("tip").is_none(), "{name}: early");
            wait(cx, Duration::from_millis(1));
            assert!(cx.debug_bounds("tip").is_some(), "{name}: missing");
            hover(cx, 190., 190.);
            cx.run_until_parked();
            assert!(cx.debug_bounds("tip").is_none(), "{name}: stays open");
            cx.update(|_, cx| cx.set_global(Warmth::default()));
        }
    }

    #[gpui::test]
    fn trigger_keeps_its_place_in_the_layout(cx: &mut TestAppContext) {
        let cx = stage(cx, || {
            div()
                .flex_1()
                .h(px(20.))
                .debug_selector(|| "trigger".into())
                .with_tooltip("t", "Tip")
                .into_any_element()
        });
        let bounds = cx.debug_bounds("trigger").unwrap();
        assert_eq!(bounds.size.width, px(200.));
    }

    #[gpui::test]
    fn innermost_tooltip_wins(cx: &mut TestAppContext) {
        let cx = stage(cx, || {
            div()
                .p(px(20.))
                .child(div().size(px(20.)).with_tooltip("inner", tip("inner")))
                .with_tooltip("outer", tip("outer"))
                .into_any_element()
        });
        hover(cx, 30., 30.);
        wait(cx, DELAY);
        assert!(cx.debug_bounds("inner").is_some());
        assert!(cx.debug_bounds("outer").is_none());
    }

    #[gpui::test]
    fn neighbour_shows_at_once_while_warm(cx: &mut TestAppContext) {
        let cx = stage(cx, || {
            div()
                .flex()
                .child(div().size(px(20.)).with_tooltip("a", tip("a")))
                .child(div().size(px(20.)).with_tooltip("b", tip("b")))
                .into_any_element()
        });
        hover(cx, 10., 10.);
        wait(cx, DELAY);
        assert!(cx.debug_bounds("a").is_some());
        hover(cx, 30., 10.);
        wait(cx, Duration::ZERO);
        assert!(cx.debug_bounds("b").is_some());
        assert!(cx.debug_bounds("a").is_none());
    }
}

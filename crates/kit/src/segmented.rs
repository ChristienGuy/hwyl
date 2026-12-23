use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Axis, Bounds, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Window,
    canvas, div, prelude::FluentBuilder as _, px,
};
use gpui_base::{Interpolate as _, Radio, RadioGroup, animation::ease_out_cubic};

use crate::{
    ActiveTheme,
    interaction::{Focus, InteractionStyles as _},
};

#[cfg(feature = "stories")]
pub(crate) mod stories;

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A single-choice segmented control (radio-group semantics: one tab stop,
/// arrow keys move and select). The fill slides to an option picked with the
/// pointer.
///
/// ```ignore
/// Segmented::new("mode")
///     .option("auto").option("light").option("dark")
///     .selected(1)
///     .label("Theme")
///     .on_select(|ix, _, cx| …)
/// ```
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    options: Vec<SharedString>,
    selected: usize,
    label: Option<SharedString>,
    on_select: Option<SelectHandler>,
}

impl Segmented {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            selected: 0,
            label: None,
            on_select: None,
        }
    }

    pub fn option(mut self, label: impl Into<SharedString>) -> Self {
        self.options.push(label.into());
        self
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected = index;
        self
    }

    /// Accessible name of the whole control. The options name themselves.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

/// The selected fill's slide from one option to another. At rest each option
/// draws its own fill, so nothing waits on a measurement.
#[derive(Default)]
struct Fill {
    selected: usize,
    /// The option the pointer picked last. The selection follows if the owner
    /// takes it.
    clicked: Option<usize>,
    /// The control's inner edge, and the options from there, as last drawn.
    origin: Point<Pixels>,
    options: Vec<Bounds<Pixels>>,
    /// Where it left from, and when.
    slide: Option<(Bounds<Pixels>, Instant)>,
}

impl Fill {
    /// Takes the selection for this frame. Returns where the fill is if it is
    /// between options. Only a click slides it: arrow keys repeat, and nobody
    /// is watching for a change that comes from elsewhere.
    fn select(
        &mut self,
        selected: usize,
        options: usize,
        reduce_motion: bool,
        now: Instant,
        duration: Duration,
    ) -> Option<Bounds<Pixels>> {
        if self.options.len() != options {
            *self = Self {
                selected,
                options: vec![Bounds::default(); options],
                ..Self::default()
            };
        }
        if self.selected != selected {
            let from = self
                .sliding(now, duration)
                .or_else(|| self.options.get(self.selected).copied());
            let slides = self.clicked.take() == Some(selected) && !reduce_motion;
            self.selected = selected;
            self.slide = from.filter(|_| slides).map(|from| (from, now));
        }
        let at = self.sliding(now, duration);
        if at.is_none() {
            self.slide = None;
        }
        at
    }

    fn sliding(&self, now: Instant, duration: Duration) -> Option<Bounds<Pixels>> {
        let (from, start) = self.slide?;
        let progress = now.duration_since(start).div_duration_f32(duration);
        let to = self.options.get(self.selected)?;
        (progress < 1.).then(|| from.interpolate(to, ease_out_cubic(progress)))
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let focus: Vec<Focus> = self
            .options
            .iter()
            .map(|label| Focus::of(&(id.clone(), label.clone()).into(), window, cx))
            .collect();
        let n = self.options.len();
        let fill = window.use_keyed_state((id.clone(), "fill"), cx, |_, _| Fill::default());
        let reduce_motion = cx.reduce_motion();
        let now = cx.background_executor().now();
        let duration = cx.theme().motion.slide;
        let sliding = fill.update(cx, |fill, _| {
            fill.select(self.selected, n, reduce_motion, now, duration)
        });
        if sliding.is_some() {
            window.request_animation_frame();
        }
        let t = cx.theme();
        let c = t.colors;

        // One ring round the whole control: it is one tab stop, and on the
        // checked option the ring would match its fill.
        let ring = focus
            .iter()
            .find_map(|focus| focus.ring(t.radius.md, px(1.), cx));

        RadioGroup::new(self.id)
            .relative()
            .axis(Axis::Horizontal)
            .when_some(self.label, |g, l| g.aria_label(l))
            .flex()
            .flex_none()
            .p(px(2.))
            .gap(px(2.))
            .rounded(t.radius.md)
            .border_1()
            .border_color(c.border)
            .child(measure({
                let fill = fill.clone();
                move |bounds, cx| fill.update(cx, |fill, _| fill.origin = bounds.origin)
            }))
            .children(sliding.map(|at| {
                div()
                    .debug_selector(|| "segmented-fill".into())
                    .absolute()
                    .left(at.origin.x)
                    .top(at.origin.y)
                    .w(at.size.width)
                    .h(at.size.height)
                    .rounded(t.radius.sm)
                    .bg(c.violet_soft)
            }))
            .children(
                self.options
                    .into_iter()
                    .zip(focus)
                    .enumerate()
                    .map(|(i, (label, focus))| {
                        let checked = i == self.selected;
                        let on_select = self.on_select.clone();
                        let (clicked, fill) = (fill.clone(), fill.clone());
                        Radio::new(ElementId::from((id.clone(), label.clone())))
                            .track_focus(&focus.handle)
                            .checked(checked)
                            .accessibility_label(label.clone())
                            .set_position(i + 1, n)
                            .when_some(on_select, |r, f| {
                                r.on_change(move |_, event, w, cx| {
                                    let pointer = !matches!(event, ClickEvent::Keyboard(_));
                                    clicked.update(cx, |fill, _| {
                                        fill.clicked = pointer.then_some(i);
                                    });
                                    f(i, w, cx)
                                })
                            })
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(t.radius.sm)
                            .font_family(t.fonts.mono.clone())
                            .text_size(t.fonts.mono_size)
                            .cursor_pointer()
                            .text_color(c.text_muted)
                            .when(!checked, |r| r.hover_style(|s| s.text_color(c.text)))
                            .styles(|s| {
                                s.checked(|s| {
                                    let s = s.text_color(c.violet);
                                    if sliding.is_none() {
                                        s.bg(c.violet_soft)
                                    } else {
                                        s
                                    }
                                })
                            })
                            .relative()
                            .child(measure(move |bounds, cx| {
                                fill.update(cx, |fill, _| {
                                    let at = bounds - fill.origin;
                                    // Two controls with one id share this.
                                    if let Some(option) = fill.options.get_mut(i) {
                                        *option = at;
                                    }
                                });
                            }))
                            .child(label)
                    }),
            )
            .children(ring)
    }
}

/// Reports the inner bounds of the `relative()` element it is put in.
fn measure(f: impl FnOnce(Bounds<Pixels>, &mut App) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, cx| f(bounds, cx), |_, _, _, _| {})
        .absolute()
        .inset_0()
}

use std::{f32::consts::FRAC_1_SQRT_2, rc::Rc, time::Duration};

use gpui_kit::base::{Selectable, Transition, transition};
use gpui_kit::{
    AccessibleAction, AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled, StyledText, TextAlign, Window, canvas, div, point, prelude::FluentBuilder as _, px,
    relative,
};
use smallvec::SmallVec;

use crate::{
    ActiveTheme,
    interaction::{Focus, InteractionStyles as _, Press},
    tooltip::WithTooltip as _,
};

mod icon;

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// How much of its size a button loses while pressed.
const PRESS: f32 = 0.02;
/// The fill takes its hover from the whole button, as pressing moves its edges
/// in from under the pointer.
const GROUP: &str = "kit-button";
/// Between the warning dot and the rim of the button's rounded corner.
const DOT_RIM: f32 = 0.75;

pub use icon::Icon;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub(crate) type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

#[cfg(test)]
thread_local! {
    /// What a screen reader's press does on the last button drawn that opens
    /// something. GPUI's test window can't send one.
    pub(crate) static READER_PRESS: std::cell::RefCell<Option<Handler>> =
        const { std::cell::RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Primary,
    Outline,
    Ghost,
    Icon,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    #[default]
    Medium,
}

/// A push button. Pick the variant by constructor; children are the label, and
/// the text among them its name for screen readers. It shrinks a little while
/// pressed, as does its text; other children keep their size.
///
/// `Button::primary("open").size(ButtonSize::Small).child("Open Settings…").on_click(…)`
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    variant: Variant,
    size: ButtonSize,
    disabled: bool,
    /// Accent text, for an action inside a raised surface (`Toast`).
    accent: bool,
    /// An icon button's name, as it draws none.
    name: Option<SharedString>,
    warning: Option<SharedString>,
    /// What it opens (`Popover`) is open.
    open: bool,
    /// It opens something, which a screen reader does with this.
    opens: Option<Handler>,
    children: SmallVec<[AnyElement; 2]>,
    on_click: Option<ClickHandler>,
}

impl Button {
    fn new(id: impl Into<ElementId>, variant: Variant) -> Self {
        Self {
            id: id.into(),
            variant,
            size: ButtonSize::default(),
            disabled: false,
            accent: false,
            name: None,
            warning: None,
            open: false,
            opens: None,
            children: SmallVec::new(),
            on_click: None,
        }
    }

    /// Solid fill: the one main action in a view.
    pub fn primary(id: impl Into<ElementId>) -> Self {
        Self::new(id, Variant::Primary)
    }

    /// Hairline border: secondary actions.
    pub fn outline(id: impl Into<ElementId>) -> Self {
        Self::new(id, Variant::Outline)
    }

    /// Text only until hovered: tertiary actions.
    pub fn ghost(id: impl Into<ElementId>) -> Self {
        Self::new(id, Variant::Ghost)
    }

    /// Round, with an [`Icon`] as its child. `name` is its tooltip and what a
    /// screen reader says.
    pub fn icon(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::new(id, Variant::Icon)
        }
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Something behind it needs a look: a gold dot, and `why` after its name
    /// for screen readers.
    pub fn warning(mut self, why: impl Into<SharedString>) -> Self {
        self.warning = Some(why.into());
        self
    }

    /// It opens something: tells screen readers so, and lets them do it.
    pub(crate) fn opens(mut self, toggle: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.opens = Some(Rc::new(toggle));
        self
    }

    /// Its name for screen readers, without a warning: `None` if there is no
    /// text in it.
    pub(crate) fn name(&mut self) -> Option<SharedString> {
        if self.name.is_some() {
            return self.name.clone();
        }
        // GPUI keeps plain text out of the accessibility tree.
        let texts: Vec<_> = self.children.iter_mut().filter_map(plain_text).collect();
        (!texts.is_empty()).then(|| texts.join(" ").into())
    }

    /// Ghost only: accent text and an accent hover, as the hover fill would
    /// match a raised surface.
    pub(crate) fn accent(mut self) -> Self {
        self.accent = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// How `Popover` marks its button open.
impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.open
    }
}

impl RenderOnce for Button {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let texts: Vec<Option<SharedString>> = self.children.iter_mut().map(plain_text).collect();
        let name = match (self.name(), &self.warning) {
            (Some(name), Some(why)) => Some(format!("{name}, {why}").into()),
            (name, why) => name.or(why.clone()),
        };
        let focus = Focus::of(&self.id, window, cx);
        let press = Press::of(&self.id, window, cx);
        let pressed = press.is_held && !self.disabled;
        // Down at once, so the quickest tap shows.
        let time = if pressed {
            Duration::ZERO
        } else {
            cx.theme().motion.slide
        };
        let lost: f32 = transition(
            ElementId::from((self.id.clone(), "shrink")),
            if pressed { PRESS } else { 0. },
            Transition::new(time),
            window,
            cx,
        );
        let t = cx.theme();
        let c = t.colors;
        let (height, pad, text): (Pixels, Pixels, Pixels) = match self.size {
            ButtonSize::Small => (px(24.), px(10.), t.text.small),
            ButtonSize::Medium => (px(30.), px(16.), t.text.label),
        };
        // Fully round, so a button never looks like a keycap.
        let radius = height / 2.;
        let (bg, fg, border, hover_bg, hover_fg) = match self.variant {
            Variant::Primary => (
                c.primary,
                c.on_primary,
                gpui_kit::transparent_black(),
                c.primary.opacity(0.88),
                c.on_primary,
            ),
            Variant::Outline => (
                gpui_kit::transparent_black(),
                c.text,
                c.border_strong,
                c.surface_raised,
                c.text,
            ),
            Variant::Ghost if self.accent => (
                gpui_kit::transparent_black(),
                c.accent,
                gpui_kit::transparent_black(),
                c.accent_soft,
                c.accent,
            ),
            Variant::Ghost | Variant::Icon => (
                gpui_kit::transparent_black(),
                c.text_muted,
                gpui_kit::transparent_black(),
                c.surface_raised,
                c.text,
            ),
        };

        // Looks hovered for as long as what it opened is there.
        let (bg, fg) = if self.open {
            (hover_bg, hover_fg)
        } else {
            (bg, fg)
        };
        // As big as leaves the icon clear.
        let dot = match self.size {
            ButtonSize::Small => 4.,
            ButtonSize::Medium => 6.,
        };
        let is_icon = self.variant == Variant::Icon;
        let tooltip = self
            .name
            .filter(|_| is_icon)
            .map(|name| (ElementId::from((self.id.clone(), "tooltip")), name));
        let open = self.open;

        // At least a pixel top and bottom, or rounding to whole pixels would
        // leave the height as it was.
        let pixel = px(1. / window.scale_factor());
        let above = (height * (PRESS / 2.)).max(pixel) * (lost / PRESS);
        // Inside the button, which keeps its size: nothing around it moves.
        let fill = div()
            .debug_selector(|| "button-fill".into())
            .absolute()
            .left(relative(lost / 2.))
            .right(relative(lost / 2.))
            .top(above)
            .bottom(above)
            .rounded(radius * (1. - lost))
            .border_1()
            .border_color(border)
            .bg(bg)
            .when(!self.disabled, |f| {
                f.group_hover_style(GROUP, |s| s.bg(hover_bg))
            });

        let button = press
            .track(gpui_kit::base::Button::new(self.id))
            .group(GROUP)
            .track_focus(&focus.handle)
            .disabled(self.disabled)
            .when_some(name, |b, name| b.accessibility_label(name))
            .when_some(self.on_click, |b, f| {
                b.on_click(move |e, w, cx| f(e, w, cx))
            })
            .when_some(self.opens, |b, toggle| {
                let handle = focus.handle.clone();
                let press: Handler = Rc::new(move |w, cx| {
                    // As a click does, so focus comes back here.
                    handle.focus(w, cx);
                    toggle(w, cx);
                });
                #[cfg(test)]
                READER_PRESS.replace(Some(press.clone()));
                b.aria_expanded(open)
                    .on_a11y_action(AccessibleAction::Click, move |_, w, cx| press(w, cx))
            })
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .relative()
            .max_w_full()
            .h(height)
            .map(|b| {
                if is_icon {
                    b.w(height)
                } else {
                    // The border is on the fill.
                    b.px(pad + px(1.))
                }
            })
            .text_color(fg)
            .font_family(t.fonts.ui.clone())
            .text_size(text)
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .when(!self.disabled, |b| b.cursor_pointer())
            .hover_style(|s| s.text_color(hover_fg))
            .styles(|s| s.disabled(|s| s.opacity(0.4)))
            .gap(t.space.xs + px(2.))
            // Text wider than the button ends in "…". Truncating clips, so the
            // line needs room for descenders.
            .line_height(relative(1.4))
            .child(fill)
            .children(
                self.children
                    .into_iter()
                    .zip(texts)
                    .map(|(child, shown)| match shown {
                        // `shrunk` draws one line.
                        Some(shown) if lost > 0. && !shown.contains('\n') => {
                            shrunk(shown, text, lost)
                        }
                        _ => div().min_w_0().truncate().child(child),
                    }),
            )
            .when(self.warning.is_some(), |b| {
                let inset = dot_inset(radius, dot);
                b.child(
                    div()
                        .debug_selector(|| "button-warning".into())
                        .absolute()
                        .top(inset)
                        .right(inset)
                        .size(px(dot))
                        .rounded_full()
                        .bg(c.gold),
                )
            })
            .children(focus.ring(radius, px(0.), cx));
        match tooltip {
            Some((id, name)) => button.with_tooltip(id, name).into_any_element(),
            None => button.into_any_element(),
        }
    }
}

/// How far a dot is from the top and the side, to sit [`DOT_RIM`] inside a
/// round corner on its diagonal.
fn dot_inset(radius: Pixels, dot: f32) -> Pixels {
    let from_centre = radius - px(DOT_RIM + dot / 2.);
    radius - from_centre * FRAC_1_SQRT_2 - px(dot / 2.)
}

/// `label` drawn smaller, in the middle of the space it has at full size. The
/// full-size one is laid out, but not drawn, and decides where a long label is
/// cut: at the smaller size that can fall a letter earlier or later.
fn shrunk(label: SharedString, size: Pixels, lost: f32) -> Div {
    let label = StyledText::new(label);
    let laid_out = label.layout().clone();
    div()
        .relative()
        .min_w_0()
        .child(div().truncate().invisible().child(label))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    let text = SharedString::from(laid_out.text());
                    let run = window.text_style().to_run(text.len());
                    let line =
                        window
                            .text_system()
                            .shape_line(text, size * (1. - lost), &[run], None);
                    let left = bounds.origin + point(bounds.size.width * (lost / 2.), px(0.));
                    let height = bounds.size.height;
                    if let Err(error) = line.paint(left, height, TextAlign::Left, None, window, cx)
                    {
                        log::error!("button label: {error}");
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
}

fn plain_text(element: &mut AnyElement) -> Option<SharedString> {
    if let Some(text) = element.downcast_mut::<&'static str>() {
        return Some((*text).into());
    }
    element.downcast_mut::<SharedString>().cloned()
}

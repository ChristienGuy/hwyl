use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::{FocusTrapElement as _, Presence, Transition};
use gpui_kit::{
    Anchor, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, RenderOnce, Role, StatefulInteractiveElement as _, Styled, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use smallvec::SmallVec;

use crate::{ActiveTheme, Button};

#[cfg(feature = "stories")]
pub(crate) mod stories;
#[cfg(test)]
mod tests;

/// Room for a short label and its control on one line.
const WIDTH: Pixels = px(300.);
/// How far it drops from its button as it fades in.
pub(crate) const DROP: Pixels = px(4.);

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A panel that hangs from a button, for controls used now and then. Children
/// are stacked. Controlled: `on_open_change` reports the button, Escape and a
/// press outside.
///
/// Focus goes to its first control when it opens, stays inside on Tab, and
/// goes back to the button when it closes. It takes the button's name for
/// screen readers. The window's root view must be a `gpui_kit::base::Root`.
///
/// ```ignore
/// Popover::new("app", Button::icon("app-button", "App settings").child(Icon::sliders()))
///     .open(open)
///     .on_open_change(|open, _, cx| …)
///     .child(…)
/// ```
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    button: Button,
    open: bool,
    on_open_change: Option<ChangeHandler>,
    children: SmallVec<[AnyElement; 2]>,
}

impl Popover {
    /// `button` opens and closes it, so needs no `on_click`.
    pub fn new(id: impl Into<ElementId>, button: Button) -> Self {
        Self {
            id: id.into(),
            button,
            open: false,
            on_open_change: None,
            children: SmallVec::new(),
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Popover {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = self.open;
        let inside = window
            .use_keyed_state((self.id.clone(), "inside"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let entered = window.use_keyed_state((self.id.clone(), "entered"), cx, |_, _| None);
        if entered.read(cx).is_some() != open {
            entered.update(cx, |entered: &mut Option<Subscription>, cx| {
                // The focused control may go while it is open. Without focus
                // inside, Escape and Tab would do nothing. The panel takes it,
                // not another control, which the next key would press.
                *entered = open.then(|| {
                    let inside = inside.clone();
                    cx.on_focus_lost(window, move |_, window, cx| inside.focus(window, cx))
                });
            });
            // Once each time it opens: later, a click on its background may
            // focus the panel itself.
            if open {
                let inside = inside.clone();
                window.on_next_frame(move |window, cx| {
                    if inside.is_focused(window) {
                        window.focus_next(cx);
                    }
                });
            }
        }
        // Gone at once, so it is never in the way of what comes next.
        let enter = if open {
            cx.theme().motion.enter
        } else {
            Duration::ZERO
        };
        let progress = Presence::new((self.id.clone(), "enter"), open)
            .transition(Transition::new(enter))
            .sample(window, cx)
            .progress;

        let name = self.button.name();
        let button = self.button.when_some(self.on_open_change.clone(), |b, f| {
            b.opens(move |window, cx| f(!open, window, cx))
        });
        let children = self.children;
        let trap = ElementId::from((self.id.clone(), "panel"));

        gpui_kit::base::Popover::new(self.id)
            .anchor(Anchor::TopRight)
            .offset(cx.theme().space.sm)
            .track_focus(&inside)
            .open(open)
            .when_some(self.on_open_change, |p, f| {
                p.on_open_change(move |open, window, cx| f(*open, window, cx))
            })
            .trigger(button)
            .content(move |_, _, cx| {
                let t = cx.theme();
                let c = t.colors;
                div()
                    .debug_selector(|| "popover".into())
                    .relative()
                    .top(-DROP * (1. - progress))
                    .opacity(progress)
                    .w(WIDTH)
                    .flex()
                    .flex_col()
                    .px(t.space.lg)
                    .py(t.space.xs)
                    .bg(c.surface)
                    .border_1()
                    .border_color(c.border_strong)
                    .rounded(t.radius.lg)
                    .shadow(crate::toast::shadow(t.mode.is_dark()))
                    .font_family(t.fonts.ui.clone())
                    .text_size(t.text.label)
                    .line_height(px(18.))
                    .text_color(c.text)
                    .children(children)
                    .focus_trap(trap, &inside)
                    .role(Role::Group)
                    .when_some(name, |d, name| d.aria_label(name))
            })
    }
}

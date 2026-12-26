use std::rc::Rc;

use gpui_kit::base::{Switch, Transition, transition};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    ActiveTheme,
    interaction::{Focus, Press},
    keycap::blend,
};

#[cfg(feature = "stories")]
pub(crate) mod stories;

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

const TRACK_W: f32 = 32.;
const TRACK_H: f32 = 18.;
const THUMB: f32 = 14.;
/// How much longer the thumb gets while pressed, towards the side it will go.
const STRETCH: f32 = 4.;
const INSET: f32 = 2.;

/// An on/off switch (a11y role Switch, Space/Enter, focus ring) whose thumb
/// slides between states and stretches while pressed. Controlled: render the value `on_change` reports.
///
/// `Toggle::new("login").checked(on).label("Launch at login").on_change(|v, _, cx| …)`
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    checked: bool,
    disabled: bool,
    label: Option<SharedString>,
    on_change: Option<ChangeHandler>,
}

impl Toggle {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: false,
            disabled: false,
            label: None,
            on_change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Accessible name. The switch draws no text, so set this.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = Focus::of(&self.id, window, cx);
        let press = Press::of(&self.id, window, cx);
        let slide = Transition::new(cx.theme().motion.slide);
        let progress: f32 = transition(
            ElementId::from((self.id.clone(), "thumb")),
            if self.checked { 1.0 } else { 0.0 },
            slide.clone(),
            window,
            cx,
        );
        let stretch: f32 = transition(
            ElementId::from((self.id.clone(), "stretch")),
            if press.is_held && !self.disabled {
                STRETCH
            } else {
                0.0
            },
            slide,
            window,
            cx,
        );
        let t = cx.theme();
        let c = t.colors;
        let thumb = THUMB + stretch;
        let travel = TRACK_W - thumb - INSET * 2.;
        // Track blends grey → coral with the thumb so the two move together.
        let off = c.track_off;
        let track = gpui_kit::Hsla {
            h: c.coral.h,
            s: off.s + (c.coral.s - off.s) * progress,
            l: off.l + (c.coral.l - off.l) * progress,
            a: 1.0,
        };
        // White while off: a theme-coloured thumb vanished (went black) in dark mode.
        let thumb_color = blend(gpui_kit::white(), c.on_coral, progress);

        press
            .track(Switch::new(self.id))
            .track_focus(&focus.handle)
            .checked(self.checked)
            .disabled(self.disabled)
            .when_some(self.label, |s, l| s.accessibility_label(l))
            .when_some(self.on_change, |s, f| {
                s.on_change(move |v, _, w, cx| f(v, w, cx))
            })
            .relative()
            .flex_none()
            .w(px(TRACK_W))
            .h(px(TRACK_H))
            .rounded_full()
            .bg(track)
            .when(self.disabled, |s| s.opacity(0.45))
            .when(!self.disabled, |s| s.cursor_pointer())
            .child(
                div()
                    .debug_selector(|| "toggle-thumb".into())
                    .absolute()
                    .top(px(INSET))
                    .left(px(INSET + travel * progress))
                    .w(px(thumb))
                    .h(px(THUMB))
                    .rounded_full()
                    .bg(thumb_color)
                    .shadow(vec![
                        gpui_kit::BoxShadow::new(px(0.), px(1.), gpui_kit::black().opacity(0.25))
                            .blur_radius(px(2.)),
                    ]),
            )
            .children(focus.ring(px(TRACK_H / 2.), px(0.), cx))
    }
}

use std::{rc::Rc, time::Duration};

use gpui::{
    App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_base::{Switch, Transition, transition};

use crate::{ActiveTheme, interaction::Focus};

#[cfg(feature = "stories")]
pub(crate) mod stories;

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

const TRACK_W: f32 = 32.;
const TRACK_H: f32 = 18.;
const THUMB: f32 = 14.;
const INSET: f32 = 2.;

/// An on/off switch (a11y role Switch, Space/Enter, focus ring) whose thumb
/// slides between states. Controlled: render the value `on_change` reports.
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
        let progress: f32 = transition(
            ElementId::from((self.id.clone(), "thumb")),
            if self.checked { 1.0 } else { 0.0 },
            Transition::new(Duration::from_millis(140)),
            window,
            cx,
        );
        let t = cx.theme();
        let c = t.colors;
        let travel = TRACK_W - THUMB - INSET * 2.;
        // Track blends grey → violet with the thumb so the two move together.
        let off = c.border_strong;
        let track = gpui::Hsla {
            h: c.violet.h,
            s: off.s + (c.violet.s - off.s) * progress,
            l: off.l + (c.violet.l - off.l) * progress,
            a: 1.0,
        };

        Switch::new(self.id)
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
                // Always white: a theme-coloured thumb vanished (went black) in dark mode.
                div()
                    .absolute()
                    .top(px(INSET))
                    .left(px(INSET + travel * progress))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(gpui::white())
                    .shadow(vec![
                        gpui::BoxShadow::new(px(0.), px(1.), gpui::black().opacity(0.25))
                            .blur_radius(px(2.)),
                    ]),
            )
            .children(focus.ring(px(TRACK_H / 2.), px(0.), cx))
    }
}

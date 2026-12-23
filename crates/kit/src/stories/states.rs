//! Forced interaction states, and the grid that shows them.

use std::cell::Cell;

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    InteractiveElement as _, IntoElement, LayoutId, ParentElement as _, Pixels, Styled as _,
    Window, div, px,
};

use super::Story;
use crate::ActiveTheme as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Default,
    Hover,
    Pressed,
    Focus,
    Disabled,
}

impl State {
    pub const ALL: &[State] = &[
        State::Default,
        State::Hover,
        State::Pressed,
        State::Focus,
        State::Disabled,
    ];

    fn name(self) -> &'static str {
        match self {
            State::Default => "Default",
            State::Hover => "Hover",
            State::Pressed => "Pressed",
            State::Focus => "Focus",
            State::Disabled => "Disabled",
        }
    }

    /// Disabled is a component's own setting, so rows pass it on themselves.
    pub fn is_disabled(self) -> bool {
        self == State::Disabled
    }
}

thread_local! {
    static FORCED: Cell<State> = const { Cell::new(State::Default) };
}

/// Whether the component rendering now should draw itself in `state`.
pub(crate) fn is_forced(state: State) -> bool {
    FORCED.get() == state
}

pub(crate) fn with_forced<R>(state: State, f: impl FnOnce() -> R) -> R {
    let outer = FORCED.replace(state);
    let result = f();
    FORCED.set(outer);
    result
}

/// Draws its child as if in `state`. Components render during layout, so the
/// state is only set for that step.
struct Forced {
    state: State,
    child: AnyElement,
}

impl Element for Forced {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let layout = with_forced(self.state, || self.child.request_layout(window, cx));
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

type Row = (&'static str, Box<dyn Fn(State) -> AnyElement>);

/// The "States" story: one row per variant, one column per state.
pub(crate) struct States {
    columns: &'static [State],
    rows: Vec<Row>,
}

impl States {
    /// `columns`: the states the component has, or [`State::ALL`].
    pub fn new(columns: &'static [State]) -> Self {
        Self {
            columns,
            rows: Vec::new(),
        }
    }

    pub fn row<E: IntoElement>(
        mut self,
        name: &'static str,
        render: impl Fn(State) -> E + 'static,
    ) -> Self {
        self.rows.push((
            name,
            Box::new(move |state| render(state).into_any_element()),
        ));
        self
    }
}

impl From<States> for Story {
    fn from(states: States) -> Self {
        Story::drawn("States", move |_, cx| {
            let t = cx.theme();
            let label = |text| {
                div()
                    .text_size(t.fonts.mono_size)
                    .text_color(t.colors.text_muted)
                    .child(text)
            };
            let line = |name| {
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.md)
                    .child(label(name).flex_none().w(px(56.)))
            };
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(t.space.lg)
                .child(
                    line("").children(
                        states
                            .columns
                            .iter()
                            .map(|s| label(s.name()).flex_1().min_w_0()),
                    ),
                )
                .children(states.rows.iter().map(|(name, render)| {
                    line(*name).children(states.columns.iter().map(|&state| {
                        // The id keeps each copy's focus and hover apart.
                        div()
                            .id((*name, state as usize))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .child(Forced {
                                state,
                                child: render(state),
                            })
                    }))
                }))
                .into_any_element()
        })
    }
}

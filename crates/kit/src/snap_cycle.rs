//! A snap and the sizes that pressing it again gives, drawn in its settings
//! row: a [`MiniScreen`] with a dot under each place the window's edge lands.

use std::time::Duration;

use geometry::Fraction;
use gpui_kit::base::{Transition, transition};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce,
    Role, StatefulInteractiveElement as _, Styled as _, Task, Window, div, px,
};

use crate::{
    ActiveTheme as _, Direction, MiniScreen, Region,
    mini_screen::{ROW_SIZE, inner},
};

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// What the first press gives.
const FIRST: Fraction = Fraction::ALL[0];

const DOT: Pixels = px(4.);
/// From the screen to the dots.
const DOT_GAP: Pixels = px(4.);

/// Before the first step, so a pointer on its way past starts nothing.
pub(crate) const PAUSE: Duration = Duration::from_millis(350);
/// How long each size stays, long enough to take in.
pub(crate) const HOLD: Duration = Duration::from_millis(800);

/// A snap to one side, and that pressing again goes ½ → ⅓ → ⅔. While
/// `playing`, it steps through them once and rests at ½. Controlled: the
/// caller says when, such as while the pointer is on its row.
///
/// The dots hang under the drawing and take no room, so it lines up with the
/// mini screens in other rows.
///
/// `SnapCycle::new("left", Direction::Left).playing(hovered)`
#[derive(IntoElement)]
pub struct SnapCycle {
    id: ElementId,
    side: Direction,
    playing: bool,
}

impl SnapCycle {
    pub fn new(id: impl Into<ElementId>, side: Direction) -> Self {
        Self {
            id: id.into(),
            side,
            playing: false,
        }
    }

    /// Starts a round when it turns true; back to ½ when it turns false.
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }
}

struct Round {
    playing: bool,
    shown: Fraction,
    _steps: Option<Task<()>>,
}

/// Which size to show.
fn shown(id: ElementId, playing: bool, window: &mut Window, cx: &mut App) -> Fraction {
    let round = window.use_keyed_state((id, "round"), cx, |_, _| Round {
        playing: false,
        shown: FIRST,
        _steps: None,
    });
    round.update(cx, |round, cx| {
        if round.playing != playing {
            round.playing = playing;
            round.shown = FIRST;
            round._steps = playing.then(|| {
                cx.spawn(async move |this, cx| {
                    let mut wait = PAUSE;
                    for _ in Fraction::ALL {
                        cx.background_executor().timer(wait).await;
                        wait = HOLD;
                        let shown = this.update(cx, |round, cx| {
                            round.shown = round.shown.next();
                            cx.notify();
                        });
                        if shown.is_err() {
                            return;
                        }
                    }
                })
            });
        }
        round.shown
    })
}

/// A window on `side` with this much of the screen.
fn region(side: Direction, size: f32) -> Region {
    let left = Region::new(0., 0., size, 1.);
    match side {
        Direction::Left => left,
        Direction::Right => left.mirrored(),
    }
}

/// Where that window's free edge is, across the screen.
fn edge(side: Direction, size: f32) -> f32 {
    match side {
        Direction::Left => size,
        Direction::Right => 1. - size,
    }
}

impl RenderOnce for SnapCycle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = shown(self.id.clone(), self.playing, window, cx);
        let slide = Transition::new(cx.theme().motion.slide);
        let size: f32 = transition(
            ElementId::from((self.id.clone(), "size")),
            shown.value() as f32,
            slide,
            window,
            cx,
        );
        let c = cx.theme().colors;
        let side = self.side;
        let across = inner(ROW_SIZE);
        let [_, again @ ..] = Fraction::ALL.map(|size| size.to_string());
        div()
            .id(self.id)
            .role(Role::Label)
            // Like a keycap: macOS reads a label's value.
            .aria_value(format!("Press again for {}", again.join(", ")))
            .relative()
            .flex_none()
            .child(MiniScreen::new().accent(c.gold).region(region(side, size)))
            .children(Fraction::ALL.into_iter().enumerate().map(|(ix, size)| {
                div()
                    .debug_selector(move || format!("snap-dot-{ix}"))
                    .absolute()
                    .top(ROW_SIZE.height + DOT_GAP)
                    .left(across.x + across.width * edge(side, size.value() as f32) - DOT / 2.)
                    .size(DOT)
                    .rounded_full()
                    .bg(if size == shown {
                        c.gold
                    } else {
                        c.border_strong
                    })
            }))
    }
}

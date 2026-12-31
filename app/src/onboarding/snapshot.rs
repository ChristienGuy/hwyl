//! Onboarding's pictures, a list of states: see `pictures.rs`.

use anyhow::Result;
use geometry::{Action, Fraction, Side, SnapState};
use gpui_kit::{AppContext as _, Pixels, Size, px, size};
use kit::snapshot::{RgbaImage, Shot};
use kit::{Mode, Theme};

use super::view::Onboarding;
use crate::permission::Permission;
use crate::pictures::{self, BOTH, Mac};
use crate::readiness::Off;
use crate::settings;

/// What a MacBook Air leaves a snapped window, under the menu bar.
const SCREEN: Size<f32> = Size {
    width: 1470.,
    height: 890.,
};

/// Everything one picture shows.
struct State {
    name: &'static str,
    mac: Mac,
    /// Every snap so far.
    snaps: Vec<(Side, Fraction)>,
    /// Caps Lock is held, and the last key still down.
    pressing: bool,
}

fn states() -> Vec<State> {
    use Permission::{Accessibility, AccessibilityForAll, InputMonitoring};
    let new = |name| State {
        name,
        mac: Mac::READY,
        snaps: Vec::new(),
        pressing: false,
    };
    let on = |mac, name| State { mac, ..new(name) };
    let missing = |missing| Mac {
        missing,
        off: Some(Off::Missing),
        ..Mac::READY
    };
    let off = |off| Mac {
        off: Some(off),
        ..Mac::READY
    };
    let snapped = |name, side, sizes: usize| {
        let on = |side, sizes| {
            let sizes = Fraction::ALL.into_iter().take(sizes);
            sizes.map(move |size| (side, size))
        };
        let before = if side == Side::Right { 3 } else { 0 };
        State {
            snaps: on(Side::Left, before).chain(on(side, sizes)).collect(),
            ..new(name)
        }
    };
    vec![
        on(
            missing(&[Accessibility, InputMonitoring]),
            "onboarding-permissions",
        ),
        on(
            missing(&[AccessibilityForAll, InputMonitoring]),
            "onboarding-partial",
        ),
        on(
            Mac {
                back: true,
                ..missing(&[InputMonitoring])
            },
            "onboarding-reopen",
        ),
        on(off(Off::Stuck), "onboarding-failed"),
        on(off(Off::Paused), "onboarding-paused"),
        new("onboarding"),
        // The longest line: keys as wide as they get, and written out.
        on(
            Mac {
                config: "[bindings]\nsnap-left = \"space\"\nmaximise = \"none\"",
                ..Mac::READY
            },
            "onboarding-other-key",
        ),
        State {
            pressing: true,
            ..snapped("onboarding-pressing", Side::Left, 1)
        },
        snapped("onboarding-left-half", Side::Left, 1),
        snapped("onboarding-left-third", Side::Left, 2),
        snapped("onboarding-left-two-thirds", Side::Left, 3),
        snapped("onboarding-right-third", Side::Right, 2),
        snapped("onboarding-done", Side::Right, 3),
    ]
}

impl State {
    /// The window, as wide as its last snap made it.
    fn size(&self, mode: Mode) -> Size<Pixels> {
        match self.snaps.last() {
            Some((_, fraction)) => size(
                px((SCREEN.width * fraction.value() as f32).round()),
                px(SCREEN.height),
            ),
            None => size(settings::WIDTH, settings::height(None, &Theme::new(mode))),
        }
    }

    fn render(&self, mode: Mode) -> Result<RgbaImage> {
        self.mac.draw(mode, self.size(mode), |window, cx| {
            let view = cx.new(|cx| Onboarding::new(window, cx));
            view.update(cx, |view, cx| {
                for &(side, fraction) in &self.snaps {
                    view.pretend_moved(side, fraction, cx);
                }
                view.pretend_pressing(self.pressing, cx);
            });
            view
        })
    }
}

impl Onboarding {
    /// As once the keys have come to rest.
    fn pretend_moved(&mut self, side: Side, fraction: Fraction, cx: &mut gpui_kit::Context<Self>) {
        let action = match side {
            Side::Left => Action::SnapLeft,
            Side::Right => Action::SnapRight,
        };
        self.moved(action, Some(SnapState::Snapped { side, fraction }), cx);
        self.settle();
    }

    fn pretend_pressing(&mut self, pressing: bool, cx: &mut gpui_kit::Context<Self>) {
        if pressing {
            self.press_now(Action::SnapLeft, cx);
        }
    }
}

/// Every state's pictures, by file name.
pub fn shots() -> Result<Vec<Shot>> {
    let shots = |state: State| pictures::shots(state.name, BOTH, |mode| state.render(mode));
    let shots: Result<Vec<_>> = states().into_iter().map(shots).collect();
    Ok(shots?.concat())
}

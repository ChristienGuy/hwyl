//! Pictures of onboarding, kept with the settings window's: see
//! `settings/snapshot.rs`.

use anyhow::{Context as _, Result};
use geometry::{Action, Fraction, Side, SnapState};
use gpui_kit::{AppContext as _, Pixels, Size, px, size};
use kit::snapshot::{RgbaImage, Shot, Windowless};
use kit::{Mode, Theme};

use super::view::Onboarding;
use crate::config;
use crate::readiness::{self, Off, Permission, Readiness};
use crate::settings::{self, InputMonitoringAsked};

/// What a MacBook Air leaves a snapped window, under the menu bar.
const SCREEN: Size<f32> = Size {
    width: 1470.,
    height: 890.,
};

/// Everything one picture shows.
struct State {
    name: &'static str,
    missing: &'static [Permission],
    off: Option<Off>,
    /// Someone came back after being asked for Input Monitoring.
    back: bool,
    /// Every snap so far.
    snaps: Vec<(Side, Fraction)>,
    /// As `config.toml`.
    config: &'static str,
    /// Caps Lock is held, and the last key still down.
    pressing: bool,
}

fn states() -> Vec<State> {
    use Permission::{Accessibility, AccessibilityForAll, InputMonitoring};
    let new = |name| State {
        name,
        missing: &[],
        off: None,
        back: false,
        snaps: Vec::new(),
        config: "",
        pressing: false,
    };
    let missing = |name, missing| State {
        missing,
        off: Some(Off::Missing),
        ..new(name)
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
        missing(
            "onboarding-permissions",
            &[Accessibility, InputMonitoring] as &[_],
        ),
        missing(
            "onboarding-partial",
            &[AccessibilityForAll, InputMonitoring],
        ),
        State {
            back: true,
            ..missing("onboarding-reopen", &[InputMonitoring])
        },
        State {
            off: Some(Off::Stuck),
            ..new("onboarding-failed")
        },
        State {
            off: Some(Off::Paused),
            ..new("onboarding-paused")
        },
        new("onboarding"),
        // The longest line: keys as wide as they get, and written out.
        State {
            config: "[bindings]\nsnap-left = \"space\"\nmaximise = \"none\"",
            ..new("onboarding-other-key")
        },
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
        let config = config::parse(self.config)?;
        let ready = Readiness {
            missing: self.missing.to_vec(),
            paused: self.off == Some(Off::Paused),
            off: self.off,
        };
        Windowless::new().render_in(mode, self.size(mode), |window, cx| {
            cx.set_reduce_motion(true);
            cx.set_global(config);
            readiness::pretend(ready, cx);
            if self.back {
                cx.set_global(InputMonitoringAsked);
            }
            let view = cx.new(|cx| Onboarding::new(window, cx));
            view.update(cx, |view, cx| {
                for &(side, fraction) in &self.snaps {
                    view.pretend_moved(side, fraction, cx);
                }
                view.pretend_pressing(self.pressing, cx);
            });
            cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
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
    let mut shots = Vec::new();
    for state in states() {
        for (suffix, mode) in [("light", Mode::Light), ("dark", Mode::Dark)] {
            let name = format!("{}-{suffix}.png", state.name);
            let image = state.render(mode).with_context(|| name.clone())?;
            shots.push((name, image));
        }
    }
    Ok(shots)
}

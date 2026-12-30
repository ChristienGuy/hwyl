//! Onboarding (HELM-77): the first window, which someone snaps about with the
//! real keys until they have seen every size on both sides. It asks for the
//! permissions first, and turns into the settings window at the end.
//!
//! Shown until it has been finished or skipped once (see [`crate::setup`]):
//! closed before that, it is what the next launch and "Settings…" show.
//! From then on a missing permission is the settings window's to tell.

mod progress;
mod view;

#[cfg(feature = "snapshot")]
mod snapshot;

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests;

#[cfg(feature = "snapshot")]
pub use snapshot::shots;

use geometry::{Action, SnapState};
use gpui_kit::{ActivationPolicy, AnyWindowHandle, App, AppContext as _, Global, WeakEntity, size};
use kit::ActiveTheme as _;

use crate::readiness::{self, Launch};
use crate::{settings, setup};
use view::Onboarding;

/// The view while it is open, also once it has turned into settings.
struct Open {
    window: AnyWindowHandle,
    view: WeakEntity<Onboarding>,
}
impl Global for Open {}

/// Show it, in the settings window's place. Focuses either if it is open.
pub fn open(cx: &mut App) {
    // In ⌘Tab and the Dock, to find it again after System Settings.
    cx.set_activation_policy(ActivationPolicy::Regular);
    // As settings will be, so that the window needn't change size.
    let size = size(settings::WIDTH, settings::height(None, cx.theme()));
    settings::open_window(size, cx, |window, cx| {
        let view = cx.new(|cx| Onboarding::new(window, cx));
        cx.set_global(Open {
            window: window.window_handle(),
            view: view.downgrade(),
        });
        cx.observe_release(&view, |_, cx| {
            cx.set_activation_policy(ActivationPolicy::Accessory);
        })
        .detach();
        view
    });
}

/// What "Settings…" in the menu shows: this until it is over, then settings.
pub fn open_or_settings(cx: &mut App) {
    let ready = readiness::now(cx);
    match ready.at_launch(setup::in_progress(), setup::onboarded()) {
        Launch::Onboarding => open(cx),
        Launch::Quiet | Launch::Settings => settings::open(cx),
    }
}

/// Caps Lock went down or came up.
pub fn held(down: bool, cx: &mut App) {
    with_open(cx, |view, window, cx| view.held(down, window, cx));
}

/// Whether an action would move this window.
pub fn in_front(cx: &App) -> bool {
    cx.try_global::<Open>()
        .is_some_and(|open| cx.active_window() == Some(open.window) && open.view.is_upgradable())
}

/// An action moved this window, to `state`.
pub fn moved(action: Action, state: Option<SnapState>, cx: &mut App) {
    with_open(cx, |view, _, cx| view.moved(action, state, cx));
}

fn with_open(
    cx: &mut App,
    f: impl FnOnce(&mut Onboarding, &mut gpui_kit::Window, &mut gpui_kit::Context<Onboarding>),
) {
    let Some(open) = cx.try_global::<Open>() else {
        return;
    };
    let (window, view) = (open.window, open.view.clone());
    // Neither is there once it is closed.
    let _ = window.update(cx, |_, window, cx| {
        view.update(cx, |view, cx| f(view, window, cx))
    });
}

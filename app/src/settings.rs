//! Settings window (HELM-10): shortcuts and permissions, with the app's own
//! settings behind a button.
//!
//! One instance: the tray's "Settings…" calls [`open`], which focuses the
//! window if it's already open.

mod app;
mod recorder;
mod shortcuts;
mod status;
mod strip;
mod toasts;
mod view;

#[cfg(feature = "snapshot")]
mod snapshot;

#[cfg(feature = "snapshot")]
pub use snapshot::command as snapshot_command;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Global, TitlebarOptions, WeakEntity,
    WindowBounds, WindowOptions, px, size,
};
use platform::keys::KeyCode;

pub use status::update_in_sight;
pub use view::Settings;

/// The open settings window, if any. Closed windows fail `update`, so a stale
/// handle is detected rather than cleared.
#[derive(Default)]
struct SettingsWindow {
    handle: Option<AnyWindowHandle>,
    view: Option<WeakEntity<Settings>>,
    /// Between `open_window` and its task resolving: don't open a second.
    opening: bool,
}

impl Global for SettingsWindow {}

/// Open the settings window, or focus it if already open.
pub fn open(cx: &mut App) {
    // Hwyl is an accessory app: bring it forward so the window isn't behind others.
    cx.activate(true);

    let state = cx.default_global::<SettingsWindow>();
    if state.opening {
        return;
    }
    if let Some(handle) = state.handle
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(720.), px(740.)),
            cx,
        ))),
        // Transparent titlebar: the background runs to the top edge and the
        // header strip moves the window. Title stays for Mission Control and
        // the Window menu; AppKit hides it.
        titlebar: Some(TitlebarOptions {
            title: Some("Hwyl".into()),
            appears_transparent: true,
            traffic_light_position: Some(view::TRAFFIC_LIGHTS),
        }),
        app_owns_titlebar_drag: true,
        focus: true,
        show: true,
        ..Default::default()
    };

    cx.global_mut::<SettingsWindow>().opening = true;
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Settings::new(window, cx))
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            let state = cx.global_mut::<SettingsWindow>();
            state.opening = false;
            match result {
                Ok((handle, view)) => {
                    state.handle = Some(handle);
                    state.view = Some(view.downgrade());
                    #[cfg(feature = "snapshot")]
                    if snapshot::probe_requested() {
                        snapshot::probe();
                        cx.quit();
                    }
                }
                Err(err) => log::error!("settings window failed to open: {err:#}"),
            }
        });
    })
    .detach();
}

/// Hyper + `key` recorded by the tap: to the open window's recording row.
pub fn record(key: KeyCode, cx: &mut App) {
    let view = cx
        .try_global::<SettingsWindow>()
        .and_then(|state| state.view.clone());
    if let Some(view) = view {
        let _ = view.update(cx, |view, cx| view.recorder.chord(key, cx));
    }
}

/// Needs GPUI's test app: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use gpui_kit::TestAppContext;

    use platform::permissions::Accessibility;

    use super::*;
    use crate::config::Config;
    use crate::readiness;
    use crate::readiness::app_tests::Mac;

    #[gpui_kit::test]
    fn opening_twice_keeps_one_window(cx: &mut TestAppContext) {
        cx.update(|cx| {
            kit::init(cx);
            cx.set_global(Config::default());
        });
        // Also before the first is there.
        cx.update(|cx| {
            open(cx);
            open(cx);
        });
        cx.run_until_parked();
        cx.update(open);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }

    /// Resume in a toast, with a permission gone meanwhile: that opens settings.
    #[gpui_kit::test]
    fn resuming_from_the_window_opens_no_second_one(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        cx.update(|cx| {
            kit::init(cx);
            readiness::set_paused(true, cx);
            open(cx);
        });
        cx.run_until_parked();
        mac.allow(Accessibility::Off, true);
        let window = cx.windows()[0];
        window
            .update(cx, |_, _, cx| readiness::set_paused(false, cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }
}

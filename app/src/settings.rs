//! Settings window (HELM-10): shortcuts, permissions, launch at login.
//!
//! One instance: the tray's "Settings…" calls [`open`], which focuses the
//! window if it's already open.

mod view;

#[cfg(feature = "snapshot")]
mod snapshot;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Global, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};

pub use view::Settings;

/// The open settings window, if any. Closed windows fail `update`, so a stale
/// handle is detected rather than cleared.
#[derive(Default)]
struct SettingsWindow {
    handle: Option<AnyWindowHandle>,
    /// Between `open_window` and its task resolving: don't open a second.
    opening: bool,
}

impl Global for SettingsWindow {}

/// Open the settings window, or focus it if already open.
pub fn open(cx: &mut App) {
    // Helm is an accessory app: bring it forward so the window isn't behind others.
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
            size(px(720.), px(560.)),
            cx,
        ))),
        // Transparent titlebar: the background runs to the top edge and the
        // header strip moves the window. Title stays for Mission Control and
        // the Window menu; AppKit hides it.
        titlebar: Some(TitlebarOptions {
            title: Some("Helm".into()),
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
                Ok((handle, _view)) => {
                    state.handle = Some(handle);
                    #[cfg(feature = "snapshot")]
                    if snapshot::requested() || snapshot::probe_requested() {
                        snapshot::start(handle, _view, cx);
                    }
                }
                Err(err) => log::error!("settings window failed to open: {err:#}"),
            }
        });
    })
    .detach();
}

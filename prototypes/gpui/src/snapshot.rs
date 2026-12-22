//! In-process screenshots via GPUI's `Window::render_to_image` (needs test-support).
use std::time::Duration;

use gpui_kit::component::theme::ThemeMode;
use gpui_kit::*;

use crate::Settings;
use crate::hud::{HudRegion, show_hud};

async fn wait(cx: &mut AsyncApp, ms: u64) {
    cx.background_executor().timer(Duration::from_millis(ms)).await;
}

fn save(handle: AnyWindowHandle, path: String, cx: &mut AsyncApp) {
    let r = cx.update_window(handle, |_, window, _| window.render_to_image());
    match r {
        Ok(Ok(img)) => match img.save(&path) {
            Ok(_) => eprintln!("[snapshot] wrote {path} ({}x{})", img.width(), img.height()),
            Err(e) => eprintln!("[snapshot] save {path}: {e}"),
        },
        Ok(Err(e)) | Err(e) => eprintln!("[snapshot] render {path}: {e}"),
    }
}

pub async fn run(dir: String, settings: AnyWindowHandle, view: Entity<Settings>, cx: &mut AsyncApp) {
    for (mode, name) in [(ThemeMode::Light, "settings-light"), (ThemeMode::Dark, "settings-dark")] {
        let _ = cx.update_window(settings, |_, window, cx| {
            view.update(cx, |s, cx| s.set_forced(Some(mode), window, cx));
        });
        wait(cx, 600).await;
        save(settings, format!("{dir}/{name}.png"), cx);
    }
    for (dark, region, name) in [
        (false, HudRegion::LeftThird, "hud-left-third-light"),
        (true, HudRegion::LeftThird, "hud-left-third-dark"),
        (true, HudRegion::NextDisplay, "hud-next-display-dark"),
    ] {
        cx.update(|cx| show_hud(region, Some(dark), Duration::from_millis(1500), cx));
        wait(cx, 700).await; // mid-display: past 120ms fade-in, inside hold
        let hud = cx.update(|cx| cx.windows().into_iter().find(|w| *w != settings));
        if let Some(hud) = hud {
            save(hud, format!("{dir}/{name}.png"), cx);
        }
        wait(cx, 1400).await;
    }
    cx.update(|cx| cx.quit());
}

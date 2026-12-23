//! In-process window screenshots for dev snapshot modes (`snapshot` feature).

use std::{sync::Arc, time::Duration};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, HeadlessAppContext, Pixels, Render,
    Size, Window,
};
use image::RgbaImage;

/// Draws `handle` now and saves it as a PNG at `path`, logging to stderr.
/// Callers wait for animations and theme changes to settle first.
pub fn capture(handle: AnyWindowHandle, path: &str, cx: &mut AsyncApp) {
    // Draw synchronously: an occluded or background window may not have
    // produced a frame for the latest state yet.
    let image = cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image()
    });
    match image {
        Ok(Ok(img)) => match img.save(path) {
            Ok(()) => eprintln!("[snapshot] wrote {path} ({}x{})", img.width(), img.height()),
            Err(e) => eprintln!("[snapshot] save {path}: {e}"),
        },
        Ok(Err(e)) | Err(e) => eprintln!("[snapshot] render {path}: {e}"),
    }
}

/// Renders views with no window on screen, at 2x. Repeat runs on one machine
/// give identical pixels.
pub struct Windowless(HeadlessAppContext);

impl Windowless {
    /// Sets up an app with the kit initialised.
    pub fn new() -> Self {
        let mut cx = HeadlessAppContext::with_platform(
            gpui_kit::platform::current_platform(true).text_system(),
            Arc::new(()),
            gpui_kit::platform::current_headless_renderer,
        );
        cx.update(crate::init);
        Self(cx)
    }

    pub fn render<V: Render>(
        &mut self,
        size: Size<Pixels>,
        view: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> anyhow::Result<RgbaImage> {
        let cx = &mut self.0;
        let window = cx.open_window(size, view)?.into();
        // Let transitions finish, then draw their end state.
        cx.run_until_parked();
        cx.advance_clock(Duration::from_secs(1));
        cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))?;
        let image = cx.capture_screenshot(window)?;
        cx.update_window(window, |_, window, _| window.remove_window())?;
        Ok(image)
    }
}

impl Default for Windowless {
    fn default() -> Self {
        Self::new()
    }
}

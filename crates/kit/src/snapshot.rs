//! Pictures with no window on screen (`snapshot` feature): drawing them with
//! [`Windowless`], and comparing them with the committed [`Baselines`].
//!
//! Baselines hold for one machine's text rendering: accept again after a macOS
//! update.

use std::{sync::Arc, time::Duration};

use gpui_kit::{App, Entity, HeadlessAppContext, Pixels, Render, Size, Window};

use crate::{Mode, Theme};

mod baselines;

pub use baselines::{Baselines, Shot};
pub use image::RgbaImage;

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
        self.draw(None, size, view)
    }

    /// The same in `mode`, also for a view that takes the system's appearance
    /// as its window opens.
    pub fn render_in<V: Render>(
        &mut self,
        mode: Mode,
        size: Size<Pixels>,
        view: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> anyhow::Result<RgbaImage> {
        self.draw(Some(mode), size, view)
    }

    fn draw<V: Render>(
        &mut self,
        mode: Option<Mode>,
        size: Size<Pixels>,
        view: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> anyhow::Result<RgbaImage> {
        let cx = &mut self.0;
        let window = cx.open_window(size, view)?.into();
        // Let transitions finish, then draw their end state.
        cx.run_until_parked();
        if let Some(mode) = mode {
            cx.update(|cx| Theme::new(mode).apply(cx));
            cx.run_until_parked();
        }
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

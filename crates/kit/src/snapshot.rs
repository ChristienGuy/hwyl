//! In-process window screenshots for dev snapshot modes (`snapshot` feature).

use gpui::{AnyWindowHandle, AppContext as _, AsyncApp};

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

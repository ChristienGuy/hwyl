use crate::Rect;

/// Identifies a display. On macOS this holds a `CGDirectDisplayID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DisplayId(pub u32);

/// A connected display, in AX space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    /// Stable identifier.
    pub id: DisplayId,
    /// Full bounds of the display.
    pub frame: Rect,
    /// Bounds windows may occupy: `frame` minus the menu bar and Dock.
    pub visible_frame: Rect,
}

/// The display a window belongs to: the one containing the window's centre,
/// else the one it overlaps most, else the first. `None` only when `displays`
/// is empty.
pub fn display_for(window_frame: Rect, displays: &[Display]) -> Option<&Display> {
    let (cx, cy) = window_frame.centre();
    if let Some(d) = displays.iter().find(|d| d.frame.contains_point(cx, cy)) {
        return Some(d);
    }
    displays
        .iter()
        .map(|d| (d, d.frame.overlap_area(&window_frame)))
        .filter(|&(_, area)| area > 0.0)
        // `max_by` keeps the last of equal maxima; reverse so the earliest wins.
        .rev()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(d, _)| d)
        .or_else(|| displays.first())
}

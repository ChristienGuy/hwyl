//! Connected displays in AX coordinates.
//!
//! AppKit puts the origin at the bottom-left of the primary display (the one
//! with the menu bar, `NSScreen.screens[0]`) with y growing up; AX puts it at
//! the primary display's top-left with y growing down. [`appkit_to_ax`] flips.

use geometry::{Display, DisplayId, Rect};
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_foundation::{NSNumber, NSRect, NSString};

/// An AppKit rect (bottom-left origin, y up) as `(x, y, w, h)`.
pub type AppKitRect = (f64, f64, f64, f64);

/// Converts an AppKit rect to AX space, given the primary display's height.
pub fn appkit_to_ax((x, y, w, h): AppKitRect, primary_height: f64) -> Rect {
    Rect::new(x, primary_height - (y + h), w, h)
}

/// All connected displays, primary first, in AX coordinates.
pub fn displays(mtm: MainThreadMarker) -> Vec<Display> {
    let screens = NSScreen::screens(mtm);
    let Some(primary) = screens.firstObject() else {
        return Vec::new();
    };
    let primary_height = primary.frame().size.height;
    let key = NSString::from_str("NSScreenNumber");
    screens
        .iter()
        .enumerate()
        .map(|(i, screen)| {
            let id = screen
                .deviceDescription()
                .objectForKey(&key)
                .and_then(|n| n.downcast::<NSNumber>().ok())
                .map_or(i as u32, |n| n.unsignedIntValue());
            Display {
                id: DisplayId(id),
                frame: appkit_to_ax(tuple(screen.frame()), primary_height),
                visible_frame: appkit_to_ax(tuple(screen.visibleFrame()), primary_height),
            }
        })
        .collect()
}

fn tuple(r: NSRect) -> AppKitRect {
    (r.origin.x, r.origin.y, r.size.width, r.size.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY_H: f64 = 1117.0;

    #[test]
    fn primary_frame_is_unchanged_at_origin() {
        assert_eq!(
            appkit_to_ax((0.0, 0.0, 1728.0, PRIMARY_H), PRIMARY_H),
            Rect::new(0.0, 0.0, 1728.0, PRIMARY_H)
        );
    }

    #[test]
    fn visible_frame_drops_menu_bar_from_top() {
        // AppKit: Dock 70pt at the bottom, menu bar 37pt at the top.
        let visible = (0.0, 70.0, 1728.0, PRIMARY_H - 70.0 - 37.0);
        assert_eq!(
            appkit_to_ax(visible, PRIMARY_H),
            Rect::new(0.0, 37.0, 1728.0, PRIMARY_H - 107.0)
        );
    }

    #[test]
    fn display_above_primary_has_negative_y() {
        assert_eq!(
            appkit_to_ax((-200.0, PRIMARY_H, 2560.0, 1440.0), PRIMARY_H),
            Rect::new(-200.0, -1440.0, 2560.0, 1440.0)
        );
    }

    #[test]
    fn display_below_primary_starts_at_primary_bottom() {
        assert_eq!(
            appkit_to_ax((0.0, -1080.0, 1920.0, 1080.0), PRIMARY_H),
            Rect::new(0.0, PRIMARY_H, 1920.0, 1080.0)
        );
    }

    #[test]
    fn taller_side_display_aligned_bottom() {
        // Right of primary, bottoms aligned: AppKit y == 0.
        assert_eq!(
            appkit_to_ax((1728.0, 0.0, 1080.0, 1920.0), PRIMARY_H),
            Rect::new(1728.0, PRIMARY_H - 1920.0, 1080.0, 1920.0)
        );
    }
}

use std::fmt;

use crate::{Display, Rect, display_for};

/// How far (in points) each edge of a window may drift from the frame Hwyl
/// set and still count as "untouched since Hwyl moved it". Absorbs AX
/// rounding and apps that clamp their size to a step or minimum.
const SAME_FRAME_TOLERANCE: f64 = 2.0;

/// Which edge of the display a snap is anchored to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// Anchored to the left edge.
    Left,
    /// Anchored to the right edge.
    Right,
}

/// Width of a snapped window as a fraction of its display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fraction {
    /// ½ width.
    Half,
    /// ⅓ width.
    Third,
    /// ⅔ width.
    TwoThirds,
}

impl Fraction {
    /// Every size, in the order pressing again gives them.
    pub const ALL: [Fraction; 3] = [Fraction::Half, Fraction::Third, Fraction::TwoThirds];

    /// The next size when the same snap is pressed again: ½ → ⅓ → ⅔ → ½.
    pub fn next(self) -> Fraction {
        match self {
            Fraction::Half => Fraction::Third,
            Fraction::Third => Fraction::TwoThirds,
            Fraction::TwoThirds => Fraction::Half,
        }
    }

    /// The fraction as a number in `0..=1`.
    pub fn value(self) -> f64 {
        match self {
            Fraction::Half => 1.0 / 2.0,
            Fraction::Third => 1.0 / 3.0,
            Fraction::TwoThirds => 2.0 / 3.0,
        }
    }
}

/// As people read it: `½`.
impl fmt::Display for Fraction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Fraction::Half => "½",
            Fraction::Third => "⅓",
            Fraction::TwoThirds => "⅔",
        })
    }
}

/// A window-management command. In the order that settings lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// Snap to the left edge; repeats cycle ½ → ⅓ → ⅔.
    SnapLeft,
    /// Snap to the right edge; repeats cycle ½ → ⅓ → ⅔.
    SnapRight,
    /// Fill the visible frame.
    Maximise,
    /// Keep the size, centre in the visible frame.
    Centre,
    /// Return to the frame before Hwyl's first action in this sequence.
    Restore,
    /// Move to the display on the left.
    PrevDisplay,
    /// Move to the display on the right.
    NextDisplay,
}

/// The layout Hwyl last put a window in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapState {
    /// Snapped to a side at a fraction of the width, full height.
    Snapped {
        /// Anchored edge.
        side: Side,
        /// Width fraction.
        fraction: Fraction,
    },
    /// Filling the visible frame.
    Maximised,
    /// Centred at its own size.
    Centred,
    /// Moved to another display proportionally, with no layout to keep.
    Free,
}

/// What Hwyl remembers about a window between actions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastSnap {
    /// Where Hwyl last left it. If the window's frame no longer matches it,
    /// the user has moved the window and the memory is stale.
    pub frame: Rect,
    /// The frame before Hwyl's first action in this sequence; `Restore`'s
    /// target. Later actions in the same sequence keep it.
    pub restore_frame: Rect,
    /// The layout Hwyl last applied.
    pub state: SnapState,
}

/// The outcome of [`plan`]: where to put the window and what to remember.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    /// Frame to apply to the window, in whole points.
    pub target_frame: Rect,
    /// The layout, and the frame that `Restore` goes back to. `None` after
    /// `Restore`, which ends the sequence.
    sequence: Option<(SnapState, Rect)>,
}

impl Plan {
    /// Where to move the window next, if its app gave it another size than
    /// `target_frame`'s (e.g. a minimum width) and it is now at `actual`: a
    /// right snap keeps its right edge, a centred window its centre. Other
    /// layouts keep their top-left. `None`: it can stay.
    pub fn reanchor(&self, actual: Rect) -> Option<Rect> {
        let (state, _) = self.sequence?;
        let target = self.target_frame;
        let same_size = (actual.w - target.w).abs() <= SAME_FRAME_TOLERANCE
            && (actual.h - target.h).abs() <= SAME_FRAME_TOLERANCE;
        if same_size {
            return None;
        }
        let (x, y) = match state {
            SnapState::Snapped {
                side: Side::Right, ..
            } => (target.right() - actual.w, target.y),
            SnapState::Centred => {
                let (cx, cy) = target.centre();
                (cx - actual.w / 2.0, cy - actual.h / 2.0)
            }
            _ => (target.x, target.y),
        };
        let anchored = Rect::from_edges_rounded(x, y, x + actual.w, y + actual.h);
        (anchored != actual).then_some(anchored)
    }

    /// What to remember for the window's next action, now that it is at
    /// `actual`: the frame its app accepted, so that one still finds it where
    /// Hwyl put it. `None`: forget it.
    pub fn remember(&self, actual: Rect) -> Option<LastSnap> {
        self.sequence.map(|(state, restore_frame)| LastSnap {
            frame: actual,
            restore_frame,
            state,
        })
    }
}

/// Works out where `action` puts a window currently at `window_frame`.
///
/// `last` is what the previous [`Plan::remember`] said for this window, if
/// anything. It only counts while the window still sits at `last.frame`
/// (within 2 points); otherwise the user has moved it and a
/// new sequence starts. `gap` is the inset in points from the visible frame's
/// edges and between adjacent snapped windows.
///
/// Returns `None` when the action does nothing: no displays, `Restore` with
/// nothing to restore, or a display move past the end of the display row.
pub fn plan(
    action: Action,
    window_frame: Rect,
    displays: &[Display],
    last: Option<&LastSnap>,
    gap: f64,
) -> Option<Plan> {
    let display = display_for(window_frame, displays)?;
    let current = last.filter(|l| window_frame.approx_eq(&l.frame, SAME_FRAME_TOLERANCE));
    let restore_frame = current.map_or(window_frame, |l| l.restore_frame);

    let (state, target) = match action {
        Action::SnapLeft | Action::SnapRight => {
            let side = if action == Action::SnapLeft {
                Side::Left
            } else {
                Side::Right
            };
            let fraction = match current.map(|l| l.state) {
                Some(SnapState::Snapped { side: s, fraction }) if s == side => fraction.next(),
                _ => Fraction::Half,
            };
            (SnapState::Snapped { side, fraction }, display)
        }
        Action::Maximise => (SnapState::Maximised, display),
        Action::Centre => (SnapState::Centred, display),
        Action::Restore => return Some(restore(current?, display, displays)),
        Action::PrevDisplay | Action::NextDisplay => {
            let target = neighbour(display, displays, action == Action::NextDisplay)?;
            // A window still in Hwyl's layout keeps that layout on the new
            // display; anything else is carried over proportionally.
            let state = current.map_or(SnapState::Free, |l| l.state);
            (state, target)
        }
    };

    let target_frame = layout(
        state,
        window_frame,
        &display.visible_frame,
        &target.visible_frame,
        gap,
    );
    Some(Plan {
        target_frame,
        sequence: Some((state, restore_frame)),
    })
}

/// Displays in the left→right row display moves walk: ordered by `frame.x`,
/// then `frame.y`.
fn display_row(displays: &[Display]) -> Vec<&Display> {
    let mut row: Vec<&Display> = displays.iter().collect();
    row.sort_by(|a, b| {
        a.frame
            .x
            .total_cmp(&b.frame.x)
            .then(a.frame.y.total_cmp(&b.frame.y))
    });
    row
}

/// The display beside `from`, one of `displays`, in [`display_row`], or `None` past either end.
fn neighbour<'a>(from: &Display, displays: &'a [Display], next: bool) -> Option<&'a Display> {
    let row = display_row(displays);
    let i = row.iter().position(|&d| std::ptr::eq(d, from))?;
    let j = if next {
        i.checked_add(1)?
    } else {
        i.checked_sub(1)?
    };
    row.get(j).copied()
}

/// `window`'s position and size relative to `from`, mapped onto `to`, then
/// shrunk and shifted to sit inside `to`.
fn proportional(window: Rect, from: &Rect, to: &Rect) -> Rect {
    let sx = to.w / from.w;
    let sy = to.h / from.h;
    let w = (window.w * sx).min(to.w);
    let h = (window.h * sy).min(to.h);
    let x = (to.x + (window.x - from.x) * sx).clamp(to.x, to.right() - w);
    let y = (to.y + (window.y - from.y) * sy).clamp(to.y, to.bottom() - h);
    Rect::from_edges_rounded(x, y, x + w, y + h)
}

/// `last.restore_frame` on the display it overlaps. If that display is gone
/// (the frame overlaps none), the saved size is centred on `current`, the
/// window's display now, instead of sending the window off-screen.
fn restore(last: &LastSnap, current: &Display, displays: &[Display]) -> Plan {
    let saved = last.restore_frame;
    let on_screen = displays.iter().any(|d| d.frame.overlap_area(&saved) > 0.0);
    let target_frame = if on_screen {
        saved
    } else {
        let v = &current.visible_frame;
        layout(SnapState::Centred, saved, v, v, 0.0)
    };
    Plan {
        target_frame,
        sequence: None,
    }
}

/// The frame for `state` within visible frame `v`. `window` (currently within
/// visible frame `from`) supplies the size for layouts that keep it.
fn layout(state: SnapState, window: Rect, from: &Rect, v: &Rect, gap: f64) -> Rect {
    let top = v.y + gap;
    let bottom = v.bottom() - gap;
    match state {
        SnapState::Snapped { side, fraction } => {
            // The split line sits at the exact fraction of the visible frame;
            // each neighbour keeps gap/2 clear of it. Both the ⅓ on one side
            // and the ⅔ on the other compute the same split, so they tile.
            let f = fraction.value();
            let (left, right) = match side {
                Side::Left => (v.x + gap, v.x + f * v.w - gap / 2.0),
                Side::Right => (v.right() - f * v.w + gap / 2.0, v.right() - gap),
            };
            Rect::from_edges_rounded(left, top, right, bottom)
        }
        SnapState::Maximised => Rect::from_edges_rounded(v.x + gap, top, v.right() - gap, bottom),
        SnapState::Centred => {
            let w = window.w.min(v.w - 2.0 * gap);
            let h = window.h.min(v.h - 2.0 * gap);
            let (cx, cy) = v.centre();
            Rect::from_edges_rounded(cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0)
        }
        SnapState::Free => proportional(window, from, v),
    }
}

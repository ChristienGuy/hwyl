use crate::{Display, DisplayId, Rect, display_for};

/// How far (in points) each edge of a window may drift from the frame Helm
/// set and still count as "untouched since Helm moved it". Absorbs AX
/// rounding and apps that clamp their size to a step or minimum.
pub const SAME_FRAME_TOLERANCE: f64 = 2.0;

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

/// A window-management command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Snap to the left edge; repeats cycle ½ → ⅓ → ⅔.
    SnapLeft,
    /// Snap to the right edge; repeats cycle ½ → ⅓ → ⅔.
    SnapRight,
    /// Fill the visible frame.
    Maximise,
    /// Keep the size, centre in the visible frame.
    Centre,
    /// Return to the frame before Helm's first action in this sequence.
    Restore,
    /// Move to the display on the left.
    PrevDisplay,
    /// Move to the display on the right.
    NextDisplay,
}

/// The layout Helm last put a window in.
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

/// What Helm remembers about a window between actions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastSnap {
    /// The frame Helm last set. If the window's frame no longer matches it,
    /// the user has moved the window and the memory is stale.
    pub frame: Rect,
    /// The frame before Helm's first action in this sequence; `Restore`'s
    /// target. Later actions in the same sequence keep it.
    pub restore_frame: Rect,
    /// The layout Helm last applied.
    pub state: SnapState,
}

/// What kind of change a [`Region`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegionKind {
    /// Snapped to a side.
    Snapped {
        /// Anchored edge.
        side: Side,
        /// Width fraction.
        fraction: Fraction,
    },
    /// Maximised.
    Maximised,
    /// Centred.
    Centred,
    /// Restored to its pre-snap frame.
    Restored,
    /// Moved between displays.
    DisplayMove {
        /// Display the window left.
        from: DisplayId,
        /// Display the window arrived on.
        to: DisplayId,
    },
}

/// What the HUD should draw for a plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    /// The target frame normalised to its display's visible frame: `(0, 0)`
    /// is the visible frame's top-left, `(1, 1)` its bottom-right.
    pub rect: Rect,
    /// What kind of change this is.
    pub kind: RegionKind,
}

/// The outcome of [`plan`]: where to put the window and what to remember.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    /// Frame to apply to the window, in whole points.
    pub target_frame: Rect,
    /// Display the target frame is on.
    pub display: DisplayId,
    /// What the HUD should draw.
    pub region: Region,
    /// What to remember for the window's next action (`None` after
    /// `Restore`, which ends the sequence).
    pub next_last: Option<LastSnap>,
}

/// Works out where `action` puts a window currently at `window_frame`.
///
/// `last` is what the previous [`Plan::next_last`] said for this window, if
/// anything. It only counts while the window still sits at `last.frame`
/// (within [`SAME_FRAME_TOLERANCE`]); otherwise the user has moved it and a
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

    let (state, target, kind) = match action {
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
            (
                SnapState::Snapped { side, fraction },
                display,
                RegionKind::Snapped { side, fraction },
            )
        }
        Action::Maximise => (SnapState::Maximised, display, RegionKind::Maximised),
        Action::Centre => (SnapState::Centred, display, RegionKind::Centred),
        Action::Restore => return restore(current?, display, displays),
        Action::PrevDisplay | Action::NextDisplay => {
            let target = neighbour(display, displays, action == Action::NextDisplay)?;
            // A window still in Helm's layout keeps that layout on the new
            // display; anything else is carried over proportionally.
            let state = current.map_or(SnapState::Free, |l| l.state);
            let kind = RegionKind::DisplayMove {
                from: display.id,
                to: target.id,
            };
            (state, target, kind)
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
        display: target.id,
        region: Region {
            rect: target_frame.normalised_in(&target.visible_frame),
            kind,
        },
        next_last: Some(LastSnap {
            frame: target_frame,
            restore_frame,
            state,
        }),
    })
}

/// Where to put a window whose app gave it size `actual` instead of
/// `target`'s (e.g. a minimum width), so it keeps the layout's anchor: a
/// right snap keeps its right edge, a centred window its centre. Other
/// layouts keep their top-left. Returns `actual` when the size matches.
pub fn reanchor(state: SnapState, target: Rect, actual: Rect) -> Rect {
    let same_size = (actual.w - target.w).abs() <= SAME_FRAME_TOLERANCE
        && (actual.h - target.h).abs() <= SAME_FRAME_TOLERANCE;
    if same_size {
        return actual;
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
    Rect::from_edges_rounded(x, y, x + actual.w, y + actual.h)
}

/// Displays in the left→right row display moves walk: ordered by `frame.x`,
/// then `frame.y`.
pub fn display_row(displays: &[Display]) -> Vec<&Display> {
    let mut row: Vec<&Display> = displays.iter().collect();
    row.sort_by(|a, b| {
        a.frame
            .x
            .total_cmp(&b.frame.x)
            .then(a.frame.y.total_cmp(&b.frame.y))
    });
    row
}

/// The display beside `from` in [`display_row`], or `None` past either end.
fn neighbour<'a>(from: &Display, displays: &'a [Display], next: bool) -> Option<&'a Display> {
    let row = display_row(displays);
    let i = row.iter().position(|d| d.id == from.id)?;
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
fn restore(last: &LastSnap, current: &Display, displays: &[Display]) -> Option<Plan> {
    let saved = last.restore_frame;
    let on_screen = displays.iter().any(|d| d.frame.overlap_area(&saved) > 0.0);
    let (target_frame, display) = if on_screen {
        (saved, display_for(saved, displays)?)
    } else {
        let v = &current.visible_frame;
        (layout(SnapState::Centred, saved, v, v, 0.0), current)
    };
    Some(Plan {
        target_frame,
        display: display.id,
        region: Region {
            rect: target_frame.normalised_in(&display.visible_frame),
            kind: RegionKind::Restored,
        },
        next_last: None,
    })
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

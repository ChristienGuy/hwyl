//! What the HUD draws for an event, worked out without GPUI so it is unit-tested.
//!
//! Diagram geometry is in points inside a fixed [`DIAGRAM_W`]×[`DIAGRAM_H`]
//! box, top-left origin. Displays are drawn as their visible frames (the area
//! windows can occupy), which is what [`geometry::Region::rect`] is relative to.

use geometry::{Action, Display, Fraction, Rect, RegionKind, Side, display_row};

use super::HudEvent;

pub const DIAGRAM_W: f32 = 176.;
pub const DIAGRAM_H: f32 = 84.;
/// Space between the two displays of a display move, for the arrow.
const MOVE_GAP: f32 = 26.;
/// The single-display outline is capped narrower than the box so ultrawides
/// don't read as a sliver.
const SCREEN_MAX_W: f32 = 150.;

/// Accent colour role (resolved against the theme at render time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    /// Halves and thirds.
    Teal,
    /// Maximise, centre, restore.
    Violet,
    /// Display moves.
    Amber,
}

/// A rect in diagram points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Diagram {
    /// One display outline with the target region filled.
    Screen { outline: Bounds, region: Region01 },
    /// Source and destination displays; the region is filled in `to`.
    Move {
        from: Bounds,
        to: Bounds,
        region: Region01,
        /// Arrow points right (destination is right of source).
        rightward: bool,
    },
}

/// A region normalised to its outline, clamped to `0..=1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region01 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Region01 {
    fn from_rect(r: Rect) -> Self {
        let x0 = (r.x as f32).clamp(0., 1.);
        let y0 = (r.y as f32).clamp(0., 1.);
        let x1 = (r.right() as f32).clamp(0., 1.);
        let y1 = (r.bottom() as f32).clamp(0., 1.);
        Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub diagram: Diagram,
    pub accent: Accent,
    pub label: String,
}

impl Content {
    pub fn from_event(event: &HudEvent) -> Self {
        let region = Region01::from_rect(event.plan.region.rect);
        let target = event.displays.iter().find(|d| d.id == event.plan.display);
        let screen = || Diagram::Screen {
            outline: screen_outline(target),
            region,
        };
        let (accent, label, diagram) = match event.plan.region.kind {
            RegionKind::Snapped { side, fraction } => {
                (Accent::Teal, snap_label(side, fraction), screen())
            }
            RegionKind::Maximised => (Accent::Violet, "MAXIMISE".into(), screen()),
            RegionKind::Centred => (Accent::Violet, "CENTRE".into(), screen()),
            RegionKind::Restored => (Accent::Violet, "RESTORE".into(), screen()),
            RegionKind::DisplayMove { from, to } => {
                let row = display_row(&event.displays);
                let pos = |id| row.iter().position(|d| d.id == id);
                let rightward = match (pos(from), pos(to)) {
                    (Some(f), Some(t)) => t > f,
                    _ => event.action != Action::PrevDisplay,
                };
                let arrow = if rightward { "→" } else { "←" };
                let label = match pos(to) {
                    Some(i) => format!("{arrow} DISPLAY {}", i + 1),
                    None => format!("{arrow} DISPLAY"),
                };
                let find = |id| event.displays.iter().find(|d| d.id == id);
                let diagram = match (find(from), find(to)) {
                    (Some(f), Some(t)) => {
                        let (from, to) =
                            move_outlines(&f.visible_frame, &t.visible_frame, rightward);
                        Diagram::Move {
                            from,
                            to,
                            region,
                            rightward,
                        }
                    }
                    _ => screen(),
                };
                (Accent::Amber, label, diagram)
            }
        };
        Self {
            diagram,
            accent,
            label,
        }
    }
}

fn snap_label(side: Side, fraction: Fraction) -> String {
    let side = match side {
        Side::Left => "LEFT",
        Side::Right => "RIGHT",
    };
    let fraction = match fraction {
        Fraction::Half => "½",
        Fraction::Third => "⅓",
        Fraction::TwoThirds => "⅔",
    };
    format!("{side} {fraction}")
}

/// The display's visible frame fitted into the diagram box, centred.
/// Unknown display: 16:10.
fn screen_outline(display: Option<&Display>) -> Bounds {
    let aspect = display
        .map(|d| (d.visible_frame.w / d.visible_frame.h) as f32)
        .filter(|a| a.is_finite() && *a > 0.)
        .unwrap_or(16. / 10.);
    let (w, h) = if aspect > SCREEN_MAX_W / DIAGRAM_H {
        (SCREEN_MAX_W, SCREEN_MAX_W / aspect)
    } else {
        (DIAGRAM_H * aspect, DIAGRAM_H)
    };
    Bounds {
        x: (DIAGRAM_W - w) / 2.,
        y: (DIAGRAM_H - h) / 2.,
        w,
        h,
    }
}

/// Two displays side by side (`from` on the left when `rightward`, matching
/// the arrow), at one shared scale so relative sizes hold, keeping their real
/// vertical offset, with a gap between them for the arrow. Returns `(from, to)`.
fn move_outlines(from: &Rect, to: &Rect, rightward: bool) -> (Bounds, Bounds) {
    let (left, right) = if rightward { (from, to) } else { (to, from) };
    let top = left.y.min(right.y);
    let bottom = left.bottom().max(right.bottom());
    let span_w = (left.w + right.w) as f32;
    let span_h = (bottom - top) as f32;
    let scale = ((DIAGRAM_W - MOVE_GAP) / span_w).min(DIAGRAM_H / span_h);
    let total_w = span_w * scale + MOVE_GAP;
    let total_h = span_h * scale;
    let x0 = (DIAGRAM_W - total_w) / 2.;
    let y0 = (DIAGRAM_H - total_h) / 2.;
    let place = |r: &Rect, x: f32| Bounds {
        x,
        y: y0 + (r.y - top) as f32 * scale,
        w: r.w as f32 * scale,
        h: r.h as f32 * scale,
    };
    let l = place(left, x0);
    let r = place(right, x0 + l.w + MOVE_GAP);
    if rightward { (l, r) } else { (r, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry::{DisplayId, Plan, plan};

    fn display(id: u32, x: f64, y: f64, w: f64, h: f64) -> Display {
        Display {
            id: DisplayId(id),
            frame: Rect::new(x, y, w, h),
            visible_frame: Rect::new(x, y + 25., w, h - 25.),
        }
    }

    fn event(action: Action, plan: Plan, displays: Vec<Display>) -> HudEvent {
        HudEvent {
            action,
            plan,
            displays,
        }
    }

    fn run(actions: &[Action], displays: &[Display]) -> Vec<Content> {
        let mut frame = Rect::new(200., 200., 600., 400.);
        let mut last = None;
        actions
            .iter()
            .map(|&a| {
                let p = plan(a, frame, displays, last.as_ref(), 0.).expect("plan");
                frame = p.target_frame;
                last = p.next_last;
                Content::from_event(&event(a, p, displays.to_vec()))
            })
            .collect()
    }

    #[test]
    fn labels_and_accents() {
        use Action::*;
        let displays = [display(1, 0., 0., 1512., 982.)];
        let got: Vec<_> = run(
            &[
                SnapLeft, SnapLeft, SnapLeft, SnapRight, Maximise, Centre, Restore,
            ],
            &displays,
        )
        .into_iter()
        .map(|c| (c.label, c.accent))
        .collect();
        assert_eq!(
            got,
            [
                ("LEFT ½".to_string(), Accent::Teal),
                ("LEFT ⅓".into(), Accent::Teal),
                ("LEFT ⅔".into(), Accent::Teal),
                ("RIGHT ½".into(), Accent::Teal),
                ("MAXIMISE".into(), Accent::Violet),
                ("CENTRE".into(), Accent::Violet),
                ("RESTORE".into(), Accent::Violet),
            ]
        );
    }

    #[test]
    fn snap_region_fills_left_third() {
        let displays = [display(1, 0., 0., 1512., 982.)];
        let c = &run(&[Action::SnapLeft, Action::SnapLeft], &displays)[1];
        let Diagram::Screen { outline, region } = c.diagram else {
            panic!("{:?}", c.diagram)
        };
        assert!((region.w - 1. / 3.).abs() < 0.01);
        assert_eq!((region.x, region.y, region.h), (0., 0., 1.));
        // Outline keeps the visible frame's aspect ratio.
        let aspect = outline.w / outline.h;
        assert!((aspect - 1512. / 957.).abs() < 0.01, "{aspect}");
    }

    #[test]
    fn display_move_left_to_right() {
        let displays = [
            display(1, 0., 0., 1512., 982.),
            display(2, 1512., -200., 2560., 1440.),
        ];
        let c = &run(&[Action::Maximise, Action::NextDisplay], &displays)[1];
        assert_eq!(c.label, "→ DISPLAY 2");
        assert_eq!(c.accent, Accent::Amber);
        let Diagram::Move {
            from,
            to,
            rightward,
            region,
        } = c.diagram
        else {
            panic!("{:?}", c.diagram)
        };
        assert!(rightward);
        assert!(to.x > from.x + from.w, "gap for the arrow");
        assert!(to.w > from.w, "relative sizes kept");
        assert!(to.y < from.y, "second display sits higher");
        assert!(from.x >= 0. && to.x + to.w <= DIAGRAM_W + 0.01);
        assert!(from.y + from.h <= DIAGRAM_H + 0.01 && to.y >= -0.01);
        // Maximised layout carries over: region fills the destination.
        assert!(region.w > 0.99 && region.h > 0.99);
    }

    #[test]
    fn display_move_right_to_left() {
        let displays = [
            display(1, 0., 0., 1512., 982.),
            display(2, -1920., 0., 1920., 1080.),
        ];
        let c = &run(&[Action::PrevDisplay], &displays)[0];
        assert_eq!(c.label, "← DISPLAY 1");
        let Diagram::Move {
            from,
            to,
            rightward,
            ..
        } = c.diagram
        else {
            panic!()
        };
        assert!(!rightward);
        assert!(to.x + to.w < from.x);
    }

    #[test]
    fn stacked_move_layout_follows_the_arrow() {
        // External above the laptop, left edges aligned, Dock on the
        // external's left: row order (frame) and visible_frame.x disagree.
        let external = Display {
            id: DisplayId(1),
            frame: Rect::new(0., -1080., 1920., 1080.),
            visible_frame: Rect::new(70., -1055., 1850., 1055.),
        };
        let laptop = display(2, 0., 0., 1512., 982.);
        let frame = Rect::new(300., -800., 600., 400.);
        let displays = [external, laptop];
        let p = plan(Action::NextDisplay, frame, &displays, None, 0.).unwrap();
        let c = Content::from_event(&event(Action::NextDisplay, p, displays.to_vec()));
        assert_eq!(c.label, "→ DISPLAY 2");
        let Diagram::Move { from, to, .. } = c.diagram else {
            panic!("{:?}", c.diagram)
        };
        assert!(to.x > from.x + from.w, "destination drawn right of source");
    }

    #[test]
    fn unknown_displays_fall_back_to_a_screen() {
        let displays = [
            display(1, 0., 0., 1512., 982.),
            display(2, 1512., 0., 1920., 1080.),
        ];
        let frame = Rect::new(200., 200., 600., 400.);
        let p = plan(Action::NextDisplay, frame, &displays, None, 0.).unwrap();
        let c = Content::from_event(&event(Action::NextDisplay, p, vec![]));
        assert_eq!(c.label, "→ DISPLAY");
        assert!(matches!(c.diagram, Diagram::Screen { .. }));
    }
}

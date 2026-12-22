mod common;

use common::*;
use geometry::{
    Action::*, Display, DisplayId, Fraction, LastSnap, Rect, RegionKind, Side, SnapState, plan,
};

#[test]
fn first_snap_left_is_half_and_remembers_pre_snap_frame() {
    let ds = three_displays();
    let p = plan(SnapLeft, free_window(), &ds, None, 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(0.0, 25.0, 960.0, 1055.0));
    assert_eq!(p.display, MAIN);
    assert_eq!(
        p.region.kind,
        RegionKind::Snapped {
            side: Side::Left,
            fraction: Fraction::Half
        }
    );
    assert_eq!(p.region.rect, Rect::new(0.0, 0.0, 0.5, 1.0));
    assert_eq!(
        p.next_last,
        Some(LastSnap {
            frame: p.target_frame,
            restore_frame: free_window(),
            state: SnapState::Snapped {
                side: Side::Left,
                fraction: Fraction::Half
            },
        })
    );
}

#[test]
fn first_snap_right_is_half() {
    let p = plan(SnapRight, free_window(), &three_displays(), None, 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(960.0, 25.0, 960.0, 1055.0));
    assert_eq!(p.region.rect, Rect::new(0.5, 0.0, 0.5, 1.0));
}

#[test]
fn repeated_left_cycles_half_third_two_thirds_half() {
    let plans = run(&[SnapLeft; 4], free_window(), &three_displays(), 0.0);
    assert_eq!(
        frames(&plans),
        vec![
            Rect::new(0.0, 25.0, 960.0, 1055.0),
            Rect::new(0.0, 25.0, 640.0, 1055.0),
            Rect::new(0.0, 25.0, 1280.0, 1055.0),
            Rect::new(0.0, 25.0, 960.0, 1055.0),
        ]
    );
    let fractions: Vec<_> = plans
        .iter()
        .map(|p| match p.region.kind {
            RegionKind::Snapped { fraction, .. } => fraction,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(
        fractions,
        vec![
            Fraction::Half,
            Fraction::Third,
            Fraction::TwoThirds,
            Fraction::Half
        ]
    );
}

#[test]
fn repeated_right_cycles_anchored_to_right_edge() {
    let plans = run(&[SnapRight; 4], free_window(), &three_displays(), 0.0);
    assert_eq!(
        frames(&plans),
        vec![
            Rect::new(960.0, 25.0, 960.0, 1055.0),
            Rect::new(1280.0, 25.0, 640.0, 1055.0),
            Rect::new(640.0, 25.0, 1280.0, 1055.0),
            Rect::new(960.0, 25.0, 960.0, 1055.0),
        ]
    );
}

#[test]
fn cycle_tolerates_small_ax_drift() {
    let ds = three_displays();
    let first = plan(SnapLeft, free_window(), &ds, None, 0.0).unwrap();
    let last = first.next_last.unwrap();
    // App clamped its width by 2pt and AX reported y off by 1.
    let reported = Rect::new(0.0, 26.0, 958.0, 1054.0);
    let p = plan(SnapLeft, reported, &ds, Some(&last), 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(0.0, 25.0, 640.0, 1055.0));
}

#[test]
fn cycle_restarts_at_half_after_manual_move() {
    let ds = three_displays();
    let plans = run(&[SnapLeft, SnapLeft], free_window(), &ds, 0.0);
    let last = plans[1].next_last.unwrap();
    // User dragged the window 50pt right.
    let moved = Rect::new(50.0, 25.0, 640.0, 1055.0);
    let p = plan(SnapLeft, moved, &ds, Some(&last), 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(0.0, 25.0, 960.0, 1055.0));
    // A new sequence starts: the restore frame is where the user left it.
    assert_eq!(p.next_last.unwrap().restore_frame, moved);
}

#[test]
fn switching_side_starts_at_half() {
    let plans = run(
        &[SnapLeft, SnapLeft, SnapRight],
        free_window(),
        &three_displays(),
        0.0,
    );
    assert_eq!(plans[2].target_frame, Rect::new(960.0, 25.0, 960.0, 1055.0));
    assert_eq!(
        plans[2].region.kind,
        RegionKind::Snapped {
            side: Side::Right,
            fraction: Fraction::Half
        }
    );
}

#[test]
fn snap_from_maximised_starts_at_half() {
    let plans = run(&[Maximise, SnapLeft], free_window(), &three_displays(), 0.0);
    assert_eq!(plans[1].target_frame, Rect::new(0.0, 25.0, 960.0, 1055.0));
}

#[test]
fn repeated_snaps_keep_the_original_restore_frame() {
    let plans = run(
        &[SnapLeft, SnapLeft, SnapRight, Maximise, SnapLeft],
        free_window(),
        &three_displays(),
        0.0,
    );
    for p in &plans {
        assert_eq!(p.next_last.unwrap().restore_frame, free_window());
    }
}

#[test]
fn snaps_on_negative_origin_display() {
    let ds = three_displays();
    let w = Rect::new(-1000.0, -100.0, 400.0, 300.0);
    let plans = run(&[SnapLeft, SnapLeft], w, &ds, 0.0);
    assert_eq!(
        plans[0].target_frame,
        Rect::new(-1440.0, -200.0, 720.0, 900.0)
    );
    assert_eq!(
        plans[1].target_frame,
        Rect::new(-1440.0, -200.0, 480.0, 900.0)
    );
    assert_eq!(plans[0].display, LEFT);
    let plans = run(&[SnapRight, SnapRight], w, &ds, 0.0);
    assert_eq!(
        plans[1].target_frame,
        Rect::new(-480.0, -200.0, 480.0, 900.0)
    );
}

#[test]
fn snap_with_gap_insets_outer_edges_and_halves_interior_gap() {
    let ds = three_displays();
    let l = plan(SnapLeft, free_window(), &ds, None, 10.0).unwrap();
    let r = plan(SnapRight, free_window(), &ds, None, 10.0).unwrap();
    assert_eq!(l.target_frame, Rect::new(10.0, 35.0, 945.0, 1035.0));
    assert_eq!(r.target_frame, Rect::new(965.0, 35.0, 945.0, 1035.0));
    assert_eq!(r.target_frame.x - l.target_frame.right(), 10.0);
}

fn odd_display() -> Display {
    Display {
        id: DisplayId(9),
        frame: Rect::new(0.0, 0.0, 1001.0, 801.0),
        visible_frame: Rect::new(0.0, 0.0, 1001.0, 801.0),
    }
}

/// Left ⅓ from a fresh window, and right ⅔ via Right → Right → Right.
fn third_and_two_thirds(gap: f64) -> (Rect, Rect) {
    let ds = [odd_display()];
    let w = Rect::new(100.0, 100.0, 300.0, 300.0);
    let l = run(&[SnapLeft, SnapLeft], w, &ds, gap)[1].target_frame;
    let r = run(&[SnapRight, SnapRight, SnapRight], w, &ds, gap)[2].target_frame;
    (l, r)
}

fn assert_whole(r: Rect) {
    for v in [r.x, r.y, r.w, r.h] {
        assert_eq!(v, v.round(), "{r:?} is not whole points");
    }
}

#[test]
fn third_and_two_thirds_tile_without_seam_on_odd_width() {
    let (l, r) = third_and_two_thirds(0.0);
    assert_whole(l);
    assert_whole(r);
    assert_eq!(l.x, 0.0);
    assert_eq!(l.right(), r.x, "seam between {l:?} and {r:?}");
    assert_eq!(r.right(), 1001.0);
}

#[test]
fn third_and_two_thirds_keep_exact_gap_on_odd_width_and_odd_gap() {
    let (l, r) = third_and_two_thirds(7.0);
    assert_whole(l);
    assert_whole(r);
    assert_eq!(l.x, 7.0);
    assert_eq!(r.x - l.right(), 7.0);
    assert_eq!(r.right(), 994.0);
}

#[test]
fn half_and_half_tile_on_odd_width() {
    let ds = [odd_display()];
    let w = Rect::new(100.0, 100.0, 300.0, 300.0);
    let l = plan(SnapLeft, w, &ds, None, 0.0).unwrap().target_frame;
    let r = plan(SnapRight, w, &ds, None, 0.0).unwrap().target_frame;
    assert_whole(l);
    assert_eq!(l.right(), r.x);
    assert_eq!(r.right(), 1001.0);
}

#[test]
fn no_displays_is_a_no_op() {
    assert!(plan(SnapLeft, free_window(), &[], None, 0.0).is_none());
}

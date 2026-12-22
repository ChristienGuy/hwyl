mod common;

use common::*;
use geometry::{Action::*, Rect, RegionKind, SnapState, plan};

#[test]
fn maximise_fills_visible_frame() {
    let p = plan(Maximise, free_window(), &three_displays(), None, 0.0).unwrap();
    assert_eq!(p.target_frame, main_display().visible_frame);
    assert_eq!(p.region.kind, RegionKind::Maximised);
    assert_eq!(p.region.rect, Rect::new(0.0, 0.0, 1.0, 1.0));
    let last = p.next_last.unwrap();
    assert_eq!(last.state, SnapState::Maximised);
    assert_eq!(last.restore_frame, free_window());
}

#[test]
fn maximise_with_gap_insets_every_edge() {
    let p = plan(Maximise, free_window(), &three_displays(), None, 10.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(10.0, 35.0, 1900.0, 1035.0));
}

#[test]
fn maximise_on_negative_origin_display() {
    let w = Rect::new(-1000.0, -100.0, 400.0, 300.0);
    let p = plan(Maximise, w, &three_displays(), None, 8.0).unwrap();
    assert_eq!(p.display, LEFT);
    assert_eq!(p.target_frame, Rect::new(-1432.0, -192.0, 1424.0, 884.0));
}

#[test]
fn maximise_again_is_stable_and_keeps_restore_frame() {
    let plans = run(&[Maximise, Maximise], free_window(), &three_displays(), 0.0);
    assert_eq!(plans[1].target_frame, plans[0].target_frame);
    assert_eq!(plans[1].next_last.unwrap().restore_frame, free_window());
}

#[test]
fn centre_keeps_size_and_centres_in_visible_frame() {
    let p = plan(Centre, free_window(), &three_displays(), None, 0.0).unwrap();
    // y = 25 + (1055 - 600) / 2 = 252.5: edges round half up to 253..853.
    assert_eq!(p.target_frame, Rect::new(560.0, 253.0, 800.0, 600.0));
    assert_eq!(p.region.kind, RegionKind::Centred);
    assert_eq!(p.next_last.unwrap().state, SnapState::Centred);
}

#[test]
fn centre_with_gap_leaves_a_fitting_window_alone_size_wise() {
    let p = plan(Centre, free_window(), &three_displays(), None, 10.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(560.0, 253.0, 800.0, 600.0));
}

#[test]
fn centre_clamps_oversized_window_to_visible_frame_minus_gap() {
    let huge = Rect::new(-50.0, 0.0, 3000.0, 2000.0);
    let p = plan(Centre, huge, &three_displays(), None, 10.0).unwrap();
    assert_eq!(p.display, MAIN);
    assert_eq!(p.target_frame, Rect::new(10.0, 35.0, 1900.0, 1035.0));
    let p = plan(Centre, huge, &three_displays(), None, 0.0).unwrap();
    assert_eq!(p.target_frame, main_display().visible_frame);
}

#[test]
fn centre_on_negative_origin_display() {
    let w = Rect::new(-1000.0, -100.0, 400.0, 300.0);
    let p = plan(Centre, w, &three_displays(), None, 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(-920.0, 100.0, 400.0, 300.0));
}

#[test]
fn restore_after_several_snaps_returns_to_pre_snap_frame() {
    let plans = run(
        &[
            SnapLeft, SnapLeft, SnapLeft, SnapRight, Maximise, Centre, Restore,
        ],
        free_window(),
        &three_displays(),
        0.0,
    );
    let p = plans.last().unwrap();
    assert_eq!(p.target_frame, free_window());
    assert_eq!(p.display, MAIN);
    assert_eq!(p.region.kind, RegionKind::Restored);
    assert_eq!(
        p.region.rect,
        free_window().normalised_in(&main_display().visible_frame)
    );
    assert_eq!(p.next_last, None);
}

#[test]
fn restore_tolerates_small_ax_drift() {
    let ds = three_displays();
    let last = plan(SnapLeft, free_window(), &ds, None, 0.0)
        .unwrap()
        .next_last
        .unwrap();
    let drifted = Rect::new(1.0, 25.0, 959.0, 1054.0);
    let p = plan(Restore, drifted, &ds, Some(&last), 0.0).unwrap();
    assert_eq!(p.target_frame, free_window());
}

#[test]
fn restore_without_memory_is_a_no_op() {
    assert!(plan(Restore, free_window(), &three_displays(), None, 0.0).is_none());
}

#[test]
fn restore_after_manual_move_is_a_no_op() {
    let ds = three_displays();
    let last = plan(SnapLeft, free_window(), &ds, None, 0.0)
        .unwrap()
        .next_last
        .unwrap();
    let moved = Rect::new(300.0, 300.0, 960.0, 1055.0);
    assert!(plan(Restore, moved, &ds, Some(&last), 0.0).is_none());
}

#[test]
fn restore_twice_is_a_no_op_the_second_time() {
    let plans = run(&[SnapLeft, Restore], free_window(), &three_displays(), 0.0);
    let p = &plans[1];
    assert!(
        plan(
            Restore,
            p.target_frame,
            &three_displays(),
            p.next_last.as_ref(),
            0.0
        )
        .is_none()
    );
}

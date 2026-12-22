mod common;

use common::*;
use geometry::{Action::*, Display, DisplayId, Fraction, Rect, RegionKind, Side, SnapState, plan};

#[test]
fn snapped_window_keeps_its_snap_on_the_next_display() {
    let plans = run(
        &[SnapLeft, NextDisplay],
        free_window(),
        &three_displays(),
        0.0,
    );
    let p = &plans[1];
    assert_eq!(p.target_frame, Rect::new(1920.0, 25.0, 1280.0, 1415.0));
    assert_eq!(p.display, RIGHT);
    assert_eq!(
        p.region.kind,
        RegionKind::DisplayMove {
            from: MAIN,
            to: RIGHT
        }
    );
    assert_eq!(p.region.rect, Rect::new(0.0, 0.0, 0.5, 1.0));
    let last = p.next_last.unwrap();
    assert_eq!(
        last.state,
        SnapState::Snapped {
            side: Side::Left,
            fraction: Fraction::Half
        }
    );
    assert_eq!(last.restore_frame, free_window());
}

#[test]
fn snap_cycle_continues_after_a_display_move() {
    let plans = run(
        &[SnapLeft, NextDisplay, SnapLeft],
        free_window(),
        &three_displays(),
        0.0,
    );
    // ⅓ of 2560 = 853.33: right edge rounds to 2773.
    assert_eq!(
        plans[2].target_frame,
        Rect::new(1920.0, 25.0, 853.0, 1415.0)
    );
}

#[test]
fn snapped_third_moves_to_negative_origin_display() {
    let plans = run(
        &[SnapRight, SnapRight, PrevDisplay],
        free_window(),
        &three_displays(),
        0.0,
    );
    assert_eq!(plans[2].display, LEFT);
    assert_eq!(
        plans[2].target_frame,
        Rect::new(-480.0, -200.0, 480.0, 900.0)
    );
}

#[test]
fn snapped_window_move_honours_gap() {
    let plans = run(
        &[SnapLeft, NextDisplay],
        free_window(),
        &three_displays(),
        10.0,
    );
    assert_eq!(
        plans[1].target_frame,
        Rect::new(1930.0, 35.0, 1265.0, 1395.0)
    );
}

#[test]
fn maximised_window_is_maximised_on_the_next_display() {
    let plans = run(
        &[Maximise, NextDisplay],
        free_window(),
        &three_displays(),
        6.0,
    );
    assert_eq!(
        plans[1].target_frame,
        Rect::new(1926.0, 31.0, 2548.0, 1403.0)
    );
    assert_eq!(plans[1].next_last.unwrap().state, SnapState::Maximised);
}

#[test]
fn centred_window_is_centred_on_the_next_display() {
    let plans = run(
        &[Centre, NextDisplay],
        free_window(),
        &three_displays(),
        0.0,
    );
    // RIGHT visible centre is (3200, 732.5).
    assert_eq!(
        plans[1].target_frame,
        Rect::new(2800.0, 433.0, 800.0, 600.0)
    );
}

#[test]
fn free_window_maps_proportionally() {
    let ds = three_displays();
    let p = plan(NextDisplay, free_window(), &ds, None, 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(2187.0, 193.0, 1066.0, 804.0));
    assert_eq!(p.display, RIGHT);
    assert_eq!(
        p.region.kind,
        RegionKind::DisplayMove {
            from: MAIN,
            to: RIGHT
        }
    );
    let last = p.next_last.unwrap();
    assert_eq!(last.state, SnapState::Free);
    assert_eq!(last.restore_frame, free_window());

    let p = plan(PrevDisplay, free_window(), &ds, None, 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(-1290.0, -93.0, 600.0, 511.0));
    assert_eq!(p.display, LEFT);
}

#[test]
fn free_window_is_clamped_inside_target_visible_frame() {
    // Hangs off RIGHT's bottom-right; mapped onto MAIN it would overflow.
    let w = Rect::new(4000.0, 1000.0, 1000.0, 800.0);
    let p = plan(PrevDisplay, w, &three_displays(), None, 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(1170.0, 484.0, 750.0, 596.0));
}

#[test]
fn oversized_free_window_shrinks_to_target_visible_frame() {
    let huge = Rect::new(-50.0, 0.0, 3000.0, 2000.0);
    let p = plan(NextDisplay, huge, &three_displays(), None, 0.0).unwrap();
    assert_eq!(p.target_frame, right_display().visible_frame);
}

#[test]
fn window_moved_since_snap_maps_proportionally() {
    let ds = three_displays();
    let last = plan(SnapLeft, free_window(), &ds, None, 0.0)
        .unwrap()
        .next_last
        .unwrap();
    let p = plan(NextDisplay, free_window(), &ds, Some(&last), 0.0).unwrap();
    assert_eq!(p.target_frame, Rect::new(2187.0, 193.0, 1066.0, 804.0));
    assert_eq!(p.next_last.unwrap().state, SnapState::Free);
}

#[test]
fn restore_after_display_moves_returns_to_original_display() {
    let plans = run(
        &[NextDisplay, PrevDisplay, PrevDisplay, Restore],
        free_window(),
        &three_displays(),
        0.0,
    );
    assert_eq!(plans[2].display, LEFT);
    assert_eq!(plans[3].target_frame, free_window());
    assert_eq!(plans[3].display, MAIN);
}

#[test]
fn restore_after_original_display_is_unplugged_centres_on_current_display() {
    // Window on RIGHT, moved to MAIN, then RIGHT is unplugged.
    let start = Rect::new(2100.0, 200.0, 800.0, 600.0);
    let plans = run(&[PrevDisplay], start, &three_displays(), 0.0);
    let last = plans[0].next_last.unwrap();
    let remaining = [main_display(), left_display()];
    let p = plan(Restore, plans[0].target_frame, &remaining, Some(&last), 0.0).unwrap();
    assert_eq!(p.display, MAIN);
    assert_eq!(p.target_frame, Rect::new(560.0, 253.0, 800.0, 600.0));
    let r = p.region.rect;
    assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= 1.0 && r.bottom() <= 1.0);
}

#[test]
fn stops_at_the_ends_of_the_display_row() {
    let ds = three_displays();
    let on_left = Rect::new(-1000.0, -100.0, 400.0, 300.0);
    assert!(plan(PrevDisplay, on_left, &ds, None, 0.0).is_none());
    let on_right = Rect::new(3000.0, 500.0, 400.0, 300.0);
    assert!(plan(NextDisplay, on_right, &ds, None, 0.0).is_none());
    let single = [main_display()];
    assert!(plan(NextDisplay, free_window(), &single, None, 0.0).is_none());
    assert!(plan(PrevDisplay, free_window(), &single, None, 0.0).is_none());
}

#[test]
fn straddling_window_moves_from_the_display_holding_its_centre() {
    let ds = three_displays();
    // Centre x = 1800: on MAIN, though it crosses onto RIGHT.
    let w = Rect::new(1400.0, 100.0, 800.0, 400.0);
    let p = plan(NextDisplay, w, &ds, None, 0.0).unwrap();
    assert_eq!(
        p.region.kind,
        RegionKind::DisplayMove {
            from: MAIN,
            to: RIGHT
        }
    );
    let p = plan(SnapLeft, w, &ds, None, 0.0).unwrap();
    assert_eq!(p.display, MAIN);
    assert_eq!(p.target_frame, Rect::new(0.0, 25.0, 960.0, 1055.0));
}

#[test]
fn vertically_stacked_displays_order_by_y_on_equal_x() {
    let below = Display {
        id: DisplayId(10),
        frame: Rect::new(0.0, 0.0, 1920.0, 1080.0),
        visible_frame: Rect::new(0.0, 0.0, 1920.0, 1080.0),
    };
    let above = Display {
        id: DisplayId(11),
        frame: Rect::new(0.0, -1080.0, 1920.0, 1080.0),
        visible_frame: Rect::new(0.0, -1080.0, 1920.0, 1080.0),
    };
    let ds = [below, above];
    let p = plan(PrevDisplay, free_window(), &ds, None, 0.0).unwrap();
    assert_eq!(p.display, above.id);
    assert_eq!(p.target_frame, Rect::new(200.0, -930.0, 800.0, 600.0));
    assert!(plan(NextDisplay, free_window(), &ds, None, 0.0).is_none());
}

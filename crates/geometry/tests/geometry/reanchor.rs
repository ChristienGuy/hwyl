use geometry::{Action, Display, Fraction, LastSnap, Plan, Rect, Side, SnapState, plan};

/// 1440 points wide.
fn small_display() -> Display {
    Display {
        frame: Rect::new(0.0, 0.0, 1440.0, 900.0),
        visible_frame: Rect::new(0.0, 25.0, 1440.0, 875.0),
    }
}

/// From a half on that side.
fn third(action: Action, side: Side) -> Plan {
    let window = Rect::new(0.0, 25.0, 720.0, 875.0);
    let last = LastSnap {
        frame: window,
        restore_frame: window,
        state: SnapState::Snapped {
            side,
            fraction: Fraction::Half,
        },
    };
    plan(action, window, &[small_display()], Some(&last), 0.0).expect("a snap always moves")
}

#[test]
fn matching_size_is_left_alone() {
    let plan = third(Action::SnapRight, Side::Right);
    assert_eq!(plan.target_frame, Rect::new(960.0, 25.0, 480.0, 875.0));
    assert_eq!(plan.reanchor(Rect::new(961.0, 25.0, 481.0, 875.0)), None);
}

#[test]
fn widened_right_snap_keeps_its_right_edge() {
    // An app with a 600pt minimum width.
    let plan = third(Action::SnapRight, Side::Right);
    assert_eq!(
        plan.reanchor(Rect::new(960.0, 25.0, 600.0, 875.0)),
        Some(Rect::new(840.0, 25.0, 600.0, 875.0))
    );
}

#[test]
fn widened_left_snap_keeps_its_left_edge() {
    let plan = third(Action::SnapLeft, Side::Left);
    assert_eq!(plan.reanchor(Rect::new(0.0, 25.0, 600.0, 875.0)), None);
    assert_eq!(
        plan.reanchor(Rect::new(5.0, 25.0, 600.0, 875.0)),
        Some(Rect::new(0.0, 25.0, 600.0, 875.0))
    );
}

#[test]
fn resized_centred_window_is_recentred() {
    let window = Rect::new(10.0, 40.0, 640.0, 500.0);
    let plan = plan(Action::Centre, window, &[small_display()], None, 0.0).unwrap();
    let (x, y) = plan.target_frame.centre();
    let anchored = plan
        .reanchor(Rect::new(400.0, 200.0, 800.0, 600.0))
        .unwrap();
    assert_eq!((anchored.w, anchored.h), (800.0, 600.0));
    assert!((anchored.centre().0 - x).abs() <= 1.0 && (anchored.centre().1 - y).abs() <= 1.0);
}

#[test]
fn a_clamped_window_still_counts_as_where_hwyl_put_it() {
    let clamped = Rect::new(840.0, 25.0, 600.0, 875.0);
    let last = third(Action::SnapRight, Side::Right)
        .remember(clamped)
        .unwrap();
    let next = plan(
        Action::SnapRight,
        clamped,
        &[small_display()],
        Some(&last),
        0.0,
    )
    .unwrap();
    assert_eq!(next.target_frame.w, 960.0);
}

#[test]
fn a_restored_window_stays_where_its_app_put_it_and_is_forgotten() {
    let snapped = third(Action::SnapRight, Side::Right);
    let last = snapped.remember(snapped.target_frame);
    let at = snapped.target_frame;
    let restored = plan(Action::Restore, at, &[small_display()], last.as_ref(), 0.0).unwrap();
    let resized = Rect::new(30.0, 40.0, 900.0, 875.0);
    assert_eq!(restored.reanchor(resized), None);
    assert_eq!(restored.remember(resized), None);
}

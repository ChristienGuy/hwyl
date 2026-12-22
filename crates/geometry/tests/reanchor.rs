use geometry::{Fraction, Rect, Side, SnapState, reanchor};

fn right_third() -> SnapState {
    SnapState::Snapped {
        side: Side::Right,
        fraction: Fraction::Third,
    }
}

#[test]
fn matching_size_is_left_alone() {
    let target = Rect::new(960.0, 25.0, 480.0, 875.0);
    let actual = Rect::new(961.0, 25.0, 481.0, 875.0);
    assert_eq!(reanchor(right_third(), target, actual), actual);
}

#[test]
fn widened_right_snap_keeps_its_right_edge() {
    // 1440pt display, app with a 600pt minimum width.
    let target = Rect::new(960.0, 25.0, 480.0, 875.0);
    let actual = Rect::new(960.0, 25.0, 600.0, 875.0);
    assert_eq!(
        reanchor(right_third(), target, actual),
        Rect::new(840.0, 25.0, 600.0, 875.0)
    );
}

#[test]
fn widened_left_snap_keeps_its_left_edge() {
    let state = SnapState::Snapped {
        side: Side::Left,
        fraction: Fraction::Third,
    };
    let target = Rect::new(0.0, 25.0, 480.0, 875.0);
    let actual = Rect::new(0.0, 25.0, 600.0, 875.0);
    assert_eq!(reanchor(state, target, actual), actual);
}

#[test]
fn resized_centred_window_is_recentred() {
    let target = Rect::new(400.0, 200.0, 640.0, 500.0);
    let actual = Rect::new(400.0, 200.0, 800.0, 600.0);
    assert_eq!(
        reanchor(SnapState::Centred, target, actual),
        Rect::new(320.0, 150.0, 800.0, 600.0)
    );
}

mod common;

use common::*;
use geometry::{Rect, display_for};

#[test]
fn picks_display_containing_window_centre() {
    let ds = three_displays();
    assert_eq!(display_for(free_window(), &ds).unwrap().id, MAIN);
    let on_left = Rect::new(-1000.0, -100.0, 400.0, 300.0);
    assert_eq!(display_for(on_left, &ds).unwrap().id, LEFT);
    let on_right = Rect::new(3000.0, 500.0, 400.0, 300.0);
    assert_eq!(display_for(on_right, &ds).unwrap().id, RIGHT);
}

#[test]
fn straddling_window_goes_where_its_centre_is() {
    let ds = three_displays();
    // x 1400..2200: centre x = 1800, on MAIN though it crosses onto RIGHT.
    let w = Rect::new(1400.0, 100.0, 800.0, 400.0);
    assert_eq!(display_for(w, &ds).unwrap().id, MAIN);
    // x 1700..2500: centre x = 2100, on RIGHT though it starts on MAIN.
    let w = Rect::new(1700.0, 100.0, 800.0, 400.0);
    assert_eq!(display_for(w, &ds).unwrap().id, RIGHT);
}

#[test]
fn centre_in_a_gap_falls_back_to_largest_overlap() {
    // LEFT ends at y = 700, so below LEFT and left of MAIN there's no display.
    let ds = three_displays();
    // Centre (-100, 1000) is on no display; only MAIN overlaps (200x180).
    let w = Rect::new(-400.0, 900.0, 600.0, 200.0);
    assert_eq!(display_for(w, &ds).unwrap().id, MAIN);
    // Centre (-50, 750) is on no display. Overlap LEFT 300x100 < MAIN 200x300.
    let w = Rect::new(-300.0, 600.0, 500.0, 300.0);
    assert_eq!(display_for(w, &ds).unwrap().id, MAIN);
    // Centre (-450, 750) is on no display. Overlap LEFT 900x100, MAIN none.
    let w = Rect::new(-900.0, 600.0, 900.0, 300.0);
    assert_eq!(display_for(w, &ds).unwrap().id, LEFT);
}

#[test]
fn fully_offscreen_window_falls_back_to_first_display() {
    let ds = three_displays();
    let w = Rect::new(-9000.0, -9000.0, 100.0, 100.0);
    assert_eq!(display_for(w, &ds).unwrap().id, MAIN);
}

#[test]
fn no_displays_means_none() {
    assert!(display_for(free_window(), &[]).is_none());
}

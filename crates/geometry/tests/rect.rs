use geometry::Rect;

#[test]
fn edges_and_centre() {
    let r = Rect::new(-100.0, 20.0, 300.0, 50.0);
    assert_eq!(r.right(), 200.0);
    assert_eq!(r.bottom(), 70.0);
    assert_eq!(r.centre(), (50.0, 45.0));
}

#[test]
fn contains_point_is_half_open() {
    let r = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert!(r.contains_point(0.0, 0.0));
    assert!(r.contains_point(99.9, 99.9));
    assert!(!r.contains_point(100.0, 50.0));
    assert!(!r.contains_point(50.0, 100.0));
    assert!(!r.contains_point(-0.1, 50.0));
}

#[test]
fn overlap_area() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert_eq!(a.overlap_area(&Rect::new(50.0, 50.0, 100.0, 100.0)), 2500.0);
    assert_eq!(a.overlap_area(&Rect::new(100.0, 0.0, 100.0, 100.0)), 0.0);
    assert_eq!(a.overlap_area(&Rect::new(-500.0, -500.0, 10.0, 10.0)), 0.0);
}

#[test]
fn approx_eq_allows_small_per_edge_drift() {
    let a = Rect::new(0.0, 25.0, 960.0, 1055.0);
    assert!(a.approx_eq(&a, 2.0));
    assert!(a.approx_eq(&Rect::new(1.0, 24.0, 958.0, 1057.0), 2.0));
    // Right edge drifts by 3 even though x only drifts by 1.
    assert!(!a.approx_eq(&Rect::new(1.0, 25.0, 962.0, 1055.0), 2.0));
    assert!(!a.approx_eq(&Rect::new(10.0, 25.0, 960.0, 1055.0), 2.0));
}

#[test]
fn inset_shrinks_every_edge() {
    let r = Rect::new(10.0, 10.0, 100.0, 50.0).inset(5.0);
    assert_eq!(r, Rect::new(15.0, 15.0, 90.0, 40.0));
}

#[test]
fn from_edges_rounds_edges_not_sizes() {
    // Edges 0.4 → 0 and 100.6 → 101: width is 101, not round(100.2) = 100.
    let r = Rect::from_edges_rounded(0.4, 0.4, 100.6, 50.6);
    assert_eq!(r, Rect::new(0.0, 0.0, 101.0, 51.0));
    // Negative coordinates round the same way (half up).
    let r = Rect::from_edges_rounded(-10.5, -0.5, 9.5, 0.5);
    assert_eq!(r, Rect::new(-10.0, 0.0, 20.0, 1.0));
}

#[test]
fn normalised_within_frame() {
    let frame = Rect::new(-1000.0, 0.0, 1000.0, 500.0);
    let r = Rect::new(-500.0, 0.0, 500.0, 250.0).normalised_in(&frame);
    assert_eq!(r, Rect::new(0.5, 0.0, 0.5, 0.5));
}

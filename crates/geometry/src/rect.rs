/// An axis-aligned rectangle in AX points (top-left origin, y grows down).
///
/// `x`/`y` is the top-left corner; `w`/`h` are non-negative sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

impl Rect {
    /// Builds a rect from its top-left corner and size.
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// Builds a rect from its four edges, rounding each edge (half up) to a
    /// whole point. Rounding edges rather than sizes keeps adjacent rects that
    /// share an edge seamless.
    pub fn from_edges_rounded(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        let (l, t, r, b) = (
            round_half_up(left),
            round_half_up(top),
            round_half_up(right),
            round_half_up(bottom),
        );
        Self::new(l, t, r - l, b - t)
    }

    /// Right edge (`x + w`).
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    /// Bottom edge (`y + h`).
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// Centre point `(x, y)`.
    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Whether the point lies inside, half-open: left/top edges included,
    /// right/bottom excluded, so a point on a shared display edge belongs to
    /// exactly one display.
    pub fn contains_point(&self, px: f64, py: f64) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// Area of the intersection with `other` (0 when they don't overlap).
    pub fn overlap_area(&self, other: &Rect) -> f64 {
        let w = self.right().min(other.right()) - self.x.max(other.x);
        let h = self.bottom().min(other.bottom()) - self.y.max(other.y);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }

    /// Whether every edge (left, top, right, bottom) is within `tolerance`
    /// points of the matching edge of `other`.
    pub fn approx_eq(&self, other: &Rect, tolerance: f64) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.right() - other.right()).abs() <= tolerance
            && (self.bottom() - other.bottom()).abs() <= tolerance
    }

    /// The rect shrunk by `d` on every side.
    pub fn inset(&self, d: f64) -> Rect {
        Rect::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }

    /// This rect expressed in `frame`'s unit space: `(0, 0)` is `frame`'s
    /// top-left and `(1, 1)` its bottom-right.
    pub fn normalised_in(&self, frame: &Rect) -> Rect {
        Rect::new(
            (self.x - frame.x) / frame.w,
            (self.y - frame.y) / frame.h,
            self.w / frame.w,
            self.h / frame.h,
        )
    }
}

fn round_half_up(v: f64) -> f64 {
    (v + 0.5).floor()
}

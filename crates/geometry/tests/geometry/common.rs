use geometry::{Action, Display, LastSnap, Plan, Rect, display_for, plan};

/// 1920x1080, 25pt menu bar, no Dock.
pub fn main_display() -> Display {
    Display {
        frame: Rect::new(0.0, 0.0, 1920.0, 1080.0),
        visible_frame: Rect::new(0.0, 25.0, 1920.0, 1055.0),
    }
}

/// Left of and above main (negative origin), no menu bar.
pub fn left_display() -> Display {
    Display {
        frame: Rect::new(-1440.0, -200.0, 1440.0, 900.0),
        visible_frame: Rect::new(-1440.0, -200.0, 1440.0, 900.0),
    }
}

/// Larger, right of main, 25pt menu bar.
pub fn right_display() -> Display {
    Display {
        frame: Rect::new(1920.0, 0.0, 2560.0, 1440.0),
        visible_frame: Rect::new(1920.0, 25.0, 2560.0, 1415.0),
    }
}

/// Deliberately out of left→right order.
pub fn three_displays() -> Vec<Display> {
    vec![main_display(), right_display(), left_display()]
}

/// A free-floating window on the main display.
pub fn free_window() -> Rect {
    Rect::new(200.0, 150.0, 800.0, 600.0)
}

/// Runs a sequence of actions, feeding each plan's frame and memory into the
/// next call as the app would. Panics if any step is a no-op.
pub fn run(actions: &[Action], start: Rect, displays: &[Display], gap: f64) -> Vec<Plan> {
    let mut frame = start;
    let mut last: Option<LastSnap> = None;
    let mut plans = Vec::new();
    for &action in actions {
        let p = plan(action, frame, displays, last.as_ref(), gap)
            .unwrap_or_else(|| panic!("{action:?} was a no-op"));
        frame = p.target_frame;
        last = p.next_last();
        plans.push(p);
    }
    plans
}

pub fn frames(plans: &[Plan]) -> Vec<Rect> {
    plans.iter().map(|p| p.target_frame).collect()
}

/// The display `plan` puts the window on, of [`three_displays`].
pub fn display_of(plan: &Plan) -> Display {
    *display_for(plan.target_frame, &three_displays()).expect("three to choose from")
}

/// What to remember when the window goes where it was told.
pub trait NextLast {
    fn next_last(&self) -> Option<LastSnap>;
}

impl NextLast for Plan {
    fn next_last(&self) -> Option<LastSnap> {
        self.remember(self.target_frame)
    }
}

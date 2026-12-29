//! Which snaps have been seen, and so which key to ask for next.

use std::collections::HashSet;

use geometry::{Fraction, Side, SnapState};

/// How to ask for the next key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The first: "Hold Caps Lock, press ←".
    Hold,
    /// The one just pressed: "Press ← again".
    Again,
    /// The other: "Now press →".
    Now,
}

#[derive(Debug, Clone, Default)]
pub struct Progress {
    seen: HashSet<(Side, Fraction)>,
    /// Where the window is, if snapped.
    place: Option<(Side, Fraction)>,
}

impl Progress {
    /// The window went here. `None`: back where it was.
    pub fn moved(&mut self, state: Option<SnapState>) {
        self.place = match state {
            Some(SnapState::Snapped { side, fraction }) => Some((side, fraction)),
            _ => None,
        };
        self.seen.extend(self.place);
    }

    pub fn place(&self) -> Option<(Side, Fraction)> {
        self.place
    }

    pub fn started(&self) -> bool {
        !self.seen.is_empty()
    }

    fn is_done(&self, side: Side) -> bool {
        let mut sizes = Fraction::ALL.into_iter();
        sizes.all(|size| self.seen.contains(&(side, size)))
    }

    /// The side to ask for, of those that have a key. `None` once every size
    /// has been seen on each. Stays on one side until it is done, and then
    /// goes to the other.
    pub fn next(&self, bound: impl Fn(Side) -> bool) -> Option<(Side, Ask)> {
        let here = self.place.map(|(side, _)| side);
        let side = here
            .into_iter()
            .chain([Side::Left, Side::Right])
            .find(|&side| bound(side) && !self.is_done(side))?;
        let ask = if !self.started() {
            Ask::Hold
        } else if here == Some(side) {
            Ask::Again
        } else {
            Ask::Now
        };
        Some((side, ask))
    }
}

#[cfg(test)]
mod tests {
    use Fraction::{Half, Third, TwoThirds};
    use Side::{Left, Right};

    use super::*;

    fn snap(progress: &mut Progress, side: Side, fraction: Fraction) {
        progress.moved(Some(SnapState::Snapped { side, fraction }));
    }

    #[test]
    fn three_presses_on_each_side() {
        let mut progress = Progress::default();
        let mut asked = Vec::new();
        for (side, size) in [
            (Left, Half),
            (Left, Third),
            (Left, TwoThirds),
            (Right, Half),
            (Right, Third),
            (Right, TwoThirds),
        ] {
            asked.push(progress.next(|_| true).unwrap());
            snap(&mut progress, side, size);
        }
        assert_eq!(
            asked,
            [
                (Left, Ask::Hold),
                (Left, Ask::Again),
                (Left, Ask::Again),
                (Right, Ask::Now),
                (Right, Ask::Again),
                (Right, Ask::Again),
            ]
        );
        assert_eq!(progress.next(|_| true), None);
        // And stays done, wherever it goes.
        progress.moved(None);
        assert_eq!(progress.next(|_| true), None);
    }

    #[test]
    fn it_follows_whoever_does_something_else() {
        let mut progress = Progress::default();
        // The other key first.
        snap(&mut progress, Right, Half);
        assert_eq!(progress.next(|_| true), Some((Right, Ask::Again)));
        // Then back and forth.
        snap(&mut progress, Left, Half);
        assert_eq!(progress.next(|_| true), Some((Left, Ask::Again)));
        // Maximised, or put back.
        progress.moved(Some(SnapState::Maximised));
        assert_eq!(progress.place(), None);
        assert_eq!(progress.next(|_| true), Some((Left, Ask::Now)));
        for size in [Half, Third, TwoThirds] {
            snap(&mut progress, Right, size);
        }
        // Left's half has been seen: it takes the other two.
        for size in [Third, TwoThirds] {
            assert_eq!(progress.next(|_| true).unwrap().0, Left);
            snap(&mut progress, Left, size);
        }
        assert_eq!(progress.next(|_| true), None);
    }

    #[test]
    fn a_side_with_no_key_is_left_out() {
        let mut progress = Progress::default();
        let right = |side| side == Right;
        assert_eq!(progress.next(right), Some((Right, Ask::Hold)));
        for size in [Half, Third, TwoThirds] {
            snap(&mut progress, Right, size);
        }
        assert_eq!(progress.next(right), None);
        assert_eq!(Progress::default().next(|_| false), None);
    }
}

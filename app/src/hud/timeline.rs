//! HUD opacity over time: fade in, hold, fade out. Pure, so it is unit-tested.

use std::time::Duration;

/// Full fade-in, from invisible.
pub const FADE_IN: Duration = Duration::from_millis(120);
/// Time at full opacity.
pub const HOLD: Duration = Duration::from_millis(700);
/// Fade-out to invisible.
pub const FADE_OUT: Duration = Duration::from_millis(200);

/// One show of the HUD, starting at opacity `from`. A new event while the HUD
/// is still visible starts a new timeline from the current opacity, so it
/// tops up to 1 instead of fading in from zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    from: f32,
}

impl Timeline {
    pub fn new(from: f32) -> Self {
        Self {
            from: from.clamp(0., 1.),
        }
    }

    /// Fade-in time, scaled by how far there is left to go.
    fn fade_in(&self) -> Duration {
        FADE_IN.mul_f32(1. - self.from)
    }

    /// When the timeline reaches opacity 0 and the panel can be hidden.
    pub fn total(&self) -> Duration {
        self.fade_in() + HOLD + FADE_OUT
    }

    /// Opacity `elapsed` after the start; `None` once it has faded out.
    pub fn opacity(&self, elapsed: Duration) -> Option<f32> {
        let fade_in = self.fade_in();
        if elapsed < fade_in {
            let t = elapsed.as_secs_f32() / fade_in.as_secs_f32();
            return Some(self.from + (1. - self.from) * ease_out(t));
        }
        let elapsed = elapsed - fade_in;
        if elapsed < HOLD {
            return Some(1.);
        }
        let elapsed = elapsed - HOLD;
        if elapsed < FADE_OUT {
            let t = elapsed.as_secs_f32() / FADE_OUT.as_secs_f32();
            return Some(1. - ease_in(t));
        }
        None
    }
}

/// Fast start, gentle landing (cubic).
fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// Gentle start, fast finish (quadratic): the HUD lingers, then gets out of the way.
fn ease_in(t: f32) -> f32 {
    t * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn from_zero_fades_in_holds_and_fades_out() {
        let t = Timeline::new(0.);
        assert_eq!(t.opacity(ms(0)), Some(0.));
        let mid = t.opacity(ms(60)).unwrap();
        assert!(
            mid > 0.5 && mid < 1.,
            "ease-out passes halfway early: {mid}"
        );
        assert_eq!(t.opacity(ms(120)), Some(1.));
        assert_eq!(t.opacity(ms(819)), Some(1.));
        let out = t.opacity(ms(920)).unwrap();
        assert!(out > 0. && out < 1.);
        assert_eq!(t.opacity(ms(1020)), None);
        assert_eq!(t.total(), ms(1020));
    }

    #[test]
    fn already_visible_skips_fade_in() {
        let t = Timeline::new(1.);
        assert_eq!(t.opacity(ms(0)), Some(1.));
        assert_eq!(t.total(), ms(900));
    }

    #[test]
    fn mid_fade_tops_up_from_current_opacity() {
        let t = Timeline::new(0.5);
        assert_eq!(t.opacity(ms(0)), Some(0.5));
        assert_eq!(t.total(), ms(960));
        assert_eq!(t.opacity(ms(60)), Some(1.));
    }

    #[test]
    fn never_leaves_unit_range() {
        for from in [0., 0.3, 1.] {
            let t = Timeline::new(from);
            for i in 0..1100 {
                if let Some(o) = t.opacity(ms(i)) {
                    assert!((0. ..=1.).contains(&o), "{from} @ {i}ms: {o}");
                }
            }
        }
    }
}

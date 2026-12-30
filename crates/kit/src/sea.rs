//! The onboarding window's water: three bands, a paper boat, and room for one
//! large thing afloat.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui_kit::{
    App, Bounds, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, SpringConfig, SpringState,
    StatefulInteractiveElement as _, Styled as _, TextAlign, TextRun, Window, canvas, div, font,
    linear_color_stop, linear_gradient, point, px,
};

use crate::{ActiveTheme as _, Theme, theme::Sunset};

#[cfg(feature = "stories")]
pub(crate) mod stories;

/// One wave, drawn across the whole width.
struct Band {
    /// Under the water's level.
    down: f32,
    /// From the level to a crest, and from one crest to the next.
    height: f32,
    length: f32,
    /// Where in the wave the left edge is, so that no two bands line up.
    phase: f32,
}

/// Back to front, in a box [`CALM`] tall.
const BANDS: [Band; 3] = [
    Band {
        down: 0.,
        height: 8.,
        length: 380.,
        phase: 0.,
    },
    Band {
        down: 14.,
        height: 7.,
        length: 320.,
        phase: 0.9,
    },
    Band {
        down: 52.,
        height: 5.5,
        length: 420.,
        phase: 2.6,
    },
];
/// The band that things float in: in front of the first, behind the others.
const FLOATS_IN: usize = 1;
/// Between the points a band is drawn through.
const STEP: f32 = 8.;

/// The box the waves and the boat are drawn for. In a taller one they grow, up
/// to [`SWELL`] times.
const CALM: f32 = 520.;
const SWELL: f32 = 2.2;

/// The boat as drawn for the menu bar and the app icon.
const BOAT: (f32, f32) = (40., 34.);
const BOAT_SCALE: f32 = 1.2;
/// How far its keel is under the water, and how far back it leans.
const BOAT_DRAUGHT: f32 = 3.;
const BOAT_LEAN: f32 = -3.;
/// Sail, then hull, each whole and then its shaded half over it, so that no gap
/// shows between the two. In [`Sunset::boat`]'s order.
const BOAT_SHAPES: [&[(f32, f32)]; 4] = [
    &[(20., 0.), (31., 20.), (9., 20.)],
    &[(20., 0.), (31., 20.), (20., 20.)],
    &[
        (0., 14.),
        (10., 18.5),
        (30., 18.5),
        (40., 14.),
        (30.5, 34.),
        (9.5, 34.),
    ],
    &[
        (40., 14.),
        (30., 18.5),
        (20., 18.5),
        (20., 34.),
        (30.5, 34.),
    ],
];

/// Where the floating text's middle is, across the box, and how far its foot
/// sinks for each point of its size.
const TEXT_AT: f32 = 0.36;
const TEXT_DRAUGHT: f32 = 0.015;

/// Under the box's floor, where nothing is left to see of boat or wave.
const DRAINED: f32 = -150.;

/// The water finds its level with one good bob, the boat glides, and the tilt
/// takes a few swings to settle.
const LEVEL: SpringConfig = spring(9., 0.5);
const BOAT_GLIDE: SpringConfig = spring(6.1, 1.);
const TILT: SpringConfig = spring(8., 0.26);
/// The tilt's speed for each point the box moves at once, and at most.
const SLOSH: f32 = 1.8;
const SLOSH_MAX: f32 = 560.;
/// In a drag, the boat's and the tilt's speed for each point the window moves.
const TRAIL: f32 = 4.5;
const DRAG_SLOSH: f32 = 2.3;
/// macOS tells of a dragged window's moves some nine times a second. Each is
/// spread over about this many seconds, or it would be felt as a kick.
const SPREAD: f32 = 0.12;
/// Where a drag stops pushing them further, and the fastest it makes them. The
/// boat stops at the window's edge too.
const TRAIL_LIMIT: (f32, f32) = (120., 1000.);
const TILT_LIMIT: (f32, f32) = (65., 600.);
/// The last of a drag may be drawn just after the mouse button comes up.
const LET_GO: Duration = Duration::from_millis(100);

/// By how fast it swings, in radians a second, and how soon that dies down: at
/// 1 it doesn't swing at all.
const fn spring(speed: f32, damping: f32) -> SpringConfig {
    SpringConfig::new(speed * speed, 2. * damping * speed, 1.)
}

/// Water that fills its box up to a depth, with the paper boat on it. It
/// belongs to the window: when that jumps to another place or size, the water
/// and the boat catch up. When it is [`carried`](Sea::carried), they trail
/// a little.
///
/// `Sea::new("sea").depth(px(130.)).boat(0.5)`
#[derive(IntoElement)]
pub struct Sea {
    id: ElementId,
    depth: Pixels,
    boat: f32,
    floating: Option<(SharedString, Pixels)>,
    draining: bool,
    carried: bool,
}

impl Sea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            depth: px(130.),
            boat: 0.5,
            floating: None,
            draining: false,
            carried: false,
        }
    }

    /// From the floor of the box to the water's level.
    pub fn depth(mut self, depth: Pixels) -> Self {
        self.depth = depth;
        self
    }

    /// Where the boat is, from 0 at the left edge to 1 at the right.
    pub fn boat(mut self, across: f32) -> Self {
        self.boat = across;
        self
    }

    /// Large gold text standing in the water, left of the middle. About three
    /// quarters of `size` shows over the level: keep that clear.
    pub fn floating(mut self, text: impl Into<SharedString>, size: Pixels) -> Self {
        self.floating = Some((text.into(), size));
        self
    }

    /// The water runs out, and the boat goes with it, over `motion.drain`.
    /// Then nothing is left to draw.
    pub fn draining(mut self, draining: bool) -> Self {
        self.draining = draining;
        self
    }

    /// Someone is dragging the window: it moves a little every frame. The
    /// water sloshes, and the boat trails softly instead of being left behind.
    pub fn carried(mut self, carried: bool) -> Self {
        self.carried = carried;
        self
    }
}

/// Where the box is on the screen, and what should be in it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Goal {
    /// Its left edge, on the screen.
    left: f32,
    width: f32,
    level: f32,
    /// From the box's left edge.
    boat: f32,
    /// See [`Sea::carried`].
    carried: bool,
}

/// The water as it moves.
struct Water {
    goal: Goal,
    level: SpringState,
    boat: SpringState,
    /// How much higher it is at the right edge than in the middle.
    tilt: SpringState,
    /// When it was last worked out.
    at: Instant,
    /// The level it drains from, and since when.
    draining: Option<(f32, Instant)>,
    /// When it was last carried.
    carried: Option<Instant>,
    /// How far it was dragged that boat and tilt haven't felt yet.
    pull: f32,
}

fn at_rest(position: f32) -> SpringState {
    SpringState {
        position,
        velocity: 0.,
    }
}

/// Speeds it up `by` so much, less the further it already is from `rest` that
/// way: `limit` is how far, and how fast it may go.
fn push(spring: &mut SpringState, rest: f32, by: f32, limit: (f32, f32)) {
    if by == 0. {
        return;
    }
    let (far, fast) = limit;
    let way = by.signum();
    let out = (spring.position - rest) * way;
    let room = 1. - (out / far).clamp(0., 1.).powi(2);
    let speed = spring.velocity * way + by.abs() * room;
    spring.velocity = speed.min(fast * room) * way;
}

/// How `motion.drain` goes: slow at both ends.
pub(crate) fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 {
        4. * t.powi(3)
    } else {
        1. - (2. - 2. * t).powi(3) / 2.
    }
}

impl Water {
    /// Settled, as it first shows.
    fn new(goal: Goal, now: Instant) -> Self {
        Self {
            goal,
            level: at_rest(goal.level),
            boat: at_rest(goal.boat),
            tilt: at_rest(0.),
            at: now,
            draining: None,
            carried: goal.carried.then_some(now),
            pull: 0.,
        }
    }

    /// Brings it up to `now`. `drain`: how long running out takes, while it
    /// does. Whether there is more to come.
    fn follow(&mut self, goal: Goal, drain: Option<f32>, still: bool, now: Instant) -> bool {
        let time = now.saturating_duration_since(self.at).as_secs_f32();
        self.at = now;
        // The time gone by was spent on the way to the goal before.
        let before = std::mem::replace(&mut self.goal, goal);
        self.level = LEVEL.step(self.level, before.level, time);
        self.boat = BOAT_GLIDE.step(self.boat, before.boat, time);
        self.tilt = TILT.step(self.tilt, 0., time);

        if goal.carried {
            self.carried = Some(now);
        }
        let carried = self
            .carried
            .is_some_and(|at| now.saturating_duration_since(at) < LET_GO);
        self.feel_pull(time);
        let moved = (goal.left + goal.width / 2.) - (before.left + before.width / 2.);
        if carried {
            self.pull += moved;
        } else if before != goal {
            self.pull = 0.;
            // The boat keeps its place on the screen, and the water piles up behind.
            self.boat.position += before.left - goal.left;
            self.tilt.velocity -= (moved * SLOSH).clamp(-SLOSH_MAX, SLOSH_MAX);
        }
        // One left outside comes in from just past the edge.
        self.boat.position = self.boat.position.clamp(-BOAT.0, goal.width + BOAT.0);

        if still {
            *self = Self::new(goal, now);
            if drain.is_some() {
                self.level = at_rest(DRAINED);
            }
            return false;
        }
        match drain {
            Some(seconds) => {
                let (from, since) = *self.draining.get_or_insert((self.level.position, now));
                let gone = now.saturating_duration_since(since).as_secs_f32() / seconds;
                let gone = gone.min(1.);
                self.level = at_rest(from + (DRAINED - from) * ease_in_out(gone));
                gone < 1.
            }
            None => {
                self.draining = None;
                let settled = self.pull == 0.
                    && LEVEL.is_settled(self.level, goal.level, 0.2)
                    && BOAT_GLIDE.is_settled(self.boat, goal.boat, 0.2)
                    && TILT.is_settled(self.tilt, 0., 0.2);
                if settled {
                    *self = Self {
                        carried: self.carried,
                        ..Self::new(goal, now)
                    };
                }
                !settled
            }
        }
    }

    /// The next `time` seconds' share of a drag: a push each to the boat and
    /// the tilt, never a new place, so neither jumps.
    fn feel_pull(&mut self, time: f32) {
        let mut part = self.pull * (1. - (-time / SPREAD).exp());
        if self.pull.abs() < 0.5 {
            part = self.pull;
        }
        self.pull -= part;
        let edge = if part > 0. {
            self.goal.boat
        } else {
            self.goal.width - self.goal.boat
        };
        let (far, fast) = TRAIL_LIMIT;
        let far = far.min(edge - BOAT.0 * BOAT_SCALE / 2.).max(1.);
        push(&mut self.boat, self.goal.boat, -part * TRAIL, (far, fast));
        push(&mut self.tilt, 0., -part * DRAG_SLOSH, TILT_LIMIT);
    }

    /// As it is now, to draw in a box this tall.
    fn surface(&self, height: f32) -> Surface {
        Surface {
            width: self.goal.width,
            height,
            level: self.level.position,
            tilt: self.tilt.position,
            boat: self.boat.position,
            swell: (height / CALM).clamp(1., SWELL),
        }
    }
}

/// One frame of it, from the box's top left corner.
#[derive(Clone, Copy)]
struct Surface {
    width: f32,
    height: f32,
    level: f32,
    tilt: f32,
    boat: f32,
    swell: f32,
}

impl Surface {
    /// How far down the band's edge is at `x`.
    fn y(&self, band: usize, x: f32) -> f32 {
        let Band {
            down,
            height,
            length,
            phase,
        } = BANDS[band];
        let wave = (x / (length * self.swell) * TAU + phase).sin();
        let half = self.width / 2.;
        // The bands in front tilt less, so they part as it sloshes.
        let tilt = self.tilt * (x - half) / half * (1. - band as f32 * 0.22);
        self.height - self.level + (down + height * wave) * self.swell - tilt
    }

    fn paint_band(&self, band: usize, origin: Point<Pixels>, sunset: &Sunset, window: &mut Window) {
        let floor = self.height;
        let mut path = PathBuilder::fill();
        path.move_to(origin + point(px(0.), px(floor)));
        let steps = (self.width / STEP).ceil() as usize;
        for step in 0..=steps {
            let x = (step as f32 * STEP).min(self.width);
            path.line_to(origin + point(px(x), px(self.y(band, x).min(floor))));
        }
        path.line_to(origin + point(px(self.width), px(floor)));
        path.close();
        let [from, to] = sunset.water[band];
        if let Ok(path) = path.build() {
            let across =
                linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.));
            window.paint_path(path, across);
        }
    }

    fn paint_boat(&self, origin: Point<Pixels>, sunset: &Sunset, window: &mut Window) {
        let x = self.boat;
        let rise = self.y(FLOATS_IN, x + 10.) - self.y(FLOATS_IN, x - 10.);
        let lean = rise.atan2(20.).to_degrees() + BOAT_LEAN;
        let keel = self.y(FLOATS_IN, x) + BOAT_DRAUGHT * self.swell;
        for (shape, color) in BOAT_SHAPES.iter().zip(sunset.boat) {
            let points: Vec<_> = shape.iter().map(|&(x, y)| point(px(x), px(y))).collect();
            let mut path = PathBuilder::fill();
            path.add_polygon(&points, true);
            // By the middle of its keel.
            path.translate(point(px(-BOAT.0 / 2.), px(-BOAT.1)));
            path.scale(BOAT_SCALE * self.swell);
            path.rotate(lean);
            path.translate(origin + point(px(x), px(keel)));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }

    fn paint_text(
        &self,
        (text, size): (SharedString, Pixels),
        origin: Point<Pixels>,
        t: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let run = TextRun {
            len: text.len(),
            font: gpui_kit::Font {
                weight: FontWeight::SEMIBOLD,
                ..font(t.fonts.ui.clone())
            },
            color: t.colors.gold,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text, size, &[run], None);
        let x = self.width * TEXT_AT;
        let foot = px(self.y(FLOATS_IN, x)) + size * TEXT_DRAUGHT;
        let at = origin + point(px(x) - line.width / 2., foot - line.ascent);
        let tall = line.ascent + line.descent;
        if let Err(err) = line.paint(at, tall, TextAlign::Left, None, window, cx) {
            log::warn!("couldn't draw what floats: {err}");
        }
    }
}

impl RenderOnce for Sea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let water = window.use_keyed_state((self.id.clone(), "water"), cx, |_, _| None::<Water>);
        let t = cx.theme().clone();
        let drain = self.draining.then_some(t.motion.drain.as_secs_f32());
        let (depth, across, carried) = (f32::from(self.depth), self.boat, self.carried);
        let floating = self.floating.clone();
        let sea = canvas(
            move |bounds: Bounds<Pixels>, window, cx| {
                let now = cx.background_executor().now();
                let still = cx.reduce_motion();
                let width = f32::from(bounds.size.width);
                let goal = Goal {
                    left: (window.bounds().origin.x + bounds.origin.x).into(),
                    width,
                    level: depth,
                    boat: width * across,
                    carried,
                };
                let (surface, moving) = water.update(cx, |water, _| {
                    let water = water.get_or_insert_with(|| Water::new(goal, now));
                    let moving = water.follow(goal, drain, still, now);
                    (water.surface(bounds.size.height.into()), moving)
                });
                if moving {
                    window.request_animation_frame();
                }
                surface
            },
            move |bounds, surface, window, cx| {
                if surface.level <= DRAINED {
                    return;
                }
                let origin = bounds.origin;
                surface.paint_band(0, origin, &t.sunset, window);
                if let Some(floating) = floating {
                    surface.paint_text(floating, origin, &t, window, cx);
                }
                surface.paint_boat(origin, &t.sunset, window);
                surface.paint_band(1, origin, &t.sunset, window);
                surface.paint_band(2, origin, &t.sunset, window);
            },
        )
        .size_full();
        let sea = div().size_full().overflow_hidden().child(sea);
        match self.floating {
            // Decoration, but for the text, which macOS reads as a label's value.
            Some((text, _)) => sea
                .id(self.id)
                .role(Role::Label)
                .aria_value(text)
                .into_any_element(),
            None => sea.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// ½ of a 1440pt screen, on the left.
    const HALF: Goal = Goal {
        left: 0.,
        width: 720.,
        level: 260.,
        boat: 570.,
        carried: false,
    };
    /// Then a third.
    const THIRD: Goal = Goal {
        left: 0.,
        width: 480.,
        level: 390.,
        boat: 380.,
        carried: false,
    };
    const FRAME: Duration = Duration::from_millis(16);

    /// Follows `goal` until it settles: how long that took, and each level.
    fn settle(water: &mut Water, goal: Goal, from: Instant) -> (Duration, Vec<f32>) {
        let mut levels = Vec::new();
        for frame in 0..1000 {
            let time = FRAME * frame;
            let moving = water.follow(goal, None, false, from + time);
            levels.push(water.level.position);
            if !moving {
                return (time, levels);
            }
        }
        panic!("never settles: {levels:?}");
    }

    #[test]
    fn it_is_still_until_something_changes() {
        let now = Instant::now();
        let mut water = Water::new(HALF, now);
        assert!(!water.follow(HALF, None, false, now + Duration::from_secs(9)));
        assert_eq!(water.level.position, HALF.level);
    }

    #[test]
    fn a_narrower_window_makes_it_rise_past_its_level_and_settle() {
        // A while after the last frame, which mustn't count.
        let now = Instant::now() + Duration::from_secs(60);
        let mut water = Water::new(HALF, Instant::now());
        let (took, levels) = settle(&mut water, THIRD, now);
        assert_eq!(levels[0], HALF.level, "no jump");
        assert!(levels[1] > HALF.level);
        assert!(levels.iter().any(|&level| level > THIRD.level + 5.));
        assert_eq!(water.level.position, THIRD.level);
        assert_eq!(water.boat.position, THIRD.boat);
        assert!(took < Duration::from_secs(4), "{took:?}");
    }

    #[test]
    fn the_boat_stays_where_it_was_on_the_screen() {
        let now = Instant::now();
        let mut water = Water::new(HALF, now);
        // To the right half.
        let right = Goal { left: 720., ..HALF };
        water.follow(right, None, false, now);
        // Left behind, so just outside.
        assert_eq!(water.boat.position, -BOAT.0);
        let nudged = Goal { left: 100., ..HALF };
        let mut water = Water::new(HALF, now);
        water.follow(nudged, None, false, now);
        assert_eq!(water.boat.position, HALF.boat - 100.);
        // And the water piles up on the side it came from.
        water.follow(nudged, None, false, now + FRAME);
        assert!(water.tilt.position < 0.);
        settle(&mut water, nudged, now + FRAME);
        assert_eq!(water.boat.position, HALF.boat);
    }

    /// Dragged at this many points a second for a second, then let go. Drawn
    /// every `frame`, but the window's move only told every `told` of them.
    /// How far the boat and the tilt go, and the boat's longest step.
    fn drag(speed: f32, frame: Duration, told: usize) -> (f32, f32, f32) {
        let mut now = Instant::now();
        let mut water = Water::new(HALF, now);
        let step = speed * frame.as_secs_f32() * told as f32;
        let frames = (1. / frame.as_secs_f32()) as usize;
        let further = |far: f32, new: f32| if new.abs() > far.abs() { new } else { far };
        let (mut left, mut boat, mut tilt, mut longest) = (0., 0., 0., 0_f32);
        for n in 1..=frames * 6 {
            now += frame;
            if n <= frames && n % told == 0 {
                left += step;
            }
            let goal = Goal {
                left,
                carried: n <= frames,
                ..HALF
            };
            let before = water.boat.position;
            water.follow(goal, None, false, now);
            longest = longest.max((water.boat.position - before).abs());
            boat = further(boat, water.boat.position - HALF.boat);
            tilt = further(tilt, water.tilt.position);
        }
        assert_eq!((water.boat.position, water.tilt.position), (HALF.boat, 0.));
        (boat, tilt, longest)
    }

    #[test]
    fn a_drag_sloshes_and_the_boat_trails_however_macos_tells_of_it() {
        for frame in [FRAME, FRAME / 2] {
            for told in [1, 2, 6, 12] {
                for speed in [300., -1200., 9000.] {
                    let (boat, tilt, longest) = drag(speed, frame, told);
                    let case = format!("{speed}, {frame:?} by {told}: {boat} {tilt} {longest}");
                    let least = if speed == 300. { 10. } else { 30. };
                    // To the side it came from, within reason.
                    assert!(boat * speed < 0. && tilt * speed < 0., "{case}");
                    assert!(boat.abs() > least && boat.abs() < 125., "{case}");
                    assert!(tilt.abs() > least && tilt.abs() < 75., "{case}");
                    assert!(longest < 20., "{case}");
                }
            }
        }
    }

    /// Near the left edge, as beside the permissions.
    #[test]
    fn a_drag_leaves_the_boat_in_the_window() {
        let start = Instant::now();
        let mut goal = Goal {
            boat: 87.,
            width: 580.,
            carried: true,
            ..HALF
        };
        let mut water = Water::new(goal, start);
        for n in 1..=120 {
            if n % 6 == 0 {
                goal.left += 400.;
            }
            water.follow(goal, None, false, start + FRAME * n);
            assert!(water.boat.position > 15., "{}", water.boat.position);
        }
    }

    #[test]
    fn a_jump_after_a_drag_leaves_the_boat_behind_again() {
        let now = Instant::now();
        let carried = Goal {
            carried: true,
            ..HALF
        };
        let mut water = Water::new(carried, now);
        let later = now + LET_GO;
        water.follow(HALF, None, false, later);
        water.follow(Goal { left: 100., ..HALF }, None, false, later);
        assert_eq!(water.boat.position, HALF.boat - 100.);
    }

    #[test]
    fn it_drains_from_the_level_it_is_at() {
        let now = Instant::now();
        let mut water = Water::new(HALF, now);
        // On its way up.
        water.follow(THIRD, None, false, now);
        water.follow(THIRD, None, false, now + FRAME * 5);
        let from = water.level.position;
        assert!(from > HALF.level && from < THIRD.level);
        let start = now + FRAME * 5;
        let level = |water: &mut Water, time: u64| {
            let moving = water.follow(THIRD, Some(1.), false, start + Duration::from_millis(time));
            (water.level.position, moving)
        };
        assert_eq!(level(&mut water, 0), (from, true));
        let mut last = from;
        for time in (100..1000).step_by(100) {
            let (now, moving) = level(&mut water, time);
            assert!(now < last && moving, "{now} after {last}");
            last = now;
        }
        assert_eq!(level(&mut water, 1000), (DRAINED, false));
    }

    #[test]
    fn with_reduce_motion_it_is_there_at_once() {
        let now = Instant::now();
        let mut water = Water::new(HALF, now);
        assert!(!water.follow(THIRD, None, true, now));
        assert_eq!(water.level.position, THIRD.level);
        assert_eq!(water.boat.position, THIRD.boat);
        assert_eq!(water.tilt.position, 0.);
        assert!(!water.follow(THIRD, Some(1.), true, now));
        assert_eq!(water.level.position, DRAINED);
    }
}

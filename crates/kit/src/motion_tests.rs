//! What each component does between two states, and with Reduce Motion on.

use std::time::Duration;

use geometry::Fraction;
use gpui_kit::{
    Bounds, Context, Entity, Hsla, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, div, point, px,
};

use crate::{
    ActiveTheme as _, BigKey, Button, ButtonSize, Direction, Sea, Segmented, SnapCycle, Status,
    Theme, Toggle,
    snap_cycle::{HOLD, PAUSE},
    status_dot::Mix,
    theme::{Motion, Palette},
};

const FRAME: Duration = Duration::from_millis(1);

/// A toggle at the top left, a segmented control 100pt down, a button 200pt
/// down and another right after it, and a status dot.
#[expect(clippy::struct_excessive_bools, reason = "each sets something else")]
struct Stage {
    on: bool,
    option: usize,
    status: Status,
    mix: Option<Mix>,
    /// What `mix` comes to in the current theme.
    color: Option<Hsla>,
    button_off: bool,
    button_size: ButtonSize,
    label: &'static str,
    /// The toggle's handler keeps the click to itself.
    stops_clicks: bool,
    highlighted: bool,
    tint: f32,
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mix = Mix::of("dot".into(), self.status, window, cx);
        self.mix = Some(mix);
        self.color = Some(mix.color(cx));
        self.tint = crate::keycap::tint("cap".into(), self.highlighted, window, cx);
        let stops_clicks = self.stops_clicks;
        let at = |y: f32| div().absolute().top(px(y)).left(px(0.)).flex();
        let stage = cx.entity();
        div()
            .size_full()
            .child(
                at(0.).child(Toggle::new("toggle").checked(self.on).on_change({
                    let stage = stage.clone();
                    move |on, _, cx| {
                        if stops_clicks {
                            cx.stop_propagation();
                        }
                        stage.update(cx, |stage, cx| {
                            stage.on = on;
                            cx.notify();
                        });
                    }
                })),
            )
            .child(
                at(100.).child(
                    Segmented::new("segmented")
                        .option("one")
                        .option("two")
                        .option("three")
                        .selected(self.option)
                        .on_select(move |ix, _, cx| {
                            stage.update(cx, |stage, cx| {
                                stage.option = ix;
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(
                at(200.)
                    .child(
                        Button::primary("button")
                            .disabled(self.button_off)
                            .size(self.button_size)
                            .child(self.label),
                    )
                    .child(div().debug_selector(|| "neighbour".into()).size(px(10.))),
            )
    }
}

fn stage(cx: &mut TestAppContext) -> (Entity<Stage>, &mut VisualTestContext) {
    cx.update(crate::init);
    cx.update(|cx| cx.set_reduce_motion(false));
    let (stage, cx) = cx.add_window_view(|_, _| Stage {
        on: false,
        option: 0,
        status: Status::Error,
        mix: None,
        color: None,
        button_off: false,
        button_size: ButtonSize::Medium,
        label: "Open Settings",
        stops_clicks: false,
        highlighted: false,
        tint: 0.,
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (stage, cx)
}

/// Moves the clock and runs the next frame, if anything asked for one.
fn wait(cx: &mut VisualTestContext, time: Duration) -> bool {
    cx.executor().advance_clock(time);
    let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    asked > 0
}

fn motion(cx: &mut VisualTestContext) -> Motion {
    cx.update(|_, cx| cx.theme().motion)
}

fn thumb(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("toggle-thumb").unwrap()
}

/// The moving fill. At rest the option draws its own.
fn fill(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds("segmented-fill")
}

const TOGGLE: Point<Pixels> = point(px(8.), px(8.));
const SECOND: Point<Pixels> = point(px(60.), px(112.));
const FIRST: Point<Pixels> = point(px(15.), px(112.));

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn toggle_thumb_slides(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    let slide = motion(cx).slide;
    let off = thumb(cx);
    click(cx, TOGGLE);
    wait(cx, slide / 2);
    let halfway = thumb(cx);
    wait(cx, slide);
    let on = thumb(cx);
    assert!(off.left() < halfway.left() && halfway.left() < on.left());
    assert_eq!(on.left(), px(16.));
    assert_eq!(on.size, off.size);
}

#[gpui_kit::test]
fn toggle_thumb_stretches_while_pressed(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let slide = motion(cx).slide;
    for on in [false, true] {
        stage.update(cx, |stage, cx| {
            stage.on = on;
            cx.notify();
        });
        cx.run_until_parked();
        wait(cx, slide);
        let rest = thumb(cx);
        cx.simulate_mouse_down(TOGGLE, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        wait(cx, slide);
        let pressed = thumb(cx);
        assert_eq!(pressed.size.width, rest.size.width + px(4.));
        assert_eq!(pressed.size.height, rest.size.height);
        // Only the side it will go to moves.
        if on {
            assert_eq!(pressed.right(), rest.right());
        } else {
            assert_eq!(pressed.left(), rest.left());
        }
        // Let go elsewhere: nothing changes, and it springs back.
        let away = point(px(300.), px(300.));
        cx.simulate_mouse_move(away, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(away, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        wait(cx, slide);
        assert_eq!(thumb(cx), rest);
    }
}

#[gpui_kit::test]
fn toggle_lets_go_however_the_press_ends(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let slide = motion(cx).slide;
    let rest = thumb(cx).size;
    let away = point(px(300.), px(300.));
    // Pressing Ctrl meanwhile makes macOS end it as a right click.
    for at in [TOGGLE, away] {
        cx.simulate_mouse_down(TOGGLE, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        wait(cx, slide);
        assert_ne!(thumb(cx).size, rest);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::control());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::control());
        cx.run_until_parked();
        wait(cx, slide);
        assert_eq!(thumb(cx).size, rest, "let go at {at:?}");
    }
    // A handler that keeps the click to itself.
    stage.update(cx, |stage, cx| {
        stage.stops_clicks = true;
        cx.notify();
    });
    cx.run_until_parked();
    let on = stage.read_with(cx, |stage, _| stage.on);
    click(cx, TOGGLE);
    assert_ne!(stage.read_with(cx, |stage, _| stage.on), on);
    wait(cx, slide);
    assert_eq!(thumb(cx).size, rest);
}

#[gpui_kit::test]
fn nothing_draws_once_it_has_arrived(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let longest = motion(cx).fade;
    // GPUI asks for one itself when a window opens.
    wait(cx, FRAME);
    assert!(!wait(cx, FRAME), "at first");
    click(cx, TOGGLE);
    click(cx, SECOND);
    stage.update(cx, |stage, cx| {
        stage.status = Status::Ok;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(wait(cx, longest));
    assert!(!wait(cx, FRAME));
}

#[gpui_kit::test]
fn segmented_fill_slides_to_the_clicked_option(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    let slide = motion(cx).slide;
    assert_eq!(fill(cx), None);
    click(cx, SECOND);
    let start = fill(cx).unwrap();
    // Exactly over the first option: inside the border and padding.
    assert_eq!(start.origin, point(px(3.), px(103.)));
    wait(cx, slide / 2);
    let halfway = fill(cx).unwrap();
    assert!(start.left() < halfway.left());

    // Changing one's mind turns it round from where it is.
    click(cx, FIRST);
    assert_eq!(fill(cx), Some(halfway));
    wait(cx, slide / 2);
    assert!(fill(cx).unwrap().left() < halfway.left());
    wait(cx, slide);
    assert_eq!(fill(cx), None);

    click(cx, SECOND);
    wait(cx, slide - FRAME);
    let end = fill(cx).unwrap();
    assert!((end.left() - start.right() - px(2.)).abs() < px(0.1));
    wait(cx, FRAME);
    assert_eq!(fill(cx), None);
}

#[gpui_kit::test]
fn segmented_slides_only_for_its_own_click(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    click(cx, TOGGLE);
    stage.update(cx, |stage, cx| {
        stage.option = 2;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(fill(cx), None);
}

const BUTTON: Point<Pixels> = point(px(20.), px(215.));

fn button(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("button-fill").unwrap()
}

#[gpui_kit::test]
fn button_shrinks_while_pressed(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    let slide = motion(cx).slide;
    let rest = button(cx);
    let neighbour = cx.debug_bounds("neighbour");
    let away = point(px(300.), px(300.));
    for up in [BUTTON, away] {
        cx.simulate_mouse_down(BUTTON, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        // Already there, with no time passed.
        let held = button(cx);
        // To the nearest pixel, half a point here.
        assert!((held.size.width - rest.size.width * 0.98).abs() < px(0.5));
        assert!((held.size.height - rest.size.height * 0.98).abs() < px(0.5));
        assert!(held.size.height < rest.size.height);
        assert!((held.center().x - rest.center().x).abs() < px(0.5));
        assert_eq!(cx.debug_bounds("neighbour"), neighbour);

        cx.simulate_mouse_move(up, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(up, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        wait(cx, slide / 4);
        let between = button(cx).size.width;
        assert!(between > held.size.width && between < rest.size.width);
        wait(cx, slide);
        assert_eq!(button(cx), rest, "let go at {up:?}");
    }
}

#[gpui_kit::test]
fn every_button_gets_shorter_when_pressed(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let slide = motion(cx).slide;
    // Sizes whose 2% rounds to less than a pixel, and a label of two lines.
    for (size, label) in [
        (ButtonSize::Small, "Allow…"),
        (ButtonSize::Medium, "Open\nSettings"),
    ] {
        stage.update(cx, |stage, cx| {
            (stage.button_size, stage.label) = (size, label);
            cx.notify();
        });
        cx.run_until_parked();
        let rest = button(cx);
        cx.simulate_mouse_down(BUTTON, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let held = button(cx);
        assert!(held.top() > rest.top(), "{size:?}");
        assert!(held.bottom() < rest.bottom(), "{size:?}");
        cx.simulate_mouse_up(BUTTON, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        wait(cx, slide);
    }
}

#[gpui_kit::test]
fn disabled_button_stays_put(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    stage.update(cx, |stage, cx| {
        stage.button_off = true;
        cx.notify();
    });
    cx.run_until_parked();
    let rest = button(cx);
    cx.simulate_mouse_down(BUTTON, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(button(cx), rest);
}

#[gpui_kit::test]
fn segmented_arrow_keys_are_instant(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    click(cx, SECOND);
    let slide = motion(cx).slide;
    wait(cx, slide);
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert_eq!(stage.read_with(cx, |stage, _| stage.option), 2);
    assert_eq!(fill(cx), None);
}

#[gpui_kit::test]
fn status_dot_fades_between_statuses_but_not_themes(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let fade = motion(cx).fade;
    let mix = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.mix.unwrap());
    let error = mix(cx);
    stage.update(cx, |stage, cx| {
        stage.status = Status::Ok;
        cx.notify();
    });
    cx.run_until_parked();
    wait(cx, fade / 2);
    let halfway = mix(cx);
    assert!(halfway.ok > 0. && halfway.ok < 1., "{halfway:?}");
    assert!((halfway.ok + halfway.error - 1.).abs() < 0.001);
    wait(cx, fade);
    let ok = mix(cx);
    assert_eq!((ok.ok, ok.error), (1., 0.));
    assert_ne!(ok, error);

    cx.update(|_, cx| Theme::new(crate::Mode::Dark).apply(cx));
    cx.run_until_parked();
    let color = stage.read_with(cx, |stage, _| stage.color);
    assert_eq!(color, Some(Palette::dark().green), "the first frame");
}

fn highlight(stage: &Entity<Stage>, on: bool, cx: &mut VisualTestContext) {
    stage.update(cx, |stage, cx| {
        stage.highlighted = on;
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn keycap_tint_fades_in_and_out(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let fade = motion(cx).fade;
    let tint = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.tint);
    assert_eq!(tint(cx), 0.);
    highlight(&stage, true, cx);
    wait(cx, fade / 2);
    let halfway = tint(cx);
    assert!(halfway > 0. && halfway < 1., "{halfway}");
    wait(cx, fade);
    assert_eq!(tint(cx), 1.);
    highlight(&stage, false, cx);
    wait(cx, fade / 2);
    let halfway = tint(cx);
    assert!(halfway > 0. && halfway < 1., "{halfway}");
    wait(cx, fade);
    assert_eq!(tint(cx), 0.);
}

#[gpui_kit::test]
fn reduce_motion_makes_everything_instant(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));

    click(cx, TOGGLE);
    wait(cx, FRAME);
    assert_eq!(thumb(cx).left(), px(16.));

    cx.simulate_mouse_down(TOGGLE, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    wait(cx, FRAME);
    assert_eq!(thumb(cx).size.width, px(18.));

    let rest = button(cx);
    click(cx, BUTTON);
    assert_eq!(button(cx), rest);

    click(cx, SECOND);
    assert_eq!(stage.read_with(cx, |stage, _| stage.option), 1);
    assert_eq!(fill(cx), None);

    stage.update(cx, |stage, cx| {
        stage.status = Status::Ok;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(stage.read_with(cx, |stage, _| stage.mix.unwrap().ok), 1.);

    highlight(&stage, true, cx);
    wait(cx, FRAME);
    assert_eq!(stage.read_with(cx, |stage, _| stage.tint), 1.);
}

/// A snap cycle, playing or not.
struct Row(bool);

impl Render for Row {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(SnapCycle::new("cycle", Direction::Right).playing(self.0))
    }
}

fn cycle(cx: &mut TestAppContext, still: bool) -> (Entity<Row>, &mut VisualTestContext) {
    cx.update(crate::init);
    cx.update(|cx| cx.set_reduce_motion(still));
    let (row, cx) = cx.add_window_view(|_, _| Row(false));
    cx.run_until_parked();
    (row, cx)
}

fn play(row: &Entity<Row>, on: bool, cx: &mut VisualTestContext) {
    row.update(cx, |row, cx| {
        row.0 = on;
        cx.notify();
    });
    cx.run_until_parked();
}

/// How much of the screen the window has.
fn share(cx: &mut VisualTestContext) -> f32 {
    let window = cx.debug_bounds("mini-screen-region").unwrap();
    window.size.width / px(34.)
}

fn near(cx: &mut VisualTestContext, size: f32) -> bool {
    (share(cx) - size).abs() < 0.02
}

#[gpui_kit::test]
fn snap_cycle_goes_round_once_and_rests(cx: &mut TestAppContext) {
    let (row, cx) = cycle(cx, false);
    let slide = motion(cx).slide;
    let right = cx.debug_bounds("mini-screen-region").unwrap().right();
    assert!(near(cx, 1. / 2.));
    play(&row, true, cx);
    wait(cx, PAUSE - FRAME);
    assert!(near(cx, 1. / 2.));
    wait(cx, FRAME);
    for (from, to) in [(1. / 2., 1. / 3.), (1. / 3., 2. / 3.), (2. / 3., 1. / 2.)] {
        wait(cx, slide / 3);
        let between = share(cx);
        let (low, high) = if from < to { (from, to) } else { (to, from) };
        assert!(low < between && between < high, "{from} → {to}: {between}");
        wait(cx, slide);
        assert!(near(cx, to), "{from} → {to}");
        // From the free edge only, with its dot under it.
        let window = cx.debug_bounds("mini-screen-region").unwrap();
        assert!((window.right() - right).abs() < px(0.1));
        let ix = Fraction::ALL
            .iter()
            .position(|size| size.value() as f32 == to)
            .unwrap();
        let dot = cx
            .debug_bounds(["snap-dot-0", "snap-dot-1", "snap-dot-2"][ix])
            .unwrap();
        assert!((dot.center().x - window.left()).abs() < px(0.6));
        wait(cx, HOLD - slide - slide / 3);
    }
    // Still on the row: no second round.
    wait(cx, HOLD * 4);
    assert!(near(cx, 1. / 2.));
}

#[gpui_kit::test]
fn snap_cycle_goes_back_when_left(cx: &mut TestAppContext) {
    let (row, cx) = cycle(cx, false);
    let slide = motion(cx).slide;
    play(&row, true, cx);
    // Past before it began.
    wait(cx, PAUSE / 2);
    play(&row, false, cx);
    wait(cx, PAUSE);
    assert!(near(cx, 1. / 2.));

    play(&row, true, cx);
    wait(cx, PAUSE);
    wait(cx, slide);
    assert!(near(cx, 1. / 3.));
    play(&row, false, cx);
    wait(cx, slide);
    assert!(near(cx, 1. / 2.));
    wait(cx, HOLD * 2);
    assert!(near(cx, 1. / 2.));
}

#[gpui_kit::test]
fn snap_cycle_steps_at_once_with_reduce_motion(cx: &mut TestAppContext) {
    let (row, cx) = cycle(cx, true);
    play(&row, true, cx);
    for (time, size) in [(PAUSE, 1. / 3.), (HOLD, 2. / 3.), (HOLD, 1. / 2.)] {
        wait(cx, time);
        assert!(near(cx, size), "{size}");
    }
}

/// Caps Lock, on its way to being known.
struct Caps {
    pressed: bool,
    learned: bool,
}

impl Render for Caps {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            BigKey::caps_lock("caps")
                .pressed(self.pressed)
                .learned(self.learned),
        )
    }
}

fn caps(cx: &mut TestAppContext, still: bool) -> (Entity<Caps>, &mut VisualTestContext) {
    cx.update(crate::init);
    cx.update(|cx| cx.set_reduce_motion(still));
    let (caps, cx) = cx.add_window_view(|_, _| Caps {
        pressed: false,
        learned: false,
    });
    cx.run_until_parked();
    (caps, cx)
}

fn set(caps: &Entity<Caps>, pressed: bool, learned: bool, cx: &mut VisualTestContext) {
    caps.update(cx, |caps, cx| {
        (caps.pressed, caps.learned) = (pressed, learned);
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn big_key_goes_down_at_once_and_eases_back(cx: &mut TestAppContext) {
    let (caps, cx) = caps(cx, false);
    let slide = motion(cx).slide;
    let width = |cx: &mut VisualTestContext| cx.debug_bounds("big-key-fill").unwrap().size.width;
    let rest = width(cx);
    set(&caps, true, false, cx);
    let held = width(cx);
    assert!(held < rest);
    set(&caps, false, false, cx);
    wait(cx, slide / 4);
    let between = width(cx);
    assert!(held < between && between < rest);
    wait(cx, slide);
    assert_eq!(width(cx), rest);
}

#[gpui_kit::test]
fn learned_caps_lock_keeps_its_star_in_the_middle(cx: &mut TestAppContext) {
    let (caps, cx) = caps(cx, false);
    let fade = motion(cx).fade;
    let star = |cx: &mut VisualTestContext| cx.debug_bounds("big-key-star").unwrap().center().x;
    let middle = cx.debug_bounds("big-key-fill").unwrap().center().x;
    let first = star(cx);
    assert!(first > middle);
    set(&caps, false, true, cx);
    wait(cx, fade / 4);
    let between = star(cx);
    assert!(middle < between && between < first);
    wait(cx, fade);
    assert!((star(cx) - middle).abs() < px(0.6));

    cx.update(|_, cx| cx.set_reduce_motion(true));
    set(&caps, false, false, cx);
    assert_eq!(star(cx), first);
}

struct Pool {
    depth: Pixels,
    draining: bool,
}

impl Render for Pool {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            Sea::new("sea")
                .depth(self.depth)
                .floating("½", px(120.))
                .draining(self.draining),
        )
    }
}

#[gpui_kit::test]
fn sea_draws_only_while_it_moves(cx: &mut TestAppContext) {
    cx.update(crate::init);
    cx.update(|cx| cx.set_reduce_motion(false));
    let (pool, cx) = cx.add_window_view(|_, _| Pool {
        depth: px(130.),
        draining: false,
    });
    cx.run_until_parked();
    let change = |depth: Pixels, draining, cx: &mut VisualTestContext| {
        pool.update(cx, |pool, cx| {
            (pool.depth, pool.draining) = (depth, draining);
            cx.notify();
        });
        cx.run_until_parked();
    };
    wait(cx, FRAME);
    assert!(!wait(cx, FRAME), "at first");
    change(px(300.), false, cx);
    let frame = Duration::from_millis(16);
    let frames = (0..1000).take_while(|_| wait(cx, frame)).count();
    assert!(frames > 30 && frames < 300, "{frames}");

    change(px(300.), true, cx);
    let drain = motion(cx).drain;
    assert!(wait(cx, drain / 2));
    wait(cx, drain);
    assert!(!wait(cx, FRAME), "drained");

    cx.update(|_, cx| cx.set_reduce_motion(true));
    change(px(130.), false, cx);
    assert!(!wait(cx, FRAME), "with Reduce Motion");
}

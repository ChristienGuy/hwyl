use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    AnyElement, AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, Modifiers,
    MouseButton, ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px,
};

use super::layer::{DELAY, GAP, SKIP_WINDOW};
use super::{Tooltip, WithTooltip as _};
use crate::{Button, Icon, Status, StatusDot};

type Build = fn() -> AnyElement;

/// Draws `Build` 100pt from the window's top left, 200pt wide.
struct Stage(Cell<Build>);

impl Render for Stage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .top(px(100.))
            .left(px(100.))
            .w(px(200.))
            .flex()
            .items_start()
            .child((self.0.get())())
    }
}

fn stage(cx: &mut TestAppContext, build: Build) -> &mut VisualTestContext {
    cx.update(crate::init);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let stage = cx.new(|_| Stage(Cell::new(build)));
        Root::new(stage, window, cx)
    });
    // GPUI only reports focus in an active window.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx
}

fn hover(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

fn tip(name: &'static str) -> impl Fn() -> Tooltip {
    move || Tooltip::new().child(div().debug_selector(|| name.into()).child(name))
}

/// Where the tooltip's text is, if it is open.
fn open(cx: &mut VisualTestContext, name: &'static str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(name)
}

/// Two 20pt squares side by side, with tooltips `a` and `b`.
fn pair() -> AnyElement {
    div()
        .flex()
        .child(div().size(px(20.)).with_tooltip("a", tip("a")))
        .child(div().size(px(20.)).with_tooltip("b", tip("b")))
        .into_any_element()
}

/// Two buttons, with tooltips `a` and `b`.
fn buttons() -> AnyElement {
    div()
        .flex()
        .child(Button::outline("x").child("X").with_tooltip("a", tip("a")))
        .child(Button::outline("y").child("Y").with_tooltip("b", tip("b")))
        .into_any_element()
}

#[gpui_kit::test]
fn an_icon_button_brings_its_own(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        Button::icon("app", "App settings")
            .child(Icon::sliders())
            .into_any_element()
    });
    hover(cx, 110., 110.);
    assert_eq!(cx.debug_bounds("tooltip"), None);
    wait(cx, DELAY);
    let tooltip = cx.debug_bounds("tooltip").expect("showing");
    assert!(tooltip.bottom() < px(100.));
}

#[gpui_kit::test]
fn any_element_shows_one_after_the_delay(cx: &mut TestAppContext) {
    let triggers: [(&str, Build); 4] = [
        ("button", || {
            Button::primary("b")
                .child("Save")
                .with_tooltip("t", tip("tip"))
                .into_any_element()
        }),
        ("disabled button", || {
            Button::primary("b")
                .disabled(true)
                .child("Save")
                .with_tooltip("t", tip("tip"))
                .into_any_element()
        }),
        ("status dot", || {
            StatusDot::new("dot", Status::Ok)
                .with_tooltip("t", tip("tip"))
                .into_any_element()
        }),
        ("text", || {
            "Plain text"
                .with_tooltip("t", tip("tip"))
                .into_any_element()
        }),
    ];
    for (name, build) in triggers {
        let cx = stage(cx, build);
        hover(cx, 104., 104.);
        wait(cx, DELAY - Duration::from_millis(1));
        assert!(open(cx, "tip").is_none(), "{name}: early");
        wait(cx, Duration::from_millis(1));
        assert!(open(cx, "tip").is_some(), "{name}: missing");
        hover(cx, 10., 10.);
        assert!(open(cx, "tip").is_none(), "{name}: stays open");
    }
}

#[gpui_kit::test]
fn sits_centred_above_and_below_when_there_is_no_room(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        div()
            .size(px(40.))
            .with_tooltip("t", tip("tip"))
            .into_any_element()
    });
    hover(cx, 110., 110.);
    wait(cx, DELAY + Duration::from_secs(1));
    let tip = open(cx, "tip").unwrap();
    assert!((tip.center().x - px(120.)).abs() <= px(1.), "{tip:?}");
    assert!(tip.bottom() < px(100.) - GAP, "{tip:?}");

    let cx = stage(cx, || {
        div()
            .mt(px(-100.))
            .size(px(40.))
            .with_tooltip("t", self::tip("tip"))
            .into_any_element()
    });
    hover(cx, 110., 10.);
    wait(cx, DELAY + Duration::from_secs(1));
    let tip = open(cx, "tip").unwrap();
    assert!(tip.top() > px(40.) + GAP, "{tip:?}");
}

#[gpui_kit::test]
fn first_one_rises_unless_motion_is_reduced(cx: &mut TestAppContext) {
    for reduced in [false, true] {
        let cx = stage(cx, pair);
        cx.update(|_, cx| cx.set_reduce_motion(reduced));
        hover(cx, 110., 110.);
        wait(cx, DELAY);
        // The side it goes to is known from the second frame.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let first = open(cx, "a").unwrap();
        cx.update(|_, cx| cx.set_reduce_motion(true));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let settled = open(cx, "a").unwrap();
        assert_eq!(first == settled, reduced, "{first:?} {settled:?}");
        assert!(first.top() >= settled.top());
        hover(cx, 10., 10.);
        wait(cx, SKIP_WINDOW);
    }
}

#[gpui_kit::test]
fn trigger_keeps_its_place_in_the_layout(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        div()
            .flex_1()
            .h(px(20.))
            .debug_selector(|| "trigger".into())
            .with_tooltip("t", "Tip")
            .into_any_element()
    });
    let bounds = cx.debug_bounds("trigger").unwrap();
    assert_eq!(bounds.size.width, px(200.));
}

#[gpui_kit::test]
fn innermost_tooltip_wins(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        div()
            .p(px(20.))
            .child(div().size(px(20.)).with_tooltip("inner", tip("inner")))
            .with_tooltip("outer", tip("outer"))
            .into_any_element()
    });
    hover(cx, 130., 130.);
    wait(cx, DELAY);
    assert!(open(cx, "inner").is_some());
    assert!(open(cx, "outer").is_none());
    // Back out to the outer one only.
    hover(cx, 105., 105.);
    assert!(open(cx, "inner").is_none());
    assert!(open(cx, "outer").is_some());
}

#[gpui_kit::test]
fn neighbour_shows_at_once_while_warm(cx: &mut TestAppContext) {
    let cx = stage(cx, pair);
    hover(cx, 110., 110.);
    wait(cx, DELAY);
    hover(cx, 130., 110.);
    assert!(open(cx, "a").is_none());
    assert!(open(cx, "b").is_some());

    hover(cx, 10., 10.);
    wait(cx, SKIP_WINDOW - Duration::from_millis(1));
    hover(cx, 110., 110.);
    assert!(open(cx, "a").is_some(), "still warm");

    hover(cx, 10., 10.);
    wait(cx, SKIP_WINDOW);
    hover(cx, 110., 110.);
    assert!(open(cx, "a").is_none(), "cold again");
}

#[gpui_kit::test]
fn keyboard_focus_shows_it_at_once(cx: &mut TestAppContext) {
    let cx = stage(cx, buttons);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(open(cx, "a").is_some());
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(open(cx, "a").is_none());
    assert!(open(cx, "b").is_some());
    // The pointer takes over.
    hover(cx, 10., 10.);
    assert!(open(cx, "b").is_none());
}

#[gpui_kit::test]
fn click_focus_does_not_show_it(cx: &mut TestAppContext) {
    let cx = stage(cx, buttons);
    hover(cx, 105., 105.);
    cx.simulate_click(point(px(105.), px(105.)), Modifiers::default());
    cx.run_until_parked();
    wait(cx, DELAY);
    assert!(open(cx, "a").is_none());
}

#[gpui_kit::test]
fn returning_to_the_window_does_not_show_it(cx: &mut TestAppContext) {
    let cx = stage(cx, buttons);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.deactivate_window();
    cx.run_until_parked();
    assert!(open(cx, "a").is_none());
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(open(cx, "a").is_none());
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(open(cx, "b").is_some());
}

#[gpui_kit::test]
fn escape_hides_it_until_the_next_trigger(cx: &mut TestAppContext) {
    let cx = stage(cx, buttons);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(open(cx, "a").is_none());
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(open(cx, "b").is_some());
}

#[gpui_kit::test]
fn escape_on_a_hovered_one_goes_no_further(cx: &mut TestAppContext) {
    let cx = stage(cx, pair);
    let escapes = Rc::new(Cell::new(0));
    let _seen = cx.update(|_, cx| {
        let escapes = escapes.clone();
        cx.observe_keystrokes(move |_, _, _| escapes.set(escapes.get() + 1))
    });
    hover(cx, 110., 110.);
    wait(cx, DELAY);
    assert!(open(cx, "a").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(escapes.get(), 0, "closes the tooltip only");
    hover(cx, 111., 110.);
    wait(cx, DELAY);
    assert!(open(cx, "a").is_none(), "comes back");
    // With nothing open, Escape is everyone's again.
    cx.simulate_keystrokes("escape");
    assert_eq!(escapes.get(), 1);
}

#[gpui_kit::test]
fn leaving_the_window_hides_it(cx: &mut TestAppContext) {
    // Under the window's corner, where the test window then puts the pointer.
    let cx = stage(cx, || {
        div()
            .mt(px(-100.))
            .ml(px(-100.))
            .size(px(40.))
            .with_tooltip("a", tip("a"))
            .into_any_element()
    });
    hover(cx, 10., 10.);
    wait(cx, DELAY);
    assert!(open(cx, "a").is_some());
    cx.deactivate_window();
    cx.run_until_parked();
    assert!(open(cx, "a").is_none());
}

#[gpui_kit::test]
fn resting_fingers_do_not_hide_it(cx: &mut TestAppContext) {
    let cx = stage(cx, pair);
    hover(cx, 110., 110.);
    wait(cx, DELAY);
    cx.simulate_event(ScrollEvent {
        position: point(px(110.), px(110.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(0.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(open(cx, "a").is_some());
}

#[gpui_kit::test]
fn an_occluding_element_shows_its_own(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        div()
            .size(px(20.))
            .occlude()
            .with_tooltip("t", tip("tip"))
            .into_any_element()
    });
    hover(cx, 110., 110.);
    wait(cx, DELAY);
    assert!(open(cx, "tip").is_some());
}

#[gpui_kit::test]
fn nothing_inside_a_tooltip_has_one(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        div()
            .size(px(40.))
            .with_tooltip("t", || {
                Tooltip::new().child(
                    div()
                        .debug_selector(|| "content".into())
                        .size(px(20.))
                        // Content is built when it is shown.
                        .with_tooltip("inner", || -> Tooltip { panic!("showed the inner one") }),
                )
            })
            .into_any_element()
    });
    hover(cx, 120., 120.);
    wait(cx, DELAY + Duration::from_secs(1));
    let content = open(cx, "content").unwrap().center();
    // Straight onto it: a tooltip still warm would show at once.
    hover(cx, content.x.into(), content.y.into());
    assert!(open(cx, "content").is_none());
}

#[gpui_kit::test]
fn focus_out_of_sight_shows_nothing(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        div()
            .size(px(10.))
            .overflow_hidden()
            .child(
                div()
                    .mt(px(50.))
                    .child(Button::outline("x").child("X").with_tooltip("a", tip("a"))),
            )
            .into_any_element()
    });
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(open(cx, "a").is_none());
}

#[gpui_kit::test]
fn press_and_scroll_dismiss_it(cx: &mut TestAppContext) {
    let at = point(px(110.), px(110.));
    let press = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    };
    let scroll = |cx: &mut VisualTestContext| {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(-5.))),
            ..Default::default()
        });
    };
    for (name, act) in [
        ("press", &press as &dyn Fn(&mut VisualTestContext)),
        ("scroll", &scroll),
    ] {
        let cx = stage(cx, pair);
        hover(cx, 110., 110.);
        // While waiting, too.
        act(cx);
        hover(cx, 111., 110.);
        wait(cx, DELAY);
        assert!(open(cx, "a").is_none(), "{name} while waiting");
        hover(cx, 10., 10.);
        hover(cx, 110., 110.);
        wait(cx, DELAY);
        assert!(open(cx, "a").is_some(), "{name}: comes back");
        act(cx);
        cx.run_until_parked();
        assert!(open(cx, "a").is_none(), "{name} while open");
    }
}

#[gpui_kit::test]
fn goes_with_its_element(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let mut stage = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| Stage(Cell::new(pair)));
        stage = Some(view.clone());
        Root::new(view, window, cx)
    });
    let stage = stage.unwrap();
    cx.run_until_parked();
    hover(cx, 110., 110.);
    wait(cx, DELAY);
    assert!(open(cx, "a").is_some());
    stage.update(cx, |stage, cx| {
        stage.0.set(|| div().into_any_element());
        cx.notify();
    });
    cx.run_until_parked();
    wait(cx, Duration::from_millis(50));
    assert!(open(cx, "a").is_none());
}

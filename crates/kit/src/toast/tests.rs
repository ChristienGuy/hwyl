use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, point, px,
};

use super::layer::{BOTTOM, LIFETIME, RISE};
use super::{Toast, dismiss_toast, show_toast};
use crate::ActiveTheme as _;

struct Stage;

impl Render for Stage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

fn stage(cx: &mut TestAppContext, reduce_motion: bool) -> &mut VisualTestContext {
    cx.update(crate::init);
    cx.update(|cx| cx.set_reduce_motion(reduce_motion));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let stage = cx.new(|_| Stage);
        Root::new(stage, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx
}

/// Moves the clock and draws the next frame.
fn wait(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

fn show(cx: &mut VisualTestContext, text: &'static str) {
    cx.update(|window, cx| {
        show_toast(
            window,
            cx,
            move || Toast::new(text).child(div().debug_selector(move || text.into()).child(text)),
            |_| {},
        );
    });
    cx.run_until_parked();
}

fn toast(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds("toast")
}

fn fade(cx: &mut VisualTestContext) -> Duration {
    cx.update(|_, cx| cx.theme().motion.fade)
}

fn hover(cx: &mut VisualTestContext, at: gpui_kit::Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn rises_in_and_rests_above_the_bottom(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let enter = cx.update(|_, cx| cx.theme().motion.enter);
    let height = cx.update(|window, _| window.viewport_size().height);
    show(cx, "a");
    wait(cx, enter / 2);
    let midway = toast(cx).expect("showing");
    wait(cx, enter);
    let rest = toast(cx).expect("showing");
    assert_eq!(rest.bottom(), height - BOTTOM);
    assert!(midway.top() > rest.top(), "{midway:?} {rest:?}");
    assert!(midway.top() < rest.top() + RISE, "{midway:?} {rest:?}");
    // Centred.
    let width = cx.update(|window, _| window.viewport_size().width);
    assert_eq!(rest.center().x, width / 2.);
}

#[gpui_kit::test]
fn goes_by_itself(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let fade = fade(cx);
    show(cx, "a");
    wait(cx, LIFETIME - Duration::from_millis(1));
    assert!(toast(cx).is_some(), "early");
    wait(cx, Duration::from_millis(1));
    // Fading out, where it was.
    assert!(toast(cx).is_some(), "no fade");
    wait(cx, fade);
    assert!(toast(cx).is_none(), "stays");
}

#[gpui_kit::test]
fn the_pointer_holds_it_open(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let fade = fade(cx);
    show(cx, "a");
    wait(cx, Duration::from_secs(1));
    let at = toast(cx).unwrap().center();
    hover(cx, at);
    wait(cx, LIFETIME * 2);
    assert!(toast(cx).is_some(), "closed under the pointer");
    hover(cx, point(px(1.), px(1.)));
    // The second it had already used is not given back.
    wait(
        cx,
        LIFETIME - Duration::from_secs(1) - Duration::from_millis(1),
    );
    assert!(toast(cx).is_some(), "early");
    wait(cx, Duration::from_millis(1) + fade);
    assert!(toast(cx).is_none(), "stays");
}

#[gpui_kit::test]
fn a_new_one_replaces_the_old(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    show(cx, "a");
    wait(cx, Duration::from_secs(5));
    show(cx, "b");
    wait(cx, Duration::from_millis(1));
    assert!(cx.debug_bounds("a").is_none());
    assert!(cx.debug_bounds("b").is_some());
    // With a time of its own.
    wait(cx, Duration::from_secs(5));
    assert!(cx.debug_bounds("b").is_some());
}

#[gpui_kit::test]
fn dismiss_fades_it_out(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let fade = fade(cx);
    show(cx, "a");
    wait(cx, Duration::from_secs(1));
    cx.update(|window, cx| dismiss_toast(window, cx));
    wait(cx, fade / 2);
    assert!(toast(cx).is_some(), "no fade");
    wait(cx, fade);
    assert!(toast(cx).is_none(), "stays");
}

#[gpui_kit::test]
fn reduce_motion_shows_and_hides_at_once(cx: &mut TestAppContext) {
    let cx = stage(cx, true);
    let height = cx.update(|window, _| window.viewport_size().height);
    show(cx, "a");
    wait(cx, Duration::from_millis(1));
    assert_eq!(toast(cx).expect("showing").bottom(), height - BOTTOM);
    cx.update(|window, cx| dismiss_toast(window, cx));
    wait(cx, Duration::from_millis(1));
    assert!(toast(cx).is_none(), "stays");
}

#[gpui_kit::test]
fn its_action_runs_and_closes_it(cx: &mut TestAppContext) {
    thread_local! {
        static UNDONE: Cell<u32> = const { Cell::new(0) };
    }
    let cx = stage(cx, true);
    cx.update(|window, cx| {
        show_toast(
            window,
            cx,
            || {
                Toast::new("moved")
                    .child("Moved")
                    .action("Undo", |_, _| UNDONE.set(UNDONE.get() + 1))
            },
            |_| {},
        );
    });
    wait(cx, Duration::from_millis(1));
    let button = cx.debug_bounds("button-fill").expect("an action");
    cx.simulate_click(button.center(), Modifiers::default());
    wait(cx, Duration::from_millis(1));
    assert_eq!(UNDONE.get(), 1);
    assert!(toast(cx).is_none(), "stays");
}

#[gpui_kit::test]
fn says_when_it_has_gone_but_not_when_replaced(cx: &mut TestAppContext) {
    let cx = stage(cx, true);
    let gone = Rc::new(Cell::new(0));
    let show_counted = |cx: &mut VisualTestContext| {
        let gone = gone.clone();
        cx.update(|window, cx| {
            show_toast(
                window,
                cx,
                || Toast::new("moved").child("Moved").action("Undo", |_, _| {}),
                move |_| gone.set(gone.get() + 1),
            );
        });
        wait(cx, Duration::from_millis(1));
    };
    show_counted(cx);
    show(cx, "a");
    wait(cx, LIFETIME);
    assert_eq!(gone.get(), 0);
    show_counted(cx);
    wait(cx, LIFETIME);
    assert_eq!(gone.get(), 1);
    show_counted(cx);
    cx.update(|window, cx| dismiss_toast(window, cx));
    assert_eq!(gone.get(), 2);
    show_counted(cx);
    let button = cx.debug_bounds("button-fill").expect("an action");
    cx.simulate_click(button.center(), Modifiers::default());
    assert_eq!(gone.get(), 3);
}

#[gpui_kit::test]
fn focus_on_its_action_holds_it_open(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let fade = fade(cx);
    cx.update(|window, cx| {
        show_toast(
            window,
            cx,
            || Toast::new("moved").child("Moved").action("Undo", |_, _| {}),
            |_| {},
        );
    });
    wait(cx, Duration::from_secs(1));
    // Tab reaches the action.
    cx.update(|window, cx| window.focus_next(cx));
    wait(cx, LIFETIME * 2);
    assert!(toast(cx).is_some(), "closed with focus on its action");
    cx.update(|window, cx| window.blur(cx));
    wait(
        cx,
        LIFETIME - Duration::from_secs(1) - Duration::from_millis(1),
    );
    assert!(toast(cx).is_some(), "early");
    wait(cx, Duration::from_millis(1) + fade);
    assert!(toast(cx).is_none(), "stays");
}

#[gpui_kit::test]
fn a_click_on_its_text_does_not_hold_it_open(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let fade = fade(cx);
    show(cx, "a");
    wait(cx, Duration::from_secs(1));
    let text = cx.debug_bounds("a").expect("showing");
    cx.simulate_click(text.center(), Modifiers::default());
    hover(cx, point(px(1.), px(1.)));
    wait(
        cx,
        LIFETIME - Duration::from_secs(1) - Duration::from_millis(1),
    );
    assert!(toast(cx).is_some(), "early");
    wait(cx, Duration::from_millis(1) + fade);
    assert!(toast(cx).is_none(), "held by a click");
}

#[gpui_kit::test]
fn the_next_one_is_not_held_by_the_last(cx: &mut TestAppContext) {
    let cx = stage(cx, false);
    let fade = fade(cx);
    // Focus left on the first: on its host by a click, then on its action.
    show(cx, "a");
    wait(cx, Duration::from_secs(1));
    let text = cx.debug_bounds("a").expect("showing");
    cx.simulate_click(text.center(), Modifiers::default());
    hover(cx, point(px(1.), px(1.)));
    wait(cx, LIFETIME + fade);
    assert!(toast(cx).is_none(), "first stays");
    show(cx, "b");
    wait(cx, LIFETIME + fade);
    assert!(toast(cx).is_none(), "second held");
    cx.update(|window, cx| {
        show_toast(
            window,
            cx,
            || Toast::new("moved").child("Moved").action("Undo", |_, _| {}),
            |_| {},
        );
    });
    wait(cx, Duration::from_secs(1));
    cx.update(|window, cx| window.focus_next(cx));
    wait(cx, Duration::from_millis(1));
    cx.update(|window, cx| dismiss_toast(window, cx));
    wait(cx, fade + Duration::from_millis(1));
    assert!(toast(cx).is_none(), "third stays");
    show(cx, "c");
    wait(cx, LIFETIME + fade);
    assert!(toast(cx).is_none(), "fourth held");
}

/// Clicks the action of a toast that `leave` has begun to fade, then again.
fn clicks_as_it_fades(cx: &mut TestAppContext, leave: fn(&mut VisualTestContext)) -> [u32; 2] {
    let cx = stage(cx, false);
    let clicks = Rc::new(Cell::new(0));
    let counted = clicks.clone();
    cx.update(|window, cx| {
        show_toast(
            window,
            cx,
            move || {
                let clicks = counted.clone();
                Toast::new("failed")
                    .child("Update failed")
                    .action("Download", move |_, _| clicks.set(clicks.get() + 1))
            },
            |_| {},
        );
    });
    wait(cx, Duration::from_secs(1));
    let button = cx.debug_bounds("button-fill").expect("an action").center();
    leave(cx);
    [(); 2].map(|()| {
        wait(cx, Duration::from_millis(1));
        cx.simulate_click(button, Modifiers::default());
        clicks.get()
    })
}

#[gpui_kit::test]
fn its_action_runs_once(cx: &mut TestAppContext) {
    assert_eq!(clicks_as_it_fades(cx, |_| {}), [1, 1]);
}

#[gpui_kit::test]
fn a_first_click_as_it_fades_by_itself_counts(cx: &mut TestAppContext) {
    let clicks = clicks_as_it_fades(cx, |cx| {
        cx.update(|window, cx| dismiss_toast(window, cx));
    });
    assert_eq!(clicks, [1, 1]);
}

//! The keyboard, the pointer, screen readers and motion.

use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, KeyUpEvent,
    Keystroke, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px,
};

use super::DROP;
use crate::button::READER_PRESS;
use crate::{ActiveTheme as _, Button, Icon, Popover, Toggle};

/// A pop-over at the top right of the window with two toggles in it, over a
/// view that counts presses.
#[derive(Default)]
struct Stage {
    open: bool,
    on: [bool; 2],
    /// The first toggle is gone.
    first_gone: bool,
    behind: usize,
    changes: Vec<bool>,
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stage = cx.entity();
        let toggles = [0, 1].map(|ix| {
            let stage = stage.clone();
            div()
                .self_start()
                .debug_selector(move || format!("toggle-{ix}"))
                .child(
                    Toggle::new(("toggle", ix))
                        .label(["First", "Second"][ix])
                        .checked(self.on[ix])
                        .on_change(move |on, _, cx| {
                            stage.update(cx, |stage, cx| {
                                stage.on[ix] = on;
                                cx.notify();
                            });
                        }),
                )
        });
        div()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.behind += 1),
            )
            .child(
                div()
                    .absolute()
                    .top(px(20.))
                    .right(px(20.))
                    .debug_selector(|| "button".into())
                    .child(
                        Popover::new(
                            "popover",
                            Button::icon("button", "App settings").child(Icon::sliders()),
                        )
                        .open(self.open)
                        .on_open_change(move |open, _, cx| {
                            stage.update(cx, |stage, cx| {
                                stage.open = open;
                                stage.changes.push(open);
                                cx.notify();
                            });
                        })
                        .children(toggles.into_iter().skip(usize::from(self.first_gone))),
                    ),
            )
    }
}

fn stage(cx: &mut TestAppContext) -> (Entity<Stage>, &mut VisualTestContext) {
    cx.update(crate::init);
    cx.update(|cx| cx.set_reduce_motion(false));
    let mut stage = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|_| Stage::default());
        stage = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (stage.unwrap(), cx)
}

fn frame(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

fn panel(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds("popover")
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

/// A control acts when Space comes back up.
fn press(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

/// Open and at rest, with focus where it ends up.
fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    frame(cx, Duration::from_millis(1));
    frame(cx, Duration::from_secs(1));
}

const OUTSIDE: Point<Pixels> = point(px(20.), px(400.));

#[gpui_kit::test]
fn the_button_opens_and_closes_it(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    assert_eq!(panel(cx), None);
    click("button", cx);
    let open = panel(cx).unwrap();
    let button = cx.debug_bounds("button").unwrap();
    assert_eq!(open.right(), button.right());
    assert!(open.top() > button.bottom());
    click("button", cx);
    assert_eq!(panel(cx), None);
    // Each said once, and the view behind saw neither.
    stage.read_with(cx, |stage, _| {
        assert_eq!(stage.changes, [true, false]);
        assert_eq!(stage.behind, 0);
    });
}

#[gpui_kit::test]
fn the_keyboard_goes_in_round_and_back(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let on = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.on);
    for key in ["enter", "space"] {
        stage.update(cx, |stage, _| stage.on = [false; 2]);
        cx.update(|window, cx| window.blur(cx));
        press("tab", cx);
        press(key, cx);
        assert!(panel(cx).is_some(), "{key}");
        // On the first control already.
        press("space", cx);
        assert_eq!(on(cx), [true, false], "{key}");
        press("tab", cx);
        press("space", cx);
        assert_eq!(on(cx), [true, true]);
        // Round to the first again, and back to the second.
        press("tab", cx);
        press("space", cx);
        assert_eq!(on(cx), [false, true]);
        press("shift-tab", cx);
        press("space", cx);
        assert_eq!(on(cx), [false, false]);
        press("escape", cx);
        assert_eq!(panel(cx), None);
        // The button has focus again.
        press("space", cx);
        assert!(panel(cx).is_some(), "{key}: focus is lost");
        press("escape", cx);
    }
}

#[gpui_kit::test]
fn opened_with_the_pointer_escape_gives_focus_back_to_the_button(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    click("button", cx);
    assert_eq!(cx.debug_bounds("focus-ring"), None);
    press("escape", cx);
    assert_eq!(panel(cx), None);
    press("enter", cx);
    assert!(panel(cx).is_some());
}

#[gpui_kit::test]
fn a_press_outside_closes_it_and_still_counts(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    click("button", cx);
    // Inside, on a control and beside one: stays.
    click("toggle-1", cx);
    let edge = panel(cx).unwrap().origin + point(px(3.), px(3.));
    cx.simulate_click(edge, Modifiers::default());
    settle(cx);
    assert!(panel(cx).is_some());
    stage.read_with(cx, |stage, _| {
        assert_eq!(stage.on, [false, true]);
        assert_eq!(stage.behind, 0);
    });
    cx.simulate_click(OUTSIDE, Modifiers::default());
    settle(cx);
    assert_eq!(panel(cx), None);
    assert_eq!(stage.read_with(cx, |stage, _| stage.behind), 1);
}

/// Everything a screen reader finds.
fn read(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, _| window.debug_a11y_tree_json())
        .unwrap()
}

#[gpui_kit::test]
fn screen_readers_hear_the_button_open_and_the_panel_named(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    let tree = read(cx);
    assert!(tree.contains(r#""expanded": false"#), "{tree}");
    assert!(tree.contains("Click"), "{tree}");
    assert!(!tree.contains("Dialog"));
    click("button", cx);
    let tree = read(cx);
    assert!(tree.contains(r#""expanded": true"#), "{tree}");
    assert!(tree.contains("Dialog"), "{tree}");
    // The button and the panel.
    let named = tree.matches(r#""label": "App settings""#).count();
    assert_eq!(named, 2, "{tree}");
}

/// The tree must offer the press, and what it does is tried on its own:
/// GPUI's test window can't send one.
#[gpui_kit::test]
fn a_screen_reader_opens_it_and_escape_gives_focus_back(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    assert!(read(cx).contains("Click"));
    assert!(cx.update(|window, cx| window.focused(cx).is_none()));
    let reader_press = READER_PRESS.take().expect("the button opens something");
    cx.update(|window, cx| reader_press(window, cx));
    settle(cx);
    assert!(panel(cx).is_some());
    press("escape", cx);
    assert_eq!(panel(cx), None);
    // The button has focus.
    press("enter", cx);
    assert!(panel(cx).is_some());
}

#[gpui_kit::test]
fn keys_still_work_when_the_focused_control_goes(cx: &mut TestAppContext) {
    let (stage, cx) = stage(cx);
    let drop_first = |gone, cx: &mut VisualTestContext| {
        stage.update(cx, |stage, cx| {
            stage.first_gone = gone;
            cx.notify();
        });
        settle(cx);
    };
    click("button", cx);
    drop_first(true, cx);
    // No other control takes the next key.
    press("space", cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.on), [false, false]);
    press("tab", cx);
    press("space", cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.on), [false, true]);
    press("escape", cx);
    assert_eq!(panel(cx), None);

    drop_first(false, cx);
    press("enter", cx);
    assert!(panel(cx).is_some());
    drop_first(true, cx);
    press("escape", cx);
    assert_eq!(panel(cx), None);
    press("enter", cx);
    assert!(panel(cx).is_some(), "focus is lost");
}

#[gpui_kit::test]
fn it_drops_in_and_goes_at_once(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    let enter = cx.update(|_, cx| cx.theme().motion.enter);
    let at = cx.debug_bounds("button").unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    // The button's place is known from the frame before.
    let start = panel(cx).unwrap();
    frame(cx, enter / 2);
    let halfway = panel(cx).unwrap();
    frame(cx, enter);
    let rest = panel(cx).unwrap();
    assert!(start.top() < halfway.top() && halfway.top() < rest.top());
    assert_eq!(start.top(), rest.top() - DROP);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(panel(cx), None);
}

#[gpui_kit::test]
fn with_reduce_motion_it_is_simply_there(cx: &mut TestAppContext) {
    let (_, cx) = stage(cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let at = cx.debug_bounds("button").unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let start = panel(cx).unwrap();
    frame(cx, Duration::from_secs(1));
    assert_eq!(panel(cx), Some(start));
}

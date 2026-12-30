use std::time::Duration;

use geometry::{Fraction, Side};
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};
use platform::permissions::Accessibility;

use super::*;
use crate::actions::PERFORMED;
use crate::config::{self, Config};
use crate::readiness::app_tests::{Mac, pass};
use crate::readiness::{self, Launch};
use crate::setup;

const SECOND: Duration = Duration::from_secs(1);

/// A first launch, with these permissions.
fn launch(
    accessibility: Accessibility,
    input_monitoring: bool,
    cx: &mut TestAppContext,
) -> (Mac, VisualTestContext) {
    let mac = Mac::running(cx);
    mac.allow(accessibility, input_monitoring);
    cx.update(|cx| {
        kit::init(cx);
        cx.set_reduce_motion(false);
        setup::begin();
        open(cx);
    });
    cx.run_until_parked();
    let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
    window.simulate_accessibility_activation();
    // The test's platform doesn't by itself.
    window.update(|window, _| window.activate_window());
    (mac, window)
}

fn ready(cx: &mut TestAppContext) -> (Mac, VisualTestContext) {
    launch(Accessibility::AllApps, true, cx)
}

/// Everything a screen reader finds.
fn read(cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, _| window.debug_a11y_tree_json())
        .unwrap()
}

fn says(text: &str, cx: &mut VisualTestContext) -> bool {
    read(cx).contains(text)
}

/// As the action loop does, once it has moved the window.
fn snap(side: Side, fraction: Fraction, cx: &mut VisualTestContext) {
    let action = match side {
        Side::Left => Action::SnapLeft,
        Side::Right => Action::SnapRight,
    };
    let state = Some(SnapState::Snapped { side, fraction });
    cx.update(|_, cx| cx.defer(move |cx| moved(action, state, cx)));
    cx.run_until_parked();
}

fn go_through(cx: &mut VisualTestContext) {
    for side in [Side::Left, Side::Right] {
        for size in Fraction::ALL {
            snap(side, size, cx);
        }
    }
}

fn press(key: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.run_until_parked();
}

/// Settings lists every shortcut.
fn is_settings(cx: &mut VisualTestContext) -> bool {
    read(cx);
    cx.debug_bounds("shortcuts").is_some()
}

#[gpui_kit::test]
fn it_asks_for_each_size_on_both_sides(cx: &mut TestAppContext) {
    let (_mac, mut cx) = ready(cx);
    let cx = &mut cx;
    assert!(says("Hold Caps Lock, press ←", cx));
    for (side, asks) in [
        (
            Side::Left,
            ["Press ← again", "Press ← again", "Now press →"],
        ),
        (Side::Right, ["Press → again", "Press → again", "Hwyl!"]),
    ] {
        for (size, ask) in Fraction::ALL.into_iter().zip(asks) {
            snap(side, size, cx);
            pass(SECOND, cx);
            assert!(says(ask, cx), "{side:?} {size:?}: {ask}");
        }
    }
    assert!(says("Open Settings", cx));
    assert!(!says("Skip", cx));
    assert!(!is_settings(cx));
}

#[gpui_kit::test]
fn it_asks_for_the_keys_someone_has(cx: &mut TestAppContext) {
    let (_mac, mut cx) = ready(cx);
    let cx = &mut cx;
    let bind = |toml: &str, cx: &mut VisualTestContext| {
        let config = config::parse(toml).unwrap();
        cx.update(|_, cx| cx.set_global::<Config>(config));
    };
    bind("[bindings]\nsnap-left = \"none\"", cx);
    assert!(says("Hold Caps Lock, press →", cx));
    bind(
        "[bindings]\nsnap-left = \"none\"\nsnap-right = \"none\"",
        cx,
    );
    assert!(says("Open Settings", cx));
}

#[gpui_kit::test]
fn return_ends_it_in_settings(cx: &mut TestAppContext) {
    let (_mac, mut cx) = ready(cx);
    let cx = &mut cx;
    // Not before it is over.
    press("enter", cx);
    assert!(!is_settings(cx));
    go_through(cx);
    assert!(!setup::onboarded());
    PERFORMED.take();
    press("enter", cx);
    assert!(setup::onboarded() && !setup::in_progress());
    // Back to where it opened, as settings.
    assert_eq!(PERFORMED.take(), [Action::Restore]);
    assert!(is_settings(cx));
    // Shortcuts are on: they were just used.
    assert!(!says("Shortcuts are on", cx));
    pass(SECOND * 2, cx);
    assert!(is_settings(cx));
    assert!(!says("Hwyl!", cx) && !says("Open Settings", cx));
    assert_eq!(cx.windows().len(), 1);
    // From here on Return is only settings' own.
    press("enter", cx);
    assert!(is_settings(cx));
}

#[gpui_kit::test]
fn permissions_come_first_and_move_on_by_themselves(cx: &mut TestAppContext) {
    let (mac, mut cx) = launch(Accessibility::Off, false, cx);
    let cx = &mut cx;
    for text in [
        "Turn on two permissions",
        "Accessibility — Moves your windows",
        "Allow Accessibility…",
        "Input Monitoring — Sees Caps Lock, and the key you press with it",
        "Allow Input Monitoring…",
        "Nothing you type is saved or sent anywhere.",
    ] {
        assert!(says(text, cx), "{text}");
    }
    mac.allow(Accessibility::Partial, false);
    pass(SECOND, cx);
    assert!(says("Accessibility — On for some apps only", cx));
    mac.allow(Accessibility::AllApps, false);
    pass(SECOND, cx);
    assert!(!says("Allow Accessibility", cx));
    assert!(says("Allow Input Monitoring…", cx));
    mac.allow(Accessibility::AllApps, true);
    for _ in 0..5 {
        pass(SECOND, cx);
    }
    assert!(says("Hold Caps Lock, press ←", cx));
    // One can go again.
    mac.allow(Accessibility::Off, true);
    pass(SECOND, cx);
    assert!(says("Turn on two permissions", cx));
}

#[gpui_kit::test]
fn skipped_with_a_permission_missing_settings_says_so(cx: &mut TestAppContext) {
    let (_mac, mut cx) = launch(Accessibility::AllApps, false, cx);
    let cx = &mut cx;
    read(cx);
    let skip = cx.debug_bounds("skip").unwrap().center();
    cx.simulate_click(skip, Modifiers::default());
    pass(SECOND * 2, cx);
    assert!(is_settings(cx));
    assert!(says("Input Monitoring is off", cx));
    // Settings' from now on, also after a relaunch.
    assert!(setup::onboarded() && setup::in_progress());
    let launch =
        cx.update(|_, cx| readiness::now(cx).at_launch(setup::in_progress(), setup::onboarded()));
    assert_eq!(launch, Launch::Settings);
    // It never moved, so nothing is put back.
    assert_eq!(PERFORMED.take(), []);
}

#[gpui_kit::test]
fn the_menus_settings_comes_back_to_it_until_it_is_over(cx: &mut TestAppContext) {
    let (_mac, mut window) = ready(cx);
    snap(Side::Left, Fraction::Half, &mut window);
    window.deactivate_window();
    cx.update(open_or_settings);
    pass(SECOND * 2, &mut window);
    // The same one, where it was.
    assert!(says("Press ← again", &mut window));
    assert!(!setup::onboarded());
    assert_eq!(cx.windows().len(), 1);

    close(&mut window);
    assert_eq!(cx.windows().len(), 0);
    cx.update(open_or_settings);
    cx.run_until_parked();
    let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
    window.simulate_accessibility_activation();
    assert!(says("Hold Caps Lock, press ←", &mut window));

    go_through(&mut window);
    press("enter", &mut window);
    pass(SECOND * 2, &mut window);
    close(&mut window);
    cx.update(open_or_settings);
    cx.run_until_parked();
    let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
    window.simulate_accessibility_activation();
    assert!(is_settings(&mut window));
}

fn close(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn closing_it_with_everything_on_shows_it_again(cx: &mut TestAppContext) {
    let (_mac, mut window) = ready(cx);
    close(&mut window);
    assert!(!setup::onboarded() && setup::in_progress());
    let launch =
        cx.update(|cx| readiness::now(cx).at_launch(setup::in_progress(), setup::onboarded()));
    assert_eq!(launch, Launch::Onboarding);
}

#[gpui_kit::test]
fn closing_it_before_that_shows_it_again(cx: &mut TestAppContext) {
    let (_mac, mut cx) = launch(Accessibility::Off, true, cx);
    close(&mut cx);
    assert!(!setup::onboarded() && setup::in_progress());
}

/// As macOS does to turn Input Monitoring on.
#[gpui_kit::test]
fn quitting_shows_it_again(cx: &mut TestAppContext) {
    let _open = ready(cx);
    cx.update(|cx| cx.shutdown());
    cx.run_until_parked();
    assert!(!setup::onboarded() && setup::in_progress());
}

#[gpui_kit::test]
fn caps_lock_brings_it_forward_for_the_first_press_only(cx: &mut TestAppContext) {
    let (_mac, mut window) = ready(cx);
    let hold = |cx: &mut TestAppContext| {
        for down in [true, false] {
            cx.update(|cx| held(down, cx));
            cx.run_until_parked();
        }
    };
    window.deactivate_window();
    assert!(!cx.update(|cx| in_front(cx)));
    hold(cx);
    assert!(cx.update(|cx| in_front(cx)));
    snap(Side::Left, Fraction::Half, &mut window);
    window.deactivate_window();
    hold(cx);
    assert!(!cx.update(|cx| in_front(cx)));
}

#[gpui_kit::test]
fn the_water_runs_out_while_settings_comes(cx: &mut TestAppContext) {
    let (_mac, mut cx) = ready(cx);
    let cx = &mut cx;
    go_through(cx);
    pass(SECOND, cx);
    press("enter", cx);
    let drain = cx.update(|_, cx| cx.theme().motion.drain);
    pass(drain / 2, cx);
    let view = cx.update(|_, cx| cx.global::<Open>().view.upgrade().unwrap());
    assert!(!view.read_with(cx, |view, _| view.is_gone()));
    pass(drain, cx);
    assert!(view.read_with(cx, |view, _| view.is_gone()));
}

#[gpui_kit::test]
fn with_reduce_motion_settings_is_there_at_once(cx: &mut TestAppContext) {
    let (_mac, mut cx) = ready(cx);
    let cx = &mut cx;
    cx.update(|_, cx| cx.set_reduce_motion(true));
    go_through(cx);
    press("enter", cx);
    let view = cx.update(|_, cx| cx.global::<Open>().view.upgrade().unwrap());
    assert!(view.read_with(cx, |view, _| view.is_gone()));
    assert!(is_settings(cx));
}

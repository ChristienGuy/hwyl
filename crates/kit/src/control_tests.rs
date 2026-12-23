//! What every control owes the keyboard and screen readers.

use gpui::{
    AnyElement, AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use gpui_base::Root;

use crate::{Button, Key, Keycap, Segmented, Toggle};

type Build = fn() -> AnyElement;

/// Draws one control at the window's top left.
struct Stage(Build);

impl Render for Stage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().items_start().child((self.0)())
    }
}

fn stage(cx: &mut TestAppContext, control: Build) -> &mut VisualTestContext {
    cx.update(crate::init);
    // `Root` moves focus on Tab.
    let (_, cx) = cx.add_window_view(|window, cx| {
        let stage = cx.new(|_| Stage(control));
        Root::new(stage, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx
}

const CONTROLS: [(&str, Build); 3] = [
    ("button", || {
        Button::outline("x").child("Allow…").into_any_element()
    }),
    ("toggle", || {
        Toggle::new("x").label("Launch at login").into_any_element()
    }),
    ("segmented", || {
        Segmented::new("x")
            .label("Theme")
            .option("light")
            .option("dark")
            .into_any_element()
    }),
];

#[gpui::test]
fn focus_ring_is_for_the_keyboard_only(cx: &mut TestAppContext) {
    for (name, control) in CONTROLS {
        let cx = stage(cx, control);
        let ring = |cx: &mut VisualTestContext| cx.debug_bounds("focus-ring").is_some();
        assert!(!ring(cx), "{name}: at rest");
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert!(ring(cx), "{name}: after Tab");
        cx.simulate_click(point(px(8.), px(8.)), Modifiers::default());
        cx.run_until_parked();
        assert!(!ring(cx), "{name}: after a click");
    }
}

fn accessibility_tree(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, _| window.debug_a11y_tree_json())
        .unwrap()
}

/// A label is read by its value on macOS, not by its name.
#[gpui::test]
fn keycap_is_read_by_its_full_name(cx: &mut TestAppContext) {
    let cx = stage(cx, || Keycap::new("x", Key::LEFT).into_any_element());
    let tree = accessibility_tree(cx);
    assert!(tree.contains(r#""value": "Left Arrow""#), "{tree}");
}

#[gpui::test]
fn controls_have_accessible_names(cx: &mut TestAppContext) {
    let names: [&[&str]; 3] = [
        &["Allow…"],
        &["Launch at login"],
        &["Theme", "light", "dark"],
    ];
    for ((control, build), names) in CONTROLS.into_iter().zip(names) {
        let cx = stage(cx, build);
        let tree = accessibility_tree(cx);
        for name in names {
            assert!(tree.contains(name), "{control}: no {name} in {tree}");
        }
    }
}

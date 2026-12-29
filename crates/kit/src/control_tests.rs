//! What every control owes the keyboard and screen readers.

use gpui_kit::base::Root;
use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};

use crate::{
    Button, ButtonSize, Direction, Icon, Key, Keycap, Popover, Segmented, Shortcut, SnapCycle,
    Toast, Toggle,
};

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

/// Every interactive component, with what a screen reader must find in it.
/// `stories/checks.rs` fails when one isn't here.
pub(crate) const CONTROLS: &[(&str, &[&str], Build)] = &[
    ("Button", &["Allow…"], || {
        Button::outline("x").child("Allow…").into_any_element()
    }),
    ("Button", &["App settings, needs approval"], || {
        Button::icon("x", "App settings")
            .warning("needs approval")
            .child(Icon::sliders())
            .into_any_element()
    }),
    ("Popover", &["App settings"], || {
        Popover::new(
            "x",
            Button::icon("button", "App settings").child(Icon::sliders()),
        )
        .into_any_element()
    }),
    ("Toggle", &["Launch at login"], || {
        Toggle::new("x").label("Launch at login").into_any_element()
    }),
    ("Segmented", &["Theme", "light", "dark"], || {
        Segmented::new("x")
            .label("Theme")
            .option("light")
            .option("dark")
            .into_any_element()
    }),
    ("Shortcut", &["Left half shortcut"], || {
        Shortcut::new("x")
            .label("Left half shortcut")
            .child(Keycap::hyper("h"))
            .into_any_element()
    }),
    ("Toast", &["Undo"], || {
        Toast::new("x")
            .child("Moved from Left half")
            .action("Undo", |_, _| {})
            .into_any_element()
    }),
];

#[gpui_kit::test]
fn focus_ring_is_for_the_keyboard_only(cx: &mut TestAppContext) {
    for (name, _, control) in CONTROLS {
        let cx = stage(cx, *control);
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
#[gpui_kit::test]
fn keycap_is_read_by_its_full_name(cx: &mut TestAppContext) {
    let cx = stage(cx, || Keycap::new("x", Key::LEFT).into_any_element());
    let tree = accessibility_tree(cx);
    assert!(tree.contains(r#""value": "Left Arrow""#), "{tree}");
}

/// The dots don't say it, so screen readers are told.
#[gpui_kit::test]
fn snap_cycle_says_to_press_again(cx: &mut TestAppContext) {
    let cx = stage(cx, || {
        SnapCycle::new("x", Direction::Left).into_any_element()
    });
    let tree = accessibility_tree(cx);
    assert!(
        tree.contains(r#""value": "Press again for ⅓, ⅔""#),
        "{tree}"
    );
}

/// Unbound: the dashed cap says so to screen readers too.
#[gpui_kit::test]
fn record_keycap_reads_as_no_shortcut(cx: &mut TestAppContext) {
    let cx = stage(cx, || Keycap::record("x").into_any_element());
    let tree = accessibility_tree(cx);
    assert!(tree.contains(r#""value": "No shortcut""#), "{tree}");
}

/// Return and Space come from `gpui-base`'s `Button`, tested there.
#[gpui_kit::test]
fn shortcut_clicks(cx: &mut TestAppContext) {
    use std::cell::Cell;
    thread_local! {
        static CLICKS: Cell<u32> = const { Cell::new(0) };
    }
    let cx = stage(cx, || {
        Shortcut::new("x")
            .label("Left half shortcut")
            .child(Keycap::hyper("h"))
            .on_click(|_, _, _| CLICKS.set(CLICKS.get() + 1))
            .into_any_element()
    });
    cx.simulate_click(point(px(8.), px(8.)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(CLICKS.get(), 1);
}

#[gpui_kit::test]
fn controls_have_accessible_names(cx: &mut TestAppContext) {
    for (control, names, build) in CONTROLS {
        let cx = stage(cx, *build);
        let tree = accessibility_tree(cx);
        assert!(
            !names.is_empty(),
            "{control}: say what names it should have"
        );
        for name in *names {
            // Ids hold names too.
            let label = format!(r#""label": "{name}""#);
            assert!(tree.contains(&label), "{control}: no {name} in {tree}");
        }
    }
}

/// The dot is drawn, and inside the button's circle, at both sizes.
#[gpui_kit::test]
fn warning_dot_is_inside_its_button(cx: &mut TestAppContext) {
    fn icon(size: ButtonSize) -> Button {
        Button::icon("x", "App settings")
            .size(size)
            .child(Icon::sliders())
    }
    let cx = stage(cx, || icon(ButtonSize::Medium).into_any_element());
    assert_eq!(cx.debug_bounds("button-warning"), None);
    let sizes: [Build; 2] = [
        || {
            icon(ButtonSize::Medium)
                .warning("needs approval")
                .into_any_element()
        },
        || {
            icon(ButtonSize::Small)
                .warning("needs approval")
                .into_any_element()
        },
    ];
    for build in sizes {
        let cx = stage(cx, build);
        let dot = cx.debug_bounds("button-warning").expect("drawn");
        let button = cx.debug_bounds("button-fill").unwrap();
        let from_centre = dot.center() - button.center();
        let reach =
            f32::from(from_centre.x).hypot(from_centre.y.into()) + f32::from(dot.size.width / 2.);
        let radius = f32::from(button.size.width / 2.);
        assert!(reach <= radius - 0.25, "{reach} of {radius}");
    }
}

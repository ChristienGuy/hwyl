//! The settings view: header, a strip while permissions are being set up,
//! and shortcuts grouped Snap / Window / Display.

use std::path::PathBuf;

use geometry::Action;
use gpui_kit::{
    App, Context, Div, FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, div,
    point, px, size,
};
use kit::{ActiveTheme, Theme};

use super::app::update_button;
use super::recorder::Recorder;
use super::shortcuts;
use super::status::{self, InputMonitoringAsked, LoginItem, Strip, update_in_sight};
use super::strip;
use super::toasts::Toasts;
use crate::catalog::ACTIONS;
use crate::config::{self, Config};
use crate::readiness;
use crate::setup;
use crate::updates;

/// Traffic lights' inset from the window's top-left corner: over the drawings
/// (`space.margin`), and centred in [`HEADER`]. They are 14pt tall.
pub const TRAFFIC_LIGHTS: Point<Pixels> = point(px(20.), px(20.));

/// The one line at the top: traffic lights, name and buttons.
const HEADER: Pixels = px(54.);
/// Kept clear for the traffic lights: three, 23pt apart, and a gap.
const LIGHTS_W: Pixels = px(60. + 16.);

/// The window's width. Its height is [`height`].
pub const WIDTH: Pixels = px(580.);

/// From the edge of the settings button to its icon.
const ICON_INSET: Pixels = px(7.);

/// Over the shortcuts, under the header.
const HEADER_GAP: Pixels = px(6.);
/// Over and under the strip.
const STRIP_TOP: Pixels = px(4.);
const STRIP_BOTTOM: Pixels = px(16.);

/// The window's height with this strip under the header: just its content.
pub fn height(strip: Option<&Strip>, t: &Theme) -> Pixels {
    let above = match strip {
        Some(strip) => STRIP_TOP + strip::height(strip) + STRIP_BOTTOM,
        None => HEADER_GAP,
    };
    HEADER + above + shortcuts::height() + t.space.margin
}

pub struct Settings {
    pub(super) login: LoginItem,
    /// A permission was missing at some point while this window was open, or
    /// before a relaunch.
    pub(super) setup: bool,
    /// `setup` may be saved for the next launch: nobody has seen it end.
    pub(super) unseen: bool,
    /// Someone came back to the window after being asked for Input Monitoring.
    pub(super) back: bool,
    pub(super) active: bool,
    /// Snapshot mode pins `login`.
    pub(super) frozen: bool,
    pub(super) recorder: Recorder,
    /// The shortcut the pointer is on.
    pub(super) hovered: Option<Action>,
    /// Of each row's keys, as in [`ACTIONS`].
    pub(super) shortcut_focus: [FocusHandle; ACTIONS.len()],
    /// What [`height`] was when the window last followed it.
    fitted: Pixels,
    /// The pop-over with the app's own settings.
    pub(super) app_open: bool,
    pub(super) toasts: Toasts,
    pub(super) config_path: PathBuf,
    _subscriptions: Vec<Subscription>,
    /// Dropped with the view when the window closes, which stops polling.
    _poll: Task<()>,
}

impl Settings {
    /// How tall to open the window: what [`Self::new`] will find to say.
    pub fn opening_height(cx: &mut App) -> Pixels {
        readiness::check(cx);
        let setup = !readiness::now(cx).missing.is_empty() || setup::in_progress();
        let back = cx.has_global::<InputMonitoringAsked>();
        let strip = Strip::of(readiness::now(cx), setup, back);
        height(strip.as_ref(), cx.theme())
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The answer may be a while old, and someone is about to read it.
        readiness::check(cx);
        let login = LoginItem::read();
        Self::starting_from(login, setup::in_progress(), config::path(), window, cx)
    }

    /// The same, told what would be read from the system.
    pub(super) fn starting_from(
        login: LoginItem,
        setup_in_progress: bool,
        config_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            kit::theme::follow_system(window, cx),
            cx.observe_global::<Config>(|_, cx| cx.notify()),
            updates::observe(cx, |_, cx| cx.notify()),
            readiness::observe(cx, Self::readiness_changed),
            // Coming back may be from System Settings.
            cx.observe_window_activation(window, |this, window, cx| {
                this.active = window.is_window_active();
                if this.active {
                    this.back = cx.has_global::<InputMonitoringAsked>();
                    this.finish_setup(cx);
                    cx.notify();
                }
            }),
        ];
        let toasts = Toasts::new(window, cx);
        let setup = !readiness::now(cx).missing.is_empty() || setup_in_progress;
        let back = cx.has_global::<InputMonitoringAsked>();
        let strip = Strip::of(readiness::now(cx), setup, back);
        Self {
            login,
            setup,
            unseen: setup,
            back,
            active: window.is_window_active(),
            frozen: false,
            recorder: Recorder::new(config_path.clone(), toasts.clone(), window, cx),
            hovered: None,
            shortcut_focus: std::array::from_fn(|_| cx.focus_handle()),
            fitted: height(strip.as_ref(), cx.theme()),
            app_open: false,
            toasts,
            config_path,
            _subscriptions: subscriptions,
            _poll: status::poll(cx),
        }
    }
}

pub(super) fn mono(text: impl Into<SharedString>, color: Hsla, t: &Theme) -> Div {
    div()
        .font_family(t.fonts.mono.clone())
        .text_size(t.text.caption)
        .text_color(color)
        .child(text.into())
}

/// Small muted UI-font text (labels, notes, hints).
pub(super) fn muted(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .text_size(t.text.small)
        .text_color(t.colors.text_muted)
        .child(text.into())
}

pub(super) fn column() -> Div {
    div().flex().flex_col()
}

impl Settings {
    /// Makes the window taller or shorter by as much as its content just
    /// became. By, not to: someone may have resized it.
    fn fit(&mut self, window: &mut Window, cx: &App) {
        let height = height(self.strip(cx).as_ref(), cx.theme());
        let by = height - self.fitted;
        self.fitted = height;
        if by != px(0.) && !window.is_fullscreen() {
            let now = window.viewport_size();
            window.resize(size(now.width, now.height + by));
        }
    }

    fn header(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let update = update_in_sight(cx).map(|offer| update_button("update", offer));
        div()
            .h(HEADER)
            .pl(LIGHTS_W)
            .flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.sm)
                    .child(
                        div()
                            .text_size(t.text.display)
                            .text_color(t.colors.coral)
                            .child("✦"),
                    )
                    .child(
                        div()
                            .text_size(t.text.title)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Hwyl"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t.space.sm)
                    .debug_selector(|| "header-buttons".into())
                    // The icon, not its button's edge, lines up with the rows.
                    .mr(-ICON_INSET)
                    // The header is a drag handle, which would take the press.
                    // Kept from the window too, so stop a recording here.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.recorder.press(cx);
                            cx.stop_propagation();
                        }),
                    )
                    .children(update)
                    .child(self.app(cx)),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit(window, cx);
        let t = cx.theme().clone();
        let notice = self.notice(cx);
        let above = if notice.is_some() {
            STRIP_BOTTOM
        } else {
            HEADER_GAP
        };
        let c = t.colors;
        div()
            .id("settings")
            .size_full()
            .bg(c.background)
            .text_color(c.text)
            .font_family(t.fonts.ui.clone())
            .px(t.space.margin)
            .flex()
            .flex_col()
            // A press anywhere stops recording; a row's own click follows.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.recorder.press(cx)),
            )
            .child(
                // The header is the window's drag handle. The app owns
                // titlebar drags (`app_owns_titlebar_drag`), so AppKit won't move it.
                div()
                    .id("titlebar")
                    // Run the strip to the window's side edges so it drags too.
                    .mx(-t.space.margin)
                    .px(t.space.margin)
                    // Owning the drag also stops AppKit's titlebar double-click
                    // (zoom/minimise per System Settings), so forward it.
                    .on_mouse_down(MouseButton::Left, |ev, window, _| {
                        if ev.click_count == 2 {
                            window.titlebar_double_click()
                        } else {
                            window.start_window_move()
                        }
                    })
                    .child(self.header(&t, cx)),
            )
            .children(notice.map(|strip| strip.mt(STRIP_TOP)))
            .child(self.shortcuts(window, cx).mt(above))
    }
}

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
pub(super) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, point};
    use platform::keys::KeyCode;
    use platform::login_item;
    use platform::permissions::Accessibility;
    use platform::updater::Pretend;

    use super::super::SettingsWindow;
    use super::super::recorder::Row;
    use crate::hyper::app_tests::running;
    use crate::readiness::app_tests::{Mac, pass};
    use crate::readiness::{Off, Permission, Readiness};

    use super::*;

    /// Everything granted, and shortcuts on.
    pub const ON: Readiness = Readiness {
        missing: Vec::new(),
        paused: false,
        off: None,
    };
    /// Granted, but they keep failing to start.
    pub const STUCK: Readiness = Readiness {
        missing: Vec::new(),
        paused: false,
        off: Some(Off::Stuck),
    };

    fn missing() -> Readiness {
        Readiness {
            missing: vec![Permission::InputMonitoring],
            off: Some(Off::Missing),
            ..ON
        }
    }

    /// The window with everything granted, shortcuts on and a new version out.
    pub fn open(cx: &mut TestAppContext) -> (Entity<Settings>, &mut VisualTestContext) {
        cx.update(|cx| {
            kit::init(cx);
            cx.set_reduce_motion(true);
            cx.set_global(Config::default());
            updates::force(Some("999.0.0"), cx);
        });
        window(cx)
    }

    fn window(cx: &mut TestAppContext) -> (Entity<Settings>, &mut VisualTestContext) {
        let (view, cx) = live(cx);
        show(&view, ON, cx);
        show_login(&view, login_item::Status::Enabled, cx);
        (view, cx)
    }

    /// Nothing pinned: it checks the permissions as in the app.
    pub fn live(cx: &mut TestAppContext) -> (Entity<Settings>, &mut VisualTestContext) {
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let login = LoginItem {
                status: login_item::Status::Enabled,
                available: true,
            };
            // Never the real config.
            let config = temp_config();
            let settings = cx.new(|cx| Settings::starting_from(login, false, config, window, cx));
            // As once `open` is done: chords come to it.
            cx.set_global(SettingsWindow {
                handle: Some(window.window_handle()),
                view: Some(settings.downgrade()),
                opening: false,
            });
            view = Some(settings.clone());
            gpui_kit::base::Root::new(settings, window, cx)
        });
        cx.update(|window, _| window.activate_window());
        cx.simulate_accessibility_activation();
        (view.unwrap(), cx)
    }

    /// A file of its own, not made yet.
    fn temp_config() -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let name = format!("hwyl-settings-{}-{n}.toml", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    pub fn show(view: &Entity<Settings>, ready: Readiness, cx: &mut VisualTestContext) {
        view.update(cx, |view, cx| {
            readiness::pretend(ready, cx);
            view.force_setup(false, false, cx);
        });
    }

    pub fn show_login(
        view: &Entity<Settings>,
        status: login_item::Status,
        cx: &mut VisualTestContext,
    ) {
        let login = LoginItem {
            status,
            available: true,
        };
        view.update(cx, |view, cx| view.force_login(login, cx));
    }

    fn tells(cx: &mut VisualTestContext) -> bool {
        read(cx).contains(r#""label": "Update""#)
    }

    /// Everything a screen reader finds.
    pub fn read(cx: &mut VisualTestContext) -> String {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, _| window.debug_a11y_tree_json())
            .unwrap()
    }

    #[gpui_kit::test]
    fn the_window_is_as_tall_as_its_content(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let both = Readiness {
            missing: vec![Permission::AccessibilityForAll, Permission::InputMonitoring],
            ..missing()
        };
        let tall = |cx: &mut VisualTestContext| {
            cx.update(|window, _| window.window_bounds().get_bounds().size.height)
        };
        let started = tall(cx);
        let granted = cx.update(|_, cx| height(None, cx.theme()));
        for (ready, setup, back) in [
            (missing(), true, false),
            // Also offers to quit and reopen.
            (missing(), true, true),
            (both, true, false),
            (STUCK, true, false),
            (ON, true, false),
            (ON, false, false),
        ] {
            view.update(cx, |view, cx| {
                readiness::pretend(ready, cx);
                view.force_setup(setup, back, cx);
            });
            read(cx);
            let content = cx.debug_bounds("shortcuts").unwrap().bottom() + px(20.);
            let strip = view.read_with(cx, |view, cx| view.strip(cx));
            let wanted = cx.update(|_, cx| height(strip.as_ref(), cx.theme()));
            assert_eq!(content, wanted, "{strip:?}");
            // By as much, whatever size it had.
            assert_eq!(tall(cx) - started, wanted - granted, "{strip:?}");
            // The test window doesn't tell GPUI by itself.
            let now = cx.update(|window, _| window.window_bounds().get_bounds().size);
            cx.simulate_resize(now);
        }
    }

    #[gpui_kit::test]
    fn a_row_is_pointed_at_by_pointer_or_keyboard(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let pointed_at = |cx: &mut VisualTestContext| -> Vec<Action> {
            read(cx);
            let view = view.clone();
            cx.update(|window, cx| {
                let view = view.read(cx);
                let rows = ACTIONS.iter().enumerate();
                rows.filter(|&(ix, _)| view.pointed_at(ix, window))
                    .map(|(_, info)| info.action)
                    .collect()
            })
        };
        assert_eq!(pointed_at(cx), []);
        for (name, action) in [
            ("snap-left", Action::SnapLeft),
            ("snap-right", Action::SnapRight),
        ] {
            let row = cx.debug_bounds(name).unwrap().center();
            cx.simulate_mouse_move(row, None, Modifiers::default());
            assert_eq!(pointed_at(cx), [action]);
        }
        cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::default());
        assert_eq!(pointed_at(cx), []);
        // Past Update and the settings button.
        for _ in 0..3 {
            cx.simulate_keystrokes("tab");
        }
        assert_eq!(pointed_at(cx), [Action::SnapLeft]);
    }

    #[gpui_kit::test]
    fn a_new_version_waits_until_nothing_is_wrong(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        assert!(tells(cx));
        show(&view, missing(), cx);
        assert!(!tells(cx));
        show(&view, STUCK, cx);
        assert!(!tells(cx));
        show(&view, ON, cx);
        assert!(tells(cx));
    }

    #[gpui_kit::test]
    fn a_revoked_permission_shows_and_stops_a_recording(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        cx.update(|cx| {
            kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let (view, cx) = live(cx);
        record(&view, Action::Centre, cx);
        pass(Duration::from_secs(1), cx);
        assert_eq!(recording(&view, cx), Some(Action::Centre));
        assert!(!read(cx).contains("Accessibility"));

        mac.allow(Accessibility::Partial, true);
        pass(Duration::from_secs(1), cx);
        assert_eq!(mac.keyboard.did(), ["stop", "restore"]);
        assert_eq!(recording(&view, cx), None);
        assert!(cx.debug_bounds("toast").is_some());
        assert!(read(cx).contains("Accessibility isn't on for all apps"));
    }

    #[gpui_kit::test]
    fn no_checks_no_update(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        assert!(tells(cx));
        // As after a launch with a broken config.toml.
        cx.update(|_, cx| cx.global_mut::<Config>().check_for_updates = false);
        assert!(!tells(cx));
    }

    #[gpui_kit::test]
    fn update_opens_the_release(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        // First of the header's buttons. Dragging the window would panic here.
        let buttons = cx.debug_bounds("header-buttons").unwrap();
        let at = point(buttons.left() + px(10.), buttons.center().y);
        cx.simulate_click(at, Modifiers::default());
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/ChristienGuy/hwyl/releases/tag/v999.0.0")
        );
    }

    const PAGE: &str = "https://github.com/ChristienGuy/hwyl/releases/tag/v999.0.0";

    pub fn next(next: Pretend, cx: &mut VisualTestContext) {
        cx.update(|_, cx| updates::pretend_next(next, cx));
        cx.run_until_parked();
    }

    /// In a release build, which has found a version.
    pub fn found(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            if !updates::can_install(cx) {
                updates::pretend(cx);
            }
            updates::pretend_found("999.0.0", cx);
        });
        cx.run_until_parked();
    }

    fn click_update(cx: &mut VisualTestContext) {
        let buttons = cx.debug_bounds("header-buttons").unwrap();
        let at = point(buttons.left() + px(10.), buttons.center().y);
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }

    fn status(cx: &mut VisualTestContext) -> Option<updates::Offer> {
        cx.update(|_, cx| updates::offer(cx))
    }

    /// The nodes with this label.
    pub fn labelled(label: &str, cx: &mut VisualTestContext) -> Vec<serde_json::Value> {
        let tree: serde_json::Value = serde_json::from_str(&read(cx)).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let named = nodes.values().filter(|node| node["aria"]["label"] == label);
        named.cloned().collect()
    }

    /// Whether a screen reader can, which is whether anyone can.
    pub fn can_press(node: &serde_json::Value) -> bool {
        node["aria"]["on_action"].to_string().contains("Click")
    }

    #[gpui_kit::test]
    fn update_installs_and_says_so(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        found(cx);
        assert!(can_press(&labelled("Update", cx)[0]));
        click_update(cx);
        assert_eq!(status(cx), Some(updates::Offer::Updating));
        assert_eq!(cx.opened_url(), None);
        // Also when something goes wrong meanwhile.
        for ready in [ON, missing(), STUCK] {
            show(&view, ready, cx);
            assert!(!tells(cx));
            let updating = labelled("Updating…", cx);
            assert_eq!(updating.len(), 1);
            assert!(!can_press(&updating[0]), "{updating:?}");
        }
    }

    #[gpui_kit::test]
    fn a_failed_update_is_told_once_with_the_page(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        found(cx);
        click_update(cx);
        assert!(!toast(cx));
        next(Pretend::Failed, cx);
        assert!(tells(cx));
        assert!(toast(cx));
        press_action(cx);
        assert_eq!(cx.opened_url().as_deref(), Some(PAGE));
        // Nothing new to tell.
        assert!(!cx.update(|_, cx| updates::failed_untold(cx).is_some()));
        // The button tries again.
        click_update(cx);
        assert_eq!(status(cx), Some(updates::Offer::Updating));
    }

    fn toast(cx: &mut VisualTestContext) -> bool {
        offers("Download", cx)
    }

    /// Whether the open toast has this action.
    fn offers(action: &str, cx: &mut VisualTestContext) -> bool {
        let shown = labelled(action, cx).len() == 1;
        assert!(!shown || cx.debug_bounds("toast").is_some());
        shown
    }

    /// Longer than one toast stays, and its fade.
    fn wait(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(Duration::from_secs(7));
        cx.run_until_parked();
        wait_for_fade(cx);
    }

    fn fail_unseen(cx: &mut VisualTestContext) {
        found(cx);
        cx.deactivate_window();
        cx.update(|_, cx| updates::update(cx));
        next(Pretend::Failed, cx);
    }

    fn look(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_failed_update_outlives_the_next_check(cx: &mut TestAppContext) {
        for automatic in [false, true] {
            let (_, cx) = open(cx);
            cx.update(|_, cx| cx.global_mut::<Config>().update_automatically = automatic);
            fail_unseen(cx);
            found(cx);
            assert!(!toast(cx));
            look(cx);
            assert!(toast(cx), "automatic: {automatic}");
            wait(cx);
            assert!(!toast(cx));
            cx.deactivate_window();
            look(cx);
            assert!(!toast(cx), "told twice");
        }
    }

    #[gpui_kit::test]
    fn trying_again_takes_a_failed_update_away(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        fail_unseen(cx);
        look(cx);
        assert!(toast(cx));
        cx.update(|_, cx| updates::update(cx));
        cx.run_until_parked();
        wait_for_fade(cx);
        assert!(!toast(cx));
    }

    fn wait_for_fade(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_click_on_a_row_takes_a_toast_away_but_not_a_failed_update(cx: &mut TestAppContext) {
        let _hyper = running(cx);
        let (view, cx) = open(cx);
        moved(&view, cx);
        assert!(offers("Undo", cx));
        record(&view, Action::Centre, cx);
        wait_for_fade(cx);
        assert!(cx.debug_bounds("toast").is_none());
        fail_unseen(cx);
        look(cx);
        record(&view, Action::Centre, cx);
        wait_for_fade(cx);
        assert_eq!(recording(&view, cx), Some(Action::Centre));
        assert!(toast(cx));
        std::fs::remove_file(config_path(&view, cx)).unwrap();
    }

    #[gpui_kit::test]
    fn a_failed_update_waits_for_what_undo_has_to_say(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        found(cx);
        cx.update(|_, cx| updates::update(cx));
        moved(&view, cx);
        next(Pretend::Failed, cx);
        let config = config_path(&view, cx);
        std::fs::write(&config, "not toml").unwrap();
        press_action(cx);
        // "Not saved".
        assert!(cx.debug_bounds("toast").is_some());
        assert!(!toast(cx) && !offers("Undo", cx));
        // Off the toast, which waits under the pointer.
        cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::default());
        wait(cx);
        assert!(toast(cx));
        wait(cx);
        assert!(!toast(cx), "told twice");
        std::fs::remove_file(config).unwrap();
    }

    /// Maximise takes Left from Left half.
    fn moved(view: &Entity<Settings>, cx: &mut VisualTestContext) {
        record(view, Action::Maximise, cx);
        view.update(cx, |view, cx| view.recorder.chord(KeyCode::LEFT, cx));
        cx.run_until_parked();
    }

    /// As with Return on the row's keys.
    pub fn record(view: &Entity<Settings>, action: Action, cx: &mut VisualTestContext) {
        let recorder = view.read_with(cx, |view, _| view.recorder.clone());
        cx.update(|window, cx| recorder.click(action, true, window, cx));
        cx.run_until_parked();
    }

    /// The row that is.
    pub fn recording(view: &Entity<Settings>, cx: &mut VisualTestContext) -> Option<Action> {
        view.read_with(cx, |view, cx| {
            let mut actions = ACTIONS.iter().map(|info| info.action);
            actions.find(|&action| matches!(view.recorder.row(action, cx), Row::Recording { .. }))
        })
    }

    pub fn config_path(view: &Entity<Settings>, cx: &mut VisualTestContext) -> PathBuf {
        view.read_with(cx, |view, _| view.config_path.clone())
    }

    /// The toast is over everything, so its button is drawn last.
    pub fn press_action(cx: &mut VisualTestContext) {
        let button = cx.debug_bounds("button-fill").unwrap();
        cx.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_failed_update_is_told_when_settings_opens(cx: &mut TestAppContext) {
        cx.update(|cx| {
            kit::init(cx);
            cx.set_reduce_motion(true);
            cx.set_global(Config::default());
            updates::pretend(cx);
            updates::pretend_found("999.0.0", cx);
            updates::update(cx);
            updates::pretend_next(Pretend::Failed, cx);
        });
        let (_, cx) = window(cx);
        assert!(toast(cx));
        assert!(tells(cx));
        // Closed before it was read: again in the next window.
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        let (_, cx) = window(cx);
        assert!(toast(cx));
    }

    /// As after config.toml is saved: the list is drawn again, unasked.
    #[gpui_kit::test]
    fn the_shortcuts_follow_a_replaced_config(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        // Not `read`, which would draw it whether or not the window asked to be.
        let drawn = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap()
        };
        read(cx);
        assert!(!drawn(cx).contains("Reset"));
        let unbound = config::parse("[bindings]\nmaximise = \"none\"\n").unwrap();
        cx.update(|_, cx| cx.set_global(unbound));
        assert!(drawn(cx).contains("Reset"));
    }

    #[gpui_kit::test]
    fn the_toggle_follows_the_config(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update(cx, |view, cx| view.set_app_open(true, cx));
        read(cx);
        assert_eq!(toggle(cx), "True");
        cx.update(|_, cx| cx.global_mut::<Config>().check_for_updates = false);
        assert_eq!(toggle(cx), "False");
    }

    /// What the toggle says to a screen reader, which is what it shows.
    fn toggle(cx: &mut VisualTestContext) -> serde_json::Value {
        let tree: serde_json::Value = serde_json::from_str(&read(cx)).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let mut named = nodes
            .values()
            .map(|node| &node["aria"])
            .filter(|aria| aria["label"] == "Check for updates");
        named.next().unwrap()["toggled"].clone()
    }
}

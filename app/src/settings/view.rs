//! The settings view: header, a strip while permissions are being set up,
//! and shortcuts grouped Snap / Window / Display.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{
    AnyWindowHandle, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, SharedString, Styled, Subscription, Task, Window, div,
    point, px,
};
use kit::{ActiveTheme, Theme, Toast};

use super::app::{update_button, update_failed};
use super::recorder::{Plain, Recorder};
use super::status::{self, InputMonitoringAsked, LoginItem, update_in_sight};
use crate::config::{self, Config};
use crate::hyper::Recording;
use crate::readiness;
use crate::setup;
use crate::updates;

/// Traffic lights' inset from the window's top-left corner. AppKit sizes its
/// titlebar container to `button height (16pt) + 2 * y`, centring the lights.
pub const TRAFFIC_LIGHTS: Point<Pixels> = point(px(16.), px(12.));

/// Transparent titlebar strip above the header: matches AppKit's container
/// (`16 + 2 * TRAFFIC_LIGHTS.y`) so the header starts just below the lights.
const TITLEBAR: Pixels = px(40.);

/// From the edge of the settings button to its icon.
const ICON_INSET: Pixels = px(7.);

/// The open toast.
#[derive(Clone)]
pub(super) enum Showing {
    Notice(Rc<dyn Fn() -> Toast>),
    /// Stays until it has been read: see `tell_failed_update`.
    FailedUpdate,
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
    /// Snapshot mode pins `login` and the recorder.
    pub(super) frozen: bool,
    pub(super) recorder: Recorder,
    /// The tap records instead of running chords while this is held.
    pub(super) capture: Option<Recording>,
    /// The row a press in the window just stopped recording, so its own
    /// click doesn't start it again.
    pub(super) stopped_by_press: Option<geometry::Action>,
    /// The pop-over with the app's own settings.
    pub(super) app_open: bool,
    /// Set when it opens, a moment after `show`.
    pub(super) showing: Option<Showing>,
    pub(super) config_path: PathBuf,
    /// Clears the saved tint.
    pub(super) untint: Option<Task<()>>,
    /// For the toast layer, which belongs to the window rather than the view.
    window: AnyWindowHandle,
    _subscriptions: Vec<Subscription>,
    /// Dropped with the view when the window closes, which stops polling.
    _poll: Task<()>,
}

impl Settings {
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
        let view = cx.entity().downgrade();
        let this_window = window.window_handle();
        let subscriptions = vec![
            kit::theme::follow_system(window, cx),
            cx.observe_global::<Config>(|_, cx| cx.notify()),
            updates::observe(cx, |this, cx| {
                this.tell_failed_update(cx);
                cx.notify();
            }),
            readiness::observe(cx, Self::readiness_changed),
            // Window blur stops recording. Coming back may be from System Settings.
            cx.observe_window_activation(window, |this, window, cx| {
                this.active = window.is_window_active();
                if this.active {
                    this.back = cx.has_global::<InputMonitoringAsked>();
                    this.finish_setup(cx);
                    this.tell_failed_update(cx);
                    cx.notify();
                } else {
                    this.cancel(cx);
                }
            }),
            // Before key bindings, so Return, Space and Tab are keys to
            // record rather than presses of the focused control.
            cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() != this_window {
                    return;
                }
                let Some(key) = Plain::of(&event.keystroke) else {
                    return;
                };
                let taken = view
                    .update(cx, |this, cx| this.plain(key, cx))
                    .unwrap_or(false);
                if taken {
                    cx.stop_propagation();
                }
            }),
        ];
        let setup = !readiness::now(cx).missing.is_empty() || setup_in_progress;
        let this = Self {
            login,
            setup,
            unseen: setup,
            back: cx.has_global::<InputMonitoringAsked>(),
            active: window.is_window_active(),
            frozen: false,
            recorder: Recorder::default(),
            capture: None,
            stopped_by_press: None,
            app_open: false,
            showing: None,
            config_path,
            untint: None,
            window: this_window,
            _subscriptions: subscriptions,
            _poll: status::poll(cx),
        };
        this.tell_failed_update(cx);
        this
    }

    /// Show the recorder in this state (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_recorder(&mut self, recorder: Recorder, cx: &mut Context<Self>) {
        self.frozen = true;
        self.recorder = recorder;
        self.announce(cx);
        cx.notify();
    }

    /// Shows `toast`, in place of any open one; `None` takes it away, unless it
    /// says that an update failed and nobody has read it.
    pub(super) fn toast(&self, toast: Option<Rc<dyn Fn() -> Toast>>, cx: &mut Context<Self>) {
        if let Some(toast) = toast {
            self.show(Showing::Notice(toast), cx);
            return;
        }
        let window = self.window;
        let view = cx.entity().downgrade();
        cx.defer(move |cx| {
            let unread = view.read_with(cx, |this, cx| {
                matches!(this.showing, Some(Showing::FailedUpdate))
                    && updates::failed_untold(cx).is_some()
            });
            if !unread.unwrap_or(false) {
                let _ = window.update(cx, |_, window, cx| kit::dismiss_toast(window, cx));
            }
        });
    }

    /// After this update, as the window may be mid-update.
    pub(super) fn show(&self, toast: Showing, cx: &mut Context<Self>) {
        let window = self.window;
        let view = cx.entity().downgrade();
        cx.defer(move |cx| {
            let build: Rc<dyn Fn() -> Toast> = match &toast {
                Showing::Notice(build) => build.clone(),
                Showing::FailedUpdate => {
                    // One asked for in the same update came first: after it.
                    let taken = view.read_with(cx, |this, _| {
                        matches!(this.showing, Some(Showing::Notice(_)))
                    });
                    if taken.unwrap_or(false) {
                        return;
                    }
                    let Some(page) = updates::failed_untold(cx).map(str::to_owned) else {
                        return;
                    };
                    Rc::new(move || update_failed(page.clone()))
                }
            };
            let _ = window.update(cx, |_, window, cx| {
                let _ = view.update(cx, |this, _| this.showing = Some(toast));
                kit::show_toast_then(
                    window,
                    cx,
                    move || build(),
                    move |cx| {
                        let _ = view.update(cx, |this, cx| this.toast_gone(cx));
                    },
                );
            });
        });
    }

    fn toast_gone(&mut self, cx: &mut Context<Self>) {
        if let Some(Showing::FailedUpdate) = self.showing.take() {
            updates::told(cx);
        }
        self.tell_failed_update(cx);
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
    fn header(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let update = update_in_sight(cx).map(|offer| update_button("update", offer));
        div()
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
                            this.pressed(cx);
                            cx.stop_propagation();
                        }),
                    )
                    .children(update)
                    .child(self.app(cx)),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let c = t.colors;
        div()
            .id("settings")
            .size_full()
            .bg(c.background)
            .text_color(c.text)
            .font_family(t.fonts.ui.clone())
            .px(t.space.margin)
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(16.))
            // A press anywhere stops recording; a row's own click follows.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.pressed(cx)),
            )
            .child(
                // Titlebar strip + header: the window's drag handle. The app owns
                // titlebar drags (`app_owns_titlebar_drag`), so AppKit won't move it.
                div()
                    .id("titlebar")
                    // Run the strip to the window's side edges so it drags too.
                    .mx(-t.space.margin)
                    .px(t.space.margin)
                    .pt(TITLEBAR)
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
            .children(self.notice(cx))
            .child(self.shortcuts(cx))
    }
}

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
pub(super) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use geometry::Action;
    use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, point};
    use platform::keys::KeyCode;
    use platform::login_item;
    use platform::permissions::Accessibility;
    use platform::updater::Pretend;

    use super::super::recorder::Moved;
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
    fn live(cx: &mut TestAppContext) -> (Entity<Settings>, &mut VisualTestContext) {
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let login = LoginItem {
                status: login_item::Status::Enabled,
                available: true,
            };
            // Never the real config.
            let config = temp_config();
            let settings = cx.new(|cx| Settings::starting_from(login, false, config, window, cx));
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
        view.update(cx, |view, cx| view.clicked(Action::Centre, true, cx));
        let recording =
            |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.recorder.recording.is_some());
        pass(Duration::from_secs(1), cx);
        assert!(recording(cx));
        assert!(!read(cx).contains("Accessibility"));

        mac.allow(Accessibility::Partial, true);
        pass(Duration::from_secs(1), cx);
        assert_eq!(mac.keyboard.did(), ["stop", "restore"]);
        assert!(!recording(cx));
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
            Some("https://github.com/ChristienGuy/homebrew-tap/releases/tag/v999.0.0")
        );
    }

    const PAGE: &str = "https://github.com/ChristienGuy/homebrew-tap/releases/tag/v999.0.0";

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
    fn a_failed_update_is_not_told_once_it_no_longer_matters(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        fail_unseen(cx);
        next(Pretend::Gone, cx);
        look(cx);
        assert!(!toast(cx));
        // Tried again.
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

    /// The click that brings the window forward is often on a row.
    #[gpui_kit::test]
    fn a_click_on_a_row_does_not_lose_a_failed_update(cx: &mut TestAppContext) {
        let _hyper = running(cx);
        let (view, cx) = open(cx);
        fail_unseen(cx);
        look(cx);
        view.update(cx, |view, cx| view.clicked(Action::Centre, true, cx));
        wait_for_fade(cx);
        assert!(view.read_with(cx, |view, _| view.recorder.recording.is_some()));
        assert!(toast(cx));
        wait(cx);
        assert!(!toast(cx));
    }

    #[gpui_kit::test]
    fn a_failed_update_takes_turns_with_other_toasts(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        found(cx);
        cx.update(|_, cx| updates::update(cx));
        moved(&view, cx);
        assert!(offers("Undo", cx));
        next(Pretend::Failed, cx);
        assert!(offers("Undo", cx) && !toast(cx));
        wait(cx);
        assert!(toast(cx) && !offers("Undo", cx));
        // One that comes later goes first.
        moved(&view, cx);
        assert!(offers("Undo", cx) && !toast(cx));
        wait(cx);
        assert!(toast(cx));
        press_action(cx);
        assert_eq!(cx.opened_url().as_deref(), Some(PAGE));
        wait(cx);
        assert!(!toast(cx) && !offers("Undo", cx));
        moved(&view, cx);
        wait(cx);
        assert!(!toast(cx), "told twice");
    }

    #[gpui_kit::test]
    fn a_failed_update_waits_for_what_undo_has_to_say(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        found(cx);
        cx.update(|_, cx| updates::update(cx));
        moved(&view, cx);
        next(Pretend::Failed, cx);
        let config = view.read_with(cx, |view, _| view.config_path.clone());
        std::fs::write(&config, "not toml").unwrap();
        press_action(cx);
        // "Not saved".
        assert!(view.read_with(cx, |view, _| matches!(
            view.showing,
            Some(Showing::Notice(_))
        )));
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

    fn moved(view: &Entity<Settings>, cx: &mut VisualTestContext) {
        let recorder = Recorder {
            moved: Some(Moved {
                to: Action::Maximise,
                from: Action::SnapLeft,
                key: KeyCode::LEFT,
                previous: Some(KeyCode::SPACE),
            }),
            ..Recorder::default()
        };
        view.update(cx, |view, cx| view.force_recorder(recorder, cx));
        cx.run_until_parked();
    }

    /// The toast is over everything, so its button is drawn last.
    fn press_action(cx: &mut VisualTestContext) {
        let button = cx.debug_bounds("button-fill").unwrap();
        cx.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_failed_update_waits_for_someone_to_look(cx: &mut TestAppContext) {
        let (_, cx) = open(cx);
        found(cx);
        click_update(cx);
        cx.deactivate_window();
        next(Pretend::Failed, cx);
        assert!(cx.update(|_, cx| updates::failed_untold(cx).is_some()));
        assert!(!toast(cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert!(toast(cx));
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

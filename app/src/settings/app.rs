//! The app's own settings, in a pop-over behind the header's button.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, InteractiveElement as _, ParentElement as _, Pixels, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, px,
};
use kit::{ActiveTheme as _, Button, ButtonSize, Icon, Popover, Theme, Toggle};
use platform::login_item;

use super::Settings;
use super::shortcuts::not_saved;
use super::view::{column, mono, muted};
use crate::config::{self, Config};

/// Room for a label with a note under it.
const ROW: Pixels = px(44.);

/// Text that a screen reader finds, which GPUI's plain text isn't.
fn label(text: &'static str, t: &Theme) -> Stateful<Div> {
    muted(text, t).id(text).role(Role::Label).aria_value(text)
}

/// `name` on the left; its control goes on the right.
fn row(name: &'static str, note: Option<&'static str>, t: &Theme) -> Div {
    div().flex().items_center().gap(t.space.md).h(ROW).child(
        column()
            .flex_1()
            .child(name)
            .children(note.map(|note| label(note, t))),
    )
}

impl Settings {
    fn set_launch_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(err) = login_item::set_enabled(on) {
            log::error!("launch at login → {on}: {err}");
        }
        // Re-read either way: on error the toggle snaps back to the real state.
        self.status.login = login_item::status();
        log::info!("launch at login: {:?}", self.status.login);
        cx.notify();
    }

    fn set_check_for_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        match config::set_check_for_updates(&config::path(), on) {
            Ok(config) => {
                log::info!("check for updates: {on}");
                // At once, not after the watcher's reload.
                cx.set_global(config);
            }
            Err(err) => {
                log::error!("check for updates → {on} not saved: {err:#}");
                self.toast(Some(Rc::new(not_saved)), cx);
            }
        }
    }

    /// Also stops a recording: the button keeps its press from the window,
    /// where any other press does that.
    pub(super) fn set_app_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.app_open = open;
        if open {
            self.cancel(cx);
        }
        cx.notify();
    }

    /// The button at the header's right, and what it opens.
    pub(super) fn app(&self, cx: &Context<Self>) -> Popover {
        let t = cx.theme();
        let approve = self.status.login == login_item::Status::RequiresApproval;
        let button = Button::icon("app-button", "App settings")
            .child(Icon::sliders())
            .when(approve, |b| b.warning("needs approval"));
        let view = cx.entity();
        Popover::new("app", button)
            .open(self.app_open)
            .on_open_change(move |open, _, cx| {
                view.update(cx, |this, cx| this.set_app_open(open, cx))
            })
            .when(self.app_open, |p| p.children(self.app_rows(approve, t, cx)))
    }

    fn app_rows(&self, approve: bool, t: &Theme, cx: &Context<Self>) -> [Div; 3] {
        let available = self.status.login_available;
        let note = match (approve, available) {
            (true, _) => Some("Needs approval"),
            (_, false) => Some("Only from Hwyl.app"),
            _ => None,
        };
        let view = cx.entity();
        let login = row("Launch at login", note, t)
            .when(approve, |row| {
                row.child(
                    Button::outline("open-login-items")
                        .size(ButtonSize::Small)
                        .child("Allow…")
                        .on_click(|_, _, cx| cx.open_url(login_item::LOGIN_ITEMS_PANE_URL)),
                )
            })
            .child(
                Toggle::new("launch-at-login-toggle")
                    .label("Launch at login")
                    .checked(self.status.login.is_on())
                    .disabled(!available)
                    .on_change(move |on, _, cx| {
                        view.update(cx, |this, cx| this.set_launch_at_login(on, cx))
                    }),
            );

        let view = cx.entity();
        let updates = row("Check for updates", None, t).child(
            Toggle::new("check-for-updates-toggle")
                .label("Check for updates")
                .checked(cx.global::<Config>().check_for_updates)
                .on_change(move |on, _, cx| {
                    view.update(cx, |this, cx| this.set_check_for_updates(on, cx))
                }),
        );

        let version = env!("CARGO_PKG_VERSION");
        let version = row("Version", None, t).child(
            mono(version, t.colors.text_muted, t)
                .id("version")
                .role(Role::Label)
                .aria_value(SharedString::from(format!("Version {version}"))),
        );
        let line = |row: Div| row.border_t_1().border_color(t.colors.border);
        [login, line(updates), line(version)]
    }
}

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use geometry::Action;
    use gpui_kit::{
        Entity, KeyUpEvent, Keystroke, Modifiers, Pixels, Point, TestAppContext, VisualTestContext,
        point, px,
    };

    use super::super::recorder::Recorder;
    use super::super::status::Snapshot;
    use super::super::view::tests::{GRANTED, open, read, show};
    use super::*;
    use crate::hyper::Health;

    /// The settings button is last in the header. Dragging the window would
    /// panic here.
    fn click_button(cx: &mut VisualTestContext) {
        let buttons = cx.debug_bounds("header-buttons").unwrap();
        click(point(buttons.right() - px(10.), buttons.center().y), cx);
    }

    fn click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }

    fn press(key: &'static str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        settle(cx);
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }

    fn is_open(view: &Entity<Settings>, cx: &mut VisualTestContext) -> bool {
        let open = view.read_with(cx, |view, _| view.app_open);
        assert_eq!(open, read(cx).contains("Launch at login"));
        open
    }

    fn record(view: &Entity<Settings>, cx: &mut VisualTestContext) {
        view.update(cx, |view, cx| {
            let recorder = Recorder {
                recording: Some(Action::Centre),
                ..Recorder::default()
            };
            view.force_recorder(recorder, cx);
        });
        cx.run_until_parked();
    }

    fn recording(view: &Entity<Settings>, cx: &mut VisualTestContext) -> bool {
        view.read_with(cx, |view, _| view.recorder.recording.is_some())
    }

    #[gpui_kit::test]
    fn the_rows_and_the_version_are_read_out(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        assert!(!is_open(&view, cx));
        let tree = read(cx);
        assert!(tree.contains(r#""label": "App settings""#), "{tree}");
        assert!(!tree.contains("Version"), "{tree}");
        click_button(cx);
        assert!(is_open(&view, cx));
        let tree = read(cx);
        let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
        for text in ["Check for updates", version] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
        for text in ["approval", "Allow…", "Only from"] {
            assert!(!tree.contains(text), "{text}: {tree}");
        }
    }

    #[gpui_kit::test]
    fn approval_is_asked_for_on_the_button_and_inside(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let status = Snapshot {
            login: login_item::Status::RequiresApproval,
            ..GRANTED
        };
        show(&view, status, Health::On, cx);
        let tree = read(cx);
        assert!(tree.contains("App settings, needs approval"), "{tree}");
        click_button(cx);
        let tree = read(cx);
        for text in ["Needs approval", "Allow…"] {
            assert!(tree.contains(text), "{text}: {tree}");
        }
        // Not from a bundle: nothing to approve.
        let status = Snapshot {
            login: login_item::Status::NotFound,
            login_available: false,
            ..GRANTED
        };
        show(&view, status, Health::On, cx);
        let tree = read(cx);
        assert!(tree.contains("Only from Hwyl.app"), "{tree}");
        assert!(!tree.contains("approval"), "{tree}");
    }

    #[gpui_kit::test]
    fn escape_closes_it_and_leaves_the_window(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        click_button(cx);
        assert!(is_open(&view, cx));
        press("escape", cx);
        assert!(!is_open(&view, cx));
        // The button has focus again.
        press("enter", cx);
        assert!(is_open(&view, cx));
        press("escape", cx);
        press("escape", cx);
        assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
    }

    #[gpui_kit::test]
    fn opening_it_stops_a_recording(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        record(&view, cx);
        assert!(recording(&view, cx));
        click_button(cx);
        assert!(is_open(&view, cx));
        assert!(!recording(&view, cx));
    }

    #[gpui_kit::test]
    fn pressing_update_stops_a_recording(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        record(&view, cx);
        let buttons = cx.debug_bounds("header-buttons").unwrap();
        click(point(buttons.left() + px(10.), buttons.center().y), cx);
        assert!(cx.opened_url().is_some());
        assert!(!recording(&view, cx));
    }

    /// The poll takes "Allow…" away with focus on it.
    #[gpui_kit::test]
    fn escape_still_closes_it_once_approved(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let waiting = Snapshot {
            login: login_item::Status::RequiresApproval,
            ..GRANTED
        };
        show(&view, waiting, Health::On, cx);
        read(cx);
        click_button(cx);
        assert!(read(cx).contains("Allow…"));
        show(&view, GRANTED, Health::On, cx);
        settle(cx);
        assert!(!read(cx).contains("Allow…"));
        press("escape", cx);
        assert!(!is_open(&view, cx));
        press("enter", cx);
        assert!(is_open(&view, cx));
    }

    #[gpui_kit::test]
    fn a_press_outside_closes_it_and_reaches_the_window(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        click_button(cx);
        // Nothing records with it open, but if something did, the press that
        // closes it would stop that too.
        record(&view, cx);
        click(point(px(10.), px(600.)), cx);
        assert!(!is_open(&view, cx));
        assert!(!recording(&view, cx));
    }
}

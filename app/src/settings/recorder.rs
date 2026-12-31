//! Recording a shortcut (HELM-19): what each click and key does while a row
//! records, and everything that follows from it: the file, the tap, the toast
//! and the row's tint.
//!
//! Plain keys, the window losing focus and shortcuts going off are noticed
//! here. The view passes on clicks, `settings::record` passes on Hyper + key
//! from the tap, and neither has anything to do after.

use std::path::PathBuf;
use std::time::Duration;

use geometry::Action;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, Keystroke, ParentElement as _, Subscription, Task,
    WeakEntity, Window,
};
use kit::{Keycap, Toast};
use platform::keys::KeyCode;

use super::shortcuts::key;
use super::toasts::{Toasts, not_saved};
use crate::catalog;
use crate::config::{self, Change, Config, default_key};
use crate::hyper::Recording;
use crate::readiness::{self, Off};

/// How long a saved shortcut's keycaps stay tinted.
const SAVED_TINT: Duration = Duration::from_secs(1);

/// The window's recorder. One row records at a time, and not for longer than
/// this lives.
#[derive(Clone)]
pub(super) struct Recorder(Entity<Driver>);

/// How a row is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Rest,
    /// Waiting for a shortcut.
    Recording {
        /// A plain key was pressed: say that Hyper has to be held.
        hold_hyper: bool,
    },
    /// Just saved: its keycaps are tinted for a moment.
    Saved,
}

/// A row to show (pictures only).
#[cfg(feature = "snapshot")]
#[derive(Clone, Copy)]
pub(super) enum Pretend {
    /// Recording, after a plain key.
    HoldHyper(Action),
    /// It just took this key from the action that has it by default.
    Took(Action, KeyCode),
}

impl Recorder {
    /// Saves to `config_path`.
    pub fn new(config_path: PathBuf, toasts: Toasts, window: &mut Window, cx: &mut App) -> Self {
        Self(cx.new(|cx| Driver::new(config_path, toasts, window, cx)))
    }

    /// Whoever draws by this is drawn again when it changes.
    pub fn row(&self, action: Action, cx: &App) -> Row {
        self.0.read(cx).row(action)
    }

    /// A click on a row's keys: record, or say why not. Nothing if the press that
    /// began it stopped this row; one by keyboard has none.
    pub fn click(&self, action: Action, keyboard: bool, window: &mut Window, cx: &mut App) {
        self.0
            .update(cx, |this, cx| this.click(action, keyboard, window, cx));
    }

    /// A press anywhere in the window, before the click it may become.
    pub fn press(&self, cx: &mut App) {
        self.0.update(cx, |this, cx| this.press(cx));
    }

    /// Something else needs the keys.
    pub fn stop(&self, cx: &mut App) {
        self.0.update(cx, |this, cx| this.stop(cx));
    }

    /// Hyper + `key` from the tap.
    pub fn chord(&self, key: KeyCode, cx: &mut App) {
        self.0.update(cx, |this, cx| this.chord(key, cx));
    }

    /// Back to its default key, taking it from whoever has it.
    pub fn reset(&self, action: Action, cx: &mut App) {
        self.0.update(cx, |this, cx| {
            this.stop(cx);
            this.assign(action, default_key(action), cx);
        });
    }

    #[cfg(feature = "snapshot")]
    pub fn pretend(&self, pretend: Pretend, cx: &mut App) {
        self.0.update(cx, |this, cx| match pretend {
            Pretend::HoldHyper(action) => {
                this.start(action, cx);
                this.plain(Plain::Other, cx);
            }
            Pretend::Took(action, key) => {
                let moved = Moved::by(action, key, &Config::default());
                this.saved = Some((action, Task::ready(())));
                this.announce(moved, cx);
            }
        });
    }
}

/// A plain key (no Hyper) pressed while recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plain {
    /// Cancels.
    Escape,
    /// Unbinds the action.
    Delete,
    /// Anything else: Caps Lock wasn't held.
    Other,
}

impl Plain {
    /// What `keystroke` means while recording; `None` leaves it to the window
    /// (⌘W and ⌘Q still work).
    fn of(keystroke: &Keystroke) -> Option<Self> {
        let m = keystroke.modifiers;
        if m.platform {
            return None;
        }
        let plain = !(m.control || m.alt || m.shift);
        Some(match keystroke.key.as_str() {
            "escape" if plain => Plain::Escape,
            "backspace" if plain => Plain::Delete,
            _ => Plain::Other,
        })
    }
}

/// A key taken from another action, until the next recording or the window
/// closes. The toast offers Undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Moved {
    /// Has the key now.
    to: Action,
    /// Had it, now unbound.
    from: Action,
    key: KeyCode,
    /// `to`'s key before.
    previous: Option<KeyCode>,
}

impl Moved {
    /// What putting `action` on `key` takes, if another action has it.
    fn by(action: Action, key: KeyCode, config: &Config) -> Option<Self> {
        let from = config.action_for(key).filter(|&from| from != action)?;
        Some(Self {
            to: action,
            from,
            key,
            previous: config.key_for(action),
        })
    }
}

/// A row waiting for a shortcut. It holds the tap, so the tap can't be left
/// recording: however this goes away, Hyper + key runs shortcuts again.
struct Waiting {
    action: Action,
    hold_hyper: bool,
    tap: Recording,
}

struct Driver {
    config_path: PathBuf,
    toasts: Toasts,
    waiting: Option<Waiting>,
    /// The row a press in the window just stopped recording, so its own
    /// click doesn't start it again.
    stopped_by_press: Option<Action>,
    /// With what ends its tint.
    saved: Option<(Action, Task<()>)>,
    moved: Option<Moved>,
    _subscriptions: [Subscription; 3],
}

impl Driver {
    fn new(
        config_path: PathBuf,
        toasts: Toasts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let this = cx.weak_entity();
        let this_window = window.window_handle();
        let subscriptions = [
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop(cx);
                }
            }),
            readiness::observe(cx, Self::readiness_changed),
            // Before key bindings, so Return, Space and Tab are keys to
            // record rather than presses of the focused control.
            cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() != this_window {
                    return;
                }
                let Some(key) = Plain::of(&event.keystroke) else {
                    return;
                };
                let taken = this
                    .update(cx, |this, cx| this.plain(key, cx))
                    .unwrap_or(false);
                if taken {
                    cx.stop_propagation();
                }
            }),
        ];
        Self {
            config_path,
            toasts,
            waiting: None,
            stopped_by_press: None,
            saved: None,
            moved: None,
            _subscriptions: subscriptions,
        }
    }

    fn row(&self, action: Action) -> Row {
        match (&self.waiting, &self.saved) {
            (Some(waiting), _) if waiting.action == action => Row::Recording {
                hold_hyper: waiting.hold_hyper,
            },
            (_, Some((saved, _))) if *saved == action => Row::Saved,
            _ => Row::Rest,
        }
    }

    fn click(
        &mut self,
        action: Action,
        keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The press that began this click stopped this row recording.
        let stopped = self.stopped_by_press.take();
        if !keyboard && stopped == Some(action) {
            return;
        }
        if let Some(off) = readiness::now(cx).off {
            self.toasts.show(move || blocked_toast(off), cx);
            return;
        }
        if window.is_window_active() {
            self.start(action, cx);
            return;
        }
        // In the background nothing would stop it. But the click that brings
        // the window forward can get here before GPUI has heard that it did,
        // by a task already queued: look again from one behind it.
        cx.spawn_in(window, async move |this, cx| {
            let _ = this.update_in(cx, |this, window, cx| {
                if window.is_window_active() {
                    this.start(action, cx);
                }
            });
        })
        .detach();
    }

    fn start(&mut self, action: Action, cx: &mut Context<Self>) {
        // From one row to another the tap keeps recording. Starting it again
        // would have the old one's end switch it off.
        let tap = match self.waiting.take() {
            Some(waiting) => waiting.tap,
            None => Recording::start(cx),
        };
        self.waiting = Some(Waiting {
            action,
            hold_hyper: false,
            tap,
        });
        self.saved = None;
        self.moved = None;
        self.toasts.clear(cx);
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.waiting.take().is_some() {
            cx.notify();
        }
    }

    fn press(&mut self, cx: &mut Context<Self>) {
        self.stopped_by_press = self.waiting.as_ref().map(|waiting| waiting.action);
        self.stop(cx);
    }

    /// Paused, or Hyper lost, while a row records: stop, and say why.
    fn readiness_changed(&mut self, cx: &mut Context<Self>) {
        if self.waiting.is_some()
            && let Some(off) = readiness::now(cx).off
        {
            self.stop(cx);
            self.toasts.show(move || blocked_toast(off), cx);
        }
    }

    fn chord(&mut self, key: KeyCode, cx: &mut Context<Self>) {
        // Not in the key table (Hwyl can't name it): keep waiting.
        if key.info().is_none() {
            return;
        }
        if let Some(waiting) = self.waiting.take() {
            self.assign(waiting.action, key, cx);
        }
    }

    /// A plain key; `false` if not recording.
    fn plain(&mut self, key: Plain, cx: &mut Context<Self>) -> bool {
        let Some(waiting) = &mut self.waiting else {
            return false;
        };
        let action = waiting.action;
        match key {
            Plain::Escape => self.stop(cx),
            Plain::Delete => {
                self.stop(cx);
                self.save(&[(action, None)], None, cx);
            }
            Plain::Other => {
                waiting.hold_hyper = true;
                cx.notify();
            }
        }
        true
    }

    /// Puts `action` on `key`, taking it from whoever has it.
    fn assign(&mut self, action: Action, key: KeyCode, cx: &mut Context<Self>) {
        let config = cx.global::<Config>();
        if config.key_for(action) == Some(key) {
            self.moved = None;
            self.tint(action, cx);
            return;
        }
        let moved = Moved::by(action, key, config);
        self.save(&[(action, Some(key))], moved, cx);
    }

    /// Both actions back as they were before the last steal.
    fn undo(&mut self, cx: &mut Context<Self>) {
        // Another recording began since: the toast is fading.
        let Some(moved) = self.moved.take() else {
            return;
        };
        self.stop(cx);
        let back = [(moved.to, moved.previous), (moved.from, Some(moved.key))];
        self.save(&back, None, cx);
    }

    /// Writes `bindings`, in order, and shows how that went. `moved` is what it
    /// takes from another action. A failed write takes nothing.
    fn save(
        &mut self,
        bindings: &[(Action, Option<KeyCode>)],
        moved: Option<Moved>,
        cx: &mut Context<Self>,
    ) {
        self.saved = None;
        self.moved = None;
        cx.notify();
        if let Err(err) = config::save(&self.config_path, Change::Bindings(bindings), cx) {
            log::error!("shortcuts {bindings:?} not saved: {err:#}");
            self.toasts.show(not_saved, cx);
            return;
        }
        log::info!("shortcuts: {bindings:?}");
        if let &[(action, Some(_)), ..] = bindings {
            self.tint(action, cx);
        }
        self.announce(moved, cx);
    }

    /// A steal just written: say so, with Undo. Anything else written takes the
    /// old notice away.
    fn announce(&mut self, moved: Option<Moved>, cx: &mut Context<Self>) {
        self.moved = moved;
        let Some(moved) = moved else {
            self.toasts.clear(cx);
            return;
        };
        let this = cx.weak_entity();
        self.toasts
            .show(move || moved_toast(moved, this.clone()), cx);
    }

    fn tint(&mut self, action: Action, cx: &mut Context<Self>) {
        let end = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVED_TINT).await;
            let _ = this.update(cx, |this, cx| {
                this.saved = None;
                cx.notify();
            });
        });
        self.saved = Some((action, end));
        cx.notify();
    }
}

/// "Moved ✦ ← from Left half", with Undo.
fn moved_toast(moved: Moved, driver: WeakEntity<Driver>) -> Toast {
    Toast::new("moved")
        .child("Moved")
        .child(Keycap::hyper("moved-hyper"))
        .child(Keycap::new("moved-key", key(moved.key)))
        .child(format!("from {}", catalog::info(moved.from).label))
        .action("Undo", move |_, cx| {
            let _ = driver.update(cx, |this, cx| this.undo(cx));
        })
}

/// Why the row can't record: without Hyper, Caps Lock + a key never gets here.
/// Resume when that is all it takes.
fn blocked_toast(off: Off) -> Toast {
    let why = match off {
        Off::Paused => "Can't record while Hwyl is paused",
        // The window's strip says which.
        Off::Missing => "Can't record until Hwyl has its permissions",
        Off::NotStarted | Off::Stuck => "Can't record: Hyper didn't start",
        Off::Disabled => "Can't record: Hyper is off (--no-hyper)",
    };
    Toast::new("blocked")
        .child(why)
        .when(off == Off::Paused, |toast| {
            toast.action("Resume", |_, cx| readiness::set_paused(false, cx))
        })
}

/// Needs GPUI's test window: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use gpui_kit::{Empty, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px};
    use platform::hyper::{Chord, KVK_F18};
    use platform::permissions::Accessibility;

    use super::super::Settings;
    use super::super::view::tests::{config_path, labelled, live, press_action, read, recording};
    use super::*;
    use crate::hyper;
    use crate::readiness::app_tests::{Mac, pass};

    const WAITING: Row = Row::Recording { hold_hyper: false };

    fn named(name: &str) -> KeyCode {
        KeyCode::from_name(name).unwrap()
    }

    /// The settings window as in the app, on a Mac that allows everything: the
    /// tap's chords come to it through the action loop.
    struct Open<'a> {
        mac: Mac,
        view: WeakEntity<Settings>,
        file: PathBuf,
        /// Whether the tap records, as an update asks.
        tap_records: Box<dyn Fn() -> bool>,
        cx: &'a mut VisualTestContext,
    }

    impl Drop for Open<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.file);
        }
    }

    impl<'a> Open<'a> {
        fn new(cx: &'a mut TestAppContext) -> Self {
            Self::with("", cx)
        }

        /// With this in config.toml.
        fn with(text: &str, cx: &'a mut TestAppContext) -> Self {
            let mac = Mac::running(cx);
            cx.update(|cx| {
                kit::init(cx);
                cx.set_reduce_motion(true);
            });
            let tap_records = Box::new(cx.update(|cx| hyper::recording(cx)));
            let (view, cx) = live(cx);
            let file = config_path(&view, cx);
            let view = view.downgrade();
            let mut this = Self {
                mac,
                view,
                file,
                tap_records,
                cx,
            };
            if !text.is_empty() {
                this.replace_config(text);
            }
            this
        }

        /// As an editor does, and the reload after.
        fn replace_config(&mut self, text: &str) {
            std::fs::write(&self.file, text).unwrap();
            let config = config::load(&self.file).unwrap();
            self.cx.update(|_, cx| cx.set_global(config));
            self.cx.run_until_parked();
        }

        fn recorder(&mut self) -> Recorder {
            let view = self.view.upgrade().unwrap();
            view.read_with(self.cx, |view, _| view.recorder.clone())
        }

        fn click_at(&mut self, at: Point<Pixels>) {
            self.cx.simulate_click(at, Modifiers::default());
            self.cx.run_until_parked();
        }

        /// With the mouse, on the row's keys.
        fn click(&mut self, action: &'static str) {
            read(self.cx);
            let keys = self.cx.debug_bounds(action).unwrap();
            self.click_at(point(keys.right() - px(12.), keys.center().y));
        }

        /// Clicked, and now recording.
        fn record(&mut self, action: &'static str) {
            self.click(action);
            assert_eq!(self.row(action), WAITING);
            assert!((self.tap_records)());
        }

        fn press(&mut self, key: &str) {
            self.cx.simulate_keystrokes(key);
            self.cx.run_until_parked();
        }

        /// Caps Lock + `key`, which the tap records.
        fn hyper(&mut self, key: KeyCode) {
            let chord = self.mac.keyboard.press_hyper(key);
            assert_eq!(chord, Some(Chord::Record(key)));
            self.cx.run_until_parked();
        }

        fn row(&mut self, action: &str) -> Row {
            let action = config::parse_action(action).unwrap();
            let recorder = self.recorder();
            self.cx.update(|_, cx| recorder.row(action, cx))
        }

        /// Its key, which the file and the app agree on.
        fn key(&mut self, action: &str) -> Option<KeyCode> {
            let config = self.cx.update(|_, cx| cx.global::<Config>().clone());
            assert_eq!(config::load(&self.file).unwrap(), config);
            config.key_for(config::parse_action(action).unwrap())
        }

        fn unsaved(&self) -> bool {
            !self.file.exists()
        }

        /// Which toast is open.
        fn toast(&mut self) -> Option<&'static str> {
            let shown = read(self.cx);
            ["moved", "blocked", "not-saved"]
                .into_iter()
                .find(|id| shown.contains(&format!(r#""Name(\"{id}\")""#)))
        }

        /// No row records, and nor does the tap.
        fn assert_over(&mut self) {
            let view = self.view.upgrade().unwrap();
            assert_eq!(recording(&view, self.cx), None);
            self.assert_tap_over();
        }

        fn assert_tap_over(&self) {
            assert!(!(self.tap_records)());
            let chord = self.mac.keyboard.press_hyper(named("left"));
            assert!(!matches!(chord, Some(Chord::Record(_))), "{chord:?}");
        }
    }

    #[gpui_kit::test]
    fn a_chord_is_saved_and_tinted_for_a_moment(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        assert!(open.unsaved());
        open.hyper(named("t"));
        open.assert_over();
        assert_eq!(open.key("centre"), Some(named("t")));
        assert_eq!(open.row("centre"), Row::Saved);
        assert_eq!(open.toast(), None);
        // The next one runs it.
        let chord = open.mac.keyboard.press_hyper(named("t"));
        assert_eq!(chord, Some(Chord::Run(named("t"))));
        pass(SAVED_TINT, open.cx);
        assert_eq!(open.row("centre"), Row::Rest);
    }

    #[gpui_kit::test]
    fn its_own_key_is_tinted_with_nothing_to_save(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("snap-left");
        open.hyper(KeyCode::LEFT);
        open.assert_over();
        assert_eq!(open.row("snap-left"), Row::Saved);
        assert_eq!(open.toast(), None);
        assert!(open.unsaved());
    }

    #[gpui_kit::test]
    fn a_key_without_a_name_keeps_it_waiting(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        let mut codes = (0..128).filter(|&code| code != KVK_F18).map(KeyCode);
        let nameless = codes.find(|key| key.info().is_none()).unwrap();
        open.record("centre");
        open.hyper(nameless);
        assert_eq!(open.row("centre"), WAITING);
        assert!((open.tap_records)());
        open.hyper(named("t"));
        open.assert_over();
        assert_eq!(open.key("centre"), Some(named("t")));
    }

    /// One the tap sent just before the recording ended.
    #[gpui_kit::test]
    fn a_late_chord_does_nothing(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.cx.update(|_, cx| super::super::record(named("t"), cx));
        open.assert_over();
        assert_eq!(open.row("centre"), Row::Rest);
        assert_eq!(open.toast(), None);
        assert!(open.unsaved());
    }

    #[gpui_kit::test]
    fn a_taken_key_is_told_and_undo_puts_both_back(cx: &mut TestAppContext) {
        let before = "[bindings]\ncentre = \"none\"\n";
        let mut open = Open::with(before, cx);
        open.record("centre");
        open.hyper(KeyCode::LEFT);
        open.assert_over();
        assert_eq!(open.key("centre"), Some(KeyCode::LEFT));
        assert_eq!(open.key("snap-left"), None);
        assert_eq!(open.row("centre"), Row::Saved);
        assert_eq!(open.toast(), Some("moved"));

        press_action(open.cx);
        open.assert_over();
        assert_eq!(open.key("centre"), None);
        assert_eq!(open.key("snap-left"), Some(KeyCode::LEFT));
        assert_eq!(std::fs::read_to_string(&open.file).unwrap(), before);
        // It has no keycaps to tint.
        assert_eq!(open.row("centre"), Row::Rest);
        assert_eq!(open.toast(), None);
    }

    #[gpui_kit::test]
    fn undo_tints_the_key_it_gives_back(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("maximise");
        open.hyper(KeyCode::LEFT);
        assert_eq!(open.toast(), Some("moved"));
        press_action(open.cx);
        open.assert_over();
        assert_eq!(open.key("maximise"), Some(KeyCode::SPACE));
        assert_eq!(open.key("snap-left"), Some(KeyCode::LEFT));
        assert_eq!(open.row("maximise"), Row::Saved);
        assert_eq!(open.toast(), None);
    }

    #[gpui_kit::test]
    fn the_next_recording_ends_undo(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("maximise");
        open.hyper(KeyCode::LEFT);
        assert_eq!(open.toast(), Some("moved"));
        // On the button as it fades, once the next one has started.
        let undo = open.cx.debug_bounds("button-fill").unwrap().center();
        open.cx.update(|_, cx| cx.set_reduce_motion(false));
        open.record("centre");
        open.click_at(undo);
        // The toast took the click, not the window behind it.
        assert_eq!(open.row("centre"), WAITING);
        assert_eq!(open.key("maximise"), Some(KeyCode::LEFT));
        assert_eq!(open.row("maximise"), Row::Rest);
    }

    #[gpui_kit::test]
    fn escape_cancels(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.press("escape");
        open.assert_over();
        assert_eq!(open.row("centre"), Row::Rest);
        assert_eq!(open.toast(), None);
        assert!(open.unsaved());
    }

    #[gpui_kit::test]
    fn delete_unbinds(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.press("backspace");
        open.assert_over();
        assert_eq!(open.key("centre"), None);
        assert_eq!(open.row("centre"), Row::Rest);
        assert_eq!(open.toast(), None);
    }

    #[gpui_kit::test]
    fn other_keys_ask_for_hyper_and_keep_it_waiting(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        for key in ["t", "enter", "space", "tab", "shift-escape"] {
            open.record("centre");
            // The window's own shortcuts are left alone.
            open.press("cmd-t");
            assert_eq!(open.row("centre"), WAITING);
            open.press(key);
            assert_eq!(open.row("centre"), Row::Recording { hold_hyper: true });
            assert!((open.tap_records)(), "{key}");
            open.press("escape");
            open.assert_over();
        }
        assert!(open.unsaved());
    }

    #[gpui_kit::test]
    fn a_click_on_its_row_or_elsewhere_stops_it(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.click("centre");
        open.assert_over();
        // The click after that is a new one.
        open.record("centre");
        open.click_at(point(px(10.), px(600.)));
        open.assert_over();
        assert_eq!(open.toast(), None);
        assert!(open.unsaved());
        open.record("centre");
    }

    #[gpui_kit::test]
    fn a_click_on_another_row_records_that_one(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.record("restore");
        assert_eq!(open.row("centre"), Row::Rest);
        // With no press before it the tap is handed over.
        let recorder = open.recorder();
        open.cx
            .update(|window, cx| recorder.click(Action::Maximise, true, window, cx));
        assert_eq!(open.row("maximise"), WAITING);
        assert_eq!(open.row("restore"), Row::Rest);
        open.hyper(named("t"));
        open.assert_over();
        assert_eq!(open.key("maximise"), Some(named("t")));
    }

    #[gpui_kit::test]
    fn reset_takes_the_default_back_and_stops_a_recording(cx: &mut TestAppContext) {
        let bindings = "[bindings]\nmaximise = \"t\"\ncentre = \"space\"\n";
        let mut open = Open::with(bindings, cx);
        open.record("restore");
        let recorder = open.recorder();
        open.cx.update(|_, cx| recorder.reset(Action::Maximise, cx));
        open.assert_over();
        assert_eq!(open.key("maximise"), Some(KeyCode::SPACE));
        assert_eq!(open.key("centre"), None);
        assert_eq!(open.row("maximise"), Row::Saved);
        assert_eq!(open.toast(), Some("moved"));
    }

    #[gpui_kit::test]
    fn losing_focus_stops_it(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.cx.deactivate_window();
        open.assert_over();
        assert_eq!(open.row("centre"), Row::Rest);
        assert_eq!(open.toast(), None);
        assert!(open.unsaved());
    }

    /// As an accessibility press or a ⌘-click does, leaving it behind.
    #[gpui_kit::test]
    fn a_click_in_the_background_records_nothing(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.cx.deactivate_window();
        open.click("centre");
        open.assert_over();
        assert_eq!(open.row("centre"), Row::Rest);
        assert_eq!(open.toast(), None);
        assert!(open.unsaved());
    }

    /// The click that brings the window forward, handled before GPUI has heard
    /// that it did.
    #[gpui_kit::test]
    fn a_click_that_activates_the_window_records(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.cx.deactivate_window();
        let recorder = open.recorder();
        open.cx.update(|window, cx| {
            window.activate_window();
            assert!(!window.is_window_active());
            recorder.click(Action::Centre, false, window, cx);
        });
        open.cx.run_until_parked();
        assert_eq!(open.row("centre"), WAITING);
        assert!((open.tap_records)());
    }

    #[gpui_kit::test]
    fn closing_the_window_stops_it(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.cx.update(|window, _| window.remove_window());
        open.cx.run_until_parked();
        assert!(open.view.upgrade().is_none());
        open.assert_tap_over();
        assert!(open.unsaved());
    }

    /// With the window still there, and nothing told to stop.
    #[gpui_kit::test]
    fn dropping_the_view_stops_it(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.cx.update(|window, cx| {
            window.replace_root(cx, |_, _| Empty);
            window.draw(cx).clear(cx);
        });
        open.cx.run_until_parked();
        assert!(open.view.upgrade().is_none());
        open.assert_tap_over();
        assert!(open.unsaved());
    }

    #[gpui_kit::test]
    fn pausing_stops_it_and_offers_to_resume(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.cx.update(|_, cx| readiness::set_paused(true, cx));
        open.cx.run_until_parked();
        open.assert_over();
        assert_eq!(open.toast(), Some("blocked"));
        // Nor does one start.
        open.click("centre");
        open.assert_over();
        assert_eq!(open.toast(), Some("blocked"));
        assert_eq!(labelled("Resume", open.cx).len(), 1);

        press_action(open.cx);
        open.assert_over();
        assert_eq!(open.toast(), None);
        let chord = open.mac.keyboard.press_hyper(KeyCode::LEFT);
        assert_eq!(chord, Some(Chord::Run(KeyCode::LEFT)));
        assert!(open.unsaved());
        open.record("centre");
    }

    #[gpui_kit::test]
    fn a_revoked_permission_stops_it_and_says_so(cx: &mut TestAppContext) {
        for (accessibility, input) in [(Accessibility::Off, true), (Accessibility::AllApps, false)]
        {
            let mut open = Open::new(cx);
            open.record("centre");
            open.mac.allow(accessibility, input);
            pass(Duration::from_secs(1), open.cx);
            open.assert_over();
            assert_eq!(open.toast(), Some("blocked"));
            assert!(labelled("Resume", open.cx).is_empty());
            assert!(open.unsaved());
        }
    }

    #[gpui_kit::test]
    fn a_tap_that_dies_stops_it_and_says_so(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.mac.keyboard.break_tap();
        pass(Duration::from_secs(2), open.cx);
        open.assert_over();
        assert_eq!(open.toast(), Some("blocked"));
        // Also once it is known to be stuck.
        pass(Duration::from_secs(20), open.cx);
        open.cx
            .update(|_, cx| assert_eq!(readiness::now(cx).off, Some(Off::Stuck)));
        assert_eq!(open.toast(), None);
        open.click("centre");
        open.assert_over();
        assert_eq!(open.toast(), Some("blocked"));
        assert!(open.unsaved());
    }

    /// It keeps waiting, and goes by the new one from then on.
    #[gpui_kit::test]
    fn a_replaced_config_does_not_stop_it(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("centre");
        open.replace_config("[bindings]\nrestore = \"t\"\n");
        assert_eq!(open.row("centre"), WAITING);
        assert!((open.tap_records)());
        open.hyper(named("t"));
        open.assert_over();
        assert_eq!(open.key("centre"), Some(named("t")));
        assert_eq!(open.key("restore"), None);
        assert_eq!(open.toast(), Some("moved"));
    }

    #[gpui_kit::test]
    fn a_failed_save_stops_it_and_changes_nothing(cx: &mut TestAppContext) {
        let mut open = Open::with("[bindings]\nmaximise = \"t\"\n", cx);
        let before = open.cx.update(|_, cx| cx.global::<Config>().clone());
        std::fs::write(&open.file, "not toml").unwrap();
        let recorder = open.recorder();
        for way in ["take a key", "unbind", "reset"] {
            open.record("maximise");
            match way {
                "take a key" => open.hyper(KeyCode::LEFT),
                "unbind" => open.press("backspace"),
                _ => open.cx.update(|_, cx| recorder.reset(Action::Maximise, cx)),
            }
            open.assert_over();
            assert_eq!(open.row("maximise"), Row::Rest, "{way}");
            assert_eq!(open.toast(), Some("not-saved"), "{way}");
            let after = open.cx.update(|_, cx| cx.global::<Config>().clone());
            assert_eq!(after, before, "{way}");
        }
        assert_eq!(std::fs::read_to_string(&open.file).unwrap(), "not toml");
    }

    #[gpui_kit::test]
    fn a_failed_undo_leaves_the_key_where_it_is(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        open.record("maximise");
        open.hyper(KeyCode::LEFT);
        assert_eq!(open.toast(), Some("moved"));
        let taken = open.cx.update(|_, cx| cx.global::<Config>().clone());
        std::fs::write(&open.file, "not toml").unwrap();
        press_action(open.cx);
        open.assert_over();
        assert_eq!(open.row("maximise"), Row::Rest);
        assert_eq!(open.toast(), Some("not-saved"));
        let now = open.cx.update(|_, cx| cx.global::<Config>().clone());
        assert_eq!(now, taken);
    }

    /// Unasked, unlike [`read`], which would draw it either way.
    #[gpui_kit::test]
    fn the_row_is_drawn_again_when_it_changes(cx: &mut TestAppContext) {
        let mut open = Open::new(cx);
        read(open.cx);
        let drawn = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, _| window.debug_a11y_tree_json())
        };
        let rest = drawn(open.cx);
        let recorder = open.recorder();
        open.cx
            .update(|window, cx| recorder.click(Action::Centre, true, window, cx));
        // Its keycaps gave way to the prompt.
        let waiting = drawn(open.cx);
        assert_ne!(waiting, rest);
        let key = |key, cx: &mut VisualTestContext| {
            let driver = recorder.0.clone();
            cx.update(|_, cx| driver.update(cx, |driver, cx| driver.plain(key, cx)));
        };
        key(Plain::Other, open.cx);
        let hint = drawn(open.cx);
        assert!(hint != waiting && hint != rest);
        key(Plain::Escape, open.cx);
        let after = drawn(open.cx);
        assert!(after != hint && after != waiting);
    }
}

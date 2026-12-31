//! Whether Hwyl can work, and if not, what is missing: permissions, Pause and
//! Hyper's state as one answer, for the settings window, the menu bar and
//! recording a shortcut.
//!
//! macOS doesn't say when a permission changes, so they are read every
//! [`POLL`], and more often while the settings window calls [`check`]. Everyone
//! gets the answer from the last read, and [`on_change`] when it changes.
//!
//! Hyper never goes by that answer. It is handed each [`Reading`] as it comes
//! from macOS, before anyone else hears of it, and judges for itself.

use std::time::{Duration, Instant};

use gpui_kit::{App, Context, Global, Subscription};
use platform::hyper::Chord;
use platform::permissions::{self, Accessibility};

use crate::hyper::{self, Hyper, POLL};
use crate::permission::{Permission, Reading};

/// Why shortcuts don't run, so Caps Lock is a plain Caps Lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Off {
    /// `--no-hyper`.
    Disabled,
    /// Paused from the menu bar; resuming fixes it.
    Paused,
    /// [`Readiness::missing`] says what.
    Missing,
    /// Permitted, but the tap isn't running, perhaps yet.
    NotStarted,
    /// Permitted, but it keeps failing to start.
    Stuck,
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readiness {
    /// The permissions still to grant, in the order to ask for them. Whatever
    /// else is true: also while paused.
    pub missing: Vec<Permission>,
    /// Also with `--no-hyper`, where it stops only `--action`.
    pub paused: bool,
    /// `None` while shortcuts run.
    pub off: Option<Off>,
}

/// Before [`init`].
static UNKNOWN: Readiness = Readiness {
    missing: Vec::new(),
    paused: false,
    off: Some(Off::Disabled),
};

impl Readiness {
    /// Something needs fixing before shortcuts can run. Pause doesn't.
    pub fn is_wrong(&self) -> bool {
        !self.missing.is_empty() || self.off == Some(Off::Stuck)
    }

    /// Whether to offer to quit and reopen: macOS may not tell a running app
    /// that Input Monitoring was switched on. `back`: someone came back to the
    /// window after being asked for it.
    pub fn offers_reopen(&self, back: bool) -> bool {
        back && self.missing == [Permission::InputMonitoring]
    }
}

/// Apart from [`Engine`], so that only a new answer tells observers.
struct Answer(Readiness);
impl Global for Answer {}

type Read = Box<dyn Fn() -> (Accessibility, bool)>;

/// Hyper, kept in step with the permissions and Pause. Nothing else drives it.
struct Engine {
    /// `None` with `--no-hyper`.
    hyper: Option<Hyper>,
    /// From macOS, or a test.
    read: Read,
    /// When the permissions were last read, and what was missing then.
    last: Instant,
    missing: Vec<Permission>,
    paused: bool,
}
impl Global for Engine {}

impl Engine {
    fn read(&mut self, now: Instant) -> Reading {
        self.last = now;
        let (accessibility, input_monitoring) = (self.read)();
        let reading = Reading::of(accessibility, input_monitoring);
        self.missing = reading.missing().to_vec();
        reading
    }

    /// Without a permission Hyper stops, and gives Caps Lock back.
    fn check(&mut self, now: Instant) {
        let reading = self.read(now);
        if let Some(hyper) = &mut self.hyper {
            hyper.check(self.paused, reading, now);
        }
    }

    /// Gives Caps Lock back at once.
    fn pause(&mut self, now: Instant) {
        self.paused = true;
        if let Some(hyper) = &mut self.hyper {
            hyper.pause(now);
        }
    }

    fn resume(&mut self, now: Instant) {
        self.paused = false;
        let reading = self.read(now);
        if let Some(hyper) = &mut self.hyper
            && let Err(err) = hyper.resume(reading, now)
        {
            log::warn!("hyper not started: {err}");
        }
    }

    fn answer(&self, now: Instant) -> Readiness {
        let off = match &self.hyper {
            None => Some(Off::Disabled),
            Some(_) if self.paused => Some(Off::Paused),
            Some(_) if !self.missing.is_empty() => Some(Off::Missing),
            Some(hyper) if hyper.is_live() => None,
            Some(hyper) if hyper.is_stuck(now) => Some(Off::Stuck),
            Some(_) => Some(Off::NotStarted),
        };
        Readiness {
            missing: self.missing.clone(),
            paused: self.paused,
            off,
        }
    }
}

/// Start Hyper if it's permitted, and keep it and the answer in step with
/// permissions for as long as the app runs. `on_chord` runs on the tap thread.
pub fn init(cx: &mut App, on_chord: impl Fn(Chord) + Send + Sync + 'static) {
    let hyper = hyper::system(cx, on_chord);
    // Neither prompts: settings says why first, then asks on a click.
    let read = || {
        (
            permissions::accessibility(),
            permissions::input_monitoring_granted(),
        )
    };
    start(hyper, Box::new(read), cx);
}

fn start(hyper: Option<Hyper>, read: Read, cx: &mut App) {
    let enabled = hyper.is_some();
    cx.set_global(Engine {
        hyper,
        read,
        last: cx.background_executor().now(),
        missing: Vec::new(),
        paused: false,
    });
    give_back_on_quit(cx);
    drive(cx, Engine::resume);
    if !enabled {
        // Nothing to keep in step: the settings window's checks will do.
        return;
    }
    cx.spawn(async move |cx| {
        let mut wait = POLL;
        loop {
            cx.background_executor().timer(wait).await;
            wait = cx.update(|cx| {
                let due = until_due(cx);
                if !due.is_zero() {
                    return due;
                }
                check(cx);
                // From now, not from the read: a slow check would be due again
                // at once, and never let go of the main thread.
                POLL
            });
        }
    })
    .detach();
}

/// GPUI never drops globals on quit, so `Drop for Hyper` won't run: give Caps
/// Lock back explicitly. macOS says it's quitting for all of these: menu Quit,
/// ⌘Q, logout, `osascript ... quit`, and Sparkle's quit to install an update.
fn give_back_on_quit(cx: &App) {
    cx.on_app_quit(|cx| {
        if let Some(hyper) = &mut cx.global_mut::<Engine>().hyper {
            hyper.pause(Instant::now());
        }
        async {}
    })
    .detach();
}

/// Until the permissions have gone unread for [`POLL`].
fn until_due(cx: &App) -> Duration {
    let last = cx.global::<Engine>().last;
    POLL.saturating_sub(cx.background_executor().now() - last)
}

/// Does `f`, then tells everyone the answer if it is news.
fn drive(cx: &mut App, f: impl FnOnce(&mut Engine, Instant)) {
    if !cx.has_global::<Engine>() {
        // A picture or a test of something else.
        return;
    }
    let at = cx.background_executor().now();
    f(cx.global_mut(), at);
    let answer = cx.global::<Engine>().answer(cx.background_executor().now());
    if *now(cx) != answer {
        cx.set_global(Answer(answer));
    }
}

/// Read the permissions now. Hyper hears of them first.
pub fn check(cx: &mut App) {
    drive(cx, Engine::check);
}

/// Pause gives Caps Lock back at once.
pub fn set_paused(paused: bool, cx: &mut App) {
    log::info!("{}", if paused { "paused" } else { "resumed" });
    drive(
        cx,
        if paused {
            Engine::pause
        } else {
            Engine::resume
        },
    );
}

/// The answer as of the last read.
pub fn now(cx: &App) -> &Readiness {
    cx.try_global::<Answer>()
        .map_or(&UNKNOWN, |answer| &answer.0)
}

/// Call `f` when there is another answer.
pub fn on_change(cx: &mut App, f: impl FnMut(&mut App) + 'static) {
    cx.observe_global::<Answer>(f).detach();
}

/// The same, for as long as a view lives.
pub fn observe<V: 'static>(
    cx: &mut Context<V>,
    f: impl FnMut(&mut V, &mut Context<V>) + 'static,
) -> Subscription {
    cx.observe_global::<Answer>(f)
}

/// Pin the answer (pictures and tests).
#[cfg(any(test, feature = "snapshot"))]
pub fn pretend(answer: Readiness, cx: &mut App) {
    cx.set_global(Answer(answer));
}

#[cfg(test)]
pub mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::TestAppContext;

    use super::*;
    use crate::config::Config;
    use crate::hyper::tests::{Fake, set_up};

    /// A Mac to run on: its permissions, and its keyboard.
    pub struct Mac {
        permissions: Rc<Cell<(Accessibility, bool)>>,
        reads: Rc<Cell<u32>>,
        pub keyboard: Fake,
    }

    impl Mac {
        /// Launched with both permissions, unless `--no-hyper`.
        fn launch(hyper: bool, cx: &mut TestAppContext) -> Self {
            let mac = Self {
                permissions: Rc::new(Cell::new((Accessibility::AllApps, true))),
                reads: Rc::default(),
                keyboard: Fake::default(),
            };
            let (permissions, reads) = (mac.permissions.clone(), mac.reads.clone());
            let read = move || {
                reads.set(reads.get() + 1);
                permissions.get()
            };
            cx.update(|cx| {
                cx.set_global(Config::default());
                let hyper = hyper.then(|| set_up(mac.keyboard.clone(), cx));
                start(hyper, Box::new(read), cx);
            });
            mac
        }

        pub fn running(cx: &mut TestAppContext) -> Self {
            let mac = Self::launch(true, cx);
            assert_eq!(mac.keyboard.did(), ["start", "remap"]);
            assert_eq!(cx.update(|cx| now(cx).off), None);
            mac
        }

        pub fn allow(&self, accessibility: Accessibility, input_monitoring: bool) {
            self.permissions.set((accessibility, input_monitoring));
        }

        /// Reads of the permissions since last asked.
        fn reads(&self) -> u32 {
            self.reads.take()
        }
    }

    pub fn pass(time: Duration, cx: &mut TestAppContext) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    /// Every answer from here on.
    fn heard(cx: &mut TestAppContext) -> Rc<Cell<Vec<Readiness>>> {
        let heard: Rc<Cell<Vec<Readiness>>> = Rc::default();
        let hear = heard.clone();
        cx.update(|cx| {
            on_change(cx, move |cx| {
                let mut answers = hear.take();
                answers.push(now(cx).clone());
                hear.set(answers);
            });
        });
        heard
    }

    fn answer(missing: &[Permission], paused: bool, off: Option<Off>) -> Readiness {
        Readiness {
            missing: missing.to_vec(),
            paused,
            off,
        }
    }

    #[gpui_kit::test]
    fn a_revoked_permission_gives_caps_lock_back_and_is_told_once(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        let heard = heard(cx);
        pass(POLL * 5, cx);
        assert_eq!(heard.take(), []);
        for (accessibility, input, missing) in [
            (Accessibility::AllApps, false, Permission::InputMonitoring),
            (Accessibility::Off, true, Permission::Accessibility),
            (
                Accessibility::Partial,
                true,
                Permission::AccessibilityForAll,
            ),
        ] {
            mac.allow(accessibility, input);
            pass(POLL, cx);
            assert_eq!(mac.keyboard.did(), ["stop", "restore"]);
            pass(POLL * 5, cx);
            assert_eq!(mac.keyboard.did(), [""; 0]);
            assert_eq!(
                heard.take(),
                [answer(&[missing], false, Some(Off::Missing))]
            );

            mac.allow(Accessibility::AllApps, true);
            pass(POLL * 5, cx);
            assert_eq!(mac.keyboard.did(), ["start", "remap"]);
            assert_eq!(heard.take(), [answer(&[], false, None)]);
        }
    }

    #[gpui_kit::test]
    fn a_permission_that_changes_while_paused_is_told(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        let heard = heard(cx);
        cx.update(|cx| set_paused(true, cx));
        assert_eq!(mac.keyboard.did(), ["stop", "restore"]);
        assert_eq!(heard.take(), [answer(&[], true, Some(Off::Paused))]);

        mac.allow(Accessibility::Off, true);
        pass(POLL, cx);
        let missing = [Permission::Accessibility];
        assert_eq!(heard.take(), [answer(&missing, true, Some(Off::Paused))]);
        mac.allow(Accessibility::AllApps, true);
        pass(POLL, cx);
        assert_eq!(heard.take(), [answer(&[], true, Some(Off::Paused))]);
        assert_eq!(mac.keyboard.did(), [""; 0]);
    }

    /// What GPUI does when macOS says the app is quitting, whoever asked.
    #[gpui_kit::test]
    fn quitting_gives_caps_lock_back(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        cx.update(|cx| cx.shutdown());
        assert_eq!(mac.keyboard.did(), ["stop", "restore"]);
    }

    /// The answer still says that nothing is missing.
    #[gpui_kit::test]
    fn resuming_goes_by_macos_and_not_by_the_answer(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        cx.update(|cx| set_paused(true, cx));
        mac.keyboard.did();
        mac.allow(Accessibility::AllApps, false);
        cx.update(|cx| {
            assert!(now(cx).missing.is_empty());
            set_paused(false, cx);
            assert_eq!(now(cx).off, Some(Off::Missing));
        });
        assert_eq!(mac.keyboard.did(), [""; 0]);
    }

    #[gpui_kit::test]
    fn permissions_are_read_every_two_seconds_or_as_often_as_asked(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        // To start with.
        assert_eq!(mac.reads(), 1);
        let seconds = |n: u32, ask: bool, cx: &mut TestAppContext| {
            for _ in 0..n {
                pass(Duration::from_secs(1), cx);
                if ask {
                    cx.update(check);
                }
            }
            mac.reads()
        };
        assert_eq!(seconds(60, false, cx), 30);
        // The settings window is open: nobody else reads.
        assert_eq!(seconds(60, true, cx), 60);
        cx.update(|cx| set_paused(true, cx));
        assert_eq!(seconds(60, false, cx), 30);
    }

    /// Nothing else gets a turn on the main thread during one.
    #[gpui_kit::test]
    fn a_slow_check_is_followed_by_a_wait(cx: &mut TestAppContext) {
        let reads = Rc::new(Cell::new(0));
        let (count, executor) = (reads.clone(), cx.executor());
        cx.update(|cx| {
            cx.set_global(Config::default());
            let hyper = set_up(Fake::default(), cx);
            let read = move || {
                count.set(count.get() + 1);
                assert!(count.get() < 100, "read again at once");
                executor.advance_clock(POLL * 2);
                (Accessibility::AllApps, true)
            };
            start(Some(hyper), Box::new(read), cx);
        });
        cx.run_until_parked();
        let before = reads.get();
        pass(POLL, cx);
        assert_eq!(reads.get(), before + 1);
    }

    #[gpui_kit::test]
    fn without_hyper_only_the_window_reads(cx: &mut TestAppContext) {
        let mac = Mac::launch(false, cx);
        assert_eq!(mac.reads(), 1);
        mac.allow(Accessibility::Partial, true);
        pass(POLL * 5, cx);
        assert_eq!(mac.reads(), 0);
        cx.update(check);
        let missing = [Permission::AccessibilityForAll];
        let off = Some(Off::Disabled);
        cx.update(|cx| assert_eq!(*now(cx), answer(&missing, false, off)));
        cx.update(|cx| set_paused(true, cx));
        cx.update(|cx| assert_eq!(*now(cx), answer(&missing, true, off)));
        assert_eq!(mac.keyboard.did(), [""; 0]);
    }

    #[gpui_kit::test]
    fn failing_to_start_is_told_once_it_has_lasted(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        let heard = heard(cx);
        mac.keyboard.break_tap();
        for _ in 0..10 {
            pass(Duration::from_secs(1), cx);
        }
        assert_eq!(
            heard.take(),
            [
                answer(&[], false, Some(Off::NotStarted)),
                answer(&[], false, Some(Off::Stuck))
            ]
        );
    }
}

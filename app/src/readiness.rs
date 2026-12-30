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

use crate::hyper::{self, POLL};
use crate::onboarding;

/// A permission Hyper and snapping can't work without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    /// Not allowed for all apps. Perhaps for some: macOS doesn't say.
    AccessibilityForAll,
    InputMonitoring,
}

/// What macOS says about the permissions right now. Can't be copied, and Hyper
/// uses it up: a tap can't start or stay on one kept from before.
pub struct Reading(Vec<Permission>);

impl Reading {
    /// Which permissions Hwyl needs, in the order to ask for them.
    fn of(accessibility: Accessibility, input_monitoring: bool) -> Self {
        let accessibility = match accessibility {
            Accessibility::Off => Some(Permission::Accessibility),
            Accessibility::Partial => Some(Permission::AccessibilityForAll),
            Accessibility::AllApps => None,
        };
        let input_monitoring = (!input_monitoring).then_some(Permission::InputMonitoring);
        Self(accessibility.into_iter().chain(input_monitoring).collect())
    }

    pub fn missing(&self) -> &[Permission] {
        &self.0
    }

    #[cfg(test)]
    pub fn fake(missing: &[Permission]) -> Self {
        Self(missing.to_vec())
    }
}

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

    /// What a launch shows. `in_progress`: a permission was missing until the
    /// last launch. `onboarded`: onboarding has been finished or skipped.
    pub fn at_launch(&self, in_progress: bool, onboarded: bool) -> Launch {
        let needs_setup = !self.missing.is_empty() || in_progress;
        if self.off == Some(Off::Disabled) || !needs_setup {
            Launch::Quiet
        } else if onboarded {
            Launch::Settings
        } else {
            Launch::Onboarding
        }
    }
}

/// What a launch shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// Nothing but the menu bar item.
    Quiet,
    /// Which permission is missing, or that shortcuts are on again.
    Settings,
    Onboarding,
}

/// Apart from [`Source`], so that only a new answer tells observers.
struct Answer(Readiness);
impl Global for Answer {}

type Read = Box<dyn Fn() -> (Accessibility, bool)>;

/// Where readings come from: macOS, or a test.
struct Source {
    read: Read,
    last: Instant,
}
impl Global for Source {}

/// Start Hyper if it's permitted, and keep it and the answer in step with
/// permissions for as long as the app runs. `on_chord` runs on the tap thread.
pub fn init(cx: &mut App, on_chord: impl Fn(Chord) + Send + Sync + 'static) {
    hyper::init(cx, on_chord);
    // Neither prompts: settings says why first, then asks on a click.
    let read = || {
        (
            permissions::accessibility(),
            permissions::input_monitoring_granted(),
        )
    };
    start(Box::new(read), cx);
}

/// After Hyper is set up.
fn start(read: Read, cx: &mut App) {
    let last = cx.background_executor().now();
    cx.set_global(Source { read, last });
    resume(cx);
    if hyper::get(cx).is_none() {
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

/// Until the permissions have gone unread for [`POLL`].
fn until_due(cx: &App) -> Duration {
    let last = cx.global::<Source>().last;
    POLL.saturating_sub(cx.background_executor().now() - last)
}

fn read(cx: &mut App) -> Reading {
    let now = cx.background_executor().now();
    let source = cx.global_mut::<Source>();
    source.last = now;
    let (accessibility, input_monitoring) = (source.read)();
    Reading::of(accessibility, input_monitoring)
}

/// Read the permissions now. Hyper first: without one it stops, and gives Caps
/// Lock back.
pub fn check(cx: &mut App) {
    if !cx.has_global::<Source>() {
        // A picture or a test of something else.
        return;
    }
    let reading = read(cx);
    let missing = reading.missing().to_vec();
    let paused = now(cx).paused;
    let at = cx.background_executor().now();
    if let Some(hyper) = hyper::get_mut(cx) {
        hyper.check(paused, reading, at);
    }
    publish(paused, missing, cx);
}

/// Pause gives Caps Lock back at once. Resuming opens settings, or onboarding
/// until it is over, if a permission is missing.
pub fn set_paused(paused: bool, cx: &mut App) {
    log::info!("{}", if paused { "paused" } else { "resumed" });
    if paused {
        let at = cx.background_executor().now();
        if let Some(hyper) = hyper::get_mut(cx) {
            hyper.pause(at);
        }
        let missing = now(cx).missing.clone();
        publish(true, missing, cx);
        return;
    }
    resume(cx);
    if now(cx).off == Some(Off::Missing) {
        // Later: the click may have come from that window.
        cx.defer(onboarding::open_or_settings);
    }
}

fn resume(cx: &mut App) {
    let reading = read(cx);
    let missing = reading.missing().to_vec();
    let at = cx.background_executor().now();
    if let Some(hyper) = hyper::get_mut(cx)
        && let Err(err) = hyper.resume(reading, at)
    {
        log::warn!("hyper not started: {err}");
    }
    publish(false, missing, cx);
}

/// What is now true, to everyone if it is news.
fn publish(paused: bool, missing: Vec<Permission>, cx: &mut App) {
    let off = match hyper::get(cx) {
        None => Some(Off::Disabled),
        Some(_) if paused => Some(Off::Paused),
        Some(_) if !missing.is_empty() => Some(Off::Missing),
        Some(hyper) if hyper.is_live() => None,
        Some(hyper) if hyper.is_stuck(cx.background_executor().now()) => Some(Off::Stuck),
        Some(_) => Some(Off::NotStarted),
    };
    let answer = Readiness {
        missing,
        paused,
        off,
    };
    if *now(cx) != answer {
        cx.set_global(Answer(answer));
    }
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
#[cfg(feature = "snapshot")]
pub fn pretend(answer: Readiness, cx: &mut App) {
    cx.set_global(Answer(answer));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_lists_accessibility_first_and_partial_apart() {
        use Permission::{AccessibilityForAll, InputMonitoring};
        let missing = |accessibility, input| Reading::of(accessibility, input).missing().to_vec();
        assert_eq!(missing(Accessibility::AllApps, true), []);
        assert_eq!(missing(Accessibility::AllApps, false), [InputMonitoring]);
        assert_eq!(
            missing(Accessibility::Off, true),
            [Permission::Accessibility]
        );
        assert_eq!(
            missing(Accessibility::Off, false),
            [Permission::Accessibility, InputMonitoring]
        );
        assert_eq!(missing(Accessibility::Partial, true), [AccessibilityForAll]);
        assert_eq!(
            missing(Accessibility::Partial, false),
            [AccessibilityForAll, InputMonitoring]
        );
    }

    #[test]
    fn launch_opens_onboarding_once_and_settings_from_then_on() {
        let shown = |off, granted: bool, in_progress, onboarded| {
            let missing = if granted {
                Vec::new()
            } else {
                vec![Permission::InputMonitoring]
            };
            let paused = false;
            Readiness {
                missing,
                paused,
                off,
            }
            .at_launch(in_progress, onboarded)
        };
        for (onboarded, wanted) in [(false, Launch::Onboarding), (true, Launch::Settings)] {
            assert_eq!(shown(Some(Off::Missing), false, false, onboarded), wanted);
            assert_eq!(shown(Some(Off::Missing), false, true, onboarded), wanted);
            // Reopened by macOS after the last grant.
            assert_eq!(shown(None, true, true, onboarded), wanted);
            // As on every Mac that had Hwyl before there was onboarding.
            assert_eq!(shown(None, true, false, onboarded), Launch::Quiet);
            // The tap failed for another reason.
            let failed = shown(Some(Off::NotStarted), true, false, onboarded);
            assert_eq!(failed, Launch::Quiet);
            for granted in [false, true] {
                let disabled = shown(Some(Off::Disabled), granted, true, onboarded);
                assert_eq!(disabled, Launch::Quiet);
            }
        }
    }
}

/// Needs GPUI's test app: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
pub mod app_tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::TestAppContext;

    use super::*;
    use crate::config::Config;
    use crate::hyper::app_tests::{Fake, set_up};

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
                if hyper {
                    set_up(mac.keyboard.clone(), cx);
                }
                start(Box::new(read), cx);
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
            })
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

    /// The answer still says that nothing is missing.
    #[gpui_kit::test]
    fn resuming_goes_by_macos_and_not_by_the_answer(cx: &mut TestAppContext) {
        let mac = Mac::running(cx);
        cx.update(|cx| {
            kit::init(cx);
            set_paused(true, cx);
        });
        mac.keyboard.did();
        mac.allow(Accessibility::AllApps, false);
        cx.update(|cx| {
            assert!(now(cx).missing.is_empty());
            set_paused(false, cx);
            assert_eq!(now(cx).off, Some(Off::Missing));
        });
        assert_eq!(mac.keyboard.did(), [""; 0]);
        // Settings says what to do.
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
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
            set_up(Fake::default(), cx);
            let read = move || {
                count.set(count.get() + 1);
                assert!(count.get() < 100, "read again at once");
                executor.advance_clock(POLL * 2);
                (Accessibility::AllApps, true)
            };
            start(Box::new(read), cx);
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

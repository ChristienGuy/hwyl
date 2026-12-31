//! Installs updates with Sparkle, without any of its windows.
//!
//! Sparkle is only in released bundles. Without it [`Updater::start`] is `None`: `cargo run`,
//! tests, storybook and `just bundle`.
//! It is loaded when the app runs, so nothing here needs it to build.
//!
//! What to do when is the pure [`State`]; `Driver` is Sparkle's side of it. Every check goes
//! through Sparkle's silent path: it asks [`State::found`] whether to go on, downloads, checks the
//! signatures, unpacks, and hands over a block that quits, replaces and reopens the app.
//!
//! The app quits as from its menu: Sparkle sends the quit Apple event and waits for as long as
//! that takes, so Caps Lock is given back. Nothing kills it.
//!
//! # Use
//!
//! Main thread only. `on_change` can run inside a call to [`Updater::install`], so it should only
//! signal, as here, and not update GPUI itself:
//!
//! ```ignore
//! let (changed, mut changes) = futures::channel::mpsc::unbounded();
//! let recording = chord_keys.clone();
//! let updater = Updater::start(Options {
//!     switches: Switches {
//!         checks: config.check_for_updates,
//!         automatic: config.update_automatically,
//!     },
//!     not_now: Box::new(move || recording.get().recording),
//!     on_change: Box::new(move || drop(changed.unbounded_send(()))),
//! });
//! // `None`: this build never offers an update.
//! // Some: on each change, show `updater.status()`, and say so if `updater.take_failure()` gives
//! // one. The button calls `updater.install()`, and a changed config `updater.set(switches)`.
//! ```

mod in_use;
mod sparkle;
mod state;

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::{NSBundle, NSTimer, ns_string};

use in_use::Use;
use sparkle::Sparkle;
use state::{Do, End, Phase, State};

/// Out of the way of launching.
const AFTER_LAUNCH: Duration = Duration::from_secs(10);
/// How often to see whether anything is due.
const TICK: Duration = Duration::from_secs(60);

/// What to tell people about a newer version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// None known.
    #[default]
    None,
    Available,
    /// Being installed because they asked. Ends with the app restarting, or in `Failed`.
    Working,
    /// They asked and it didn't work. `install` tries again. The reason is in the log.
    Failed,
}

/// What people choose in settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// Look for updates daily, and show them.
    pub checks: bool,
    /// Install them too, while nobody is using the Mac. Needs `checks`.
    pub automatic: bool,
}

pub struct Options {
    pub switches: Switches,
    /// Whether an automatic restart has to wait. Asked right before one.
    pub not_now: Box<dyn Fn() -> bool>,
    /// `status` or `needs_click` has changed, or there is a failure to take.
    pub on_change: Box<dyn Fn()>,
}

/// What Sparkle might do, for [`Updater::pretend_next`].
#[derive(Clone, Debug)]
pub enum Pretend {
    /// `alone`: it can go in without a click.
    Found {
        version: String,
        alone: bool,
    },
    Installing,
    Ready,
    /// It ended without installing it.
    Failed,
    /// The app was told to quit, and hasn't.
    StillOpen,
    /// There is no update any more.
    Gone,
}

type Install = RcBlock<dyn Fn()>;

struct Inner {
    state: RefCell<State>,
    not_now: Box<dyn Fn() -> bool>,
    on_change: Box<dyn Fn()>,
    /// Unset in a pretend one.
    sparkle: OnceCell<Sparkle>,
    /// How often a pretend one would have asked it to check.
    pretend_checks: Cell<usize>,
    /// Quits, installs and reopens. Can be called again if the app didn't quit.
    install: RefCell<Option<Install>>,
    /// Tests can't wait for this Mac to be unused.
    look: Cell<fn() -> Use>,
}

impl Inner {
    fn act(&self, f: impl FnOnce(&mut State) -> Option<Do>) {
        let seen = || {
            let state = self.state.borrow();
            (state.status, state.failure.clone(), state.needs_click())
        };
        let before = seen();
        // Nothing below is called with the state borrowed: it may come back here.
        let mut action = f(&mut self.state.borrow_mut());
        if action == Some(Do::Check) && !self.start_check() {
            log::warn!("updates: Sparkle is busy");
            let now = SystemTime::now();
            self.state.borrow_mut().finished(End::Failed, now);
            action = None;
        }
        let changed = seen() != before;
        if action == Some(Do::Restart) {
            log::info!("updates: restarting to install");
            // Only queues it: the app quits later.
            let install = self.install.borrow().clone();
            if let Some(install) = install {
                install.call(());
            }
        }
        if changed {
            (self.on_change)();
        }
    }

    /// Whether it is checking now, for real or pretend.
    fn start_check(&self) -> bool {
        let Some(sparkle) = self.sparkle.get() else {
            self.pretend_checks.set(self.pretend_checks.get() + 1);
            return true;
        };
        sparkle.start_check()
    }

    fn tick(&self) {
        let free = self.state.borrow().phase == Phase::Ready
            && self.look.get()().none()
            && !(self.not_now)();
        self.act(|state| state.tick(SystemTime::now(), free));
    }
}

/// Cheap to clone. Lives as long as the app.
#[derive(Clone)]
pub struct Updater(Rc<Inner>);

impl Updater {
    /// `None` where there is no Sparkle to install with, or it can't be used.
    pub fn start(options: Options) -> Option<Self> {
        let bundle = NSBundle::mainBundle();
        if bundle
            .objectForInfoDictionaryKey(ns_string!("SUPublicEDKey"))
            .is_none()
        {
            log::info!("updates: this build can't install them");
            return None;
        }
        let mtm = MainThreadMarker::new().expect("updates: not on the main thread");
        let updater = Self::new(options);
        match Sparkle::load(&bundle, &updater.0, mtm) {
            Ok(sparkle) => {
                let _ = updater.0.sparkle.set(sparkle);
                updater.tick_from_now_on();
                Some(updater)
            }
            Err(err) => {
                log::error!("updates: can't use Sparkle: {err}");
                None
            }
        }
    }

    /// Without Sparkle, for tests and pictures of the app: goes where `pretend_next` says, and
    /// `install` only says that it is working.
    pub fn pretend(on_change: Box<dyn Fn()>) -> Self {
        Self::new(Options {
            switches: Switches::default(),
            not_now: Box::new(|| true),
            on_change,
        })
    }

    /// Has a pretend one get to `next`.
    pub fn pretend_next(&self, next: Pretend) {
        let now = SystemTime::now();
        self.0.act(|state| match next {
            Pretend::Found { version, alone } => {
                if state.found(version, alone) {
                    return None;
                }
                state.finished(End::Fine, now)
            }
            Pretend::Installing => {
                state.installing();
                None
            }
            Pretend::Ready => state.ready(now),
            Pretend::Failed => state.finished(End::Failed, now),
            Pretend::StillOpen => {
                state.failed();
                None
            }
            Pretend::Gone => state.finished(End::NoUpdate, now),
        });
    }

    /// How often a pretend one would have sent a request.
    pub fn pretend_checks(&self) -> usize {
        self.0.pretend_checks.get()
    }

    fn new(options: Options) -> Self {
        Self(Rc::new(Inner {
            state: RefCell::new(State::new(options.switches)),
            not_now: options.not_now,
            on_change: options.on_change,
            sparkle: OnceCell::new(),
            pretend_checks: Cell::new(0),
            install: RefCell::new(None),
            look: Cell::new(Use::now),
        }))
    }

    fn tick_from_now_on(&self) {
        let timer = |after: Duration, repeats: bool| {
            let inner = Rc::downgrade(&self.0);
            let tick = RcBlock::new(move |_| {
                if let Some(inner) = inner.upgrade() {
                    inner.tick();
                }
            });
            // SAFETY: scheduled on this thread, the main one, where `Inner` lives.
            let timer = unsafe {
                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                    after.as_secs_f64(),
                    repeats,
                    &tick,
                )
            };
            // Lets macOS wake up for several things at once.
            timer.setTolerance(after.as_secs_f64() / 5.0);
        };
        timer(AFTER_LAUNCH, false);
        timer(TICK, true);
    }

    pub fn status(&self) -> Status {
        self.0.state.borrow().status
    }

    /// The version of an update they asked for, if it has failed since this was last called.
    pub fn take_failure(&self) -> Option<String> {
        self.0.state.borrow_mut().failure.take()
    }

    /// Whether the update there is only goes in with `install`, even if `automatic`: replacing the
    /// app takes an administrator's password, or the feed isn't signed as it should be.
    pub fn needs_click(&self) -> bool {
        self.0.state.borrow().needs_click()
    }

    /// Installs the update there is, and restarts the app.
    pub fn install(&self) {
        self.0.act(|state| state.install(SystemTime::now()));
    }

    /// For when someone asks the app to restart, whatever for. True: it will, with the update that
    /// is ready or nearly so. False: there is none, nothing was started, and the app has to
    /// restart itself.
    ///
    /// Never quit and reopen the app without asking this. Sparkle's installer sees it quit too, and
    /// replaces it: the old version may open meanwhile, only to be told to quit and stay closed.
    ///
    /// Doesn't ask `not_now` or wait for the Mac to be unused, as `install` doesn't. It fails like
    /// `install`, at once if the installer has died, or after two minutes if the app hasn't quit.
    /// They still want their restart then: call this again.
    ///
    /// An ordinary quit has the same race, but only with someone who opens the app again before the
    /// installer is done. That takes a moment once an update is ready, and seconds just before.
    #[must_use]
    pub fn restart(&self) -> bool {
        let mut restarts = false;
        self.0.act(|state| {
            let action;
            (restarts, action) = state.restart(SystemTime::now());
            action
        });
        restarts
    }

    /// Call it with what is chosen now, whatever changed, if anything.
    ///
    /// `checks` off sends no request, and hides a known update and what a check under way finds.
    /// What they asked for goes on: `install` ends in `Working`, `Failed` or, without the password,
    /// `Available`. On shows a known update again, and checks if the last one was over a day ago.
    ///
    /// `automatic` on also gets an update that is already known. With either off, one that is
    /// already downloading or downloaded still goes in when the app quits.
    pub fn set(&self, switches: Switches) {
        self.0.act(|state| state.set(switches, SystemTime::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_which_never_go_in_by_themselves() {
        let changes = Rc::new(Cell::new(0));
        let count = changes.clone();
        let updater = Updater::pretend(Box::new(move || count.set(count.get() + 1)));
        updater.set(Switches {
            checks: true,
            automatic: true,
        });
        let find = |alone| {
            updater.pretend_next(Pretend::Found {
                version: "2.0.0".to_owned(),
                alone,
            });
            (updater.needs_click(), changes.get())
        };
        assert_eq!(find(true), (false, 1));
        // The same version, but Hwyl was moved to where only an administrator can replace it.
        assert_eq!(find(false), (true, 2));
        assert_eq!(updater.status(), Status::Available);
        assert_eq!(find(true), (false, 3));
        find(false);
        updater.pretend_next(Pretend::Gone);
        assert!(!updater.needs_click());
    }

    /// A pretend one that knows of an update.
    pub fn pretend_found(on_change: impl Fn() + 'static) -> Updater {
        let updater = Updater::pretend(Box::new(on_change));
        updater.set(Switches {
            checks: true,
            automatic: false,
        });
        updater.pretend_next(Pretend::Found {
            version: "2.0.0".to_owned(),
            alone: true,
        });
        updater
    }

    /// An updater without Sparkle, with an update ready. Counts the restarts and changes.
    pub fn ready_one(not_now: &Rc<Cell<bool>>) -> (Updater, Rc<Cell<u32>>, Rc<Cell<u32>>) {
        let count = || {
            let count = Rc::new(Cell::new(0));
            let counted = count.clone();
            (count, move || counted.set(counted.get() + 1))
        };
        let ((restarts, restart), (changes, change)) = (count(), count());
        let not_now = not_now.clone();
        let updater = Updater::new(Options {
            switches: Switches {
                checks: true,
                automatic: true,
            },
            not_now: Box::new(move || not_now.get()),
            on_change: Box::new(change),
        });
        *updater.0.install.borrow_mut() = Some(RcBlock::new(restart));
        updater.0.act(|state| {
            state.check(SystemTime::now());
            state.found("2.0.0".to_owned(), true);
            state.ready(SystemTime::now())
        });
        (updater, restarts, changes)
    }

    #[test]
    fn a_restart_waits_for_the_app_and_for_hyper() {
        const UNUSED: Use = Use {
            untouched: in_use::UNTOUCHED,
            hyper: false,
            screen_on: false,
        };
        let not_now = Rc::new(Cell::new(true));
        let (updater, restarts, _) = ready_one(&not_now);
        updater.0.look.set(|| UNUSED);
        updater.0.tick();
        assert_eq!(restarts.get(), 0);
        not_now.set(false);
        updater.0.look.set(|| Use {
            hyper: true,
            ..UNUSED
        });
        updater.0.tick();
        assert_eq!(restarts.get(), 0);
        updater.0.look.set(|| UNUSED);
        updater.0.tick();
        assert_eq!(restarts.get(), 1);
    }

    #[test]
    fn failing_again_at_once_is_told() {
        let (updater, _, changes) = ready_one(&Rc::default());
        let fail = || {
            updater.0.act(|state| {
                state.install(SystemTime::now());
                state.finished(End::Failed, SystemTime::now())
            });
        };
        fail();
        let before = (updater.status(), changes.get());
        assert_eq!(before.0, Status::Failed);
        assert_eq!(updater.take_failure().as_deref(), Some("2.0.0"));
        assert_eq!(updater.take_failure(), None);
        fail();
        assert_eq!((updater.status(), changes.get()), (before.0, before.1 + 1));
        assert_eq!(updater.take_failure().as_deref(), Some("2.0.0"));
    }

    #[test]
    fn a_pretend_one_tells_of_its_changes() {
        let changes = Rc::new(Cell::new(0));
        let count = changes.clone();
        let updater = pretend_found(move || count.set(count.get() + 1));
        let before = (changes.get(), updater.pretend_checks());
        updater.install();
        assert_eq!(updater.status(), Status::Working);
        let after = (changes.get(), updater.pretend_checks());
        assert_eq!(after, (before.0 + 1, before.1 + 1));
    }

    #[test]
    fn there_is_none_outside_a_release() {
        assert!(
            Updater::start(Options {
                switches: Switches {
                    checks: true,
                    automatic: true,
                },
                not_now: Box::new(|| false),
                on_change: Box::new(|| {}),
            })
            .is_none()
        );
    }
}

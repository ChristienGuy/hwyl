//! Installs updates with Sparkle, without any of its windows (HELM-59).
//!
//! Sparkle is only in released bundles. Without it [`Updater::start`] is `None`, and the app can
//! still link to the release page: `cargo run`, tests, storybook and `just bundle`.
//! It is loaded when the app runs, so nothing here needs it to build.
//!
//! What to do when is the pure [`State`]; [`Driver`] is Sparkle's side of it. Every check goes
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
//! // `None`: keep today's check, and open the release page.
//! // Some: on each change, show `updater.status()`, and say so if `updater.take_failure()` gives
//! // one. The button calls `updater.install()`, and a changed config `updater.set(switches)`.
//! ```

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, SystemTime};

use block2::{DynBlock, RcBlock};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CFBundle, CFDictionary, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::{
    NSArray, NSBundle, NSDictionary, NSError, NSHTTPCookieAcceptPolicy, NSHTTPCookieStorage,
    NSMutableURLRequest, NSObject, NSObjectProtocol, NSString, NSTimer, ns_string,
};

/// Out of the way of launching.
const AFTER_LAUNCH: Duration = Duration::from_secs(10);
/// How often to see whether anything is due.
const TICK: Duration = Duration::from_secs(60);
const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
/// After a failure: at login the network is often not up yet.
const RETRY: Duration = Duration::from_secs(60 * 60);
/// Quitting takes a moment. After this it isn't going to happen.
const QUITTING: Duration = Duration::from_secs(120);
/// No key, click or movement for this long, before restarting unasked.
const UNTOUCHED: Duration = Duration::from_secs(10 * 60);

/// Instead of Sparkle's own, which names the app, its version and Sparkle's.
const USER_AGENT: &str = "update-check";
/// Otherwise it lists the languages set up on this Mac.
const LANGUAGE: &str = "en";

/// What to tell people. The text is the new version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// No update known.
    #[default]
    None,
    Available(String),
    /// Being installed because they asked. Ends with the app restarting, or in `Failed`.
    Working(String),
    /// They asked and it didn't work. `install` tries again. The reason is in the log.
    Failed(String),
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

/// What [`State`] wants done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Check,
    Restart,
}

/// How a check ended, when it didn't end in an update being ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// Done, or stopped because [`State::found`] said so.
    Fine,
    NoUpdate,
    /// They didn't give the administrator password it asked for.
    Canceled,
    Failed,
}

#[derive(Debug, Default)]
struct State {
    switches: Switches,
    status: Status,
    /// The version they asked for that failed, until the app takes it.
    failure: Option<String>,
    /// The newest version Sparkle found, shown or not.
    found: Option<String>,
    /// That one never goes in by itself.
    needs_click: bool,
    /// Between asking Sparkle to check and it being done.
    busy: bool,
    /// They asked for the update.
    wanted: bool,
    /// This check found one, and was told to stop there.
    let_go: bool,
    /// Its installer is at work. From some point on, which Sparkle doesn't tell, that one replaces
    /// the app as soon as it quits. Ends in `ready` or `finished`.
    installing: bool,
    /// Downloaded and checked: only a restart is left. Sparkle also installs it if the app quits.
    /// It doesn't check meanwhile. Ends when its installer does.
    ready: bool,
    /// When the app was last told to restart.
    restarting: Option<SystemTime>,
    /// The last check: when it began, and how long until the next.
    last: Option<(SystemTime, Duration)>,
}

/// An error means the clock was put back: long enough.
fn passed(since: SystemTime, wait: Duration, now: SystemTime) -> bool {
    now.duration_since(since).map_or(true, |past| past >= wait)
}

impl State {
    fn version(&self) -> Option<String> {
        match &self.status {
            Status::None => None,
            Status::Available(v) | Status::Working(v) | Status::Failed(v) => Some(v.clone()),
        }
    }

    /// Shows the update there is, if they want to see it.
    fn tell(&mut self) {
        if self.status == Status::None
            && self.switches.checks
            && let Some(version) = &self.found
        {
            self.status = Status::Available(version.clone());
        }
    }

    fn check(&mut self, now: SystemTime) -> Option<Do> {
        if self.busy || self.ready {
            return None;
        }
        self.busy = true;
        self.let_go = false;
        // Until it has succeeded.
        self.last = Some((now, RETRY));
        Some(Do::Check)
    }

    /// Checks again first, so that it is the newest they get.
    fn install(&mut self, now: SystemTime) -> Option<Do> {
        let version = self.version()?;
        if self.wanted {
            return None;
        }
        self.wanted = true;
        self.status = Status::Working(version);
        if self.ready {
            self.restarting = Some(now);
            return Some(Do::Restart);
        }
        // Busy: goes on in `found`, `ready` or `finished`, wherever the check has got to.
        self.check(now)
    }

    /// They want the app to restart. Whether that has to be left to Sparkle, and is.
    fn restart(&mut self, now: SystemTime) -> (bool, Option<Do>) {
        let Some(version) = &self.found else {
            return (false, None);
        };
        if !self.installing && !self.ready {
            return (false, None);
        }
        self.status = Status::Working(version.clone());
        self.wanted = true;
        self.restarting = Some(now);
        // Installing: goes on in `ready`, or fails.
        (true, self.ready.then_some(Do::Restart))
    }

    /// Sparkle found `version`. Whether to download it. `alone`: it can go in without anybody.
    fn found(&mut self, version: String, alone: bool) -> bool {
        self.found = Some(version.clone());
        self.needs_click = !alone;
        self.installing = false;
        if self.wanted {
            self.status = Status::Working(version);
        } else {
            self.status = Status::None;
            self.tell();
        }
        let go_on = self.wanted || (self.switches.automatic && self.switches.checks && alone);
        self.let_go = !go_on;
        go_on
    }

    fn ready(&mut self, now: SystemTime) -> Option<Do> {
        self.installing = false;
        self.ready = true;
        self.wanted.then(|| {
            self.restarting = Some(now);
            Do::Restart
        })
    }

    /// Whatever Sparkle had ready is gone too: it only ends then if its installer did.
    fn finished(&mut self, end: End, now: SystemTime) -> Option<Do> {
        self.busy = false;
        self.installing = false;
        self.ready = false;
        let restarting = self.restarting.take().is_some();
        if end != End::Failed
            && let Some((_, wait)) = &mut self.last
        {
            *wait = DAILY;
        }
        if self.wanted && self.let_go {
            // They asked after it had stopped, before it was done.
            return self.check(now);
        }
        match (end, self.version()) {
            // Taken back, or already installed by Homebrew.
            (End::NoUpdate, _) => {
                self.found = None;
                self.needs_click = false;
                self.status = Status::None;
            }
            // `restart` said that the app would.
            (End::Canceled, Some(_)) if self.wanted && restarting => self.failed(),
            (End::Canceled, Some(version)) => self.status = Status::Available(version),
            (End::Fine | End::Failed, Some(_)) if self.wanted => self.failed(),
            _ => {}
        }
        self.wanted = false;
        None
    }

    fn failed(&mut self) {
        self.wanted = false;
        if let Some(version) = self.version() {
            self.status = Status::Failed(version.clone());
            self.failure = Some(version);
        }
    }

    /// Every minute. `free`: nobody would notice a restart.
    fn tick(&mut self, now: SystemTime, free: bool) -> Option<Do> {
        if let Some(since) = self.restarting
            && self.wanted
            && passed(since, QUITTING, now)
        {
            self.failed();
        }
        if !self.switches.checks {
            return None;
        }
        if self.ready {
            let waited = self
                .restarting
                .is_none_or(|since| passed(since, RETRY, now));
            if self.switches.automatic && !self.wanted && waited && free {
                self.restarting = Some(now);
                return Some(Do::Restart);
            }
            return None;
        }
        let due = self
            .last
            .is_none_or(|(began, wait)| passed(began, wait, now));
        due.then(|| self.check(now)).flatten()
    }

    fn set(&mut self, switches: Switches, now: SystemTime) -> Option<Do> {
        let was = std::mem::replace(&mut self.switches, switches);
        if switches == was {
            return None;
        }
        if switches.automatic && !was.automatic && self.found.is_some() {
            // Get that one now, not tomorrow.
            self.last = None;
        }
        if switches.checks {
            self.tell();
        } else if was.checks && !self.wanted {
            // Only when switched: what came of an install since then stays.
            self.status = Status::None;
        }
        // Both are set by now, so this begins no check that either rules out.
        self.tick(now, false)
    }
}

/// Who might notice a restart, as far as can be told.
#[derive(Clone, Copy, Debug)]
struct Use {
    /// How long ago the last key, click or movement was.
    untouched: Duration,
    /// Hyper is held.
    hyper: bool,
    /// An app keeps the screen on, as for a film, a call or a presentation.
    screen_on: bool,
}

impl Use {
    fn now() -> Self {
        let untouched = [
            CGEventSourceStateID::HIDSystemState,
            // Also what screen sharing sends.
            CGEventSourceStateID::CombinedSessionState,
        ]
        .into_iter()
        .map(|state| {
            // kCGAnyInputEventType
            CGEventSource::seconds_since_last_event_type(state, CGEventType(u32::MAX))
        })
        .fold(f64::INFINITY, f64::min);
        Self {
            // Not a time: as if just now.
            untouched: Duration::try_from_secs_f64(untouched).unwrap_or_default(),
            hyper: CGEventSource::key_state(
                CGEventSourceStateID::HIDSystemState,
                crate::hyper::KVK_F18,
            ),
            screen_on: screen_kept_on(),
        }
    }

    fn none(self) -> bool {
        self.untouched >= UNTOUCHED && !self.hyper && !self.screen_on
    }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMCopyAssertionsStatus(status: *mut *const CFDictionary) -> i32;
}

fn screen_kept_on() -> bool {
    let mut status = std::ptr::null();
    // SAFETY: IOKit's signature. On success the dictionary is ours to release.
    let status = unsafe {
        if IOPMCopyAssertionsStatus(&mut status) != 0 {
            return true;
        }
        let Some(status) = std::ptr::NonNull::new(status.cast_mut()) else {
            return false;
        };
        CFRetained::from_raw(status)
    };
    // SAFETY: documented as assertion names to counts.
    let status = unsafe { status.cast_unchecked::<CFString, CFNumber>() };
    ["PreventUserIdleDisplaySleep", "NoDisplaySleepAssertion"]
        .iter()
        .filter_map(|name| status.get(&CFString::from_str(name))?.as_i64())
        .any(|count| count > 0)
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

struct Sparkle {
    /// An `SPUUpdater`. It doesn't keep its delegate.
    updater: Retained<AnyObject>,
    _driver: Retained<Driver>,
}

impl Inner {
    fn act(&self, f: impl FnOnce(&mut State) -> Option<Do>) {
        let mut state = self.state.borrow_mut();
        let seen = |state: &State| {
            (
                state.status.clone(),
                state.failure.clone(),
                state.needs_click,
            )
        };
        let before = seen(&state);
        let mut action = f(&mut state);
        if action == Some(Do::Check) && !self.start_check() {
            log::warn!("updates: Sparkle is busy");
            state.finished(End::Failed, SystemTime::now());
            action = None;
        }
        let changed = seen(&state) != before;
        drop(state);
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

    /// Asks Sparkle to check. It answers later, never within this call.
    fn start_check(&self) -> bool {
        let Some(sparkle) = self.sparkle.get() else {
            self.pretend_checks.set(self.pretend_checks.get() + 1);
            return true;
        };
        // SAFETY: SPUUpdater.h. Main thread: `Inner` can't leave it.
        unsafe {
            let busy: bool = msg_send![&*sparkle.updater, sessionInProgress];
            if !busy {
                let _: () = msg_send![&*sparkle.updater, checkForUpdatesInBackground];
            }
            !busy
        }
    }

    fn tick(&self) {
        let free = self.state.borrow().ready && self.look.get()().none() && !(self.not_now)();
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
        match Self::load(&bundle, options, mtm) {
            Ok(updater) => Some(updater),
            Err(err) => {
                log::error!("updates: can't use Sparkle: {err}");
                None
            }
        }
    }

    /// Without Sparkle, for tests and pictures of the app: shows `status`, and `install` only says
    /// that it is working.
    pub fn pretend(status: Status, on_change: Box<dyn Fn()>) -> Self {
        let options = Options {
            switches: Switches::default(),
            not_now: Box::new(|| true),
            on_change,
        };
        let updater = Self::new(options);
        {
            let mut state = updater.0.state.borrow_mut();
            state.status = status;
            state.found = state.version();
        }
        updater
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
                state.installing = true;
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
            state: RefCell::new(State {
                switches: options.switches,
                ..State::default()
            }),
            not_now: options.not_now,
            on_change: options.on_change,
            sparkle: OnceCell::new(),
            pretend_checks: Cell::new(0),
            install: RefCell::new(None),
            look: Cell::new(Use::now),
        }))
    }

    fn load(bundle: &NSBundle, options: Options, mtm: MainThreadMarker) -> Result<Self, String> {
        let frameworks = bundle.privateFrameworksPath().ok_or("no frameworks")?;
        let path = NSString::from_str(&format!("{frameworks}/Sparkle.framework"));
        let framework = NSBundle::bundleWithPath(&path).ok_or("it isn't in the app")?;
        // The hardened runtime refuses one signed by somebody else.
        // SAFETY: Sparkle is made to be loaded like this. It has no constructors of its own to clash.
        unsafe { framework.loadAndReturnError() }.map_err(|err| describe(&err))?;
        let class = AnyClass::get(c"SPUUpdater").ok_or("no SPUUpdater")?;
        let feed = feed_url(bundle).ok_or("no feed")?;
        let needs_password = needs_password().ok_or("can't ask whether it takes a password")?;

        // GitHub could tell this Mac from others by them. Nothing else here uses cookies.
        NSHTTPCookieStorage::sharedHTTPCookieStorage()
            .setCookieAcceptPolicy(NSHTTPCookieAcceptPolicy::Never);

        let updater = Self::new(options);
        let driver = Driver::new(
            Ivars {
                inner: Rc::downgrade(&updater.0),
                feed,
                needs_password,
            },
            mtm,
        );
        // SAFETY: SPUUpdater.h, on the main thread. `driver` has every required method of
        // SPUUserDriver, and those of SPUUpdaterDelegate it wants.
        let sparkle = unsafe {
            let sparkle: Allocated<AnyObject> = msg_send![class, alloc];
            let sparkle: Retained<AnyObject> = msg_send![
                sparkle,
                initWithHostBundle: bundle,
                applicationBundle: bundle,
                userDriver: &*driver,
                delegate: &*driver,
            ];
            let _: () = msg_send![&*sparkle, setUserAgentString: &*NSString::from_str(USER_AGENT)];
            let headers = NSDictionary::from_slices(
                &[ns_string!("Accept-Language")],
                &[&*NSString::from_str(LANGUAGE)],
            );
            let _: () = msg_send![&*sparkle, setHttpHeaders: &*headers];
            let started: Result<(), Retained<NSError>> = msg_send![&*sparkle, startUpdater: _];
            started.map_err(|err| describe(&err))?;
            sparkle
        };
        let _ = updater.0.sparkle.set(Sparkle {
            updater: sparkle,
            _driver: driver,
        });
        updater.tick_from_now_on();
        Ok(updater)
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
        self.0.state.borrow().status.clone()
    }

    /// The version of an update they asked for, if it has failed since this was last called.
    pub fn take_failure(&self) -> Option<String> {
        self.0.state.borrow_mut().failure.take()
    }

    /// Whether the update there is only goes in with `install`, even if `automatic`: replacing the
    /// app takes an administrator's password, or the feed isn't signed as it should be.
    pub fn needs_click(&self) -> bool {
        self.0.state.borrow().needs_click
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

/// With the errors that caused it: Sparkle's own say little.
fn describe(err: &NSError) -> String {
    let mut text = format!("{} ({})", err.localizedDescription(), err.code());
    let mut cause = err.underlyingErrors().firstObject();
    while let Some(err) = cause {
        text += &format!(": {} ({})", err.localizedDescription(), err.code());
        cause = err.underlyingErrors().firstObject();
    }
    text
}

/// SUErrors.h
mod code {
    pub const NO_UPDATE: isize = 1001;
    pub const CANCELED: isize = 4007;
}

/// SPUAppcastSigningValidationStatus.h
const FEED_NOT_SIGNED: isize = 2;

/// SPUUserUpdateState.h
mod choice {
    pub const INSTALL: isize = 1;
    pub const DISMISS: isize = 2;
}

struct Ivars {
    inner: Weak<Inner>,
    feed: Retained<NSString>,
    /// Whether replacing the app takes an administrator.
    needs_password: fn() -> bool,
}

/// From Info.plist: Sparkle would let user defaults replace it.
fn feed_url(bundle: &NSBundle) -> Option<Retained<NSString>> {
    let url = bundle.objectForInfoDictionaryKey(ns_string!("SUFeedURL"))?;
    url.downcast().ok()
}

/// Sparkle's own answer, as it is Sparkle that would stop: SUInstallerLauncher+Private.h.
/// scripts/try-sparkle.m makes sure that a release has it.
fn needs_password() -> Option<fn() -> bool> {
    type Ask = unsafe extern "C" fn(&NSString) -> Bool;
    fn ask() -> Option<Ask> {
        let sparkle = CFBundle::bundle_with_identifier(Some(&CFString::from_static_str(
            "org.sparkle-project.Sparkle",
        )))?;
        let name = CFString::from_static_str("SPUSystemNeedsAuthorizationAccessForBundlePath");
        let ask = sparkle.function_pointer_for_name(Some(&name));
        // SAFETY: its signature in that header. Null is `None`.
        unsafe { std::mem::transmute::<*mut std::ffi::c_void, Option<Ask>>(ask) }
    }
    ask()?;
    Some(|| {
        // SAFETY: as above.
        ask().is_none_or(|ask| unsafe { ask(&NSBundle::mainBundle().bundlePath()) }.as_bool())
    })
}

define_class!(
    /// Sparkle's `SPUUserDriver` and `SPUUpdaterDelegate`. The user driver's methods are only used
    /// for what the silent path can't do: an app that takes an administrator to replace, and a
    /// feed whose signature has been wrong for weeks. See "Lost keys" in docs/releasing.md.
    // SAFETY: NSObject has no subclassing rules, and Driver doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HwylUpdateDriver"]
    #[ivars = Ivars]
    struct Driver;

    unsafe impl NSObjectProtocol for Driver {}

    /// SPUUpdaterDelegate
    impl Driver {
        #[unsafe(method_id(feedURLStringForUpdater:))]
        fn feed(&self, _updater: &AnyObject) -> Retained<NSString> {
            self.ivars().feed.clone()
        }

        /// Nothing about this Mac, even if user defaults turn that on.
        #[unsafe(method_id(allowedSystemProfileKeysForUpdater:))]
        fn profile_keys(&self, _updater: &AnyObject) -> Retained<NSArray<NSString>> {
            NSArray::new()
        }

        /// The headers given to the updater are lost on the way when Sparkle asks first: `show_found`.
        #[unsafe(method(updater:willDownloadUpdate:withRequest:))]
        fn will_download(
            &self,
            _updater: &AnyObject,
            _item: &AnyObject,
            request: &NSMutableURLRequest,
        ) {
            for (header, value) in [("User-Agent", USER_AGENT), ("Accept-Language", LANGUAGE)] {
                request.setValue_forHTTPHeaderField(
                    Some(&NSString::from_str(value)),
                    &NSString::from_str(header),
                );
            }
        }

        #[unsafe(method(updater:shouldProceedWithUpdate:updateCheck:error:))]
        fn should_proceed(
            &self,
            _updater: &AnyObject,
            item: &AnyObject,
            _check: isize,
            error: *mut *mut NSError,
        ) -> Bool {
            let version = version(item);
            log::info!("updates: {version} is out");
            // Told to go on with one of these, it would stop later, to ask. Turned down then, it
            // keeps this version and never looks for a newer one.
            let alone = !(self.ivars().needs_password)() && feed_status(item) != FEED_NOT_SIGNED;
            let mut go_on = false;
            self.act(|state| {
                go_on = state.found(version, alone);
                None
            });
            if !go_on && !error.is_null() {
                // Sparkle doesn't log this one.
                let stop = our_error(code::NO_UPDATE);
                // SAFETY: an autoreleased out-parameter, checked for null.
                unsafe { *error = Retained::autorelease_ptr(stop) };
            }
            go_on.into()
        }

        #[unsafe(method(updater:willExtractUpdate:))]
        fn will_extract(&self, _updater: &AnyObject, _item: &AnyObject) {
            self.act(|state| {
                state.installing = true;
                None
            });
        }

        #[unsafe(method(updater:willInstallUpdateOnQuit:immediateInstallationBlock:))]
        fn ready(
            &self,
            _updater: &AnyObject,
            _item: &AnyObject,
            install: &DynBlock<dyn Fn()>,
        ) -> Bool {
            log::info!("updates: ready to install");
            if let Some(inner) = self.ivars().inner.upgrade() {
                *inner.install.borrow_mut() = Some(install.copy());
            }
            self.act(|state| state.ready(SystemTime::now()));
            // We'll call the block.
            Bool::YES
        }

        #[unsafe(method(updater:didFinishUpdateCycleForUpdateCheck:error:))]
        fn finished(&self, _updater: &AnyObject, _check: isize, error: Option<&NSError>) {
            let end = match error.map(|err| (err, err.code())) {
                None => End::Fine,
                Some((err, code::NO_UPDATE)) if *err.domain() == *ns_string!(OURS) => End::Fine,
                Some((_, code::NO_UPDATE)) => End::NoUpdate,
                Some((_, code::CANCELED)) => End::Canceled,
                Some((err, _)) => {
                    log::error!("updates: {}", describe(err));
                    End::Failed
                }
            };
            if let Some(inner) = self.ivars().inner.upgrade() {
                // Does nothing any more.
                *inner.install.borrow_mut() = None;
            }
            self.act(|state| state.finished(end, SystemTime::now()));
        }
    }

    /// SPUUserDriver
    impl Driver {
        /// Not asked, as `SUEnableAutomaticChecks` is in Info.plist. But without an answer Sparkle
        /// would never check again.
        #[unsafe(method(showUpdatePermissionRequest:reply:))]
        fn permission(&self, _request: &AnyObject, reply: &DynBlock<dyn Fn(*mut AnyObject)>) {
            let Some(class) = AnyClass::get(c"SUUpdatePermissionResponse") else {
                log::error!("updates: no SUUpdatePermissionResponse");
                return;
            };
            // SAFETY: SUUpdatePermissionResponse.h.
            let no: Retained<AnyObject> = unsafe {
                let no: Allocated<AnyObject> = msg_send![class, alloc];
                msg_send![no, initWithAutomaticUpdateChecks: false, sendSystemProfile: false]
            };
            reply.call((Retained::as_ptr(&no).cast_mut(),));
        }

        #[unsafe(method(showUserInitiatedUpdateCheckWithCancellation:))]
        fn checking(&self, _cancel: &DynBlock<dyn Fn()>) {}

        #[unsafe(method(showUpdateFoundWithAppcastItem:state:reply:))]
        fn show_found(
            &self,
            item: &AnyObject,
            _state: &AnyObject,
            reply: &DynBlock<dyn Fn(isize)>,
        ) {
            let version = version(item);
            let mut wanted = false;
            self.act(|state| {
                // Not automatically: this way can ask for a password.
                wanted = state.found(version, false);
                None
            });
            // Turned down, Sparkle keeps what it has downloaded and offers that until the app is
            // opened again. `should_proceed` stops all but one that came to need a password since.
            reply.call((if wanted {
                choice::INSTALL
            } else {
                choice::DISMISS
            },));
        }

        #[unsafe(method(showUpdateReleaseNotesWithDownloadData:))]
        fn release_notes(&self, _data: &AnyObject) {}

        #[unsafe(method(showUpdateReleaseNotesFailedToDownloadWithError:))]
        fn no_release_notes(&self, _error: &NSError) {}

        // `finished` hears of these errors too.
        #[unsafe(method(showUpdateNotFoundWithError:acknowledgement:))]
        fn not_found(&self, _error: &NSError, done: &DynBlock<dyn Fn()>) {
            done.call(());
        }

        #[unsafe(method(showUpdaterError:acknowledgement:))]
        fn failed(&self, _error: &NSError, done: &DynBlock<dyn Fn()>) {
            done.call(());
        }

        #[unsafe(method(showDownloadInitiatedWithCancellation:))]
        fn downloading(&self, _cancel: &DynBlock<dyn Fn()>) {}

        #[unsafe(method(showDownloadDidReceiveExpectedContentLength:))]
        fn download_size(&self, _length: u64) {}

        #[unsafe(method(showDownloadDidReceiveDataOfLength:))]
        fn downloaded(&self, _length: u64) {}

        #[unsafe(method(showDownloadDidStartExtractingUpdate))]
        fn unpacking(&self) {}

        #[unsafe(method(showExtractionReceivedProgress:))]
        fn unpacked(&self, _progress: f64) {}

        #[unsafe(method(showReadyToInstallAndRelaunch:))]
        fn show_ready(&self, reply: &DynBlock<dyn Fn(isize)>) {
            // Only got here because they asked.
            reply.call((choice::INSTALL,));
        }

        #[unsafe(method(showInstallingUpdateWithApplicationTerminated:retryTerminatingApplication:))]
        fn installing(&self, quit: Bool, again: &DynBlock<dyn Fn()>) {
            if quit.as_bool() {
                return;
            }
            // Told to quit just now. If it doesn't, `install` can tell it again.
            if let Some(inner) = self.ivars().inner.upgrade() {
                *inner.install.borrow_mut() = Some(again.copy());
            }
            self.act(|state| {
                state.ready(SystemTime::now());
                None
            });
        }

        #[unsafe(method(showUpdateInstalledAndRelaunched:acknowledgement:))]
        fn installed(&self, _relaunched: Bool, done: &DynBlock<dyn Fn()>) {
            done.call(());
        }

        #[unsafe(method(dismissUpdateInstallation))]
        fn dismiss(&self) {}
    }
);

const OURS: &str = "me.chrisguy.hwyl.updates";

fn our_error(code: isize) -> Retained<NSError> {
    NSError::new(code, ns_string!(OURS))
}

/// Of an `SUAppcastItem`.
fn version(item: &AnyObject) -> String {
    // SAFETY: SUAppcastItem.h: a non-null NSString.
    let version: Retained<NSString> = unsafe { msg_send![item, displayVersionString] };
    version.to_string()
}

/// Of the feed an `SUAppcastItem` came from.
fn feed_status(item: &AnyObject) -> isize {
    // SAFETY: SUAppcastItem.h: an NSInteger enum.
    unsafe { msg_send![item, signingValidationStatus] }
}

impl Driver {
    fn new(ivars: Ivars, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn act(&self, f: impl FnOnce(&mut State) -> Option<Do>) {
        if let Some(inner) = self.ivars().inner.upgrade() {
            inner.act(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use objc2::{AnyThread, ClassType};
    use objc2_foundation::NSUserDefaults;

    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    /// Sparkle, as far as [`State`] knows it, and a clock.
    struct Fake {
        state: State,
        now: SystemTime,
        checks: usize,
        restarts: usize,
    }

    impl Fake {
        fn new(checks: bool, automatic: bool) -> Self {
            Self {
                state: State {
                    switches: Switches { checks, automatic },
                    ..State::default()
                },
                now: SystemTime::now(),
                checks: 0,
                restarts: 0,
            }
        }

        fn did(&mut self, action: Option<Do>) {
            match action {
                Some(Do::Check) => self.checks += 1,
                Some(Do::Restart) => self.restarts += 1,
                None => {}
            }
        }

        fn install(&mut self) {
            let action = self.state.install(self.now);
            self.did(action);
        }

        fn tick(&mut self, after: Duration, free: bool) {
            self.now += after;
            let action = self.state.tick(self.now, free);
            self.did(action);
        }

        fn ready(&mut self) {
            let action = self.state.ready(self.now);
            self.did(action);
        }

        fn finished(&mut self, end: End) {
            let action = self.state.finished(end, self.now);
            self.did(action);
        }

        fn found(&mut self, version: &str) -> bool {
            self.state.found(version.to_owned(), true)
        }

        fn set(&mut self, switches: Switches) {
            let action = self.state.set(switches, self.now);
            self.did(action);
        }

        fn set_checks(&mut self, checks: bool) {
            self.set(Switches {
                checks,
                ..self.state.switches
            });
        }

        fn set_automatic(&mut self, automatic: bool) {
            self.set(Switches {
                automatic,
                ..self.state.switches
            });
        }

        /// One that isn't gone on with.
        fn finds(version: &str) -> Self {
            let mut fake = Self::new(true, false);
            fake.tick(MINUTE, false);
            assert!(!fake.found(version));
            fake.finished(End::Fine);
            fake
        }
    }

    fn available(version: &str) -> Status {
        Status::Available(version.to_owned())
    }
    fn working(version: &str) -> Status {
        Status::Working(version.to_owned())
    }
    fn failed(version: &str) -> Status {
        Status::Failed(version.to_owned())
    }

    #[test]
    fn tells_which_never_go_in_by_themselves() {
        let changes = Rc::new(Cell::new(0));
        let count = changes.clone();
        let updater = Updater::pretend(Status::None, Box::new(move || count.set(count.get() + 1)));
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
        assert_eq!(updater.status(), available("2.0.0"));
        assert_eq!(find(true), (false, 3));
        find(false);
        updater.pretend_next(Pretend::Gone);
        assert!(!updater.needs_click());
    }

    #[test]
    fn a_check_only_tells() {
        let mut fake = Fake::finds("2.0.0");
        assert_eq!(fake.state.status, available("2.0.0"));
        fake.tick(MINUTE, true);
        assert_eq!((fake.checks, fake.restarts), (1, 0));
    }

    #[test]
    fn checks_daily_and_sooner_after_a_failure() {
        let mut fake = Fake::new(true, false);
        fake.tick(MINUTE, false);
        // No second one meanwhile, however long it takes.
        fake.tick(DAILY, false);
        assert_eq!(fake.checks, 1);
        fake.finished(End::Failed);
        fake.tick(MINUTE, false);
        assert_eq!(fake.checks, 2);
        fake.finished(End::Failed);
        fake.tick(RETRY - MINUTE, false);
        assert_eq!(fake.checks, 2);
        fake.tick(MINUTE, false);
        assert_eq!(fake.checks, 3);
        fake.finished(End::NoUpdate);
        fake.tick(DAILY - MINUTE, false);
        assert_eq!(fake.checks, 3);
        fake.tick(MINUTE, false);
        assert_eq!(fake.checks, 4);
    }

    #[test]
    fn a_failed_check_is_not_shown() {
        let mut fake = Fake::finds("2.0.0");
        fake.tick(DAILY, false);
        fake.finished(End::Failed);
        assert_eq!(fake.state.status, available("2.0.0"));
    }

    #[test]
    fn a_release_taken_back_is_no_longer_shown() {
        let mut fake = Fake::finds("2.0.0");
        fake.tick(DAILY, false);
        fake.finished(End::NoUpdate);
        assert_eq!(fake.state.status, Status::None);
    }

    #[test]
    fn install_gets_the_newest_and_restarts() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        assert_eq!(fake.state.status, working("2.0.0"));
        assert_eq!(fake.checks, 2);
        fake.install();
        assert_eq!(fake.checks, 2);
        assert!(fake.found("2.0.1"));
        assert_eq!(fake.state.status, working("2.0.1"));
        fake.ready();
        assert_eq!(fake.restarts, 1);
    }

    #[test]
    fn install_does_nothing_without_an_update() {
        let mut fake = Fake::new(true, false);
        fake.install();
        assert_eq!((fake.checks, fake.state.status), (0, Status::None));
    }

    #[test]
    fn install_during_a_check_joins_it() {
        let mut fake = Fake::finds("2.0.0");
        fake.tick(DAILY, false);
        fake.install();
        assert_eq!(fake.checks, 2);
        assert!(fake.found("2.0.0"));
        fake.ready();
        assert_eq!((fake.checks, fake.restarts), (2, 1));
    }

    #[test]
    fn install_just_after_a_check_let_it_go_checks_again() {
        for end in [End::Fine, End::Failed] {
            let mut fake = Fake::finds("2.0.0");
            fake.tick(DAILY, false);
            assert!(!fake.found("2.0.0"));
            fake.install();
            fake.finished(end);
            assert_eq!(fake.checks, 3);
            assert_eq!(fake.state.status, working("2.0.0"));
            assert!(fake.found("2.0.0"));
        }
    }

    #[test]
    fn a_failed_install_can_be_tried_again() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        fake.finished(End::Failed);
        assert_eq!(fake.state.status, failed("2.0.0"));
        fake.install();
        assert_eq!(fake.state.status, working("2.0.0"));
        assert_eq!(fake.checks, 3);
    }

    #[test]
    fn no_password_is_not_a_failure() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        fake.finished(End::Canceled);
        assert_eq!(fake.state.status, available("2.0.0"));
    }

    /// Nobody else will restart the app.
    #[test]
    fn no_password_fails_a_restart_they_asked_for() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        assert!(fake.found("2.0.0"));
        fake.state.installing = true;
        let (restarts, action) = fake.state.restart(fake.now);
        fake.did(action);
        assert!(restarts);
        fake.finished(End::Canceled);
        assert_eq!(fake.state.failure.as_deref(), Some("2.0.0"));
        assert_eq!(fake.state.status, failed("2.0.0"));
        assert_eq!(fake.state.restart(fake.now), (false, None));
    }

    #[test]
    fn automatic_waits_until_nobody_would_notice() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, true);
        assert!(fake.found("2.0.0"));
        fake.ready();
        assert_eq!(fake.state.status, available("2.0.0"));
        fake.tick(DAILY, false);
        // It doesn't check while one is waiting.
        assert_eq!((fake.checks, fake.restarts), (1, 0));
        fake.tick(MINUTE, true);
        assert_eq!(fake.restarts, 1);
    }

    #[test]
    fn install_takes_what_automatic_got_ready() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.ready();
        fake.install();
        assert_eq!((fake.checks, fake.restarts), (1, 1));
        assert_eq!(fake.state.status, working("2.0.0"));
    }

    #[test]
    fn automatic_switched_off_no_longer_restarts() {
        for (checks, automatic) in [(true, false), (false, true)] {
            let mut fake = Fake::new(true, true);
            fake.tick(MINUTE, false);
            fake.found("2.0.0");
            fake.ready();
            fake.set_automatic(automatic);
            fake.set_checks(checks);
            fake.tick(DAILY, true);
            assert_eq!(fake.restarts, 0);
        }
    }

    #[test]
    fn an_automatic_failure_is_not_shown() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.finished(End::Failed);
        assert_eq!(fake.state.status, available("2.0.0"));
    }

    #[test]
    fn an_app_that_stays_open_is_asked_again() {
        // Unasked: not every minute.
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.ready();
        fake.tick(MINUTE, true);
        fake.tick(MINUTE, true);
        fake.tick(QUITTING, true);
        assert_eq!(fake.restarts, 1);
        assert_eq!(fake.state.status, available("2.0.0"));
        fake.tick(RETRY, true);
        assert_eq!(fake.restarts, 2);
        // Asked: says so.
        fake.install();
        fake.tick(QUITTING, true);
        assert_eq!(fake.state.status, failed("2.0.0"));
        fake.install();
        assert_eq!(fake.restarts, 4);
    }

    #[test]
    fn off_checks_nothing_and_shows_nothing() {
        let mut fake = Fake::finds("2.0.0");
        fake.set_checks(false);
        assert_eq!(fake.state.status, Status::None);
        fake.tick(DAILY, true);
        assert_eq!(fake.checks, 1);
        // On again: shown at once, and looked for as it has been a day.
        fake.set_checks(true);
        assert_eq!(fake.state.status, available("2.0.0"));
        assert_eq!(fake.checks, 2);
        fake.finished(End::NoUpdate);
        fake.set_checks(false);
        fake.set_checks(true);
        assert_eq!((fake.checks, fake.state.status), (2, Status::None));
    }

    #[test]
    fn off_during_a_check_shows_nothing_until_on_again() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.set_checks(false);
        assert!(!fake.found("2.0.0"));
        fake.finished(End::Fine);
        assert_eq!(fake.state.status, Status::None);
        fake.set_checks(true);
        assert_eq!(fake.state.status, available("2.0.0"));
    }

    /// From any two switches to any others, with an update known, soon after a check and a day on.
    #[test]
    fn every_change_of_the_switches() {
        let all = [(false, false), (false, true), (true, false), (true, true)]
            .map(|(checks, automatic)| Switches { checks, automatic });
        for (was, to) in all.iter().flat_map(|was| all.map(|to| (*was, to))) {
            for due in [false, true] {
                let mut fake = Fake::finds("2.0.0");
                fake.state.switches = was;
                fake.state.status = Status::None;
                fake.state.tell();
                if due {
                    fake.now += DAILY;
                }
                fake.set(to);
                let gets_it = to.automatic && !was.automatic;
                let checks = to != was && to.checks && (due || gets_it);
                let shown = if to.checks {
                    available("2.0.0")
                } else {
                    Status::None
                };
                assert_eq!(
                    (fake.checks - 1, &fake.state.status),
                    (usize::from(checks), &shown),
                    "{was:?} to {to:?}, due: {due}"
                );
                // The same again, as when something else in the config changes.
                fake.finished(End::Failed);
                fake.now += DAILY;
                let before = fake.checks;
                fake.set(to);
                assert_eq!(fake.checks, before);
                // Off stays off.
                fake.tick(DAILY, true);
                assert_eq!(fake.checks > before, to.checks);
            }
        }
    }

    #[test]
    fn off_leaves_an_install_alone() {
        for (end, status) in [
            (End::Failed, failed("2.0.0")),
            (End::Canceled, available("2.0.0")),
        ] {
            let mut fake = Fake::finds("2.0.0");
            fake.install();
            fake.set_checks(false);
            assert_eq!(fake.state.status, working("2.0.0"));
            assert!(fake.found("2.0.0"));
            fake.finished(end);
            assert_eq!(fake.state.status, status);
            // Checks were off already.
            fake.set_automatic(true);
            assert_eq!((fake.checks, &fake.state.status), (2, &status));
        }
    }

    #[test]
    fn off_and_on_keeps_one_that_is_ready() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.ready();
        fake.set_checks(false);
        assert_eq!(fake.state.status, Status::None);
        fake.set_checks(true);
        assert_eq!(fake.state.status, available("2.0.0"));
        fake.install();
        assert_eq!((fake.checks, fake.restarts), (1, 1));
    }

    #[test]
    fn off_during_the_download_shows_it_once_on_again() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.set_checks(false);
        fake.ready();
        assert_eq!(fake.state.status, Status::None);
        fake.set_checks(true);
        fake.install();
        assert_eq!(fake.restarts, 1);
    }

    #[test]
    fn a_dead_installer_is_not_waited_for() {
        // Asked to restart, or not yet.
        for clicks in [1, 0] {
            let mut fake = Fake::new(true, true);
            fake.tick(MINUTE, false);
            fake.found("2.0.0");
            fake.ready();
            if clicks == 1 {
                fake.install();
            }
            fake.finished(End::Failed);
            let shown = if clicks == 1 { failed } else { available };
            assert_eq!(fake.state.status, shown("2.0.0"));
            fake.install();
            assert_eq!((fake.checks, fake.restarts), (2, clicks));
            assert!(fake.found("2.0.1"));
            fake.ready();
            assert_eq!(fake.restarts, clicks + 1);
        }
        // By itself, too.
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.ready();
        fake.finished(End::Failed);
        fake.tick(RETRY, false);
        assert_eq!(fake.checks, 2);
    }

    #[test]
    fn one_that_needs_somebody_waits_for_a_click() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, true);
        assert!(!fake.state.found("2.0.0".to_owned(), false));
        fake.finished(End::Fine);
        assert_eq!(fake.state.status, available("2.0.0"));
        // Still looks for newer ones.
        fake.tick(DAILY, true);
        assert!(!fake.state.found("3.0.0".to_owned(), false));
        fake.finished(End::Fine);
        assert_eq!(fake.state.status, available("3.0.0"));
        fake.install();
        assert!(fake.state.found("3.0.0".to_owned(), false));
    }

    #[test]
    fn install_during_a_check_is_not_started_twice() {
        for (end, status) in [
            (End::Canceled, available("2.0.0")),
            (End::Failed, failed("2.0.0")),
        ] {
            // Before it finds the update, while that downloads, and without it getting that far.
            for (before, after) in [(false, true), (true, false), (false, false)] {
                let mut fake = Fake::finds("2.0.0");
                fake.set_automatic(true);
                assert_eq!(fake.checks, 2);
                if before {
                    assert!(fake.found("2.0.0"));
                }
                fake.install();
                if after {
                    assert!(fake.found("2.0.0"));
                }
                fake.finished(end);
                assert_eq!(fake.checks, 2);
                assert_eq!(fake.state.status, status);
            }
        }
    }

    #[test]
    fn automatic_switched_on_gets_the_known_one() {
        let mut fake = Fake::finds("2.0.0");
        fake.set_automatic(true);
        assert_eq!(fake.checks, 2);
        assert!(fake.found("2.0.0"));
        // Only when switched, and only if there is one.
        fake.finished(End::NoUpdate);
        fake.set_automatic(true);
        fake.set_automatic(false);
        fake.set_automatic(true);
        assert_eq!(fake.checks, 2);
        // During a check that had already stopped: at the next tick.
        let mut fake = Fake::new(true, false);
        fake.tick(MINUTE, false);
        fake.found("2.0.0");
        fake.set_automatic(true);
        fake.finished(End::Fine);
        fake.tick(MINUTE, false);
        assert_eq!(fake.checks, 2);
    }

    #[test]
    fn restart_is_only_for_an_update_on_its_way_in() {
        let mut fake = Fake::new(true, false);
        assert_eq!(fake.state.restart(fake.now), (false, None));
        let mut fake = Fake::finds("2.0.0");
        assert_eq!(fake.state.restart(fake.now), (false, None));
        // Downloading: that stops when the app quits.
        fake.install();
        fake.found("2.0.0");
        assert_eq!(fake.state.restart(fake.now), (false, None));
        assert_eq!((fake.checks, fake.restarts), (2, 0));
    }

    #[test]
    fn restart_with_one_ready_installs_it() {
        for checks in [true, false] {
            let mut fake = Fake::new(true, true);
            fake.tick(MINUTE, false);
            fake.found("2.0.0");
            fake.ready();
            // Hidden or not, Sparkle has it.
            fake.set_checks(checks);
            let restart = (true, Some(Do::Restart));
            assert_eq!(fake.state.restart(fake.now), restart);
            assert_eq!(fake.state.status, working("2.0.0"));
            // The app is still there: it can be told again, and says so in the end.
            assert_eq!(fake.state.restart(fake.now), restart);
            fake.tick(QUITTING, false);
            assert_eq!(
                (&fake.state.status, fake.state.failure.take()),
                (&failed("2.0.0"), Some("2.0.0".to_owned()))
            );
            assert_eq!(fake.state.restart(fake.now), restart);
            // The installer dies: the app can restart itself.
            fake.finished(End::Failed);
            assert_eq!(
                (&fake.state.status, fake.state.failure.take()),
                (&failed("2.0.0"), Some("2.0.0".to_owned()))
            );
            assert_eq!(fake.state.restart(fake.now), (false, None));
            assert_eq!(fake.checks, 1);
        }
    }

    #[test]
    fn restart_while_it_installs_waits_for_that() {
        for dies in [false, true] {
            let mut fake = Fake::new(true, true);
            fake.tick(MINUTE, false);
            fake.found("2.0.0");
            fake.state.installing = true;
            assert_eq!(fake.state.restart(fake.now), (true, None));
            if dies {
                fake.finished(End::Failed);
                assert_eq!(fake.state.status, failed("2.0.0"));
                assert_eq!(fake.state.restart(fake.now), (false, None));
            } else {
                fake.ready();
                assert_eq!(fake.restarts, 1);
            }
            assert_eq!(fake.checks, 1);
        }
    }

    #[test]
    fn restart_does_not_ask_the_app() {
        let (updater, restarts, _) = ready_one(&Rc::new(Cell::new(true)));
        assert!(updater.restart());
        assert_eq!(restarts.get(), 1);
        // From when Sparkle starts its installer.
        let updater = Updater::pretend(available("2.0.0"), Box::new(|| {}));
        assert!(!updater.restart());
        let driver = driver(&updater, || false);
        // SAFETY: SPUUpdaterDelegate.h.
        let () = unsafe { msg_send![&*driver, updater: &*driver, willExtractUpdate: &*driver] };
        assert!(updater.restart());
    }

    #[test]
    fn use_of_any_kind_counts() {
        let unused = Use {
            untouched: UNTOUCHED,
            hyper: false,
            screen_on: false,
        };
        assert!(unused.none());
        let touched = UNTOUCHED - Duration::from_secs(1);
        for used in [
            Use {
                untouched: touched,
                ..unused
            },
            Use {
                hyper: true,
                ..unused
            },
            Use {
                screen_on: true,
                ..unused
            },
        ] {
            assert!(!used.none(), "{used:?}");
        }
    }

    /// An updater without Sparkle, with an update ready. Counts the restarts and changes.
    fn ready_one(not_now: &Rc<Cell<bool>>) -> (Updater, Rc<Cell<u32>>, Rc<Cell<u32>>) {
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
            untouched: UNTOUCHED,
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
        assert_eq!(before.0, failed("2.0.0"));
        assert_eq!(updater.take_failure().as_deref(), Some("2.0.0"));
        assert_eq!(updater.take_failure(), None);
        fail();
        assert_eq!((updater.status(), changes.get()), (before.0, before.1 + 1));
        assert_eq!(updater.take_failure().as_deref(), Some("2.0.0"));
    }

    #[derive(Debug)]
    struct Item {
        feed_status: isize,
    }
    define_class!(
        /// As much of an `SUAppcastItem` as is used.
        // SAFETY: as for `Driver`.
        #[unsafe(super(NSObject))]
        #[ivars = Item]
        struct FakeItem;

        impl FakeItem {
            #[unsafe(method_id(displayVersionString))]
            fn version(&self) -> Retained<NSString> {
                NSString::from_str("2.0.0")
            }

            #[unsafe(method(signingValidationStatus))]
            fn feed_status(&self) -> isize {
                self.ivars().feed_status
            }
        }
    );
    define_class!(
        // SAFETY: as for `Driver`.
        #[unsafe(super(NSObject))]
        #[name = "SUUpdatePermissionResponse"]
        #[ivars = Cell<Option<(bool, bool)>>]
        struct FakeResponse;

        impl FakeResponse {
            #[unsafe(method_id(initWithAutomaticUpdateChecks:sendSystemProfile:))]
            fn init(this: Allocated<Self>, checks: bool, profile: bool) -> Retained<Self> {
                let this = this.set_ivars(Cell::new(Some((checks, profile))));
                // SAFETY: NSObject's init.
                unsafe { msg_send![super(this), init] }
            }
        }
    );

    fn item(feed_status: isize) -> Retained<FakeItem> {
        let this = FakeItem::alloc().set_ivars(Item { feed_status });
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn driver(updater: &Updater, needs_password: fn() -> bool) -> Retained<Driver> {
        // SAFETY: nothing of it needs the main thread but Sparkle, which isn't here.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let ivars = Ivars {
            inner: Rc::downgrade(&updater.0),
            feed: NSString::from_str("https://example.com/ours"),
            needs_password,
        };
        Driver::new(ivars, mtm)
    }

    fn proceeds(driver: &Driver, item: &FakeItem) -> bool {
        let mut error: *mut NSError = std::ptr::null_mut();
        // SAFETY: SPUUpdaterDelegate.h.
        let go_on: bool = unsafe {
            msg_send![driver, updater: item, shouldProceedWithUpdate: item, updateCheck: 0isize,
                error: &mut error]
        };
        // Sparkle takes no error to mean that there is something to show.
        assert_eq!(error.is_null(), go_on);
        go_on
    }

    #[test]
    fn only_what_needs_nobody_goes_in_by_itself() {
        let (updater, ..) = ready_one(&Rc::default());
        let (good, bad) = (item(1), item(FEED_NOT_SIGNED));
        assert!(proceeds(&driver(&updater, || false), &good));
        assert!(!proceeds(&driver(&updater, || true), &good));
        assert!(!proceeds(&driver(&updater, || false), &bad));
        updater.install();
        assert!(proceeds(&driver(&updater, || true), &bad));
    }

    #[test]
    fn sparkle_always_gets_an_answer() {
        let (updater, ..) = ready_one(&Rc::default());
        let found = |driver: &Driver| {
            let answer = Rc::new(Cell::new(0));
            let answered = answer.clone();
            let reply = RcBlock::new(move |choice: isize| answered.set(choice));
            let item = item(1);
            // SAFETY: SPUUserDriver.h.
            let () = unsafe {
                msg_send![driver, showUpdateFoundWithAppcastItem: &*item, state: &*item, reply: &*reply]
            };
            answer.get()
        };
        let driver = driver(&updater, || false);
        assert_eq!(found(&driver), choice::DISMISS);
        updater.install();
        assert_eq!(found(&driver), choice::INSTALL);
        drop(updater);
        assert_eq!(found(&driver), choice::DISMISS);

        // No checks by Sparkle, and nothing about this Mac.
        let _ = FakeResponse::class();
        let answer = Rc::new(Cell::new(None));
        let answered = answer.clone();
        let reply = RcBlock::new(move |response: *mut AnyObject| {
            // SAFETY: the class above.
            let response = unsafe { &*response.cast::<FakeResponse>() };
            answered.set(response.ivars().get());
        });
        // SAFETY: SPUUserDriver.h.
        let () =
            unsafe { msg_send![&*driver, showUpdatePermissionRequest: &*driver, reply: &*reply] };
        assert_eq!(answer.get(), Some((false, false)));
    }

    #[test]
    fn a_finished_check_drops_the_restart() {
        let (updater, restarts, _) = ready_one(&Rc::default());
        let driver = driver(&updater, || false);
        let error = our_error(4005);
        // SAFETY: SPUUpdaterDelegate.h.
        let () = unsafe {
            msg_send![&*driver, updater: &*driver, didFinishUpdateCycleForUpdateCheck: 0isize,
                error: &*error]
        };
        assert!(updater.0.install.borrow().is_none());
        updater.install();
        assert!(updater.0.state.borrow().busy);
        assert_eq!(restarts.get(), 0);
    }

    #[test]
    fn requests_say_nothing_about_the_app() {
        let (updater, ..) = ready_one(&Rc::default());
        let driver = driver(&updater, || false);
        let request = NSMutableURLRequest::new();
        // SAFETY: SPUUpdaterDelegate.h.
        let () = unsafe {
            msg_send![&*driver, updater: &*driver, willDownloadUpdate: &*driver, withRequest: &*request]
        };
        let header = |name: &str| {
            request
                .valueForHTTPHeaderField(&NSString::from_str(name))
                .map(|value| value.to_string())
        };
        assert_eq!(header("User-Agent").as_deref(), Some("update-check"));
        assert_eq!(header("Accept-Language").as_deref(), Some("en"));
    }

    #[test]
    fn user_defaults_cannot_change_the_feed() {
        let folder = std::env::temp_dir().join(format!("updater-{}.app", std::process::id()));
        std::fs::create_dir_all(folder.join("Contents")).unwrap();
        std::fs::write(
            folder.join("Contents/Info.plist"),
            r#"<plist version="1.0"><dict><key>SUFeedURL</key><string>https://example.com/ours</string></dict></plist>"#,
        )
        .unwrap();
        let bundle = NSBundle::bundleWithPath(&NSString::from_str(folder.to_str().unwrap()));
        // For this process only.
        let theirs = NSDictionary::<NSString, AnyObject>::from_slices(
            &[ns_string!("SUFeedURL")],
            &[ns_string!("https://example.com/theirs").as_ref()],
        );
        // SAFETY: a string, for a key that takes one.
        unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&theirs) };
        let feed = feed_url(&bundle.unwrap()).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(feed.to_string(), "https://example.com/ours");

        // Without an answer here, Sparkle would ask the user defaults.
        let (updater, ..) = ready_one(&Rc::default());
        let driver = driver(&updater, || false);
        // SAFETY: SPUUpdaterDelegate.h.
        let feed: Option<Retained<NSString>> =
            unsafe { msg_send![&*driver, feedURLStringForUpdater: &*driver] };
        assert_eq!(feed.unwrap().to_string(), "https://example.com/ours");
    }

    #[test]
    fn a_pretend_one_tells_of_its_changes() {
        let changes = Rc::new(std::cell::Cell::new(0));
        let count = changes.clone();
        let updater = Updater::pretend(
            available("2.0.0"),
            Box::new(move || count.set(count.get() + 1)),
        );
        updater.set(Switches {
            checks: false,
            automatic: true,
        });
        assert_eq!((changes.get(), updater.pretend_checks()), (0, 0));
        updater.install();
        assert_eq!(updater.status(), working("2.0.0"));
        assert_eq!((changes.get(), updater.pretend_checks()), (1, 1));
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

    #[test]
    fn macos_says_whether_it_is_in_use() {
        // Whichever it is: that asking works.
        let _ = Use::now().none();
    }
}

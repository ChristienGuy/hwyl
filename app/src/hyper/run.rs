//! Running Hyper: when to start and stop the tap, and always giving Caps Lock
//! back. Reaches the system only through [`Keyboard`], so tests can fail it.

use std::fmt;
use std::time::{Duration, Instant};

use platform::hidutil;
use platform::hyper::{self, ChordKeys};

use crate::readiness::{Permission, Reading};

/// What Hyper does to the system.
pub trait Keyboard {
    /// Start a tap. Dropping it stops it.
    fn start_tap(&self) -> Result<Box<dyn RunningTap>, hyper::Error>;
    /// Caps Lock → F18. A failure may leave it partly done.
    fn remap(&self) -> Result<(), hidutil::Error>;
    fn restore(&self) -> Result<(), hidutil::Error>;
}

pub trait RunningTap {
    /// Whether key events reach it.
    fn enabled(&self) -> bool;
    /// Notices a stuck tap by counting calls, so never more often than [`POLL`].
    fn check(&self) {}
}

#[derive(Debug)]
pub enum StartError {
    /// The first of those not granted.
    Missing(Permission),
    Hidutil(hidutil::Error),
    Tap(hyper::Error),
    /// The tap was created, but macOS sends it nothing.
    TapOff,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Missing(permission) => f.write_str(match permission {
                Permission::Accessibility => "Accessibility permission not granted",
                Permission::AccessibilityForAll => {
                    "Accessibility permission not granted for all apps"
                }
                Permission::InputMonitoring => "Input Monitoring permission not granted",
            }),
            StartError::Hidutil(e) => write!(f, "{e}"),
            StartError::Tap(e) => write!(f, "{e}"),
            StartError::TapOff => f.write_str("macOS switched the key tap off"),
        }
    }
}

impl std::error::Error for StartError {}

/// The longest permissions go unread, for as long as the app runs, and how
/// often the tap is checked.
pub const POLL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Start,
    /// Stop the tap and give Caps Lock back.
    Stop,
    /// Try again to give Caps Lock back.
    Restore,
    /// Until the next try is due.
    Wait,
    /// All as it should be.
    Nothing,
}

/// Attempts at something that keeps failing.
#[derive(Debug, Default, PartialEq, Eq)]
struct Retry {
    attempts: u32,
    first: Option<Instant>,
    last: Option<Instant>,
    /// The last failure logged: the same one again isn't news.
    logged: Option<String>,
}

impl Retry {
    const LONGEST: Duration = Duration::from_secs(60);
    /// Failing for this long is worth saying.
    const GRACE: Duration = Duration::from_secs(5);

    fn attempted(&mut self, now: Instant) {
        self.attempts += 1;
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    /// Twice as long after each attempt.
    fn due(&self, now: Instant) -> bool {
        let Some(last) = self.last else { return true };
        let wait = POLL * 2u32.pow((self.attempts - 1).min(5));
        now >= last + wait.min(Self::LONGEST)
    }

    fn stuck(&self, now: Instant) -> bool {
        self.first.is_some_and(|first| now >= first + Self::GRACE)
    }

    /// Whether `failure` hasn't just been logged.
    fn is_news(&mut self, failure: &str) -> bool {
        let news = self.logged.as_deref() != Some(failure);
        if news {
            self.logged = Some(failure.to_owned());
        }
        news
    }
}

/// The Hyper key. Dropping it stops the tap and restores Caps Lock.
pub struct Hyper {
    keyboard: Box<dyn Keyboard>,
    tap: Option<Box<dyn RunningTap>>,
    /// Shared with the running tap.
    pub keys: ChordKeys,
    /// Caps Lock may be F18, which does nothing without a tap. Cleared only
    /// once a restore works.
    remapped: bool,
    /// Starting: a success counts until a check finds the tap live [`POLL`] on.
    starting: Retry,
    restoring: Retry,
    /// When the tap was last checked.
    tap_checked: Option<Instant>,
}

impl Hyper {
    /// Not yet running; call `resume`. Until then Caps Lock may still be
    /// remapped, by a run that was killed.
    pub fn new(keyboard: Box<dyn Keyboard>, keys: ChordKeys) -> Self {
        Hyper {
            keyboard,
            tap: None,
            keys,
            remapped: true,
            starting: Retry::default(),
            restoring: Retry::default(),
            tap_checked: None,
        }
    }

    pub fn is_live(&self) -> bool {
        self.tap.as_ref().is_some_and(|tap| tap.enabled())
    }

    /// Starting has failed for a while.
    pub fn is_stuck(&self, now: Instant) -> bool {
        self.starting.stuck(now)
    }

    /// Stop the tap and give Caps Lock back.
    pub fn pause(&mut self, now: Instant) {
        self.tap = None;
        self.restore(now);
    }

    fn restore(&mut self, now: Instant) {
        if !self.remapped {
            return;
        }
        self.restoring.attempted(now);
        match self.keyboard.restore() {
            Ok(()) => {
                self.remapped = false;
                self.restoring = Retry::default();
            }
            Err(err) => {
                let err = err.to_string();
                if self.restoring.is_news(&err) {
                    log::error!("restoring Caps Lock failed, will retry: {err}");
                }
            }
        }
    }

    /// Start unless running. Whenever this fails, Caps Lock is given back.
    pub fn resume(&mut self, reading: Reading, now: Instant) -> Result<(), StartError> {
        if let Some(&permission) = reading.missing().first() {
            self.pause(now);
            return Err(StartError::Missing(permission));
        }
        if self.is_live() {
            return Ok(());
        }
        self.starting.attempted(now);
        // A dead one.
        self.tap = None;
        match self.start() {
            Ok(tap) => {
                self.tap = Some(tap);
                Ok(())
            }
            Err(err) => {
                self.restore(now);
                Err(err)
            }
        }
    }

    /// The tap first, and only a working one: without it a remapped Caps Lock
    /// does nothing.
    fn start(&mut self) -> Result<Box<dyn RunningTap>, StartError> {
        let tap = self.keyboard.start_tap().map_err(StartError::Tap)?;
        if !tap.enabled() {
            return Err(StartError::TapOff);
        }
        self.remapped = true;
        self.keyboard.remap().map_err(StartError::Hidutil)?;
        Ok(tap)
    }

    /// Start, stop or give Caps Lock back, if any is due. Call at least once
    /// per [`POLL`], with what macOS says then.
    pub fn check(&mut self, paused: bool, reading: Reading, now: Instant) {
        if self.tap_checked.is_none_or(|last| now >= last + POLL) {
            self.tap_checked = Some(now);
            if let Some(tap) = &self.tap {
                tap.check();
            }
        }
        let step = self.next(paused, reading.missing().is_empty(), now);
        self.act(step, reading, now);
    }

    fn next(&self, paused: bool, granted: bool, now: Instant) -> Step {
        let wanted = granted && !paused;
        if wanted && self.is_live() {
            Step::Nothing
        } else if wanted && self.starting.due(now) {
            Step::Start
        } else if self.tap.is_some() {
            Step::Stop
        } else if self.remapped && self.restoring.due(now) {
            Step::Restore
        } else if wanted || self.remapped {
            Step::Wait
        } else {
            Step::Nothing
        }
    }

    fn act(&mut self, step: Step, reading: Reading, now: Instant) {
        match step {
            Step::Start => match self.resume(reading, now) {
                Ok(()) => log::info!("hyper started"),
                // Creating a tap can fail until a grant propagates.
                Err(err) => {
                    let err = err.to_string();
                    if self.starting.is_news(&err) {
                        log::warn!("hyper not started: {err}");
                    }
                }
            },
            Step::Stop => {
                log::warn!("a permission was taken away, or the tap died: hyper stopped");
                self.pause(now);
            }
            Step::Restore => self.restore(now),
            Step::Wait => {}
            // One that has only just started may yet die.
            Step::Nothing if self.starting.last.is_none_or(|last| now >= last + POLL) => {
                self.starting = Retry::default();
            }
            Step::Nothing => {}
        }
    }
}

impl Drop for Hyper {
    fn drop(&mut self) {
        self.pause(Instant::now());
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    #[cfg(feature = "snapshot")]
    use platform::hyper::{
        Chord, EventKind, KVK_F18, KeyCode, KeyEvent, State, Verdict, decide_chords,
    };

    use super::*;

    /// The keys a tap takes, and whom it tells.
    #[cfg(feature = "snapshot")]
    type Wires = (ChordKeys, Rc<dyn Fn(Chord)>);

    /// The system, with everything done to it in order.
    #[derive(Default)]
    pub struct World {
        did: Vec<&'static str>,
        no_tap: bool,
        tap_off: bool,
        /// Until the next one starts.
        only_this_one: bool,
        remap_fails: bool,
        restore_fails: bool,
        checks: u32,
        #[cfg(feature = "snapshot")]
        running: bool,
        #[cfg(feature = "snapshot")]
        wires: Option<Wires>,
    }

    #[derive(Clone, Default)]
    pub struct Fake(Rc<RefCell<World>>);

    struct FakeTap(Fake);

    fn granted() -> Reading {
        Reading::fake(&[])
    }

    fn failed() -> hidutil::Error {
        hidutil::Error::Failed {
            code: Some(1),
            stderr: "no".into(),
        }
    }

    impl Fake {
        fn set(&self, change: impl FnOnce(&mut World)) {
            change(&mut self.0.borrow_mut());
        }

        /// What was done since last asked.
        pub fn did(&self) -> Vec<&'static str> {
            std::mem::take(&mut self.0.borrow_mut().did)
        }

        /// From now on macOS sends taps nothing.
        #[cfg(feature = "snapshot")]
        pub fn break_tap(&self) {
            self.set(|world| world.tap_off = true);
        }

        #[cfg(feature = "snapshot")]
        pub fn wire(&self, keys: ChordKeys, on_chord: impl Fn(Chord) + 'static) {
            self.set(|world| world.wires = Some((keys, Rc::new(on_chord))));
        }

        /// Caps Lock + `key`: what a running tap makes of it. Only a recorded
        /// one goes on to the app, as running one would move this Mac's windows.
        #[cfg(feature = "snapshot")]
        pub fn press_hyper(&self, key: KeyCode) -> Option<Chord> {
            let (keys, on_chord) = {
                let world = self.0.borrow();
                if !world.running || world.tap_off {
                    return None;
                }
                world.wires.clone().unwrap()
            };
            let mut state = State::default();
            let mut chord = None;
            for (kind, keycode) in [
                (EventKind::KeyDown, KVK_F18),
                (EventKind::KeyDown, key.0),
                (EventKind::KeyUp, key.0),
                (EventKind::KeyUp, KVK_F18),
            ] {
                let event = KeyEvent {
                    kind,
                    keycode,
                    flags: 0,
                    autorepeat: false,
                    f18_down: true,
                };
                let (next, verdict) = decide_chords(state, event, keys.get());
                state = next;
                match verdict {
                    Verdict::Chord(key) => chord = Some(Chord::Run(key)),
                    Verdict::Record(key) => {
                        chord = Some(Chord::Record(key));
                        on_chord(Chord::Record(key));
                    }
                    _ => {}
                }
            }
            chord
        }

        fn hyper(&self) -> Hyper {
            Hyper::new(Box::new(self.clone()), ChordKeys::new([]))
        }

        /// Running, with nothing left over from before.
        pub fn running(&self, now: Instant) -> Hyper {
            let mut hyper = self.hyper();
            hyper.resume(granted(), now).unwrap();
            check(&mut hyper, false, true, now);
            // As when it has been for a while.
            hyper.starting = Retry::default();
            assert_eq!(self.did(), ["start", "remap"]);
            hyper
        }
    }

    impl Keyboard for Fake {
        fn start_tap(&self) -> Result<Box<dyn RunningTap>, hyper::Error> {
            let mut world = self.0.borrow_mut();
            if world.no_tap {
                world.did.push("no tap");
                return Err(hyper::Error::TapCreate);
            }
            world.did.push("start");
            if world.only_this_one {
                world.tap_off = false;
            }
            #[cfg(feature = "snapshot")]
            {
                world.running = true;
            }
            Ok(Box::new(FakeTap(self.clone())))
        }

        fn remap(&self) -> Result<(), hidutil::Error> {
            let mut world = self.0.borrow_mut();
            world.did.push("remap");
            if world.remap_fails {
                Err(failed())
            } else {
                Ok(())
            }
        }

        fn restore(&self) -> Result<(), hidutil::Error> {
            let mut world = self.0.borrow_mut();
            world.did.push("restore");
            if world.restore_fails {
                Err(failed())
            } else {
                Ok(())
            }
        }
    }

    impl RunningTap for FakeTap {
        fn enabled(&self) -> bool {
            !self.0.0.borrow().tap_off
        }

        fn check(&self) {
            self.0.0.borrow_mut().checks += 1;
        }
    }

    impl Drop for FakeTap {
        fn drop(&mut self) {
            let mut world = self.0.0.borrow_mut();
            world.did.push("stop");
            #[cfg(feature = "snapshot")]
            {
                world.running = false;
            }
        }
    }

    /// One pass of the app's loop.
    fn check(hyper: &mut Hyper, paused: bool, granted: bool, now: Instant) -> Step {
        let missing = [Permission::InputMonitoring];
        let step = hyper.next(paused, granted, now);
        let reading = Reading::fake(if granted { &[] } else { &missing });
        hyper.check(paused, reading, now);
        step
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn starts_the_tap_before_remapping() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.hyper();
        hyper.resume(granted(), t0).unwrap();
        assert_eq!(fake.did(), ["start", "remap"]);
        assert!(hyper.is_live());
        // Nothing more to do, and every check looks for a stuck tap.
        assert_eq!(check(&mut hyper, false, true, t0 + secs(2)), Step::Nothing);
        assert_eq!(check(&mut hyper, false, true, t0 + secs(4)), Step::Nothing);
        assert_eq!(fake.did(), [""; 0]);
        assert_eq!(fake.0.borrow().checks, 2);
        assert!(!hyper.is_stuck(t0 + secs(100)));
    }

    /// It takes a few unanswered checks for a stuck one.
    #[test]
    fn the_tap_is_checked_no_more_often_however_often_permissions_are() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        fake.set(|w| w.checks = 0);
        for ms in (100..=10_000).step_by(100) {
            check(&mut hyper, false, true, t0 + Duration::from_millis(ms));
        }
        assert_eq!(fake.0.borrow().checks, 5);
        // A permission taken away doesn't wait for that.
        check(&mut hyper, false, false, t0 + Duration::from_millis(10_100));
        assert_eq!(fake.did(), ["stop", "restore"]);
    }

    /// However often it is checked: the settings window does so every second.
    #[test]
    fn a_tap_that_soon_dies_each_time_is_stuck() {
        for every in [500, 1000, 2000] {
            let (fake, t0) = (Fake::default(), Instant::now());
            let mut hyper = fake.running(t0);
            fake.set(|w| w.only_this_one = true);
            let (mut starts, mut born, mut stuck) = (0, 0, false);
            for ms in (every..=300_000).step_by(every as usize) {
                let now = t0 + Duration::from_millis(ms);
                fake.set(|w| w.tap_off = ms - born >= 1500);
                if check(&mut hyper, false, true, now) == Step::Start {
                    (starts, born) = (starts + 1, ms);
                }
                stuck |= hyper.is_stuck(now);
            }
            assert!(starts < 15 && stuck, "every {every} ms: {starts} starts");
        }
    }

    #[test]
    fn a_failed_remap_is_undone_and_leaves_no_tap() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        hyper.pause(t0);
        assert_eq!(fake.did(), ["stop", "restore"]);
        fake.set(|w| w.remap_fails = true);
        let err = hyper.resume(granted(), t0).unwrap_err();
        assert!(matches!(err, StartError::Hidutil(_)));
        assert_eq!(fake.did(), ["start", "remap", "stop", "restore"]);
        assert!(!hyper.is_live());
    }

    #[test]
    fn a_tap_that_gets_no_events_never_remaps() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        hyper.pause(t0);
        fake.did();
        fake.set(|w| w.tap_off = true);
        let err = hyper.resume(granted(), t0).unwrap_err();
        assert!(matches!(err, StartError::TapOff));
        // Nothing to restore either.
        assert_eq!(fake.did(), ["start", "stop"]);
        assert!(hyper.is_stuck(t0 + secs(5)));
    }

    #[test]
    fn a_leftover_remap_is_undone_when_hyper_cant_start() {
        let (fake, t0) = (Fake::default(), Instant::now());
        // Launched with a permission missing, after a kill -9.
        let mut hyper = fake.hyper();
        let err = hyper
            .resume(Reading::fake(&[Permission::Accessibility]), t0)
            .unwrap_err();
        assert!(matches!(err, StartError::Missing(_)));
        assert_eq!(fake.did(), ["restore"]);
        assert_eq!(check(&mut hyper, false, false, t0 + secs(2)), Step::Nothing);
        assert_eq!(fake.did(), [""; 0]);
        // With permissions but no tap.
        fake.set(|w| w.no_tap = true);
        let mut hyper = fake.hyper();
        hyper.resume(granted(), t0).unwrap_err();
        assert_eq!(fake.did(), ["no tap", "restore"]);
    }

    #[test]
    fn partial_accessibility_never_remaps() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.hyper();
        hyper
            .resume(Reading::fake(&[Permission::AccessibilityForAll]), t0)
            .unwrap_err();
        assert_eq!(fake.did(), ["restore"]);
        assert_eq!(check(&mut hyper, false, false, t0 + secs(2)), Step::Nothing);
        assert_eq!(fake.did(), [""; 0]);
    }

    #[test]
    fn a_revoked_permission_stops_the_tap_then_restores() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        assert_eq!(check(&mut hyper, false, false, t0), Step::Stop);
        assert_eq!(fake.did(), ["stop", "restore"]);
        assert_eq!(check(&mut hyper, false, false, t0 + secs(2)), Step::Nothing);
        assert_eq!(check(&mut hyper, false, true, t0 + secs(4)), Step::Start);
        assert_eq!(fake.did(), ["start", "remap"]);
    }

    #[test]
    fn pause_revoke_resume_grant_again() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        hyper.pause(t0);
        assert_eq!(check(&mut hyper, true, true, t0), Step::Nothing);
        assert_eq!(check(&mut hyper, true, false, t0), Step::Nothing);
        hyper
            .resume(Reading::fake(&[Permission::InputMonitoring]), t0)
            .unwrap_err();
        assert_eq!(check(&mut hyper, false, false, t0), Step::Nothing);
        assert_eq!(fake.did(), ["stop", "restore"]);
        assert_eq!(check(&mut hyper, false, true, t0), Step::Start);
        assert_eq!(fake.did(), ["start", "remap"]);
    }

    #[test]
    fn a_failed_restore_is_retried_less_and_less_until_it_works() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        fake.set(|w| w.restore_fails = true);
        hyper.pause(t0);
        assert_eq!(fake.did(), ["stop", "restore"]);
        // Paused for ten minutes, checked every two seconds.
        for s in (2..=600).step_by(2) {
            check(&mut hyper, true, true, t0 + secs(s));
        }
        let tries = fake.did();
        assert!(tries.iter().all(|did| *did == "restore"));
        assert!((10..=16).contains(&tries.len()), "{}", tries.len());
        fake.set(|w| w.restore_fails = false);
        assert_eq!(check(&mut hyper, true, true, t0 + secs(700)), Step::Restore);
        assert_eq!(fake.did(), ["restore"]);
        assert_eq!(check(&mut hyper, true, true, t0 + secs(900)), Step::Nothing);
        assert_eq!(fake.did(), [""; 0]);
    }

    #[test]
    fn a_dead_tap_is_replaced_and_caps_lock_is_plain_between_tries() {
        let (fake, t0) = (Fake::default(), Instant::now());
        let mut hyper = fake.running(t0);
        // Live at the last check, so replaced at once.
        check(&mut hyper, false, true, t0);
        fake.set(|w| w.tap_off = true);
        assert_eq!(check(&mut hyper, false, true, t0 + secs(2)), Step::Start);
        assert_eq!(fake.did(), ["stop", "start", "stop", "restore"]);
        assert_eq!(check(&mut hyper, false, true, t0 + secs(3)), Step::Wait);

        // One that dies before a check saw it live: stopped until due.
        fake.set(|w| w.tap_off = false);
        assert_eq!(check(&mut hyper, false, true, t0 + secs(4)), Step::Start);
        fake.set(|w| w.tap_off = true);
        fake.did();
        assert_eq!(check(&mut hyper, false, true, t0 + secs(6)), Step::Stop);
        assert_eq!(fake.did(), ["stop", "restore"]);
    }

    #[test]
    fn dropping_gives_caps_lock_back() {
        let fake = Fake::default();
        drop(fake.running(Instant::now()));
        assert_eq!(fake.did(), ["stop", "restore"]);
    }

    #[test]
    fn retries_back_off_to_a_minute() {
        let t0 = Instant::now();
        let mut retry = Retry::default();
        assert!(retry.due(t0));
        retry.attempted(t0);
        assert!(!retry.due(t0 + secs(1)));
        assert!(retry.due(t0 + secs(2)));
        retry.attempted(t0 + secs(2));
        assert!(!retry.due(t0 + secs(5)));
        assert!(retry.due(t0 + secs(6)));
        for _ in 0..50 {
            retry.attempted(t0 + secs(6));
        }
        assert!(!retry.due(t0 + secs(65)));
        assert!(retry.due(t0 + secs(66)));
    }

    #[test]
    fn stuck_only_after_a_grace_period() {
        let t0 = Instant::now();
        let mut retry = Retry::default();
        assert!(!retry.stuck(t0 + secs(100)));
        retry.attempted(t0);
        assert!(!retry.stuck(t0 + secs(4)));
        // From the first attempt, not the last.
        retry.attempted(t0 + secs(4));
        assert!(retry.stuck(t0 + secs(5)));
    }

    #[test]
    fn the_same_failure_is_logged_once() {
        let mut retry = Retry::default();
        assert!(retry.is_news("a"));
        assert!(!retry.is_news("a"));
        assert!(retry.is_news("b"));
        assert!(Retry::default().is_news("b"));
    }
}

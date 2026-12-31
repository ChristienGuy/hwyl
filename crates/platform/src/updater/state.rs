//! What to do when: pure, told of the time and of what Sparkle did.

use std::time::{Duration, SystemTime};

use super::{Status, Switches};

const DAILY: Duration = Duration::from_hours(24);
/// After a failure: at login the network is often not up yet.
const RETRY: Duration = Duration::from_hours(1);
/// Quitting takes a moment. After this it isn't going to happen.
const QUITTING: Duration = Duration::from_secs(120);

/// What [`State`] wants done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Check,
    Restart,
}

/// How a check ended, when it didn't end in an update being ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Done, or stopped because [`State::found`] said so.
    Fine,
    NoUpdate,
    /// They didn't give the administrator password it asked for.
    Canceled,
    Failed,
}

/// The newest version Sparkle found, shown or not.
#[derive(Debug)]
struct Found {
    version: String,
    /// It can go in without a click.
    alone: bool,
}

/// How far Sparkle has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    /// Asked to check, and perhaps downloading what it found.
    Checking,
    /// This check found one, and was told to stop there. Not done yet.
    LetGo,
    /// Its installer is at work. From some point on, which Sparkle doesn't tell, that one replaces
    /// the app as soon as it quits. Ends in `Ready` or `Idle`.
    Installing,
    /// Downloaded and checked: only a restart is left. Sparkle also installs it if the app quits.
    /// It doesn't check meanwhile. Ends when its installer does.
    Ready,
}

#[derive(Debug, Default)]
pub struct State {
    pub switches: Switches,
    pub status: Status,
    /// The version they asked for that failed, until the app takes it.
    pub failure: Option<String>,
    found: Option<Found>,
    pub phase: Phase,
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
    pub fn new(switches: Switches) -> Self {
        Self {
            switches,
            ..Self::default()
        }
    }

    /// That one never goes in by itself.
    pub fn needs_click(&self) -> bool {
        self.found.as_ref().is_some_and(|found| !found.alone)
    }

    /// Shows the update there is, if they want to see it.
    fn tell(&mut self) {
        if self.status == Status::None && self.switches.checks && self.found.is_some() {
            self.status = Status::Available;
        }
    }

    pub fn check(&mut self, now: SystemTime) -> Option<Do> {
        if self.phase != Phase::Idle {
            return None;
        }
        self.phase = Phase::Checking;
        // Until it has succeeded.
        self.last = Some((now, RETRY));
        Some(Do::Check)
    }

    /// Checks again first, so that it is the newest they get.
    pub fn install(&mut self, now: SystemTime) -> Option<Do> {
        if matches!(self.status, Status::None | Status::Working) {
            return None;
        }
        self.status = Status::Working;
        if self.phase == Phase::Ready {
            self.restarting = Some(now);
            return Some(Do::Restart);
        }
        // Not idle: goes on in `found`, `ready` or `finished`, wherever the check has got to.
        self.check(now)
    }

    /// They want the app to restart. Whether that has to be left to Sparkle, and is.
    pub fn restart(&mut self, now: SystemTime) -> (bool, Option<Do>) {
        if self.found.is_none() || !matches!(self.phase, Phase::Installing | Phase::Ready) {
            return (false, None);
        }
        self.status = Status::Working;
        self.restarting = Some(now);
        // Installing: goes on in `ready`, or fails.
        (true, (self.phase == Phase::Ready).then_some(Do::Restart))
    }

    /// Sparkle found `version`. Whether to download it. `alone`: it can go in without anybody.
    pub fn found(&mut self, version: String, alone: bool) -> bool {
        self.found = Some(Found { version, alone });
        let wanted = self.status == Status::Working;
        if !wanted {
            self.status = Status::None;
            self.tell();
        }
        let go_on = wanted || (self.switches.automatic && self.switches.checks && alone);
        self.phase = if go_on { Phase::Checking } else { Phase::LetGo };
        go_on
    }

    pub fn installing(&mut self) {
        self.phase = Phase::Installing;
    }

    pub fn ready(&mut self, now: SystemTime) -> Option<Do> {
        self.phase = Phase::Ready;
        (self.status == Status::Working).then(|| {
            self.restarting = Some(now);
            Do::Restart
        })
    }

    /// Whatever Sparkle had ready is gone too: it only ends then if its installer did.
    pub fn finished(&mut self, end: End, now: SystemTime) -> Option<Do> {
        let was = std::mem::take(&mut self.phase);
        let restarting = self.restarting.take().is_some();
        if end != End::Failed
            && let Some((_, wait)) = &mut self.last
        {
            *wait = DAILY;
        }
        if self.status == Status::Working && was == Phase::LetGo {
            // They asked after it had stopped, before it was done.
            return self.check(now);
        }
        match (end, self.status) {
            // Taken back, or already installed by Homebrew.
            (End::NoUpdate, _) => {
                self.found = None;
                self.status = Status::None;
            }
            // `restart` said that the app would.
            (End::Canceled, Status::Working) if restarting => self.failed(),
            (End::Canceled, Status::Working | Status::Failed) => self.status = Status::Available,
            (End::Fine | End::Failed, Status::Working) => self.failed(),
            _ => {}
        }
        None
    }

    pub fn failed(&mut self) {
        if self.status != Status::None {
            self.status = Status::Failed;
            self.failure = self.found.as_ref().map(|found| found.version.clone());
        }
    }

    /// Every minute. `free`: nobody would notice a restart.
    pub fn tick(&mut self, now: SystemTime, free: bool) -> Option<Do> {
        if let Some(since) = self.restarting
            && self.status == Status::Working
            && passed(since, QUITTING, now)
        {
            self.failed();
        }
        if !self.switches.checks {
            return None;
        }
        if self.phase == Phase::Ready {
            let waited = self
                .restarting
                .is_none_or(|since| passed(since, RETRY, now));
            if self.switches.automatic && self.status != Status::Working && waited && free {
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

    pub fn set(&mut self, switches: Switches, now: SystemTime) -> Option<Do> {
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
        } else if was.checks && self.status != Status::Working {
            // Only when switched: what came of an install since then stays.
            self.status = Status::None;
        }
        // Both are set by now, so this begins no check that either rules out.
        self.tick(now, false)
    }
}

#[cfg(test)]
mod tests {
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
                state: State::new(Switches { checks, automatic }),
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

    /// What they are told, of which version.
    fn told(state: &State) -> (Status, &str) {
        let version = state.found.as_ref().map_or("", |found| &found.version);
        (state.status, version)
    }

    fn available(version: &str) -> (Status, &str) {
        (Status::Available, version)
    }
    fn working(version: &str) -> (Status, &str) {
        (Status::Working, version)
    }
    fn failed(version: &str) -> (Status, &str) {
        (Status::Failed, version)
    }

    #[test]
    fn a_check_only_tells() {
        let mut fake = Fake::finds("2.0.0");
        assert_eq!(told(&fake.state), available("2.0.0"));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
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
        assert_eq!(told(&fake.state), working("2.0.0"));
        assert_eq!(fake.checks, 2);
        fake.install();
        assert_eq!(fake.checks, 2);
        assert!(fake.found("2.0.1"));
        assert_eq!(told(&fake.state), working("2.0.1"));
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
            assert_eq!(told(&fake.state), working("2.0.0"));
            assert!(fake.found("2.0.0"));
        }
    }

    #[test]
    fn a_failed_install_can_be_tried_again() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        fake.finished(End::Failed);
        assert_eq!(told(&fake.state), failed("2.0.0"));
        fake.install();
        assert_eq!(told(&fake.state), working("2.0.0"));
        assert_eq!(fake.checks, 3);
    }

    #[test]
    fn no_password_is_not_a_failure() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        fake.finished(End::Canceled);
        assert_eq!(told(&fake.state), available("2.0.0"));
    }

    /// Nobody else will restart the app.
    #[test]
    fn no_password_fails_a_restart_they_asked_for() {
        let mut fake = Fake::finds("2.0.0");
        fake.install();
        assert!(fake.found("2.0.0"));
        fake.state.installing();
        let (restarts, action) = fake.state.restart(fake.now);
        fake.did(action);
        assert!(restarts);
        fake.finished(End::Canceled);
        assert_eq!(fake.state.failure.as_deref(), Some("2.0.0"));
        assert_eq!(told(&fake.state), failed("2.0.0"));
        assert_eq!(fake.state.restart(fake.now), (false, None));
    }

    #[test]
    fn automatic_waits_until_nobody_would_notice() {
        let mut fake = Fake::new(true, true);
        fake.tick(MINUTE, true);
        assert!(fake.found("2.0.0"));
        fake.ready();
        assert_eq!(told(&fake.state), available("2.0.0"));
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
        assert_eq!(told(&fake.state), working("2.0.0"));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
        fake.tick(RETRY, true);
        assert_eq!(fake.restarts, 2);
        // Asked: says so.
        fake.install();
        fake.tick(QUITTING, true);
        assert_eq!(told(&fake.state), failed("2.0.0"));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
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
                    Status::Available
                } else {
                    Status::None
                };
                assert_eq!(
                    (fake.checks - 1, fake.state.status),
                    (usize::from(checks), shown),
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
            assert_eq!(told(&fake.state), working("2.0.0"));
            assert!(fake.found("2.0.0"));
            fake.finished(end);
            assert_eq!(told(&fake.state), status);
            // Checks were off already.
            fake.set_automatic(true);
            assert_eq!((fake.checks, told(&fake.state)), (2, status));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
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
            assert_eq!(told(&fake.state), shown("2.0.0"));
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
        assert_eq!(told(&fake.state), available("2.0.0"));
        // Still looks for newer ones.
        fake.tick(DAILY, true);
        assert!(!fake.state.found("3.0.0".to_owned(), false));
        fake.finished(End::Fine);
        assert_eq!(told(&fake.state), available("3.0.0"));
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
                assert_eq!(told(&fake.state), status);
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
            assert_eq!(told(&fake.state), working("2.0.0"));
            // The app is still there: it can be told again, and says so in the end.
            assert_eq!(fake.state.restart(fake.now), restart);
            fake.tick(QUITTING, false);
            assert_eq!(
                (fake.state.status, fake.state.failure.take()),
                (Status::Failed, Some("2.0.0".to_owned()))
            );
            assert_eq!(fake.state.restart(fake.now), restart);
            // The installer dies: the app can restart itself.
            fake.finished(End::Failed);
            assert_eq!(
                (fake.state.status, fake.state.failure.take()),
                (Status::Failed, Some("2.0.0".to_owned()))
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
            fake.state.installing();
            assert_eq!(fake.state.restart(fake.now), (true, None));
            if dies {
                fake.finished(End::Failed);
                assert_eq!(told(&fake.state), failed("2.0.0"));
                assert_eq!(fake.state.restart(fake.now), (false, None));
            } else {
                fake.ready();
                assert_eq!(fake.restarts, 1);
            }
            assert_eq!(fake.checks, 1);
        }
    }
}

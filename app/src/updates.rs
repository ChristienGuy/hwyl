//! Whether a newer release is out, and installing it: for the settings window
//! and the menu bar. [`Updater`] does both.
//!
//! Only released builds have one: any other never offers an update.

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::{App, Global};
#[cfg(any(test, feature = "snapshot"))]
use platform::updater::Pretend;
use platform::updater::{Options, Status, Switches, Updater};

use crate::config::Config;
use crate::{hyper, readiness};

/// Where a release can be got by hand.
const RELEASES: &str = "https://github.com/ChristienGuy/hwyl/releases";

#[derive(Default)]
struct Updates {
    engine: Option<Updater>,
    /// Someone asked for the app to restart, which the engine is to do.
    restarting: bool,
    /// An update someone asked for failed, and nobody was told: the page to get it from. Kept when a later
    /// check finds the version again.
    untold: Option<String>,
}

impl Global for Updates {}

/// The page of a release. `version` comes from the feed: anything but numbers
/// leads to the list of them.
fn release_page(version: &str) -> String {
    if version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        format!("{RELEASES}/tag/v{version}")
    } else {
        RELEASES.to_owned()
    }
}

/// What to say about a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    Update,
    /// Someone pressed it. Ends with the app restarting, or in `Failed`.
    Updating,
    /// It did, and they haven't been told: see [`failed_untold`].
    Failed,
}

/// Where it can be said. Never in both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The window's header, and the menu bar.
    InSight,
    /// Beside the version, for updates that go in by themselves.
    BesideVersion,
}

/// What to say there. Nothing while something is wrong: that comes first,
/// except over an update that is on its way.
pub fn offer(place: Place, cx: &App) -> Option<Offer> {
    let right_place = match place {
        Place::InSight => !automatic(cx),
        Place::BesideVersion => automatic(cx),
    };
    let offer = known(cx).filter(|_| right_place)?;
    (offer == Offer::Updating || !readiness::now(cx).is_wrong()).then_some(offer)
}

/// `None`: no newer version is.
fn known(cx: &App) -> Option<Offer> {
    match engine(cx)?.status() {
        Status::Working(_) => Some(Offer::Updating),
        Status::Available(_) | Status::Failed(_) if failed_untold(cx).is_some() => {
            Some(Offer::Failed)
        }
        Status::Available(_) | Status::Failed(_) => Some(Offer::Update),
        Status::None => None,
    }
}

fn engine(cx: &App) -> Option<&Updater> {
    cx.try_global::<Updates>()?.engine.as_ref()
}

/// Whether this build can install updates itself.
pub fn can_install(cx: &App) -> bool {
    engine(cx).is_some()
}

/// Whether updates go in by themselves, and the one there is, if any, can.
fn automatic(cx: &App) -> bool {
    let Switches { checks, automatic } = switches(cx);
    checks && automatic && engine(cx).is_some_and(|engine| !engine.needs_click())
}

/// If an update someone asked for failed, and they don't know yet, the page to
/// get it from. Call [`told`] once they do.
pub fn failed_untold(cx: &App) -> Option<&str> {
    cx.try_global::<Updates>()?.untold.as_deref()
}

/// They know that it failed.
pub fn told(cx: &mut App) {
    if failed_untold(cx).is_some() {
        cx.global_mut::<Updates>().untold = None;
    }
}

/// What every "Update" does, wherever it is.
pub fn update(cx: &mut App) {
    if matches!(known(cx), Some(Offer::Update | Offer::Failed))
        && let Some(engine) = engine(cx).cloned()
    {
        cx.global_mut::<Updates>().untold = None;
        engine.install();
    }
}

/// Restarts the app, whatever for. With an update that is ready, or nearly, the
/// engine has to do it: see [`Updater::restart`].
pub fn restart(cx: &mut App) {
    if engine(cx).cloned().is_some_and(|engine| engine.restart()) {
        cx.global_mut::<Updates>().restarting = true;
    } else {
        cx.restart();
    }
}

/// Call `f` when there may be something else to say.
pub fn on_change(cx: &mut App, f: impl FnMut(&mut App) + 'static) {
    cx.observe_global::<Updates>(f).detach();
}

/// The same, for as long as a view lives.
pub fn observe<V: 'static>(
    cx: &mut gpui_kit::Context<V>,
    f: impl FnMut(&mut V, &mut gpui_kit::Context<V>) + 'static,
) -> gpui_kit::Subscription {
    cx.observe_global::<Updates>(f)
}

/// Starts checking, for as long as the app runs.
pub fn init(cx: &mut App) {
    begin(Updater::start, cx);
}

fn begin(start: impl FnOnce(Options) -> Option<Updater>, cx: &mut App) {
    let not_now = Box::new(hyper::recording(cx));
    let switches = switches(cx);
    connect(
        |on_change| {
            start(Options {
                switches,
                not_now,
                on_change,
            })
        },
        cx,
    );
}

fn switches(cx: &App) -> Switches {
    let config = cx.global::<Config>();
    Switches {
        checks: config.check_for_updates,
        automatic: config.update_automatically,
    }
}

/// Uses the engine `start` gives, if any, and keeps it to the config.
fn connect(start: impl FnOnce(Box<dyn Fn()>) -> Option<Updater>, cx: &mut App) {
    let (signal, mut signals) = mpsc::unbounded();
    let Some(engine) = start(Box::new(move || drop(signal.unbounded_send(())))) else {
        return;
    };
    cx.set_global(Updates {
        engine: Some(engine.clone()),
        ..Updates::default()
    });
    cx.spawn(async move |cx| {
        while signals.next().await.is_some() {
            cx.update(changed);
        }
    })
    .detach();
    cx.observe_global::<Config>(move |cx| engine.set(switches(cx)))
        .detach();
}

/// The engine's status may have changed.
fn changed(cx: &mut App) {
    let Some(engine) = engine(cx).cloned() else {
        return;
    };
    // Tells observers.
    let updates = cx.global_mut::<Updates>();
    let failure = engine.take_failure();
    if failure.is_some() && updates.restarting {
        // They still want that, and hear of the update after it. The engine
        // has given this one up, or takes two minutes to fail again.
        restart(cx);
        return;
    }
    if engine.status() == Status::None {
        // Nothing to get any more.
        updates.untold = None;
    } else if let Some(version) = failure {
        updates.untold = Some(release_page(&version));
    }
}

/// Pretend this is a local build, which can't install updates (pictures and tests).
#[cfg(any(test, feature = "snapshot"))]
pub fn pretend_local(cx: &mut App) {
    cx.set_global(Updates::default());
}

/// Pretend this build can install updates (pictures and tests).
#[cfg(any(test, feature = "snapshot"))]
pub fn pretend(cx: &mut App) {
    connect(
        |on_change| Some(Updater::pretend(Status::None, on_change)),
        cx,
    );
    engine(cx).expect("just connected").set(switches(cx));
}

/// Pretend that Sparkle got to `next` (pictures and tests).
#[cfg(any(test, feature = "snapshot"))]
pub fn pretend_next(next: Pretend, cx: &mut App) {
    engine(cx)
        .cloned()
        .expect("`pretend` comes first")
        .pretend_next(next);
}

#[cfg(any(test, feature = "snapshot"))]
pub fn pretend_found(version: &str, cx: &mut App) {
    let version = version.to_owned();
    pretend_next(
        Pretend::Found {
            version,
            alone: true,
        },
        cx,
    );
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui_kit::TestAppContext;

    use super::*;
    use crate::hyper::app_tests::running;

    /// Newer than any real one.
    const NEW: &str = "999.0.0";

    fn switch(on: bool, cx: &mut App) {
        cx.set_global(Config {
            check_for_updates: on,
            ..Config::default()
        });
    }

    const PAGE: &str = "https://github.com/ChristienGuy/hwyl/releases/tag/v999.0.0";

    /// A release build that found [`NEW`].
    fn found(cx: &mut TestAppContext) {
        cx.update(|cx| {
            switch(true, cx);
            pretend(cx);
            pretend_found(NEW, cx);
        });
        cx.run_until_parked();
    }

    fn next(next: Pretend, cx: &mut TestAppContext) {
        cx.update(|cx| pretend_next(next, cx));
        cx.run_until_parked();
    }

    fn offered(cx: &mut TestAppContext) -> Option<Offer> {
        cx.update(|cx| known(cx))
    }

    fn untold(cx: &mut TestAppContext) -> Option<String> {
        cx.update(|cx| failed_untold(cx).map(str::to_owned))
    }

    /// How many requests the engine would have sent.
    fn requests(cx: &mut TestAppContext) -> usize {
        cx.update(|cx| engine(cx).unwrap().pretend_checks())
    }

    #[gpui_kit::test]
    fn the_engine_follows_the_config(cx: &mut TestAppContext) {
        found(cx);
        assert_eq!(offered(cx), Some(Offer::Update));
        assert_eq!(requests(cx), 1);
        cx.update(|cx| cx.global_mut::<Config>().update_automatically = true);
        // It gets the one it found now, not tomorrow.
        assert_eq!(requests(cx), 2);
        next(Pretend::Failed, cx);
        cx.update(|cx| cx.global_mut::<Config>().check_for_updates = false);
        assert_eq!(offered(cx), None);
        cx.update(|cx| {
            let config = cx.global_mut::<Config>();
            config.check_for_updates = true;
            config.update_automatically = false;
        });
        assert_eq!(offered(cx), Some(Offer::Update));
        assert_eq!(requests(cx), 2);
        // It was off, so this is a change.
        cx.update(|cx| cx.global_mut::<Config>().update_automatically = true);
        assert_eq!(requests(cx), 3);
    }

    /// One save of the file can change both.
    #[gpui_kit::test]
    fn checks_off_with_automatic_on_asks_nobody(cx: &mut TestAppContext) {
        found(cx);
        cx.update(|cx| {
            let config = cx.global_mut::<Config>();
            config.check_for_updates = false;
            config.update_automatically = true;
        });
        assert_eq!(offered(cx), None);
        assert_eq!(requests(cx), 1);
        // Both arrived: it goes for the one it knows as soon as it may.
        cx.update(|cx| cx.global_mut::<Config>().check_for_updates = true);
        assert_eq!(requests(cx), 2);
    }

    #[gpui_kit::test]
    fn the_engines_changes_reach_the_app(cx: &mut TestAppContext) {
        found(cx);
        let told = Arc::new(AtomicUsize::new(0));
        let count = told.clone();
        cx.update(|cx| {
            on_change(cx, move |_| {
                count.fetch_add(1, Ordering::SeqCst);
            });
        });
        // Not through `update`: as when the engine gets somewhere by itself.
        cx.update(|cx| engine(cx).unwrap().clone().install());
        cx.run_until_parked();
        assert_eq!(told.load(Ordering::SeqCst), 1);
        assert_eq!(offered(cx), Some(Offer::Updating));
    }

    #[gpui_kit::test]
    fn switching_off_hides_what_nobody_asked_for(cx: &mut TestAppContext) {
        cx.update(|cx| {
            switch(false, cx);
            pretend(cx);
            pretend_found(NEW, cx);
        });
        assert_eq!(offered(cx), None);
        cx.update(|cx| switch(true, cx));
        assert_eq!(offered(cx), Some(Offer::Update));
        // Asked for before.
        cx.update(update);
        cx.update(|cx| switch(false, cx));
        assert_eq!(offered(cx), Some(Offer::Updating));
        next(Pretend::Failed, cx);
        assert_eq!(untold(cx).as_deref(), Some(PAGE));
        assert_eq!(offered(cx), Some(Offer::Failed));
    }

    #[gpui_kit::test]
    fn only_a_failure_after_a_press_is_told_and_once(cx: &mut TestAppContext) {
        found(cx);
        next(Pretend::Failed, cx);
        assert_eq!(untold(cx), None);
        cx.update(update);
        next(Pretend::Failed, cx);
        assert_eq!(untold(cx).as_deref(), Some(PAGE));
        // Until someone tells them, whatever a check finds.
        cx.update(|cx| pretend_found(NEW, cx));
        cx.run_until_parked();
        assert_eq!(offered(cx), Some(Offer::Failed));
        assert_eq!(untold(cx).as_deref(), Some(PAGE));
        cx.update(told);
        cx.update(|cx| pretend_found(NEW, cx));
        next(Pretend::Failed, cx);
        assert_eq!(untold(cx), None);
        // Pressed again, then found out to be gone.
        cx.update(update);
        next(Pretend::Failed, cx);
        assert_eq!(untold(cx).as_deref(), Some(PAGE));
        next(Pretend::Gone, cx);
        assert_eq!(untold(cx), None);
    }

    /// `Failed`, then `Failed` again before the app looks.
    #[gpui_kit::test]
    fn failing_again_at_once_is_told_again(cx: &mut TestAppContext) {
        found(cx);
        cx.update(update);
        next(Pretend::Failed, cx);
        cx.update(told);
        cx.update(|cx| {
            update(cx);
            pretend_next(Pretend::Failed, cx);
        });
        cx.run_until_parked();
        assert_eq!(untold(cx).as_deref(), Some(PAGE));
    }

    /// How often GPUI restarted the app.
    fn restarts(cx: &mut TestAppContext) -> Arc<AtomicUsize> {
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        cx.update(|cx| {
            cx.on_app_restart(move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
            })
            .detach();
        });
        count
    }

    #[gpui_kit::test]
    fn the_app_restarts_itself_with_no_update_ready(cx: &mut TestAppContext) {
        let restarts = restarts(cx);
        // Without the engine, and with one that only knows of an update.
        cx.update(restart);
        assert_eq!(restarts.load(Ordering::SeqCst), 1);
        found(cx);
        cx.update(restart);
        assert_eq!(restarts.load(Ordering::SeqCst), 2);
        assert_eq!(offered(cx), Some(Offer::Update));
    }

    #[gpui_kit::test]
    fn a_restart_is_left_to_an_update_that_is_ready(cx: &mut TestAppContext) {
        for ready in [Pretend::Installing, Pretend::Ready] {
            let restarts = restarts(cx);
            found(cx);
            cx.update(|cx| cx.global_mut::<Config>().update_automatically = true);
            cx.update(|cx| pretend_found(NEW, cx));
            next(ready, cx);
            cx.update(restart);
            cx.run_until_parked();
            assert_eq!(restarts.load(Ordering::SeqCst), 0);
            assert_eq!(offered(cx), Some(Offer::Updating));
            // It is ready, but the app hasn't quit: the engine tries again.
            next(Pretend::Ready, cx);
            next(Pretend::StillOpen, cx);
            assert_eq!(restarts.load(Ordering::SeqCst), 0);
            assert_eq!(offered(cx), Some(Offer::Updating));
            // It gave up. They asked for a restart, not for the update.
            next(Pretend::Failed, cx);
            assert_eq!(restarts.load(Ordering::SeqCst), 1);
            assert_eq!(untold(cx), None);
        }
    }

    #[gpui_kit::test]
    fn a_release_starts_the_engine_as_the_config_says(cx: &mut TestAppContext) {
        for (checks, automatic) in [(true, false), (false, true)] {
            let _hyper = running(cx);
            let given = Rc::new(RefCell::new(None));
            let keep = given.clone();
            cx.update(|cx| {
                cx.set_global(Config {
                    check_for_updates: checks,
                    update_automatically: automatic,
                    ..Config::default()
                });
                let engine = move |options: Options| {
                    keep.replace(Some((options.switches, options.not_now)));
                    Some(Updater::pretend(Status::None, options.on_change))
                };
                begin(engine, cx);
                assert!(can_install(cx));
            });
            let (switches, not_now) = given.take().unwrap();
            assert_eq!(switches, Switches { checks, automatic });
            assert!(!not_now());
            let row = cx.update(hyper::Recording::start);
            assert!(not_now());
            drop(row);
        }
    }

    #[gpui_kit::test]
    fn a_build_without_the_engine_offers_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            switch(true, cx);
            begin(|_| None, cx);
            assert!(!can_install(cx) && !automatic(cx));
            assert_eq!(known(cx), None);
            update(cx);
        });
    }

    #[test]
    fn only_numbers_become_a_link() {
        assert_eq!(release_page("999.0.0"), PAGE);
        for version in ["1.2.3-beta.1", "1.2.3/../../evil", "1.2.x", " 1.2.3"] {
            assert_eq!(release_page(version), RELEASES, "{version}");
        }
    }
}

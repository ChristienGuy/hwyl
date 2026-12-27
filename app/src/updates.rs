//! Whether a newer release is out, and installing it: for the settings window
//! and the menu bar.
//!
//! Released builds have [`Updater`], which does both (HELM-59). Without it, this
//! asks GitHub shortly after launch, then about daily (HELM-52), and "Update"
//! opens the release's page.
//!
//! That request says nothing about this Mac or its Hwyl, and only a version
//! number is taken from the answer. A check that fails is logged, no more.
//!
//! Builds with debug assertions ask only `$HWYL_UPDATE_URL`, and nobody if it
//! isn't set. Release builds don't read it.

use std::fmt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::{App, Global};
#[cfg(feature = "snapshot")]
use platform::updater::Pretend;
use platform::updater::{Options, Status, Updater};
use serde::Deserialize;

use crate::config::Config;
use crate::hyper;

/// Where releases are published. The source repo is private. Its latest release
/// must be Hwyl's: see [`latest_url`].
const REPO: &str = "ChristienGuy/homebrew-tap";

const CURL: &str = "/usr/bin/curl";
const TIMEOUT_SECS: &str = "20";
/// Largest answer read. Real ones are a few kilobytes.
const MAX_BYTES: &str = "1000000";

/// Out of the way of launching.
const AFTER_LAUNCH: Duration = Duration::from_secs(10);
const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
/// After a failure: at login the network is often not up yet.
const RETRY: Duration = Duration::from_secs(60 * 60);
/// How often to see whether a check is due. A day-long timer would stand
/// still while the Mac sleeps.
const POLL: Duration = Duration::from_secs(15 * 60);

/// A release's version: `0.10.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Version {
    /// Exactly three plain numbers, so prereleases and junk are `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let plain =
                part.bytes().all(|b| b.is_ascii_digit()) && (part == "0" || !part.starts_with('0'));
            // Empty and too large fail here.
            plain.then(|| part.parse().ok()).flatten()
        });
        let version = Self {
            major: parts.next()??,
            minor: parts.next()??,
            patch: parts.next()??,
        };
        parts.next().is_none().then_some(version)
    }

    /// The one running.
    fn current() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION"))
    }

    /// Its page. Built here, never taken from the answer.
    pub fn release_url(self) -> String {
        format!("https://github.com/{REPO}/releases/tag/v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// What is used of GitHub's description of a release.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

impl Release {
    /// `None` unless it is a finished release of Hwyl: the tap may hold other
    /// apps, and a release can be out before its DMG.
    fn version(&self) -> Option<Version> {
        let version = Version::parse(self.tag_name.strip_prefix('v')?)?;
        let dmg = format!("Hwyl-{version}.dmg");
        let ours = self.assets.iter().any(|asset| asset.name == dmg);
        (ours && !self.draft && !self.prerelease).then_some(version)
    }
}

/// The latest version, from GitHub's answer. `Ok(None)`: there is none.
fn read(status: &str, body: &str) -> Result<Option<Version>, String> {
    match status {
        "200" => serde_json::from_str::<Release>(body)
            .map(|release| release.version())
            .map_err(|err| format!("unexpected answer: {err}")),
        // No release yet, or no repo.
        "404" => Ok(None),
        _ => Err(format!("HTTP {status}")),
    }
}

/// The request for `url`. Uses the proxy that `$https_proxy` and the like name.
fn request(url: &str) -> Command {
    let protocols = if cfg!(any(test, debug_assertions)) {
        "=https,http"
    } else {
        "=https"
    };
    let mut curl = Command::new(CURL);
    // First, or it does nothing: ignore the user's ~/.curlrc.
    curl.arg("--disable")
        .args(["--silent", "--show-error"])
        .args(["--proto", protocols])
        .args(["--max-time", TIMEOUT_SECS])
        .args(["--max-filesize", MAX_BYTES])
        // GitHub wants one. Says neither the app nor curl's version.
        .args(["--user-agent", "update-check"])
        .args(["--header", "Accept: application/vnd.github+json"])
        .args(["--write-out", "\n%{http_code}"])
        .args(["--url", url])
        .stdin(Stdio::null());
    curl
}

/// Sends `request` and reads the latest version. Blocks for up to
/// [`TIMEOUT_SECS`].
fn send(mut request: Command) -> Result<Option<Version>, String> {
    let output = request.output().map_err(|err| format!("{CURL}: {err}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(err.trim().to_owned());
    }
    let answer = String::from_utf8_lossy(&output.stdout);
    let (body, status) = answer.rsplit_once('\n').unwrap_or(("", &answer));
    read(status, body)
}

/// Where to ask. `None`: don't.
#[cfg(debug_assertions)]
fn url() -> Option<String> {
    std::env::var("HWYL_UPDATE_URL").ok()
}

#[cfg(not(debug_assertions))]
fn url() -> Option<String> {
    Some(latest_url())
}

/// The latest release of the whole repo. One of anything else there hides
/// Hwyl's, so publish others with "Set as the latest release" off.
#[cfg_attr(all(debug_assertions, not(test)), allow(dead_code))]
fn latest_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

/// What checks have found, and when the next is due. Not kept across launches.
#[derive(Debug, Default)]
struct Updates {
    /// Checks and installs instead: the last two fields are unused.
    engine: Option<Updater>,
    /// How many failures of the engine were dealt with.
    failures: usize,
    /// Someone asked for the app to restart, which the engine is to do.
    restarting: bool,
    /// An update someone asked for failed, and nobody was told: the page to get it from. Kept when a later
    /// check finds the version again.
    untold: Option<String>,
    latest: Option<Version>,
    /// The last check: when it began, and how long until the next.
    last: Option<(SystemTime, Duration)>,
}

impl Global for Updates {}

impl Updates {
    fn due(&self, now: SystemTime) -> bool {
        self.last.is_none_or(|(began, wait)| {
            // An error: the clock was put back.
            now.duration_since(began)
                .map_or(true, |since| since >= wait)
        })
    }

    /// Before the answer, so another check doesn't start meanwhile.
    fn began(&mut self, now: SystemTime) {
        self.last = Some((now, RETRY));
    }

    fn answered(&mut self, latest: Option<Version>) {
        self.latest = latest;
        if let Some((_, wait)) = &mut self.last {
            *wait = DAILY;
        }
    }

    fn newer_than(&self, current: Option<Version>) -> Option<Version> {
        self.latest.filter(|&latest| Some(latest) > current)
    }
}

/// What to say about a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    Update,
    /// Someone pressed it. Ends with the app restarting, or in `Update` again.
    Updating,
}

/// `None`: nothing newer is known.
pub fn offer(cx: &App) -> Option<Offer> {
    let Some(engine) = engine(cx) else {
        return available(cx).map(|_| Offer::Update);
    };
    match engine.status() {
        Status::Working(_) => Some(Offer::Updating),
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
pub fn automatic(cx: &App) -> bool {
    let (checks, automatic) = switches(cx);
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

/// The newer version, in a build that can't install it, if checking is on.
fn available(cx: &App) -> Option<Version> {
    if !cx.global::<Config>().check_for_updates {
        return None;
    }
    cx.try_global::<Updates>()?.newer_than(Version::current())
}

/// What every "Update" does, wherever it is: installs the newer version, or
/// opens its page.
pub fn update(cx: &mut App) {
    if let Some(engine) = engine(cx).cloned() {
        if offer(cx) == Some(Offer::Update) {
            cx.global_mut::<Updates>().untold = None;
            engine.install();
        }
    } else if let Some(version) = available(cx) {
        cx.open_url(&version.release_url());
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

/// Starts checking, for as long as the app runs. After `hyper::init`.
pub fn init(cx: &mut App) {
    let ask = url().map(|url| Arc::new(move || send(request(&url))) as Ask);
    begin(Updater::start, ask, cx);
}

/// One of the two: the engine, if `start_engine` gives one, or `ask`.
fn begin(start_engine: impl FnOnce(Options) -> Option<Updater>, ask: Option<Ask>, cx: &mut App) {
    let recording = hyper::recording(cx);
    let (checks, automatic) = switches(cx);
    let engine = |on_change| {
        start_engine(Options {
            checks,
            automatic,
            not_now: Box::new(recording),
            on_change,
        })
    };
    if connect(engine, cx) {
        return;
    }
    let Some(ask) = ask else {
        log::info!("development build: not checking for updates");
        return;
    };
    start(ask, cx);
}

fn switches(cx: &App) -> (bool, bool) {
    let config = cx.global::<Config>();
    (config.check_for_updates, config.update_automatically)
}

/// Uses the engine `start` gives, if any, and keeps it to the config.
fn connect(start: impl FnOnce(Box<dyn Fn()>) -> Option<Updater>, cx: &mut App) -> bool {
    let (signal, mut signals) = mpsc::unbounded();
    let Some(engine) = start(Box::new(move || drop(signal.unbounded_send(())))) else {
        return false;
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
    let mut set = switches(cx);
    cx.observe_global::<Config>(move |cx| {
        let (checks, automatic) = switches(cx);
        let was = std::mem::replace(&mut set, (checks, automatic));
        // Off first and on last: either setting going on can begin a check.
        if !checks && was.0 {
            engine.set_checks(false);
        }
        if automatic != was.1 {
            engine.set_automatic(automatic);
        }
        if checks && !was.0 {
            engine.set_checks(true);
        }
    })
    .detach();
    true
}

/// The engine's status may have changed.
fn changed(cx: &mut App) {
    let Some(engine) = engine(cx).cloned() else {
        return;
    };
    // Tells observers.
    let updates = cx.global_mut::<Updates>();
    let failures = engine.failures();
    let failed = std::mem::replace(&mut updates.failures, failures) < failures;
    if failed && updates.restarting {
        // They still want that, and hear of the update after it. The engine
        // has given this one up, or takes two minutes to fail again.
        restart(cx);
        return;
    }
    match engine.status() {
        // Nothing to get any more.
        Status::None => updates.untold = None,
        Status::Available(version) | Status::Working(version) | Status::Failed(version)
            if failed =>
        {
            updates.untold = Some(Version::parse(&version).map_or_else(
                || format!("https://github.com/{REPO}/releases"),
                Version::release_url,
            ));
        }
        _ => {}
    }
}

/// Finds the latest version, blocking. Tests fake it.
type Ask = Arc<dyn Fn() -> Result<Option<Version>, String> + Send + Sync>;

fn start(ask: Ask, cx: &mut App) {
    cx.set_global(Updates::default());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(AFTER_LAUNCH).await;
        // Turned back on in settings: no need to wait for the next poll.
        let again = ask.clone();
        cx.update(|cx| {
            cx.observe_global::<Config>(move |cx| check(&again, cx))
                .detach();
        });
        loop {
            cx.update(|cx| check(&ask, cx));
            cx.background_executor().timer(POLL).await;
        }
    })
    .detach();
}

/// Asks, off the main thread, if checking is on and it is time.
fn check(ask: &Ask, cx: &mut App) {
    let now = SystemTime::now();
    if !cx.global::<Config>().check_for_updates || !cx.global::<Updates>().due(now) {
        return;
    }
    cx.global_mut::<Updates>().began(now);
    let ask = ask.clone();
    let answer = cx.background_executor().spawn(async move { ask() });
    cx.spawn(async move |cx| match answer.await {
        Ok(latest) => {
            match latest {
                Some(latest) => log::info!("latest release: {latest}"),
                None => log::info!("no release found"),
            }
            cx.update(|cx| cx.global_mut::<Updates>().answered(latest));
        }
        Err(err) => log::info!("update check failed: {err}"),
    })
    .detach();
}

/// Pretend a check found `latest` (snapshots only).
#[cfg(feature = "snapshot")]
pub fn force(latest: Option<&str>, cx: &mut App) {
    cx.set_global(Updates {
        latest: latest.and_then(Version::parse),
        ..Updates::default()
    });
}

/// Pretend this build can install updates (snapshots only).
#[cfg(feature = "snapshot")]
pub fn pretend(cx: &mut App) {
    connect(
        |on_change| Some(Updater::pretend(Status::None, on_change)),
        cx,
    );
    let (checks, automatic) = switches(cx);
    let engine = engine(cx).unwrap();
    engine.set_automatic(automatic);
    engine.set_checks(checks);
}

/// Pretend that Sparkle got to `next` (snapshots only).
#[cfg(feature = "snapshot")]
pub fn pretend_next(next: Pretend, cx: &mut App) {
    engine(cx).cloned().unwrap().pretend_next(next);
}

#[cfg(feature = "snapshot")]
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
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn release(tag: &str, dmg: &str) -> String {
        format!(
            r#"{{"url": "https://example.com", "tag_name": "{tag}", "draft": false,
                "prerelease": false, "assets": [{{"name": "a.txt"}}, {{"name": "{dmg}"}}]}}"#
        )
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version("0.10.0") > version("0.9.0"));
        assert!(version("0.9.10") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(version("0.10.0").to_string(), "0.10.0");
    }

    #[test]
    fn prereleases_and_junk_are_not_versions() {
        for junk in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.",
            ".1.2",
            "1..2",
            "1.2.3-beta.1",
            "1.2.3+5",
            "+1.2.3",
            "-1.2.3",
            " 1.2.3",
            "v1.2.3",
            "01.2.3",
            "1.2.x",
            "1.2.３",
            "99999999999.0.0",
            "1.2.3/../../evil",
        ] {
            assert_eq!(Version::parse(junk), None, "{junk}");
        }
    }

    #[test]
    fn the_running_version_is_one() {
        assert!(Version::current().is_some());
    }

    #[test]
    fn the_answer_names_a_version() {
        let body = release("v0.2.0", "Hwyl-0.2.0.dmg");
        assert_eq!(read("200", &body), Ok(Some(version("0.2.0"))));
    }

    #[test]
    fn releases_to_ignore() {
        let good = release("v0.2.0", "Hwyl-0.2.0.dmg");
        for body in [
            release("0.2.0", "Hwyl-0.2.0.dmg"),
            release("v0.2.0-rc.1", "Hwyl-0.2.0-rc.1.dmg"),
            release("nightly", "Hwyl-nightly.dmg"),
            // Another app's, or one still being uploaded.
            release("v0.2.0", "Other-0.2.0.dmg"),
            release("v0.2.0", "Hwyl-0.1.0.dmg"),
            r#"{"tag_name": "v0.2.0"}"#.to_owned(),
            good.replace(r#""draft": false"#, r#""draft": true"#),
            good.replace(r#""prerelease": false"#, r#""prerelease": true"#),
        ] {
            assert_eq!(read("200", &body), Ok(None), "{body}");
        }
    }

    #[test]
    fn no_repo_is_no_release_and_the_rest_are_failures() {
        assert_eq!(read("404", r#"{"message": "Not Found"}"#), Ok(None));
        for (status, body) in [
            ("403", "{}"),
            ("301", "{}"),
            ("500", ""),
            ("000", ""),
            ("200", ""),
            ("200", "<html>"),
            ("200", "[]"),
        ] {
            assert!(read(status, body).is_err(), "{status} {body}");
        }
    }

    #[test]
    fn links_stay_in_the_repo() {
        let releases = "https://github.com/ChristienGuy/homebrew-tap/releases/";
        assert_eq!(
            version("0.2.0").release_url(),
            format!("{releases}tag/v0.2.0")
        );
        assert_eq!(
            latest_url(),
            "https://api.github.com/repos/ChristienGuy/homebrew-tap/releases/latest"
        );
    }

    #[test]
    fn only_a_newer_version_is_told() {
        let current = Some(version("0.2.0"));
        let mut updates = Updates::default();
        assert_eq!(updates.newer_than(current), None);
        for (latest, told) in [("0.1.9", false), ("0.2.0", false), ("0.10.0", true)] {
            updates.answered(Some(version(latest)));
            assert_eq!(updates.newer_than(current).is_some(), told, "{latest}");
        }
        // Taken back.
        updates.answered(None);
        assert_eq!(updates.newer_than(current), None);
    }

    #[test]
    fn checks_daily_and_sooner_after_a_failure() {
        let t0 = SystemTime::now();
        let secs = Duration::from_secs(1);
        let mut updates = Updates::default();
        assert!(updates.due(t0));
        updates.began(t0);
        assert!(!updates.due(t0));
        // No answer.
        assert!(!updates.due(t0 + RETRY - secs));
        assert!(updates.due(t0 + RETRY));
        updates.answered(None);
        assert!(!updates.due(t0 + RETRY));
        assert!(updates.due(t0 + DAILY));
        assert!(updates.due(t0 - secs));
    }

    /// Asks `url` itself, whatever proxy the environment names.
    fn ask(url: &str) -> Result<Option<Version>, String> {
        let mut request = request(url);
        request.args(["--noproxy", "*"]);
        send(request)
    }

    /// Answers one request at the returned URL; joining gives what was sent.
    fn serve(answer: String) -> (String, std::thread::JoinHandle<String>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", server.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !request.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0, "request cut short");
                request.extend(&chunk[..n]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(request).unwrap()
        });
        (url, served)
    }

    #[test]
    fn a_request_says_nothing_about_this_mac() {
        let body = release("v0.2.0", "Hwyl-0.2.0.dmg");
        let (url, served) = serve(format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ));
        assert_eq!(ask(&url), Ok(Some(version("0.2.0"))));
        let request = served.join().unwrap();
        let host = url
            .strip_prefix("http://")
            .and_then(|u| u.strip_suffix("/latest"));
        assert_eq!(
            request,
            format!(
                "GET /latest HTTP/1.1\r\nHost: {}\r\nUser-Agent: update-check\r\n\
                 Accept: application/vnd.github+json\r\n\r\n",
                host.unwrap()
            )
        );
    }

    #[test]
    fn a_redirect_is_not_followed_and_no_server_is_a_failure() {
        let (url, served) = serve(
            "HTTP/1.1 302 Found\r\nLocation: file:///etc/hosts\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n"
                .to_owned(),
        );
        assert_eq!(ask(&url), Err("HTTP 302".to_owned()));
        served.join().unwrap();
        // Nothing listens there now.
        let err = ask(&url).unwrap_err();
        assert!(!err.is_empty());
        assert!(ask("file:///etc/hosts").is_err());
    }
}

/// Needs GPUI's test app: `cargo test -p hwyl --features snapshot`.
#[cfg(all(test, feature = "snapshot"))]
mod switch_tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui_kit::TestAppContext;

    use super::*;
    use crate::hyper::app_tests::running;

    /// Newer than any real one.
    const NEW: &str = "999.0.0";

    /// An `Ask` that finds [`NEW`], and how often it was asked.
    fn ask() -> (Ask, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        let ask = move || {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(Version::parse(NEW))
        };
        (Arc::new(ask), count)
    }

    fn switch(on: bool, cx: &mut App) {
        cx.set_global(Config {
            check_for_updates: on,
            ..Config::default()
        });
    }

    fn known(cx: &mut TestAppContext) -> bool {
        cx.update(|cx| available(cx).is_some())
    }

    fn pass(time: Duration, cx: &mut TestAppContext) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    const PAGE: &str = "https://github.com/ChristienGuy/homebrew-tap/releases/tag/v999.0.0";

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
        cx.update(|cx| offer(cx))
    }

    fn untold(cx: &mut TestAppContext) -> Option<String> {
        cx.update(|cx| failed_untold(cx).map(str::to_owned))
    }

    fn state(cx: &mut TestAppContext) -> String {
        cx.update(|cx| format!("{:?}", engine(cx).unwrap()))
    }

    #[gpui_kit::test]
    fn the_engine_follows_the_config(cx: &mut TestAppContext) {
        found(cx);
        assert_eq!(offered(cx), Some(Offer::Update));
        assert!(state(cx).contains("busy: false"), "{}", state(cx));
        cx.update(|cx| cx.global_mut::<Config>().update_automatically = true);
        assert!(state(cx).contains("automatic: true"), "{}", state(cx));
        // It gets the one it found now, not tomorrow.
        assert!(state(cx).contains("busy: true"), "{}", state(cx));
        next(Pretend::Failed, cx);
        cx.update(|cx| cx.global_mut::<Config>().check_for_updates = false);
        assert!(state(cx).contains("checks: false"), "{}", state(cx));
        assert_eq!(offered(cx), None);
        cx.update(|cx| {
            let config = cx.global_mut::<Config>();
            config.check_for_updates = true;
            config.update_automatically = false;
        });
        assert!(state(cx).contains("checks: true"), "{}", state(cx));
        assert!(state(cx).contains("automatic: false"), "{}", state(cx));
        assert_eq!(offered(cx), Some(Offer::Update));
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
        assert!(state(cx).contains("checks: false"), "{}", state(cx));
        assert!(state(cx).contains("automatic: true"), "{}", state(cx));
        assert!(state(cx).contains("busy: false"), "{}", state(cx));
    }

    #[gpui_kit::test]
    fn the_engines_changes_reach_the_app(cx: &mut TestAppContext) {
        found(cx);
        let told = Arc::new(AtomicUsize::new(0));
        let count = told.clone();
        cx.update(|cx| {
            on_change(cx, move |_| {
                count.fetch_add(1, Ordering::SeqCst);
            })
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
        assert_eq!(offered(cx), Some(Offer::Update));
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
        assert_eq!(offered(cx), Some(Offer::Update));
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
            .detach()
        });
        count
    }

    #[gpui_kit::test]
    fn the_app_restarts_itself_with_no_update_ready(cx: &mut TestAppContext) {
        let restarts = restarts(cx);
        // Without the engine, and with one that only knows of an update.
        cx.update(|cx| force(Some(NEW), cx));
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
    fn a_release_uses_the_engine_alone_as_the_config_says(cx: &mut TestAppContext) {
        for (checks, automatic) in [(true, false), (false, true)] {
            let _hyper = running(cx);
            let (ask, count) = ask();
            let given = Rc::new(RefCell::new(None));
            let keep = given.clone();
            cx.update(|cx| {
                cx.set_global(Config {
                    check_for_updates: checks,
                    update_automatically: automatic,
                    ..Config::default()
                });
                let engine = move |options: Options| {
                    keep.replace(Some((options.checks, options.automatic, options.not_now)));
                    Some(Updater::pretend(Status::None, options.on_change))
                };
                begin(engine, Some(ask), cx);
                assert!(can_install(cx));
            });
            let (gave_checks, gave_automatic, not_now) = given.take().unwrap();
            assert_eq!((gave_checks, gave_automatic), (checks, automatic));
            assert!(!not_now());
            let row = cx.update(|cx| hyper::Recording::start(cx));
            assert!(not_now());
            drop(row);
            // Nobody else is asked.
            cx.update(|cx| cx.global_mut::<Config>().check_for_updates = true);
            pass(AFTER_LAUNCH, cx);
            pass(POLL * 3, cx);
            assert_eq!(count.load(Ordering::SeqCst), 0);
        }
    }

    #[gpui_kit::test]
    fn a_build_without_the_engine_asks(cx: &mut TestAppContext) {
        let (ask, count) = ask();
        cx.update(|cx| {
            switch(true, cx);
            begin(|_| None, Some(ask), cx);
            assert!(!can_install(cx));
        });
        pass(AFTER_LAUNCH, cx);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[gpui_kit::test]
    fn off_asks_nobody_and_on_asks_at_once(cx: &mut TestAppContext) {
        let (ask, count) = ask();
        cx.update(|cx| {
            switch(false, cx);
            start(ask, cx);
        });
        pass(AFTER_LAUNCH, cx);
        pass(POLL * 3, cx);
        assert_eq!(count.load(Ordering::SeqCst), 0);
        cx.update(|cx| switch(true, cx));
        cx.run_until_parked();
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(known(cx));
        // Off and on again: asked today already.
        cx.update(|cx| switch(false, cx));
        cx.update(|cx| switch(true, cx));
        pass(POLL, cx);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[gpui_kit::test]
    fn on_asks_after_launch_and_off_hides_the_answer(cx: &mut TestAppContext) {
        let (ask, count) = ask();
        cx.update(|cx| {
            switch(true, cx);
            start(ask, cx);
        });
        cx.run_until_parked();
        assert_eq!(count.load(Ordering::SeqCst), 0);
        pass(AFTER_LAUNCH, cx);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(known(cx));
        cx.update(|cx| switch(false, cx));
        assert!(!known(cx));
    }

    #[gpui_kit::test]
    fn an_answer_after_switching_off_stays_hidden(cx: &mut TestAppContext) {
        let (ask, count) = ask();
        cx.update(|cx| {
            switch(true, cx);
            cx.set_global(Updates::default());
            check(&ask, cx);
            // The answer can't have arrived within this update.
            switch(false, cx);
        });
        cx.run_until_parked();
        assert_eq!(count.load(Ordering::SeqCst), 1);
        cx.update(|cx| assert!(cx.global::<Updates>().latest.is_some()));
        assert!(!known(cx));
    }
}

//! Sparkle's side: loading it, asking it to check, and hearing what it does.

use std::rc::{Rc, Weak};
use std::time::SystemTime;

use block2::DynBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CFBundle, CFString};
use objc2_foundation::{
    NSArray, NSBundle, NSDictionary, NSError, NSHTTPCookieAcceptPolicy, NSHTTPCookieStorage,
    NSMutableURLRequest, NSObject, NSObjectProtocol, NSString, ns_string,
};

use super::Inner;
use super::state::{Do, End, State};

/// Instead of Sparkle's own, which names the app, its version and Sparkle's.
const USER_AGENT: &str = "update-check";
/// Otherwise it lists the languages set up on this Mac.
const LANGUAGE: &str = "en";

pub struct Sparkle {
    /// An `SPUUpdater`. It doesn't keep its delegate.
    updater: Retained<AnyObject>,
    _driver: Retained<Driver>,
}

impl Sparkle {
    /// Main thread only. It tells `inner` what comes of its checks.
    pub fn load(
        bundle: &NSBundle,
        inner: &Rc<Inner>,
        mtm: MainThreadMarker,
    ) -> Result<Self, String> {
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

        let driver = Driver::new(
            Ivars {
                inner: Rc::downgrade(inner),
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
        Ok(Self {
            updater: sparkle,
            _driver: driver,
        })
    }

    /// Asks it to check, unless it is busy. The answer comes later, through [`Driver`].
    pub fn start_check(&self) -> bool {
        // SAFETY: SPUUpdater.h. Main thread: it can't leave it.
        unsafe {
            let busy: bool = msg_send![&*self.updater, sessionInProgress];
            if !busy {
                let _: () = msg_send![&*self.updater, checkForUpdatesInBackground];
            }
            !busy
        }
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
                state.installing();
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
    use std::cell::Cell;

    use block2::RcBlock;
    use objc2::{AnyThread, ClassType};
    use objc2_foundation::NSUserDefaults;

    use super::super::Updater;
    use super::super::state::Phase;
    use super::super::tests::{pretend_found, ready_one};
    use super::*;

    #[test]
    fn restart_does_not_ask_the_app() {
        let (updater, restarts, _) = ready_one(&Rc::new(Cell::new(true)));
        assert!(updater.restart());
        assert_eq!(restarts.get(), 1);
        // From when Sparkle starts its installer.
        let updater = pretend_found(|| {});
        assert!(!updater.restart());
        let driver = driver(&updater, || false);
        // SAFETY: SPUUpdaterDelegate.h.
        let () = unsafe { msg_send![&*driver, updater: &*driver, willExtractUpdate: &*driver] };
        assert!(updater.restart());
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
            unsafe {
                let () = msg_send![driver, showUpdateFoundWithAppcastItem: &*item, state: &*item, reply: &*reply];
            }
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
        unsafe {
            let () = msg_send![&*driver, updater: &*driver, didFinishUpdateCycleForUpdateCheck: 0isize,
                error: &*error];
        }
        assert!(updater.0.install.borrow().is_none());
        updater.install();
        assert_eq!(updater.0.state.borrow().phase, Phase::Checking);
        assert_eq!(restarts.get(), 0);
    }

    #[test]
    fn requests_say_nothing_about_the_app() {
        let (updater, ..) = ready_one(&Rc::default());
        let driver = driver(&updater, || false);
        let request = NSMutableURLRequest::new();
        // SAFETY: SPUUpdaterDelegate.h.
        unsafe {
            let () = msg_send![&*driver, updater: &*driver, willDownloadUpdate: &*driver, withRequest: &*request];
        }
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
}

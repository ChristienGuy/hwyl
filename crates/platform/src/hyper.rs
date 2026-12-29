//! Hyper key: Caps Lock (remapped to F18 by [`crate::hidutil`]) held = ⌃⌥⇧⌘.
//!
//! A session-level, head-inserted, filtering `CGEventTap` watches keyDown,
//! keyUp and flagsChanged (never mouse events) on its own thread and CFRunLoop.
//!
//! - F18 down/up toggles "Hyper held" and is swallowed.
//! - While held, key events get ⌃⌥⇧⌘ added to their flags.
//! - Hyper + a bound key (a [`ChordKeys`] member, with no real ⌃⌥⇧⌘ also down) is a
//!   chord: its keyDown, autorepeats and keyUp are all swallowed, and the
//!   fresh keyDown is reported once to the `on_chord` callback.
//! - Everything else passes through, unbound Hyper chords with the four
//!   modifiers.
//! - While recording ([`ChordKeys::set_recording`], the settings window's
//!   shortcut recorder), Hyper + any key is a chord, reported as
//!   [`Chord::Record`] instead of being run.
//! - Secure Event Input (password fields, Terminal's Secure Keyboard Entry)
//!   hides key events from session taps without disabling them, so an F18
//!   keyUp can be missed. A keyDown while "held" checks F18's physical state
//!   and, if it's up, forgets the stale state and passes the key plain.
//!
//! The decision logic is the pure [`decide`]; the tap only adapts `CGEvent`s.
//!
//! # Manual test (live; not run in CI)
//!
//! Remaps the real Caps Lock: run it yourself, not from an agent.
//!
//! 1. `cargo build -p hwyl`, run `target/debug/hwyl`. Grant **Accessibility**
//!    and **Input Monitoring** to the binary (or the terminal it runs from)
//!    in System Settings → Privacy & Security, then relaunch.
//! 2. Check the remap took: `hidutil property --get UserKeyMapping` lists
//!    `30064771129 → 30064771181`.
//! 3. Open a key viewer (e.g. Key Codes app, or Karabiner-EventViewer). Hold
//!    Caps + `A`: shows ⌃⌥⇧⌘A, no Caps Lock toggle, no F18. Caps alone: nothing.
//! 4. Hyper + ←/→/↑/↓/Space/[/]: the viewer sees nothing (consumed) and Hwyl
//!    logs/acts on the chord once, even when the arrow is held down.
//! 5. Hold Shift, then Caps + ←: passes through as ⌃⌥⇧⌘← (not a chord).
//! 6. Pause from the menu: Caps Lock toggles caps again (hidutil reset, tap
//!    stopped). Resume: Hyper is back.
//! 7. Quit with Ctrl-C (SIGINT) or `kill <pid>` (SIGTERM): Caps Lock restored.
//! 8. `kill -9 <pid>`: Caps Lock stays as F18 (the mapping outlives the
//!    process). Run `target/debug/hwyl --restore-caps`: Caps Lock works again,
//!    `hidutil property --get UserKeyMapping` no longer lists it (other remaps stay).
//! 9. Turn on Terminal → Secure Keyboard Entry. In another app, hold Caps,
//!    click the Terminal window, release Caps, click back. Type `A`: plain
//!    `A`, not ⌃⌥⇧⌘A (the F18 keyUp was hidden from the tap).

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
};

pub use crate::keys::KeyCode;

/// Carbon `kVK_F18`: what Caps Lock sends once [`crate::hidutil::apply`] ran.
pub const KVK_F18: u16 = 0x4F;

/// `CGEventFlags` modifier bits Hyper adds.
pub mod flags {
    pub const SHIFT: u64 = 0x2_0000;
    pub const CONTROL: u64 = 0x4_0000;
    pub const ALTERNATE: u64 = 0x8_0000;
    pub const COMMAND: u64 = 0x10_0000;
    /// ⌃⌥⇧⌘.
    pub const HYPER: u64 = SHIFT | CONTROL | ALTERNATE | COMMAND;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    KeyDown,
    KeyUp,
    FlagsChanged,
}

/// The parts of a keyboard `CGEvent` [`decide`] looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub kind: EventKind,
    pub keycode: u16,
    pub flags: u64,
    pub autorepeat: bool,
    /// F18 (Caps Lock) is physically down, per the HID system state. Only
    /// consulted on a non-F18 keyDown while [`State::held`]; the tap only
    /// queries it then and passes `true` otherwise.
    pub f18_down: bool,
}

impl KeyEvent {
    /// Whether [`decide`] reads [`KeyEvent::f18_down`] for this event in `state`.
    pub fn needs_f18_state(&self, state: &State) -> bool {
        state.held && self.kind == EventKind::KeyDown && self.keycode != KVK_F18
    }
}

/// What the tap does with an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Let it through untouched.
    Pass,
    /// Let it through with these flags.
    SetFlags(u64),
    /// Drop it.
    Swallow,
    /// Drop it and report the chord.
    Chord(KeyCode),
    /// Drop it and report the chord as recorded, not to be run.
    Record(KeyCode),
}

/// What the tap reports: chords, and Caps Lock itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chord {
    /// Hyper + a bound key: run its action.
    Run(KeyCode),
    /// Hyper + any key while recording: the shortcut being recorded.
    Record(KeyCode),
    /// Caps Lock went down, or came up. One that comes up while the tap is
    /// stopped isn't reported.
    Held(bool),
}

/// Set of macOS virtual key codes (all < 128).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeySet(u128);

impl FromIterator<KeyCode> for KeySet {
    fn from_iter<I: IntoIterator<Item = KeyCode>>(iter: I) -> Self {
        let mut set = KeySet::default();
        for key in iter {
            set.insert(key.0);
        }
        set
    }
}

/// What makes a chord: the bound keys, or any key while recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chords {
    pub keys: KeySet,
    pub recording: bool,
}

/// The keys bound to chords, shared with a running tap: [`ChordKeys::set`]
/// and [`ChordKeys::set_recording`] take effect from the next event, without
/// restarting the tap.
#[derive(Clone, Debug, Default)]
pub struct ChordKeys(Arc<Mutex<Chords>>);

impl ChordKeys {
    pub fn new(keys: impl IntoIterator<Item = KeyCode>) -> Self {
        Self(Arc::new(Mutex::new(Chords {
            keys: keys.into_iter().collect(),
            recording: false,
        })))
    }

    pub fn set(&self, keys: impl IntoIterator<Item = KeyCode>) {
        self.lock().keys = keys.into_iter().collect();
    }

    /// While on, Hyper + any key is recorded instead of run.
    pub fn set_recording(&self, recording: bool) {
        self.lock().recording = recording;
    }

    pub fn get(&self) -> Chords {
        *self.lock()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Chords> {
        // A plain `Copy` value can't be left half-written: ignore poisoning.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl KeySet {
    /// Every key code.
    pub const ALL: KeySet = KeySet(u128::MAX);

    pub fn contains_key(self, key: KeyCode) -> bool {
        self.contains(key.0)
    }

    fn contains(self, keycode: u16) -> bool {
        keycode < 128 && self.0 & (1 << keycode) != 0
    }
    fn insert(&mut self, keycode: u16) {
        if keycode < 128 {
            self.0 |= 1 << keycode;
        }
    }
    fn remove(&mut self, keycode: u16) {
        if keycode < 128 {
            self.0 &= !(1 << keycode);
        }
    }
}

/// Tap state between events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// F18 (Caps Lock) is down.
    pub held: bool,
    /// Keys whose keyDown was a chord: swallow their repeats and keyUp.
    consumed: KeySet,
    /// Keys whose keyDown passed with Hyper: their keyUp gets Hyper too, even
    /// if Caps was released first, so apps see a matched pair.
    modified: KeySet,
}

impl State {
    /// Forget everything after the tap was disabled: any keyUp (F18's or a
    /// chord/modified key's) may have been missed. A later unmatched keyUp
    /// just passes through plain.
    pub fn reset(&mut self) {
        *self = State::default();
    }

    /// What to report about Caps Lock on the way to `next`.
    fn held_change(self, next: State) -> Option<Chord> {
        (self.held != next.held).then_some(Chord::Held(next.held))
    }
}

/// Pure tap logic: next state and what to do with `event`.
pub fn decide(state: State, event: KeyEvent, bindings: KeySet) -> (State, Verdict) {
    let mut next = state;
    let kc = event.keycode;
    let with_hyper = Verdict::SetFlags(event.flags | flags::HYPER);

    let verdict = match event.kind {
        EventKind::FlagsChanged => Verdict::Pass,
        EventKind::KeyDown | EventKind::KeyUp if kc == KVK_F18 => {
            next.held = event.kind == EventKind::KeyDown;
            Verdict::Swallow
        }
        EventKind::KeyDown if event.needs_f18_state(&state) && !event.f18_down => {
            // F18's keyUp was missed (Secure Input): Hyper isn't really held,
            // and other keyUps may be missing too.
            next.reset();
            Verdict::Pass
        }
        EventKind::KeyDown => {
            if state.consumed.contains(kc) {
                // Autorepeat of a chord key, whether or not Hyper is still held.
                Verdict::Swallow
            } else if state.modified.contains(kc) {
                with_hyper
            } else if state.held {
                let real_mods = event.flags & flags::HYPER != 0;
                match bindings.contains(kc) {
                    true if !real_mods && !event.autorepeat => {
                        next.consumed.insert(kc);
                        Verdict::Chord(KeyCode(kc))
                    }
                    _ => {
                        next.modified.insert(kc);
                        with_hyper
                    }
                }
            } else {
                Verdict::Pass
            }
        }
        EventKind::KeyUp => {
            if state.consumed.contains(kc) {
                next.consumed.remove(kc);
                Verdict::Swallow
            } else if state.modified.contains(kc) {
                next.modified.remove(kc);
                with_hyper
            } else {
                // Includes keys pressed before Caps: their keyDown was plain.
                Verdict::Pass
            }
        }
    };
    (next, verdict)
}

/// [`decide`] for the tap's current [`Chords`]: while recording, Hyper + any
/// key is a [`Verdict::Record`], and nothing is run.
pub fn decide_chords(state: State, event: KeyEvent, chords: Chords) -> (State, Verdict) {
    if !chords.recording {
        return decide(state, event, chords.keys);
    }
    let (next, verdict) = decide(state, event, KeySet::ALL);
    let verdict = match verdict {
        Verdict::Chord(key) => Verdict::Record(key),
        other => other,
    };
    (next, verdict)
}

#[derive(Debug)]
pub enum Error {
    /// `CGEventTapCreate` returned null: Accessibility/Input Monitoring missing.
    TapCreate,
    RunLoopSource,
    ThreadDied,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::TapCreate => {
                "couldn't create keyboard event tap (Accessibility / Input Monitoring not granted?)"
            }
            Error::RunLoopSource => "couldn't create run loop source for event tap",
            Error::ThreadDied => "event tap thread exited during start",
        })
    }
}

impl std::error::Error for Error {}

/// `CFRunLoopStop` is documented thread-safe; objc2 marks `CFRunLoop` !Send.
struct SendRunLoop(CFRetained<CFRunLoop>);
// SAFETY: only used to call `CFRunLoopStop` from another thread.
unsafe impl Send for SendRunLoop {}

/// Running Hyper tap. Stops on [`HyperTap::stop`] or drop.
pub struct HyperTap {
    run_loop: SendRunLoop,
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    beats: Arc<AtomicU64>,
    pulse: Cell<Pulse>,
    thread: Option<JoinHandle<()>>,
    /// Disconnects when the thread ends.
    ended: mpsc::Receiver<()>,
}

/// Whether the tap thread still turns its loop, by how many [`HyperTap::check`]s
/// in a row found no beat since the one before.
///
/// Counted in checks, not time, so a sleep, or the app being slowed down as a
/// whole, isn't mistaken for a stuck thread: each check wakes the thread, which
/// has until the next one to answer.
#[derive(Debug, Clone, Copy, Default)]
struct Pulse {
    beats: u64,
    missed: u32,
}

impl Pulse {
    /// A thread this late (6 s at the app's 2 s checks) isn't just busy: its
    /// callback takes far less, or macOS switches the tap off.
    const STUCK: u32 = 3;

    fn check(self, beats: u64) -> Self {
        let missed = if beats == self.beats {
            self.missed + 1
        } else {
            0
        };
        Pulse { beats, missed }
    }

    fn is_stuck(self) -> bool {
        self.missed >= Self::STUCK
    }
}

/// How long stopping waits for the tap thread before leaving it behind.
const STOP_TIMEOUT: Duration = Duration::from_secs(1);

/// Join `thread`, whose end disconnects `ended`. `false` if it is still busy
/// after `timeout`: it is left to end by itself.
fn join_within(thread: JoinHandle<()>, ended: &mpsc::Receiver<()>, timeout: Duration) -> bool {
    if ended.recv_timeout(timeout) == Err(mpsc::RecvTimeoutError::Timeout) {
        return false;
    }
    let _ = thread.join();
    true
}

impl HyperTap {
    /// Install the tap on a new thread. `on_chord` runs on the tap thread
    /// inside the event callback: keep it quick (e.g. send on a channel).
    ///
    /// Only keys in `bindings` make chords; update them through the shared
    /// handle while the tap runs.
    pub fn start(
        bindings: ChordKeys,
        on_chord: impl Fn(Chord) + Send + 'static,
    ) -> Result<Self, Error> {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let thread_stop = stop.clone();
        let enabled = Arc::new(AtomicBool::new(false));
        let thread_enabled = enabled.clone();
        let beats = Arc::new(AtomicU64::new(0));
        let thread_beats = beats.clone();
        let (alive, ended) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("hwyl-hyper-tap".into())
            .spawn(move || {
                let _alive = alive;
                run_tap(
                    bindings,
                    Box::new(on_chord),
                    thread_stop,
                    thread_enabled,
                    thread_beats,
                    tx,
                )
            })
            .map_err(|_| Error::ThreadDied)?;
        match rx.recv() {
            Ok(Ok(run_loop)) => Ok(HyperTap {
                run_loop,
                stop,
                enabled,
                beats,
                pulse: Cell::default(),
                thread: Some(thread),
                ended,
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(Error::ThreadDied)
            }
        }
    }

    /// Whether macOS delivers events to the tap, as of the last half second.
    /// It switches a tap off when a permission is taken away. Also `false`
    /// once [`HyperTap::check`] finds the thread stuck.
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst) && !self.pulse.get().is_stuck()
    }

    /// See whether the tap thread answered the last check, and wake it to
    /// answer this one. Call every couple of seconds.
    pub fn check(&self) {
        let beats = self.beats.load(Ordering::SeqCst);
        self.pulse.set(self.pulse.get().check(beats));
        self.run_loop.0.stop();
    }

    /// Remove the tap and join its thread, waiting at most [`STOP_TIMEOUT`].
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.stop.store(true, Ordering::SeqCst);
            self.run_loop.0.stop();
            if !join_within(thread, &self.ended, STOP_TIMEOUT) {
                eprintln!("hwyl: the key tap's thread is stuck; leaving it behind");
            }
        }
    }
}

impl Drop for HyperTap {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct Ctx {
    state: RefCell<State>,
    bindings: ChordKeys,
    on_chord: Box<dyn Fn(Chord) + Send>,
    port: OnceCell<CFRetained<CFMachPort>>,
}

impl Ctx {
    fn change(&self, next: State) {
        let before = self.state.replace(next);
        if let Some(held) = before.held_change(next) {
            self.report(held);
        }
    }

    fn report(&self, chord: Chord) {
        // A panicking callback must not unwind into CoreGraphics.
        let _ = catch_unwind(AssertUnwindSafe(|| (self.on_chord)(chord)));
    }
}

fn run_tap(
    bindings: ChordKeys,
    on_chord: Box<dyn Fn(Chord) + Send>,
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    beats: Arc<AtomicU64>,
    started: mpsc::Sender<Result<SendRunLoop, Error>>,
) {
    let ctx = Box::new(Ctx {
        state: RefCell::new(State::default()),
        bindings,
        on_chord,
        port: OnceCell::new(),
    });
    let mask: u64 = (1 << CGEventType::KeyDown.0)
        | (1 << CGEventType::KeyUp.0)
        | (1 << CGEventType::FlagsChanged.0);

    // SAFETY: `ctx` outlives the tap: the port is invalidated before `ctx` drops.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask,
            Some(tap_callback),
            &*ctx as *const Ctx as *mut c_void,
        )
    };
    let Some(port) = port else {
        let _ = started.send(Err(Error::TapCreate));
        return;
    };
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
        port.invalidate();
        let _ = started.send(Err(Error::RunLoopSource));
        return;
    };
    let run_loop = CFRunLoop::current().expect("thread has a run loop");
    // SAFETY: framework-provided static mode strings.
    let (common, default) = unsafe { (kCFRunLoopCommonModes, kCFRunLoopDefaultMode) };
    run_loop.add_source(Some(&source), common);
    CGEvent::tap_enable(&port, true);
    let _ = ctx.port.set(port.clone());
    enabled.store(CGEvent::tap_is_enabled(&port), Ordering::SeqCst);

    if started.send(Ok(SendRunLoop(run_loop))).is_err() {
        stop.store(true, Ordering::SeqCst);
    }
    // Timed slices so a `stop()` racing the first `run_in_mode` can't hang.
    while !stop.load(Ordering::SeqCst) {
        CFRunLoop::run_in_mode(default, 0.5, false);
        beats.fetch_add(1, Ordering::SeqCst);
        enabled.store(CGEvent::tap_is_enabled(&port), Ordering::SeqCst);
    }

    CGEvent::tap_enable(&port, false);
    source.invalidate();
    port.invalidate();
    drop(ctx);
}

unsafe extern "C-unwind" fn tap_callback(
    _proxy: CGEventTapProxy,
    ty: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `user_info` is the `Ctx` from `run_tap`, alive while the tap is.
    let ctx = unsafe { &*(user_info as *const Ctx) };
    let pass = event.as_ptr();

    if ty == CGEventType::TapDisabledByTimeout || ty == CGEventType::TapDisabledByUserInput {
        if let Some(port) = ctx.port.get() {
            CGEvent::tap_enable(port, true);
        }
        // KeyUps (F18's included) may have been missed while disabled.
        ctx.change(State::default());
        return pass;
    }
    let kind = match ty {
        CGEventType::KeyDown => EventKind::KeyDown,
        CGEventType::KeyUp => EventKind::KeyUp,
        CGEventType::FlagsChanged => EventKind::FlagsChanged,
        _ => return pass,
    };
    // SAFETY: CoreGraphics hands us a valid event for the callback's duration.
    let ev = unsafe { event.as_ref() };
    let key_event = KeyEvent {
        kind,
        keycode: CGEvent::integer_value_field(Some(ev), CGEventField::KeyboardEventKeycode) as u16,
        flags: CGEvent::flags(Some(ev)).0,
        autorepeat: CGEvent::integer_value_field(Some(ev), CGEventField::KeyboardEventAutorepeat)
            != 0,
        f18_down: true,
    };
    let state = *ctx.state.borrow();
    let key_event = KeyEvent {
        f18_down: !key_event.needs_f18_state(&state)
            || CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, KVK_F18),
        ..key_event
    };

    let (next, verdict) = decide_chords(state, key_event, ctx.bindings.get());
    ctx.change(next);

    match verdict {
        Verdict::Pass => pass,
        Verdict::SetFlags(f) => {
            CGEvent::set_flags(Some(ev), CGEventFlags(f));
            pass
        }
        Verdict::Swallow => null_mut(),
        Verdict::Chord(key) | Verdict::Record(key) => {
            let chord = match verdict {
                Verdict::Record(_) => Chord::Record(key),
                _ => Chord::Run(key),
            };
            ctx.report(chord);
            null_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_is_stuck_after_three_silent_checks() {
        let mut pulse = Pulse::default().check(1);
        for _ in 0..2 {
            pulse = pulse.check(1);
            assert!(!pulse.is_stuck());
        }
        // Any answer clears it.
        assert!(!pulse.check(2).check(2).is_stuck());
        assert!(pulse.check(1).is_stuck());
    }

    #[test]
    fn stopping_waits_for_the_thread_but_not_forever() {
        let spawn = |work: Duration| {
            let (alive, ended) = mpsc::channel::<()>();
            let thread = std::thread::spawn(move || {
                let _alive = alive;
                std::thread::sleep(work);
            });
            (thread, ended)
        };
        let (thread, ended) = spawn(Duration::ZERO);
        assert!(join_within(thread, &ended, Duration::from_secs(5)));
        let (thread, ended) = spawn(Duration::from_secs(5));
        let before = std::time::Instant::now();
        assert!(!join_within(thread, &ended, Duration::from_millis(20)));
        assert!(before.elapsed() < Duration::from_secs(2));
    }

    const KVK_A: u16 = 0x00;
    const KVK_SHIFT: u16 = 0x38;
    const FN_NUMPAD: u64 = 0x80_0000 | 0x20_0000; // arrows carry these
    /// The default bindings' keys.
    const DEFAULTS: [KeyCode; 7] = [
        KeyCode::LEFT,
        KeyCode::RIGHT,
        KeyCode::DOWN,
        KeyCode::UP,
        KeyCode::SPACE,
        KeyCode::LEFT_BRACKET,
        KeyCode::RIGHT_BRACKET,
    ];
    const KVK_T: u16 = 0x11;
    const KVK_F5: u16 = 0x60;

    fn all() -> KeySet {
        DEFAULTS.into_iter().collect()
    }

    fn ev(kind: EventKind, keycode: u16, flags: u64, autorepeat: bool) -> KeyEvent {
        KeyEvent {
            kind,
            keycode,
            flags,
            autorepeat,
            f18_down: true,
        }
    }
    /// A keyDown seen while F18 is physically up (its keyUp was missed).
    fn down_f18_up(kc: u16) -> KeyEvent {
        KeyEvent {
            f18_down: false,
            ..down(kc)
        }
    }
    fn down(kc: u16) -> KeyEvent {
        ev(EventKind::KeyDown, kc, 0, false)
    }
    fn up(kc: u16) -> KeyEvent {
        ev(EventKind::KeyUp, kc, 0, false)
    }
    fn repeat(kc: u16) -> KeyEvent {
        ev(EventKind::KeyDown, kc, 0, true)
    }

    /// Feed events in order, returning the verdicts and final state.
    fn run(state: State, events: &[KeyEvent], bindings: KeySet) -> (State, Vec<Verdict>) {
        let mut s = state;
        let mut out = vec![];
        for &e in events {
            let (n, v) = decide(s, e, bindings);
            s = n;
            out.push(v);
        }
        (s, out)
    }

    fn held() -> State {
        decide(State::default(), down(KVK_F18), all()).0
    }

    #[test]
    fn caps_lock_is_reported_when_it_goes_down_and_up() {
        let mut state = State::default();
        let mut told = Vec::new();
        for event in [
            down(KVK_F18),
            repeat(KVK_F18),
            down(KeyCode::LEFT.0),
            up(KeyCode::LEFT.0),
            up(KVK_F18),
            down(KVK_A),
            // Its keyUp is missed, which the next key gives away.
            down(KVK_F18),
            down_f18_up(KVK_A),
        ] {
            let (next, _) = decide(state, event, all());
            told.extend(state.held_change(next));
            state = next;
        }
        assert_eq!(told, [true, false, true, false].map(Chord::Held));
    }

    #[test]
    fn f18_matches_carbon() {
        assert_eq!(KVK_F18, 79);
        assert_eq!(KeyCode(KVK_F18).info().map(|k| k.name), None);
    }

    #[test]
    fn hyper_flags_are_ctrl_opt_shift_cmd() {
        assert_eq!(flags::HYPER, 0x1E_0000);
    }

    #[test]
    fn f18_down_and_up_toggle_held_and_are_swallowed() {
        let (s, v) = decide(State::default(), down(KVK_F18), all());
        assert!(s.held);
        assert_eq!(v, Verdict::Swallow);
        let (s, v) = decide(s, up(KVK_F18), all());
        assert!(!s.held);
        assert_eq!(v, Verdict::Swallow);
        assert_eq!(s, State::default());
    }

    #[test]
    fn f18_autorepeat_is_swallowed_and_stays_held() {
        let (s, v) = decide(held(), repeat(KVK_F18), all());
        assert!(s.held);
        assert_eq!(v, Verdict::Swallow);
    }

    #[test]
    fn keys_pass_untouched_without_hyper() {
        let (s, v) = run(State::default(), &[down(KVK_A), up(KVK_A)], all());
        assert_eq!(v, [Verdict::Pass, Verdict::Pass]);
        assert_eq!(s, State::default());
        let (_, v) = decide(State::default(), down(KeyCode::LEFT.0), all());
        assert_eq!(v, Verdict::Pass);
    }

    #[test]
    fn unbound_key_gets_hyper_modifiers_on_down_and_up() {
        let (s, v) = run(held(), &[down(KVK_A), up(KVK_A)], all());
        assert_eq!(
            v,
            [
                Verdict::SetFlags(flags::HYPER),
                Verdict::SetFlags(flags::HYPER)
            ]
        );
        assert_eq!(s, held());
    }

    #[test]
    fn existing_flags_are_kept_when_adding_hyper() {
        let (_, v) = decide(held(), ev(EventKind::KeyDown, KVK_A, 0x100, false), all());
        assert_eq!(v, Verdict::SetFlags(0x100 | flags::HYPER));
    }

    #[test]
    fn bound_chord_is_reported_once_and_fully_consumed() {
        let left = KeyCode::LEFT.0;
        let arrow = |kind, ar| ev(kind, left, FN_NUMPAD, ar);
        let (s, v) = run(
            held(),
            &[
                arrow(EventKind::KeyDown, false),
                arrow(EventKind::KeyDown, true),
                arrow(EventKind::KeyDown, true),
                arrow(EventKind::KeyUp, false),
            ],
            all(),
        );
        assert_eq!(
            v,
            [
                Verdict::Chord(KeyCode::LEFT),
                Verdict::Swallow,
                Verdict::Swallow,
                Verdict::Swallow,
            ]
        );
        assert_eq!(s, held());
    }

    #[test]
    fn every_default_binding_is_a_chord() {
        for k in DEFAULTS {
            let (_, v) = decide(held(), down(k.0), all());
            assert_eq!(v, Verdict::Chord(k));
        }
    }

    #[test]
    fn unregistered_hyper_key_passes_with_modifiers() {
        let (_, v) = decide(
            held(),
            down(KeyCode::UP.0),
            [KeyCode::LEFT].into_iter().collect(),
        );
        assert_eq!(v, Verdict::SetFlags(flags::HYPER));
    }

    #[test]
    fn repeated_presses_each_report() {
        let space = KeyCode::SPACE.0;
        let (_, v) = run(
            held(),
            &[down(space), up(space), down(space), up(space)],
            all(),
        );
        assert_eq!(
            v,
            [
                Verdict::Chord(KeyCode::SPACE),
                Verdict::Swallow,
                Verdict::Chord(KeyCode::SPACE),
                Verdict::Swallow,
            ]
        );
    }

    #[test]
    fn chord_key_up_after_hyper_release_is_still_swallowed() {
        let right = KeyCode::RIGHT.0;
        let (s, v) = run(
            held(),
            &[down(right), up(KVK_F18), repeat(right), up(right)],
            all(),
        );
        assert_eq!(
            v,
            [
                Verdict::Chord(KeyCode::RIGHT),
                Verdict::Swallow,
                Verdict::Swallow,
                Verdict::Swallow,
            ]
        );
        assert_eq!(s, State::default());
    }

    #[test]
    fn modified_key_up_after_hyper_release_keeps_modifiers() {
        let (s, v) = run(
            held(),
            &[down(KVK_A), up(KVK_F18), repeat(KVK_A), up(KVK_A)],
            all(),
        );
        assert_eq!(
            v,
            [
                Verdict::SetFlags(flags::HYPER),
                Verdict::Swallow,
                Verdict::SetFlags(flags::HYPER),
                Verdict::SetFlags(flags::HYPER),
            ]
        );
        assert_eq!(s, State::default());
    }

    #[test]
    fn key_held_before_hyper_releases_plainly() {
        // `A` went down plain, so its keyUp stays plain even while Hyper is held.
        let (_, v) = run(
            State::default(),
            &[down(KVK_A), down(KVK_F18), up(KVK_A)],
            all(),
        );
        assert_eq!(v, [Verdict::Pass, Verdict::Swallow, Verdict::Pass]);
    }

    #[test]
    fn autorepeat_of_bound_key_pressed_before_hyper_is_not_a_chord() {
        let left = KeyCode::LEFT.0;
        let (_, v) = run(
            State::default(),
            &[down(left), down(KVK_F18), repeat(left)],
            all(),
        );
        assert_eq!(v[2], Verdict::SetFlags(flags::HYPER));
    }

    #[test]
    fn f18_with_other_modifiers_held_passes_chord_through() {
        // Shift held, then Caps: Shift's flagsChanged passes, F18 is swallowed,
        // and Hyper+Shift+← is not the Hyper+← chord.
        let left = KeyCode::LEFT.0;
        let (s, v) = run(
            State::default(),
            &[
                ev(EventKind::FlagsChanged, KVK_SHIFT, flags::SHIFT, false),
                ev(EventKind::KeyDown, KVK_F18, flags::SHIFT, false),
                ev(EventKind::KeyDown, left, flags::SHIFT | FN_NUMPAD, false),
                ev(EventKind::KeyUp, left, flags::SHIFT | FN_NUMPAD, false),
            ],
            all(),
        );
        assert!(s.held);
        assert_eq!(
            v,
            [
                Verdict::Pass,
                Verdict::Swallow,
                Verdict::SetFlags(flags::HYPER | FN_NUMPAD),
                Verdict::SetFlags(flags::HYPER | FN_NUMPAD),
            ]
        );
    }

    #[test]
    fn non_modifier_flags_do_not_block_chords() {
        let (_, v) = decide(
            held(),
            ev(EventKind::KeyDown, KeyCode::DOWN.0, FN_NUMPAD, false),
            all(),
        );
        assert_eq!(v, Verdict::Chord(KeyCode::DOWN));
    }

    #[test]
    fn flags_changed_passes_while_held() {
        let (s, v) = decide(
            held(),
            ev(EventKind::FlagsChanged, KVK_SHIFT, flags::SHIFT, false),
            all(),
        );
        assert_eq!(v, Verdict::Pass);
        assert!(s.held);
    }

    #[test]
    fn reset_forgets_held_consumed_and_modified() {
        let chord = KeyCode::UP.0;
        let (s, _) = decide(held(), down(chord), all());
        let (mut s, _) = decide(s, down(KVK_A), all());
        s.reset();
        assert_eq!(s, State::default());
        // Next plain presses of both keys pass untouched.
        assert_eq!(decide(s, down(chord), all()).1, Verdict::Pass);
        assert_eq!(decide(s, down(KVK_A), all()).1, Verdict::Pass);
        assert_eq!(decide(s, up(KVK_A), all()).1, Verdict::Pass);
    }

    #[test]
    fn any_bound_key_is_a_chord() {
        let bound: KeySet = [KeyCode(KVK_T), KeyCode(KVK_F5), KeyCode(KVK_A)]
            .into_iter()
            .collect();
        for kc in [KVK_T, KVK_F5, KVK_A] {
            let (s, v) = run(held(), &[down(kc), repeat(kc), up(kc)], bound);
            assert_eq!(
                v,
                [
                    Verdict::Chord(KeyCode(kc)),
                    Verdict::Swallow,
                    Verdict::Swallow
                ]
            );
            assert_eq!(s, held());
        }
        // Defaults are no longer bound: they pass with Hyper.
        let (_, v) = decide(held(), down(KeyCode::LEFT.0), bound);
        assert_eq!(v, Verdict::SetFlags(flags::HYPER));
    }

    #[test]
    fn unbound_keys_pass_through_with_hyper() {
        let (_, v) = run(held(), &[down(KVK_T), up(KVK_T)], KeySet::default());
        assert_eq!(v, [Verdict::SetFlags(flags::HYPER); 2]);
        let (_, v) = decide(held(), down(KeyCode::SPACE.0), KeySet::default());
        assert_eq!(v, Verdict::SetFlags(flags::HYPER));
    }

    #[test]
    fn chord_keys_update_in_place() {
        let keys = ChordKeys::new([KeyCode::LEFT]);
        let shared = keys.clone();
        assert!(shared.get().keys.contains_key(KeyCode::LEFT));
        keys.set([KeyCode(KVK_T)]);
        assert!(!shared.get().keys.contains_key(KeyCode::LEFT));
        assert!(shared.get().keys.contains_key(KeyCode(KVK_T)));
        keys.set_recording(true);
        assert!(shared.get().recording);
        // Recording keeps the bound keys for afterwards.
        keys.set_recording(false);
        assert_eq!(shared.get().keys, [KeyCode(KVK_T)].into_iter().collect());
    }

    fn recording() -> Chords {
        Chords {
            keys: all(),
            recording: true,
        }
    }

    #[test]
    fn recording_reports_any_hyper_key_instead_of_running_it() {
        // Bound and unbound keys alike, Esc and ⌫ included.
        for kc in [KeyCode::LEFT.0, KVK_T, KVK_F5, 0x35, 0x33] {
            let (s, v) = decide_chords(held(), down(kc), recording());
            assert_eq!(v, Verdict::Record(KeyCode(kc)), "{kc:#x}");
            // Its repeats and keyUp are swallowed like a chord's.
            let (s, v) = decide_chords(s, repeat(kc), recording());
            assert_eq!(v, Verdict::Swallow);
            let (_, v) = decide_chords(s, up(kc), recording());
            assert_eq!(v, Verdict::Swallow);
        }
    }

    #[test]
    fn recording_passes_plain_keys_and_extra_modifiers() {
        // Plain keys reach the settings window, which says to hold Caps Lock.
        let (_, v) = decide_chords(State::default(), down(KVK_T), recording());
        assert_eq!(v, Verdict::Pass);
        // Hyper + Shift + key isn't a chord: it passes with the modifiers.
        let (_, v) = decide_chords(
            held(),
            ev(EventKind::KeyDown, KVK_T, flags::SHIFT, false),
            recording(),
        );
        assert_eq!(v, Verdict::SetFlags(flags::HYPER));
        // Caps Lock itself is never recorded.
        let (s, v) = decide_chords(State::default(), down(KVK_F18), recording());
        assert!(s.held);
        assert_eq!(v, Verdict::Swallow);
    }

    #[test]
    fn not_recording_runs_bound_chords() {
        let chords = Chords {
            keys: all(),
            recording: false,
        };
        let (_, v) = decide_chords(held(), down(KeyCode::LEFT.0), chords);
        assert_eq!(v, Verdict::Chord(KeyCode::LEFT));
        let (_, v) = decide_chords(held(), down(KVK_T), chords);
        assert_eq!(v, Verdict::SetFlags(flags::HYPER));
    }

    #[test]
    fn missed_f18_key_up_clears_held_on_next_key_down() {
        // Secure Input hid F18's keyUp: the next key passes plain.
        let (s, v) = decide(held(), down_f18_up(KVK_A), all());
        assert_eq!(v, Verdict::Pass);
        assert_eq!(s, State::default());
        let (s, v) = decide(s, up(KVK_A), all());
        assert_eq!(v, Verdict::Pass);
        assert_eq!(s, State::default());
    }

    #[test]
    fn missed_f18_key_up_is_not_a_chord() {
        let left = KeyCode::LEFT.0;
        let (s, v) = decide(held(), down_f18_up(left), all());
        assert_eq!(v, Verdict::Pass);
        assert!(!s.held);
    }

    #[test]
    fn missed_f18_key_up_forgets_stale_keys() {
        // `A`'s keyUp was hidden too: once Hyper is found stale, `A` is plain again.
        let (s, _) = decide(held(), down(KVK_A), all());
        let (s, v) = decide(s, down_f18_up(KeyCode::UP.0), all());
        assert_eq!(v, Verdict::Pass);
        assert_eq!(s, State::default());
        assert_eq!(decide(s, down(KVK_A), all()).1, Verdict::Pass);
    }

    #[test]
    fn f18_state_is_only_needed_for_key_down_while_held() {
        assert!(down(KVK_A).needs_f18_state(&held()));
        assert!(!down(KVK_A).needs_f18_state(&State::default()));
        assert!(!up(KVK_A).needs_f18_state(&held()));
        assert!(!down(KVK_F18).needs_f18_state(&held()));
        // Ignored when not needed: F18 keyDown, keyUp, plain keyDown.
        let (s, v) = decide(State::default(), down_f18_up(KVK_A), all());
        assert_eq!((s, v), (State::default(), Verdict::Pass));
        let (s, v) = decide(State::default(), down_f18_up(KVK_F18), all());
        assert!(s.held);
        assert_eq!(v, Verdict::Swallow);
    }

    #[test]
    fn keyset_ignores_out_of_range_codes() {
        let mut k = KeySet::default();
        k.insert(200);
        assert!(!k.contains(200));
        k.insert(127);
        assert!(k.contains(127));
        k.remove(127);
        assert_eq!(k, KeySet::default());
    }
}

//! Recording a shortcut (HELM-19), apart from drawing it: what each key does
//! while a row records, which bindings to write, and what to show after.
//!
//! Hyper + key comes from the tap ([`Recorder::chord`]); plain keys from the
//! settings window ([`Recorder::plain`]). Writes go through
//! `config::set_bindings`, which steals: whatever held the key is unbound.

use geometry::Action;
use gpui_kit::Keystroke;
use platform::keys::KeyCode;

use crate::config::{Config, default_key};
use crate::hyper::Off;

/// Bindings to write, in order.
pub type Writes = Vec<(Action, Option<KeyCode>)>;

/// A plain key (no Hyper) pressed while recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plain {
    /// Cancels.
    Escape,
    /// Unbinds the action.
    Delete,
    /// Anything else: Caps Lock wasn't held.
    Other,
}

impl Plain {
    /// What `keystroke` means while recording; `None` leaves it to the window
    /// (⌘W and ⌘Q still work).
    pub fn of(keystroke: &Keystroke) -> Option<Self> {
        let m = keystroke.modifiers;
        if m.platform {
            return None;
        }
        let plain = !(m.control || m.alt || m.shift);
        Some(match keystroke.key.as_str() {
            "escape" if plain => Plain::Escape,
            "backspace" if plain => Plain::Delete,
            _ => Plain::Other,
        })
    }
}

/// A line under a row's label, in place of its note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    /// A plain key while recording.
    HoldHyper,
}

/// A key taken from another action, until the next recording or the window
/// closes. The view offers Undo in a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    /// Has the key now.
    pub to: Action,
    /// Had it, now unbound.
    pub from: Action,
    pub key: KeyCode,
    /// `to`'s key before.
    pub previous: Option<KeyCode>,
}

/// Why a row can't record: without Hyper, Caps Lock + a key never reaches
/// the recorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// Paused from the menu bar; resuming fixes it.
    Paused,
    /// A permission is missing; the window's strip says which.
    Permissions,
    /// Permissions are granted but the tap didn't start.
    NotStarted,
    /// `--no-hyper`.
    Disabled,
}

impl Blocked {
    /// From why Hyper is off and whether a permission is missing.
    pub fn of(off: Option<Off>, permission_missing: bool) -> Option<Self> {
        Some(match off? {
            Off::Disabled => Blocked::Disabled,
            Off::Paused => Blocked::Paused,
            Off::NotStarted if permission_missing => Blocked::Permissions,
            Off::NotStarted => Blocked::NotStarted,
        })
    }

    /// What the toast says.
    pub fn message(self) -> &'static str {
        match self {
            Blocked::Paused => "Can't record while Hwyl is paused",
            Blocked::Permissions => "Can't record until Hwyl has its permissions",
            Blocked::NotStarted => "Can't record: Hyper didn't start",
            Blocked::Disabled => "Can't record: Hyper is off (--no-hyper)",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Recorder {
    /// The row waiting for a shortcut.
    pub recording: Option<Action>,
    pub hint: Option<(Action, Hint)>,
    pub moved: Option<Moved>,
    /// Just saved: its keycaps are tinted for a moment.
    pub saved: Option<Action>,
}

impl Recorder {
    pub fn start(&mut self, action: Action) {
        self.recording = Some(action);
        self.hint = None;
        self.moved = None;
        self.saved = None;
    }

    pub fn cancel(&mut self) {
        self.recording = None;
        self.hint = None;
    }

    /// Hyper + `key` from the tap.
    pub fn chord(&mut self, key: KeyCode, config: &Config) -> Option<Writes> {
        let action = self.recording?;
        // Not in the key table (Hwyl can't name it): keep waiting.
        key.info()?;
        self.cancel();
        self.assign(action, key, config)
    }

    /// A plain key from the window. Returns what to write, if anything.
    pub fn plain(&mut self, key: Plain) -> Option<Writes> {
        let action = self.recording?;
        match key {
            Plain::Escape => {
                self.cancel();
                None
            }
            Plain::Delete => {
                self.cancel();
                Some(vec![(action, None)])
            }
            Plain::Other => {
                self.hint = Some((action, Hint::HoldHyper));
                None
            }
        }
    }

    /// Puts `action` on `key`, taking it from whoever has it.
    pub fn assign(&mut self, action: Action, key: KeyCode, config: &Config) -> Option<Writes> {
        self.moved = None;
        if config.key_for(action) == Some(key) {
            self.saved = Some(action);
            return None;
        }
        self.moved = config
            .action_for(key)
            .filter(|&from| from != action)
            .map(|from| Moved {
                to: action,
                from,
                key,
                previous: config.key_for(action),
            });
        Some(vec![(action, Some(key))])
    }

    /// Back to its default key, taking it from whoever has it.
    pub fn reset(&mut self, action: Action, config: &Config) -> Option<Writes> {
        self.cancel();
        self.assign(action, default_key(action), config)
    }

    /// Both actions back as they were before the last steal.
    pub fn undo(&mut self) -> Option<Writes> {
        let moved = self.moved.take()?;
        self.cancel();
        Some(vec![
            (moved.to, moved.previous),
            (moved.from, Some(moved.key)),
        ])
    }

    /// After writing `writes`: tint the action that got a key. A failed
    /// write moved nothing.
    pub fn written(&mut self, writes: &Writes, ok: bool) {
        let Some(&(action, key)) = writes.first() else {
            return;
        };
        if ok {
            self.saved = key.is_some().then_some(action);
        } else {
            self.moved = None;
            self.saved = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{edit_bindings, parse};

    fn key(name: &str) -> KeyCode {
        KeyCode::from_name(name).unwrap()
    }

    fn recording(action: Action) -> Recorder {
        let mut r = Recorder::default();
        r.start(action);
        r
    }

    fn keystroke(s: &'static str) -> Keystroke {
        Keystroke::parse(s).unwrap()
    }

    #[test]
    fn blocked_only_while_hyper_is_off() {
        assert_eq!(Blocked::of(None, false), None);
        // Running despite the status read: the tap knows best.
        assert_eq!(Blocked::of(None, true), None);
        assert_eq!(Blocked::of(Some(Off::Paused), true), Some(Blocked::Paused));
        assert_eq!(
            Blocked::of(Some(Off::NotStarted), true),
            Some(Blocked::Permissions)
        );
        assert_eq!(
            Blocked::of(Some(Off::NotStarted), false),
            Some(Blocked::NotStarted)
        );
        assert_eq!(
            Blocked::of(Some(Off::Disabled), false),
            Some(Blocked::Disabled)
        );
    }

    #[test]
    fn plain_keys() {
        assert_eq!(Plain::of(&keystroke("escape")), Some(Plain::Escape));
        assert_eq!(Plain::of(&keystroke("backspace")), Some(Plain::Delete));
        assert_eq!(Plain::of(&keystroke("t")), Some(Plain::Other));
        assert_eq!(Plain::of(&keystroke("enter")), Some(Plain::Other));
        assert_eq!(Plain::of(&keystroke("shift-escape")), Some(Plain::Other));
        // The window's own shortcuts still work.
        assert_eq!(Plain::of(&keystroke("cmd-w")), None);
    }

    #[test]
    fn hyper_key_records_and_stops() {
        let mut r = recording(Action::Maximise);
        let writes = r.chord(key("t"), &Config::default());
        assert_eq!(writes, Some(vec![(Action::Maximise, Some(key("t")))]));
        assert_eq!(r.recording, None);
        assert_eq!(r.moved, None);
    }

    #[test]
    fn chord_without_recording_does_nothing() {
        let mut r = Recorder::default();
        assert_eq!(r.chord(key("t"), &Config::default()), None);
        assert_eq!(r, Recorder::default());
    }

    #[test]
    fn unnamed_key_keeps_waiting() {
        let mut r = recording(Action::Maximise);
        assert_eq!(r.chord(KeyCode(0x4F), &Config::default()), None); // F18
        assert_eq!(r.recording, Some(Action::Maximise));
    }

    #[test]
    fn escape_cancels_delete_unbinds_others_hint() {
        let mut r = recording(Action::Centre);
        assert_eq!(r.plain(Plain::Other), None);
        assert_eq!(r.hint, Some((Action::Centre, Hint::HoldHyper)));
        assert_eq!(r.recording, Some(Action::Centre));

        assert_eq!(r.plain(Plain::Escape), None);
        assert_eq!(r, Recorder::default());

        let mut r = recording(Action::Centre);
        assert_eq!(r.plain(Plain::Delete), Some(vec![(Action::Centre, None)]));
        assert_eq!(r.recording, None);
        r.written(&vec![(Action::Centre, None)], true);
        assert_eq!(r.saved, None);
    }

    #[test]
    fn same_key_saves_nothing_but_still_tints() {
        let mut r = recording(Action::SnapLeft);
        assert_eq!(r.chord(KeyCode::LEFT, &Config::default()), None);
        assert_eq!(r.saved, Some(Action::SnapLeft));
    }

    #[test]
    fn steal_then_undo_puts_both_back() {
        let config = Config::default();
        let mut r = recording(Action::Maximise);
        let writes = r.chord(KeyCode::LEFT, &config).unwrap();
        assert_eq!(
            r.moved,
            Some(Moved {
                to: Action::Maximise,
                from: Action::SnapLeft,
                key: KeyCode::LEFT,
                previous: Some(KeyCode::SPACE),
            })
        );
        r.written(&writes, true);
        assert_eq!(r.saved, Some(Action::Maximise));

        let stolen = edit_bindings("", &writes).unwrap();
        let undo = r.undo().unwrap();
        assert_eq!(r.moved, None);
        let back = edit_bindings(&stolen, &undo).unwrap();
        assert_eq!(parse(&back).unwrap(), config);
        assert_eq!(back, "[bindings]\n");
    }

    #[test]
    fn undo_restores_an_unbound_action() {
        let config = parse("[bindings]\ncentre = \"none\"\n").unwrap();
        let mut r = recording(Action::Centre);
        let writes = r.chord(KeyCode::SPACE, &config).unwrap();
        let text = edit_bindings("[bindings]\ncentre = \"none\"\n", &writes).unwrap();
        let back = edit_bindings(&text, &r.undo().unwrap()).unwrap();
        assert_eq!(parse(&back).unwrap(), config);
    }

    #[test]
    fn next_recording_drops_the_notice() {
        let mut r = recording(Action::Maximise);
        r.chord(KeyCode::LEFT, &Config::default());
        assert!(r.moved.is_some());
        r.start(Action::Centre);
        assert_eq!(r.moved, None);
        assert_eq!(r.undo(), None);
    }

    #[test]
    fn reset_takes_the_default_back() {
        let config = parse("[bindings]\nmaximise = \"t\"\ncentre = \"space\"\n").unwrap();
        let mut r = Recorder::default();
        let writes = r.reset(Action::Maximise, &config).unwrap();
        assert_eq!(writes, vec![(Action::Maximise, Some(KeyCode::SPACE))]);
        assert_eq!(r.moved.map(|m| m.from), Some(Action::Centre));
    }

    #[test]
    fn failed_write_moves_nothing() {
        let mut r = recording(Action::Maximise);
        let writes = r.chord(KeyCode::LEFT, &Config::default()).unwrap();
        r.written(&writes, false);
        assert_eq!(r.moved, None);
        assert_eq!(r.saved, None);
        assert_eq!(r.undo(), None);
    }
}

//! The shortcuts list: one row per action, grouped Snap / Window / Display,
//! and recording a new shortcut for a row (HELM-19).

use std::rc::Rc;
use std::time::Duration;

use geometry::Action;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, Hsla, IntoElement, ParentElement, Pixels, Styled, WeakEntity, div, px,
};
use kit::{
    ActiveTheme, Button, ButtonSize, DisplayMove, Key, Keycap, MiniScreen, Shortcut, Theme, Toast,
};
use platform::keys::{KeyCode, Legend};

use super::Settings;
use super::recorder::{Blocked, Hint, Moved, Plain, Writes};
use super::view::{column, muted};
use crate::catalog::{self, ACTIONS, ActionInfo, Drawing, Group};
use crate::config::{self, Config};
use crate::hyper::{self, Recording};
use crate::state::AppState;

/// Row height of a shortcut.
const ROW_H: Pixels = px(48.);
/// Illustration slot at the start of a shortcut row.
const ILLO_W: Pixels = px(56.);
/// Space between the illustration and the label.
const ILLO_GAP: Pixels = px(14.);
/// The widest a shortcut's keys get (two keycaps, the dashed "Record").
const SHORTCUT_W: Pixels = px(68.);
/// The shortcut's inset and edge: pulled into the margin so its keycaps
/// line up with the text above, as they did before they were clickable.
const SHORTCUT_INSET: Pixels = px(4.);
/// How long a saved shortcut's keycaps stay tinted.
const SAVED_TINT: Duration = Duration::from_secs(1);
/// How faint an unbound action's drawing is.
const UNBOUND_OPACITY: f32 = 0.4;

/// Gold snaps, coral whole-window, plum display moves.
fn accent(group: Group, t: &Theme) -> Hsla {
    match group {
        Group::Snap => t.colors.gold,
        Group::Window => t.colors.coral,
        Group::Display => t.colors.plum,
    }
}

/// The keycap for a bound key, from the key table: character keys show the
/// active layout's legend. Main thread only.
pub fn key(key: KeyCode) -> Key {
    match key.legend() {
        Some(Legend::Char(c)) => Key::char(c),
        Some(Legend::Function(n)) => Key::function(n),
        Some(Legend::Named { glyph, name }) => Key::new(glyph, name),
        // Not in the table: config parsing never binds one.
        None => Key::new("?", format!("Key {}", key.0)),
    }
}

/// What the action does to a window, drawn on a mini screen.
fn illustration(info: &ActionInfo, t: &Theme) -> AnyElement {
    match info.drawing {
        Drawing::Screen { region, ghost } => MiniScreen::new()
            .accent(accent(info.group, t))
            .region(region)
            .when_some(ghost, |s, g| s.ghost(g))
            .into_any_element(),
        Drawing::Display(direction) => DisplayMove::new(direction).into_any_element(),
    }
}

/// Recording: what the view does with the [`super::recorder::Recorder`].
impl Settings {
    /// A click on a row's keys: record, or stop if the press that began
    /// this click stopped this row recording.
    pub(super) fn clicked(&mut self, action: Action, keyboard: bool, cx: &mut Context<Self>) {
        let stopped = self.stopped_by_press.take();
        if !keyboard && stopped == Some(action) {
            return;
        }
        if let Some(blocked) = self.blocked(cx) {
            self.toast(Some(Rc::new(move || blocked_toast(blocked))), cx);
            return;
        }
        self.recorder.start(action);
        self.toast(None, cx);
        self.recorded(None, cx);
    }

    /// A press anywhere in the window stops recording; the row's own click
    /// comes after it.
    pub(super) fn pressed(&mut self, cx: &mut Context<Self>) {
        self.stopped_by_press = self.recorder.recording;
        if self.recorder.recording.is_some() {
            self.recorder.cancel();
            self.recorded(None, cx);
        }
    }

    /// Why a row can't record now, if it can't.
    fn blocked(&self, cx: &Context<Self>) -> Option<Blocked> {
        Blocked::of(hyper::off(cx), !self.status.missing().is_empty())
    }

    /// Hyper paused or lost while a row records: stop, and say why.
    pub(super) fn hyper_changed(&mut self, cx: &mut Context<Self>) {
        if self.recorder.recording.is_none() {
            return;
        }
        if let Some(blocked) = self.blocked(cx) {
            self.cancel(cx);
            self.toast(Some(Rc::new(move || blocked_toast(blocked))), cx);
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.recorder.recording.is_some() {
            self.recorder.cancel();
            self.recorded(None, cx);
        }
    }

    /// Hyper + `key` from the tap.
    pub fn chord(&mut self, key: KeyCode, cx: &mut Context<Self>) {
        let writes = self.recorder.chord(key, cx.global::<Config>());
        self.recorded(writes, cx);
    }

    /// A plain key while recording; `false` if not recording.
    pub(super) fn plain(&mut self, key: Plain, cx: &mut Context<Self>) -> bool {
        if self.recorder.recording.is_none() {
            return false;
        }
        let writes = self.recorder.plain(key);
        self.recorded(writes, cx);
        true
    }

    fn reset(&mut self, action: Action, cx: &mut Context<Self>) {
        let writes = self.recorder.reset(action, cx.global::<Config>());
        self.recorded(writes, cx);
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let writes = self.recorder.undo();
        self.recorded(writes, cx);
    }

    /// A steal just written: say so, with Undo. Anything else written
    /// takes the old notice away.
    pub(super) fn announce(&mut self, cx: &mut Context<Self>) {
        let toast = self.recorder.moved.map(|moved| {
            let view = cx.entity().downgrade();
            Rc::new(move || moved_toast(moved, view.clone())) as Rc<dyn Fn() -> Toast>
        });
        self.toast(toast, cx);
    }

    /// After any change to the recorder: write `writes`, tap in or out of
    /// recording, tint what was saved.
    fn recorded(&mut self, writes: Option<Writes>, cx: &mut Context<Self>) {
        if let Some(writes) = writes {
            match config::set_bindings(&self.config_path, &writes) {
                Ok(config) => {
                    log::info!("shortcuts: {writes:?}");
                    // At once, not after the watcher's reload (which then
                    // finds nothing new).
                    cx.set_global(config);
                    self.recorder.written(&writes, true);
                    self.announce(cx);
                }
                Err(err) => {
                    log::error!("shortcuts {writes:?} not saved: {err:#}");
                    self.recorder.written(&writes, false);
                    self.toast(Some(Rc::new(not_saved)), cx);
                }
            }
        }
        let recording = self.recorder.recording.is_some();
        if recording != self.capture.is_some() {
            self.capture = recording.then(|| Recording::start(cx));
        }
        if self.recorder.saved.is_some() && !self.frozen {
            self.untint = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVED_TINT).await;
                let _ = this.update(cx, |this, cx| {
                    this.recorder.saved = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }
}

/// "Moved ✦ ← from Left half", with Undo.
fn moved_toast(moved: Moved, view: WeakEntity<Settings>) -> Toast {
    Toast::new("moved")
        .child("Moved")
        .child(Keycap::hyper("moved-hyper"))
        .child(Keycap::new("moved-key", key(moved.key)))
        .child(format!("from {}", catalog::info(moved.from).label))
        .action("Undo", move |_, cx| {
            let _ = view.update(cx, |this, cx| this.undo(cx));
        })
}

/// Why the row didn't start recording; Resume when that is all it takes.
fn blocked_toast(blocked: Blocked) -> Toast {
    Toast::new("blocked")
        .child(blocked.message())
        .when(blocked == Blocked::Paused, |toast| {
            toast.action("Resume", |_, cx| {
                cx.global_mut::<AppState>().paused = false;
                log::info!("resumed");
            })
        })
}

pub(super) fn not_saved() -> Toast {
    Toast::new("not-saved").child("Not saved: config.toml has an error")
}

impl Settings {
    /// Under the label: a hint while recording, or the action's note.
    fn subline(&self, info: &ActionInfo, t: &Theme) -> Option<Div> {
        let line = || {
            div()
                .text_size(t.text.small)
                .text_color(t.colors.text_muted)
                .line_height(px(15.))
                .flex()
                .items_center()
        };
        if let Some((_, Hint::HoldHyper)) = self.recorder.hint.filter(|(a, _)| *a == info.action) {
            return Some(
                line()
                    .gap(px(3.))
                    .child("Hold")
                    .child(div().text_color(t.colors.coral).child("✦"))
                    .child("Caps Lock too"),
            );
        }
        info.note.map(|n| line().child(n))
    }

    fn shortcut_row(&self, ix: usize, info: &'static ActionInfo, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
        let action = info.action;
        let bound = cx.global::<Config>().key_for(action);
        let recording = self.recorder.recording == Some(action);
        let saved = self.recorder.saved == Some(action);
        let modified = bound != Some(info.default_key);

        let view = cx.entity();
        let mut shortcut = Shortcut::new(("shortcut", ix))
            .label(format!("{} shortcut", info.label))
            .recording(recording)
            .on_click(move |ev, _, cx| {
                let keyboard = ev.is_keyboard();
                view.update(cx, |this, cx| this.clicked(action, keyboard, cx))
            });
        shortcut = match (recording, bound) {
            (true, _) => shortcut.child("Press shortcut…"),
            (false, Some(k)) => shortcut
                .child(Keycap::hyper(("hyper-keycap", ix)).highlighted(saved))
                .child(Keycap::new(("keycap", ix), key(k)).highlighted(saved)),
            (false, None) => shortcut.child(Keycap::record(("record", ix))),
        };
        let view = cx.entity();
        let reset = (modified && !recording).then(|| {
            Button::ghost(("reset", ix))
                .size(ButtonSize::Small)
                .child("↺ Reset")
                .on_click(move |_, _, cx| view.update(cx, |this, cx| this.reset(action, cx)))
        });

        div()
            .h(ROW_H)
            .flex()
            .items_center()
            .gap(ILLO_GAP)
            .child(
                div()
                    .flex_none()
                    .when(bound.is_none(), |d| d.opacity(UNBOUND_OPACITY))
                    .child(illustration(info, &t)),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(t.text.body)
                            .line_height(px(18.))
                            .child(info.label),
                    )
                    .children(self.subline(info, &t)),
            )
            .children(reset)
            // Keys and "Record" differ by a few points: line up the Resets.
            .child(
                div()
                    .min_w(SHORTCUT_W)
                    .mr(-SHORTCUT_INSET)
                    .flex()
                    .justify_end()
                    .child(shortcut),
            )
    }

    /// Every action, grouped. The first group's label line carries the
    /// Hyper hint.
    pub(super) fn shortcuts(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
        let hint = || {
            div()
                .flex()
                .gap(px(4.))
                .child(div().text_color(t.colors.coral).child("✦"))
                .child("Hyper = Caps Lock")
        };
        let mut groups = column().gap(px(26.));
        for (gx, group) in Group::ALL.into_iter().enumerate() {
            let mut rows = column();
            let members = ACTIONS.iter().enumerate().filter(|(_, i)| i.group == group);
            for (n, (ix, info)) in members.enumerate() {
                if n > 0 {
                    // Hairline from where the label text starts.
                    rows = rows.child(div().h(px(1.)).ml(ILLO_W + ILLO_GAP).bg(t.colors.border));
                }
                rows = rows.child(self.shortcut_row(ix, info, cx));
            }
            groups = groups.child(
                column()
                    .gap(px(4.))
                    .child(
                        muted(group.name(), &t)
                            .flex()
                            .justify_between()
                            .when(gx == 0, |d| d.child(hint())),
                    )
                    .child(rows),
            );
        }
        groups
    }
}

#[cfg(test)]
mod tests {
    use platform::keys::{KEYS, Legend};

    use super::*;

    #[test]
    fn named_keys_match_the_kit() {
        // Same glyph and name as the kit's constants, so they're set alike.
        let named = |code| match code {
            Some(Legend::Named { glyph, name }) => Key::new(glyph, name),
            other => panic!("{other:?}"),
        };
        let info = |k: KeyCode| Some(k.info().unwrap().legend);
        assert_eq!(named(info(KeyCode::LEFT)), Key::LEFT);
        assert_eq!(named(info(KeyCode::RIGHT)), Key::RIGHT);
        assert_eq!(named(info(KeyCode::UP)), Key::UP);
        assert_eq!(named(info(KeyCode::DOWN)), Key::DOWN);
        assert_eq!(named(info(KeyCode::SPACE)), Key::SPACE);
        for k in KEYS {
            if let Legend::Named { glyph, .. } = k.legend
                && let Some(kit) = Key::NAMED.iter().find(|n| n.glyph().as_ref() == glyph)
            {
                assert_eq!(&named(Some(k.legend)), kit, "{}", k.name);
            }
        }
    }
}

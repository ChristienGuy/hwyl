//! The shortcuts list: one row per action, grouped Snap / Window / Display.
//! What a click on one does is the [`super::recorder`]'s.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    Styled, div, px,
};
use kit::{ActiveTheme, Button, ButtonSize, DisplayMove, Key, Keycap, MiniScreen, Shortcut, Theme};
use platform::keys::{KeyCode, Legend};

use super::Settings;
use super::recorder::Row;
use super::view::{column, muted};
use crate::catalog::{ACTIONS, ActionInfo, Drawing, Group};
use crate::config::Config;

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
    // Tests draw windows on many threads, and macOS aborts if two ask at once.
    #[cfg(test)]
    static ASKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[cfg(test)]
    let _turn = ASKING.lock();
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

impl Settings {
    /// Under the label: a hint while recording, or the action's note.
    fn subline(info: &ActionInfo, row: Row, t: &Theme) -> Option<Div> {
        let line = || {
            div()
                .text_size(t.text.small)
                .text_color(t.colors.text_muted)
                .line_height(px(15.))
                .flex()
                .items_center()
        };
        if row == (Row::Recording { hold_hyper: true }) {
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
        let row = self.recorder.row(action, cx);
        let recording = matches!(row, Row::Recording { .. });
        let saved = row == Row::Saved;
        let modified = bound != Some(info.default_key);

        let recorder = self.recorder.clone();
        let mut shortcut = Shortcut::new(("shortcut", ix))
            .label(format!("{} shortcut", info.label))
            .recording(recording)
            .on_click(move |ev, window, cx| recorder.click(action, ev.is_keyboard(), window, cx));
        shortcut = match (recording, bound) {
            (true, _) => shortcut.child("Press shortcut…"),
            (false, Some(k)) => shortcut
                .child(Keycap::hyper(("hyper-keycap", ix)).highlighted(saved))
                .child(Keycap::new(("keycap", ix), key(k)).highlighted(saved)),
            (false, None) => shortcut.child(Keycap::record(("record", ix))),
        };
        let recorder = self.recorder.clone();
        let reset = (modified && !recording).then(|| {
            Button::ghost(("reset", ix))
                .size(ButtonSize::Small)
                .child("↺ Reset")
                .on_click(move |_, _, cx| recorder.reset(action, cx))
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
                    .children(Self::subline(info, row, &t)),
            )
            .children(reset)
            // Keys and "Record" differ by a few points: line up the Resets.
            .child(
                div()
                    .debug_selector(|| info.name.into())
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

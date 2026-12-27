//! Every window action and how Hwyl names and shows it: config name, label,
//! group, drawing and default key, in one table.

use geometry::Action;
use kit::{Direction, Region};
use platform::keys::KeyCode;

/// How the shortcuts list groups actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Snap,
    Window,
    Display,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Snap, Group::Window, Group::Display];

    pub fn name(self) -> &'static str {
        match self {
            Group::Snap => "Snap",
            Group::Window => "Window",
            Group::Display => "Display",
        }
    }
}

/// What an action does to a window, drawn in its settings row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drawing {
    /// One screen: the window's new frame, and a dashed `ghost` (where it
    /// was, or where it goes next).
    Screen {
        region: Region,
        ghost: Option<Region>,
    },
    /// The window moving to the display that way.
    Display(Direction),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionInfo {
    pub action: Action,
    /// Config-file and CLI name.
    pub name: &'static str,
    pub label: &'static str,
    /// A second, muted line where the label alone undersells the action.
    pub note: Option<&'static str>,
    pub group: Group,
    pub drawing: Drawing,
    /// The key it's bound to when the config doesn't say.
    pub default_key: KeyCode,
}

const HALF: Region = Region::new(0., 0., 0.5, 1.);
const TWO_THIRDS: Region = Region::new(0., 0., 2. / 3., 1.);
const RIGHT_HALF: Region = Region::new(0.5, 0., 0.5, 1.);
const RIGHT_TWO_THIRDS: Region = Region::new(1. / 3., 0., 2. / 3., 1.);

/// Every action, in config/default order.
pub const ACTIONS: [ActionInfo; 7] = [
    ActionInfo {
        action: Action::SnapLeft,
        name: "snap-left",
        label: "Left half",
        note: Some("Press again for ⅓, ⅔"),
        group: Group::Snap,
        drawing: Drawing::Screen {
            region: HALF,
            ghost: Some(TWO_THIRDS),
        },
        default_key: KeyCode::LEFT,
    },
    ActionInfo {
        action: Action::SnapRight,
        name: "snap-right",
        label: "Right half",
        note: Some("Press again for ⅓, ⅔"),
        group: Group::Snap,
        drawing: Drawing::Screen {
            region: RIGHT_HALF,
            ghost: Some(RIGHT_TWO_THIRDS),
        },
        default_key: KeyCode::RIGHT,
    },
    ActionInfo {
        action: Action::Maximise,
        name: "maximise",
        label: "Maximise",
        note: None,
        group: Group::Window,
        drawing: Drawing::Screen {
            region: Region::FULL,
            ghost: None,
        },
        default_key: KeyCode::SPACE,
    },
    ActionInfo {
        action: Action::Centre,
        name: "centre",
        label: "Centre",
        note: None,
        group: Group::Window,
        drawing: Drawing::Screen {
            region: Region::new(0.2, 0.14, 0.6, 0.72),
            ghost: None,
        },
        default_key: KeyCode::DOWN,
    },
    ActionInfo {
        action: Action::Restore,
        name: "restore",
        label: "Restore",
        note: None,
        group: Group::Window,
        drawing: Drawing::Screen {
            region: Region::new(0.3, 0.22, 0.48, 0.56),
            ghost: Some(Region::FULL),
        },
        default_key: KeyCode::UP,
    },
    ActionInfo {
        action: Action::PrevDisplay,
        name: "prev-display",
        label: "Previous display",
        note: None,
        group: Group::Display,
        drawing: Drawing::Display(Direction::Left),
        default_key: KeyCode::LEFT_BRACKET,
    },
    ActionInfo {
        action: Action::NextDisplay,
        name: "next-display",
        label: "Next display",
        note: None,
        group: Group::Display,
        drawing: Drawing::Display(Direction::Right),
        default_key: KeyCode::RIGHT_BRACKET,
    },
];

/// `action`'s row in [`ACTIONS`].
pub fn info(action: Action) -> &'static ActionInfo {
    ACTIONS
        .iter()
        .find(|i| i.action == action)
        .expect("every action is in ACTIONS")
}

/// The action with config name `name`.
pub fn parse(name: &str) -> Option<Action> {
    ACTIONS.iter().find(|i| i.name == name).map(|i| i.action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_once() {
        let all = [
            Action::SnapLeft,
            Action::SnapRight,
            Action::Maximise,
            Action::Centre,
            Action::Restore,
            Action::PrevDisplay,
            Action::NextDisplay,
        ];
        assert_eq!(ACTIONS.map(|i| i.action), all);
    }

    #[test]
    fn names_and_default_keys_are_unique() {
        for (ix, a) in ACTIONS.iter().enumerate() {
            for b in &ACTIONS[ix + 1..] {
                assert_ne!(a.name, b.name);
                assert_ne!(a.default_key, b.default_key);
            }
            assert_eq!(parse(a.name), Some(a.action));
            assert!(a.default_key.info().is_some(), "{}", a.name);
        }
    }

    #[test]
    fn right_snaps_mirror_left_ones() {
        let close = |a: Region, b: Region| (a.x - b.x).abs() < 1e-6 && a.w == b.w;
        assert!(close(HALF.mirrored(), RIGHT_HALF));
        assert!(close(TWO_THIRDS.mirrored(), RIGHT_TWO_THIRDS));
    }
}

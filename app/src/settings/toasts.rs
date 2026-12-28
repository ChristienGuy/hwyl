//! What the window's one toast says, and whose turn it is.
//!
//! What someone just did comes first: it replaces whatever is open. A failed
//! update waits for them to look and for no other toast, and is told again
//! until it has been read.

use std::rc::Rc;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, ParentElement as _, Subscription,
    Window,
};
use kit::Toast;

use crate::updates;

type Build = Rc<dyn Fn() -> Toast>;

/// Everything the window says in a toast goes through here. Failed updates it
/// finds by itself.
#[derive(Clone)]
pub(super) struct Toasts(Entity<Driver>);

impl Toasts {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self(cx.new(|cx| Driver::new(window, cx)))
    }

    /// Shows `toast`, in place of any open one.
    pub fn show(&self, toast: impl Fn() -> Toast + 'static, cx: &mut App) {
        self.0.update(cx, |this, cx| {
            this.turns.show(Rc::new(toast));
            this.settle(cx);
        });
    }

    /// Takes the open toast away, unless it says that an update failed and
    /// nobody has read it.
    pub fn clear(&self, cx: &mut App) {
        self.0.update(cx, |this, cx| {
            this.turns.clear();
            this.settle(cx);
        });
    }

    /// Pretend someone is looking (snapshots only).
    #[cfg(feature = "snapshot")]
    pub fn force_looking(&self, cx: &mut App) {
        self.0.update(cx, |this, cx| {
            this.turns.looking = true;
            this.settle(cx);
        });
    }
}

/// Carries out what [`Turns`] decides.
struct Driver {
    turns: Turns<Build>,
    /// The toast layer belongs to it.
    window: AnyWindowHandle,
    _subscriptions: [Subscription; 2],
}

impl Driver {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this = Self {
            turns: Turns {
                looking: window.is_window_active(),
                asked: None,
                open: None,
            },
            window: window.window_handle(),
            _subscriptions: [
                updates::observe(cx, |this, cx| this.settle(cx)),
                cx.observe_window_activation(window, |this, window, cx| {
                    this.turns.looking = window.is_window_active();
                    this.settle(cx);
                }),
            ],
        };
        this.settle(cx);
        this
    }

    /// After this update, as the window may be mid-update.
    fn settle(&self, cx: &mut Context<Self>) {
        let window = self.window;
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| this.take_turn(window, cx))
            });
        });
    }

    fn take_turn(&mut self, window: &Window, cx: &mut Context<Self>) {
        let failed = updates::failed_untold(cx).map(|page| {
            let page = page.to_owned();
            Rc::new(move || update_failed(page.clone())) as Build
        });
        match self.turns.next(failed) {
            Some(Step::Show(build)) => {
                let this = cx.weak_entity();
                kit::show_toast_then(
                    window,
                    cx,
                    move || build(),
                    move |cx| {
                        let _ = this.update(cx, |this, cx| this.gone(cx));
                    },
                );
            }
            Some(Step::Dismiss) => kit::dismiss_toast(window, cx),
            None => {}
        }
    }

    fn gone(&mut self, cx: &mut Context<Self>) {
        if self.turns.gone() == Some(Open::FailedUpdate) {
            updates::told(cx);
        }
        self.settle(cx);
    }
}

pub(super) fn not_saved() -> Toast {
    Toast::new("not-saved").child("Not saved: config.toml has an error")
}

fn update_failed(page: String) -> Toast {
    Toast::new("update-failed")
        .child("Update failed")
        .action("Download", move |_, cx| cx.open_url(&page))
}

/// Whose turn it is. `T` is a toast.
struct Turns<T> {
    /// Someone is looking at the window.
    looking: bool,
    /// The last thing asked for since [`Turns::next`].
    asked: Option<Asked<T>>,
    open: Option<Open>,
}

enum Asked<T> {
    Show(T),
    Clear,
}

/// The toast that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    Asked,
    FailedUpdate,
}

/// What to do with the toast.
#[derive(Debug, PartialEq, Eq)]
enum Step<T> {
    /// In place of any open one.
    Show(T),
    Dismiss,
}

impl<T> Turns<T> {
    fn show(&mut self, toast: T) {
        self.asked = Some(Asked::Show(toast));
    }

    fn clear(&mut self) {
        self.asked = Some(Asked::Clear);
    }

    /// The open toast was read or dismissed, not replaced. Gives which it was.
    fn gone(&mut self) -> Option<Open> {
        self.open.take()
    }

    /// `failed`: the toast for a failed update, while nobody has been told.
    fn next(&mut self, failed: Option<T>) -> Option<Step<T>> {
        match (self.asked.take(), self.open, failed) {
            (Some(Asked::Show(toast)), ..) => {
                self.open = Some(Open::Asked);
                Some(Step::Show(toast))
            }
            (Some(Asked::Clear), Some(Open::Asked), _) => Some(Step::Dismiss),
            // Tried again, or there is nothing to get any more.
            (_, Some(Open::FailedUpdate), None) => Some(Step::Dismiss),
            (_, None, Some(failed)) if self.looking => {
                self.open = Some(Open::FailedUpdate);
                Some(Step::Show(failed))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAILED: Option<&str> = Some("failed");

    fn looking() -> Turns<&'static str> {
        Turns {
            looking: true,
            asked: None,
            open: None,
        }
    }

    #[test]
    fn what_is_asked_for_replaces_what_is_open() {
        let mut turns = looking();
        // Whether or not anyone is looking.
        turns.looking = false;
        turns.show("moved");
        assert_eq!(turns.next(None), Some(Step::Show("moved")));
        assert_eq!(turns.next(None), None);
        turns.show("blocked");
        turns.show("not saved");
        assert_eq!(turns.next(None), Some(Step::Show("not saved")));
        turns.clear();
        assert_eq!(turns.next(None), Some(Step::Dismiss));
        assert_eq!(turns.gone(), Some(Open::Asked));
        turns.clear();
        assert_eq!(turns.next(None), None);
    }

    #[test]
    fn a_failed_update_waits_for_someone_to_look() {
        let mut turns = looking();
        turns.looking = false;
        assert_eq!(turns.next(FAILED), None);
        turns.looking = true;
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
        // Once, also when they look away and back.
        assert_eq!(turns.next(FAILED), None);
        turns.looking = false;
        assert_eq!(turns.next(FAILED), None);
        turns.looking = true;
        assert_eq!(turns.next(FAILED), None);
        assert_eq!(turns.gone(), Some(Open::FailedUpdate));
        assert_eq!(turns.next(None), None);
        // The next failure.
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
    }

    #[test]
    fn a_failed_update_waits_for_the_open_toast() {
        let mut turns = looking();
        turns.show("moved");
        assert_eq!(turns.next(None), Some(Step::Show("moved")));
        assert_eq!(turns.next(FAILED), None);
        assert_eq!(turns.gone(), Some(Open::Asked));
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
    }

    /// Undo's "Not saved", asked for as its own toast goes.
    #[test]
    fn a_failed_update_waits_for_one_asked_for_at_the_same_time() {
        let mut turns = looking();
        turns.show("moved");
        assert_eq!(turns.next(FAILED), Some(Step::Show("moved")));
        turns.show("not saved");
        assert_eq!(turns.gone(), Some(Open::Asked));
        assert_eq!(turns.next(FAILED), Some(Step::Show("not saved")));
        assert_eq!(turns.next(FAILED), None);
        assert_eq!(turns.gone(), Some(Open::Asked));
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
    }

    #[test]
    fn a_failed_update_that_was_replaced_is_told_again() {
        let mut turns = looking();
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
        turns.show("moved");
        assert_eq!(turns.next(FAILED), Some(Step::Show("moved")));
        // Not the failed update, so it isn't taken as read.
        assert_eq!(turns.gone(), Some(Open::Asked));
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
        assert_eq!(turns.gone(), Some(Open::FailedUpdate));
    }

    /// The click that brings the window forward is often on a row, which clears.
    #[test]
    fn clearing_leaves_a_failed_update_until_it_is_read() {
        let mut turns = looking();
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
        turns.clear();
        assert_eq!(turns.next(FAILED), None);
        // Not later either.
        assert_eq!(turns.next(FAILED), None);
    }

    #[test]
    fn a_failed_update_goes_once_it_no_longer_matters() {
        let mut turns = looking();
        turns.looking = false;
        assert_eq!(turns.next(FAILED), None);
        turns.looking = true;
        assert_eq!(turns.next(None), None);
        assert_eq!(turns.next(FAILED), Some(Step::Show("failed")));
        assert_eq!(turns.next(None), Some(Step::Dismiss));
    }
}

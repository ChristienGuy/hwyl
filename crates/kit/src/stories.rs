//! Story pages for `crates/storybook`, written beside each component
//! (`button/stories.rs`).
//!
//! ```ignore
//! Page::new("Button", "One primary per view.")
//!     .not_for("an on/off setting", "Toggle")
//!     .moves("Nothing. Hover and press change at once.")
//!     .child(Story::new("Variants", example! {
//!         Button::primary("save").child("Save"),
//!         Button::outline("cancel").child("Cancel"),
//!     }))
//!     .child(States::new(State::ALL).row("Primary", |state| {
//!         Button::primary("save").disabled(state.is_disabled()).child("Save")
//!     }))
//! ```

#[cfg(test)]
mod checks;
mod design;
mod example;
mod foundations;
mod settings;
mod states;

pub(crate) use example::Example;
pub(crate) use example::example;
pub(crate) use states::is_forced;
#[cfg(test)]
pub(crate) use states::with_forced;
pub(crate) use states::{State, States};

use gpui_kit::{AnyElement, App, Window};

use crate::Mode;

/// Every page, in sidebar order. Add new ones here.
pub fn pages() -> Vec<Page> {
    let groups = [
        ("Foundations", foundations::pages()),
        (
            "Components",
            vec![
                crate::button::stories::page(),
                crate::keycap::stories::page(),
                crate::big_key::stories::page(),
                crate::shortcut::stories::page(),
                crate::toggle::stories::page(),
                crate::segmented::stories::page(),
                crate::status_dot::stories::page(),
                crate::popover::stories::page(),
                crate::tooltip::stories::page(),
                crate::toast::stories::page(),
                crate::mini_screen::stories::mini_screen(),
                crate::mini_screen::stories::display_move(),
                crate::snap_cycle::stories::page(),
                crate::sea::stories::page(),
            ],
        ),
        ("Examples", vec![settings::page()]),
    ];
    let mut all = Vec::new();
    for (group, pages) in groups {
        all.extend(pages.into_iter().map(|page| Page { group, ..page }));
    }
    all
}

type Render = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One component's page: a usage line, then its stories.
pub struct Page {
    group: &'static str,
    name: &'static str,
    usage: &'static str,
    not_for: Vec<(&'static str, &'static str)>,
    motion: Option<&'static str>,
    stories: Vec<Story>,
}

impl Page {
    pub(crate) fn new(name: &'static str, usage: &'static str) -> Self {
        Self {
            group: "",
            name,
            usage,
            not_for: Vec::new(),
            motion: None,
            stories: Vec::new(),
        }
    }

    /// A case someone might reach for it in, and what to use instead: another
    /// component by its name, or a few words. Every component has one.
    pub(crate) fn not_for(mut self, case: &'static str, instead: &'static str) -> Self {
        self.not_for.push((case, instead));
        self
    }

    /// What moves and when, or why nothing does. Every component says.
    pub(crate) fn moves(mut self, motion: &'static str) -> Self {
        self.motion = Some(motion);
        self
    }

    pub(crate) fn child(mut self, story: impl Into<Story>) -> Self {
        self.stories.push(story.into());
        self
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The sidebar heading it sits under.
    pub fn group(&self) -> &'static str {
        self.group
    }

    /// When to reach for the component.
    pub fn usage(&self) -> &'static str {
        self.usage
    }

    /// "Not for an on/off setting: use Toggle."
    pub fn not_for_lines(&self) -> impl Iterator<Item = String> {
        self.not_for
            .iter()
            .map(|(case, instead)| format!("Not for {case}: use {instead}."))
    }

    pub fn motion(&self) -> Option<&'static str> {
        self.motion
    }

    /// The name on the command line: `mini-screen`.
    pub fn slug(&self) -> String {
        slug(self.name)
    }

    pub fn stories(&self) -> &[Story] {
        &self.stories
    }

    /// Where a story's picture is kept: `button/sizes-light.png`.
    pub fn picture(&self, story: &Story, mode: Mode) -> String {
        let mode = if mode.is_dark() { "dark" } else { "light" };
        format!("{}/{}-{mode}.png", self.slug(), story.slug())
    }
}

/// One titled drawing, with the code behind it when it comes from `example!`.
pub struct Story {
    name: &'static str,
    code: Option<String>,
    render: Render,
}

impl Story {
    pub(crate) fn new(name: &'static str, example: Example) -> Self {
        Self {
            name,
            code: Some(example.code()),
            render: Box::new(move |window, cx| example.render(window, cx)),
        }
    }

    /// A drawing with no code to show.
    pub(crate) fn drawn(
        name: &'static str,
        render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            name,
            code: None,
            render: Box::new(render),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn slug(&self) -> String {
        slug(self.name)
    }

    pub fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }

    pub fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        (self.render)(window, cx)
    }
}

/// `MiniScreen` and `Mini screen` → `mini-screen`.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c == ' ' || (c.is_uppercase() && !slug.is_empty() && !slug.ends_with('-')) {
            slug.push('-');
        }
        if c != ' ' {
            slug.extend(c.to_lowercase());
        }
    }
    slug
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn slugs_split_words() {
        assert_eq!(slug("MiniScreen"), "mini-screen");
        assert_eq!(slug("Long label"), "long-label");
    }

    #[test]
    fn components_say_what_moves() {
        for page in pages() {
            assert!(
                page.group() != "Components" || page.motion().is_some(),
                "{}",
                page.name()
            );
        }
    }

    #[test]
    fn slugs_are_unique() {
        let mut seen = HashSet::new();
        for page in pages() {
            assert!(seen.insert(page.slug()), "page {}", page.name());
            let mut stories = HashSet::new();
            for story in page.stories() {
                assert!(
                    stories.insert(story.slug()),
                    "{}: {}",
                    page.name(),
                    story.name()
                );
            }
        }
    }
}

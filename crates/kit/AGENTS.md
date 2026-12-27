# Working on the kit

Hwyl's own components, on `gpui-base`. `gpui-base` gives behaviour (focus, keys, screen readers); this crate gives the look. Read `DESIGN.md`, at the top of the repo, before changing how anything looks or moves: it says what each token is for, and what was already tried and rejected.

## Adding a component

1. **Look for one first.** `pub use` in `src/lib.rs` lists them, and `src/<name>/stories.rs` says when to use each. An arrangement of existing ones becomes a component when it has behaviour of its own (a value, keys, one focus stop) or a second place needs it. Until then it is a layout in the view.
2. **Write `src/<name>.rs`**, following the rules below. Copy from `toggle.rs` for a value the caller owns, `segmented.rs` for arrow keys, `button.rs` for children and variants.
3. **Write its page, `src/<name>/stories.rs`**, and list it in `pages()` in `src/stories.rs`.
4. **If it is interactive, add it to `CONTROLS`** in `src/control_tests.rs`, which tests its focus ring and screen-reader names. Test its own keys and clicks there too.
5. **Make its pictures:** `just stories-accept`, then open every new or changed PNG in `screenshots/`, light and dark, and check it against the page's words. Accepting unseen makes a bug the baseline.
6. **Run `just lint`, `just test` and `just stories-check`.** Done when all pass and only pictures you meant to change have changed.

Changing a component means steps 3 to 6 again: a new option needs a story, and the page's words must still be true.

## Component rules

- `#[derive(IntoElement)]` struct with `RenderOnce`. The constructor takes what it can't do without, with an `id` first if it keeps state or takes input.
- **Compose.** Content goes in as children (`ParentElement`), so callers can put any element inside. Variants are constructors (`Button::primary`). An option that shows, hides or places content is a child waiting to be written.
- **Controlled.** The caller owns the value and passes it back in: `checked(on)` with `on_change`.
- Colours, type, spacing, corners and durations come from `cx.theme()`. A number of its own is for a component's own proportions, named and with a reason.
- Hover, press and focus go through `interaction.rs` (`hover_style`, `Press`, `Focus`), so the States story can draw them.
- One control is one tab stop. Inside it, keys do what macOS's own control does.
- Give it a screen-reader name: from its text, or a `label` option when it draws none.
- Moving parts use `gpui_kit::base::transition` with a `theme().motion` duration, as `toggle.rs` does, and are tested, usually in `motion_tests.rs`: midway, at rest, and with Reduce Motion.

## The page

Written for someone deciding whether to use it, then copying from it.

- **Usage line:** when to reach for it, and what a reader can't see by looking, such as a missing label.
- **`.not_for(case, instead)`:** a mistake someone would really make, and what to use instead. Name a component as its type (`Toggle`). It is a matter of taste, so show the wording to the user before you commit it.
- **`.moves(…)`:** what moves and which token times it, or why nothing does.
- **Stories, in order:** ordinary use, each option, `States` if it is interactive, then the content most likely to break it: the longest real label, uneven lengths, odd letters.
- Use Hwyl's own words ("Open Input Monitoring Settings"), so lengths are real.
- `example!` shows its source as written, comments included. Comment only what a copier would get wrong.
- Interactive examples work: keep the value with `window.use_state`.

`just kit-check` fails when a component has no page, its page names nothing to use instead, an option or a value of its enum is in no story, an interactive one has no States or isn't in `CONTROLS`, a picture is missing, or a token isn't in `DESIGN.md`. Interactive means an `on_*` option or GPUI's own handler traits, so one that takes an action or an `Entity` instead is yours to add. So is judging whether a story is any good.

## Good to know

- `just hooks`, once per clone, runs `just kit-check` before each push. If `gh stack push` only says it failed, `just kit-check` says why.
- See a page without opening a window: `cargo run -p storybook --features snapshot -- button --png=out.png`.
- Simulate input only in GPUI's test window (`control_tests.rs`, `motion_tests.rs`). Real events would land in whatever the user is doing.
- In tests, move time with `cx.executor().advance_clock`; sleeping does nothing.
- Pictures depend on macOS's text drawing. If every one changed after a system update, accept them in a commit of their own.

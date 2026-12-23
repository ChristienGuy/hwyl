# Working on the kit

Helm's own components, on `gpui-base`. `gpui-base` gives behaviour (focus, keys, screen readers); this crate gives the look. Read `DESIGN.md`, at the top of the repo, before changing how anything looks or moves: it says what each token is for, and what was already tried and rejected.

## Adding a component

1. **Look for one first.** `pub use` in `src/lib.rs` lists them, and `src/<name>/stories.rs` says when to use each. A new arrangement of existing components is a layout in the view that needs it, not a component.
2. **Write `src/<name>.rs`**, following the rules below. `button.rs` is the fullest example.
3. **Write its page, `src/<name>/stories.rs`**, and list it in `pages()` in `src/stories.rs`.
4. **Make its pictures:** `just stories-accept`, then open every new or changed PNG in `screenshots/`, light and dark, and check it against the page's words. Accepting unseen makes a bug the baseline.
5. **Run `just test` and `just stories-check`.** Done when both pass and only pictures you meant to change have changed.

Changing a component means steps 3 to 5 again: a new option needs a story, and the page's words must still be true.

## Component rules

- `#[derive(IntoElement)]` struct with `RenderOnce`. The constructor takes what it can't do without, with an `id` first if it keeps state or takes input.
- **Compose.** Content goes in as children (`ParentElement`), so callers can put any element inside. Variants are constructors (`Button::primary`). An option that shows, hides or places content is a child waiting to be written.
- **Controlled.** The caller owns the value and passes it back in: `checked(on)` with `on_change`.
- Colours, type, spacing, corners and durations come from `cx.theme()`. A number of its own is for a component's own proportions, named and with a reason.
- Hover, press and focus go through `interaction.rs` (`hover_style`, `Press`, `Focus`), so the States story can draw them.
- Give it a screen-reader name: from its text, or a `label` option when it draws none.
- Moving parts use `gpui_base::transition` with a `theme().motion` duration, and are tested in `motion_tests.rs`: midway, at rest, and with Reduce Motion.

## The page

Written for someone deciding whether to use it, then copying from it.

- **Usage line:** when to reach for it, and what a reader can't see by looking, such as a missing label.
- **`.moves(…)`:** what moves and which token times it, or why nothing does.
- **Stories, in order:** ordinary use, each option, `States` if it is interactive, then the content most likely to break it: the longest real label, uneven lengths, odd letters.
- Use Helm's own words ("Open Input Monitoring Settings"), so lengths are real.
- `example!` shows its source as written, comments included. Comment only what a copier would get wrong.
- Interactive examples work: keep the value with `window.use_state`.

`just kit-check` fails when a component has no page, an option is in no story, an interactive one has no States, a picture is missing, or a token isn't in `DESIGN.md`. It can't tell whether a story is any good. That part is yours.

## Good to know

- `just hooks`, once per clone, runs `just kit-check` before each push. If `gh stack push` only says it failed, `just kit-check` says why.
- See a page without opening a window: `cargo run -p storybook --features snapshot -- button --png=out.png`.
- Simulate input only in GPUI's test window (`control_tests.rs`, `motion_tests.rs`). Real events would land in whatever the user is doing.
- In tests, move time with `cx.executor().advance_clock`; sleeping does nothing.
- Pictures depend on macOS's text drawing. If every one changed after a system update, accept them in a commit of their own.

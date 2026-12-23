# Helm's look

How Helm looks and moves, and why. Values are in `crates/kit/src/theme.rs`; this file says what each one is for. See them drawn with `just storybook`.

The look is called Quiet Tool. Helm is glanced at, not lived in: a settings window opened now and then, and a HUD seen for a second. So:

- Near-neutral surfaces with a hint of violet. Colour is kept for meaning.
- Space and alignment group things. A box is for something that floats, or something wrong.
- One primary button per view, and only when there is something to do.
- Motion shows what changed, then gets out of the way.

## Tokens

Pick by job, not by looks: two tokens that look alike today can change apart. Write each as it is here, on `cx.theme()`: `t.colors.violet`. The storybook shows these lines, so keep each to a few words.

### Colour

Accents say what kind of thing something is, the same everywhere: a teal drawing in settings and a teal HUD are both a half or a third.

- `colors.background`: Window background
- `colors.surface`: Floating panels, like the HUD
- `colors.surface_raised`: Tooltips, and hover on quiet buttons
- `colors.border`: Dividers and panel edges
- `colors.border_strong`: Edges: keycaps, outline buttons, mini screens
- `colors.track_off`: A toggle that is off
- `colors.text`: Body text
- `colors.text_muted`: Secondary text
- `colors.violet`: Hyper, primary action, selection, focus, whole-window moves
- `colors.on_violet`: Text on a violet fill
- `colors.violet_soft`: Behind the selected option
- `colors.teal`: Halves and thirds
- `colors.amber`: Display moves, warnings
- `colors.green`: Working
- `colors.red`: Not working

Text needs 4.5:1 against what it sits on, and a shape that carries meaning 3:1, in both themes. A shape may miss only if something beside it says the same, and the Colour page gives that reason. A colour is never the only sign: a status dot has its text.

### Type

- `fonts.ui`: Anything read as words
- `fonts.ui_size`: Action names and body text
- `fonts.mono`: Short fixed text: letter keys, options, version numbers
- `fonts.mono_size`: Segmented options and version numbers

Menlo has no ⅓, ⅔, ␣, ⏎ or ✦, and one missing glyph changes the font of the text around it. Set those in `fonts.ui`, on their own.

The kit and app also use sizes with no token. Their scale isn't settled (HELM-30), so match the nearest text doing the same job and add no new size.

### Spacing

- `space.xs`: Within one line of text
- `space.sm`: Things that belong together, like a dot and its text
- `space.md`: Parts of a row
- `space.lg`: Panel padding
- `space.xl`: Between sections
- `space.xxl`: Nothing yet
- `space.margin`: The window's edge

### Corners

The bigger the box, the bigger the corner.

- `radius.sm`: Keycaps, segments
- `radius.md`: Buttons, tooltips
- `radius.lg`: Notices

The HUD card and mini screens set their own.

### Motion

Named by what happens, not by speed. All ease out.

- `motion.enter`: A tooltip appears
- `motion.slide`: A toggle or selected fill moves
- `motion.fade`: A status dot changes colour

## Motion rules

- Hover, pressing a button and arrow keys show at once. They repeat, and waiting for them feels slow.
- Something moves when it changed place or state, never for decoration. Things repeated down a list stay still.
- Moving parts never push their neighbours.
- With Reduce Motion on, components land at once. `gpui_base::transition` does this.
- An animation can be interrupted: it carries on from where it is.
- Every component's page says what moves, or why nothing does.
- The HUD's fade is timed on its own, in `app/src/hud/timeline.rs`.

## Depth

Flat, with hairlines. Of the panels, only those over other content have a shadow: the HUD and tooltips.

## Decided, and what lost

Reopen one with a new reason, not by taste.

- **Settings layout: open rows in groups, no containers** (HELM-14). Lost: cards and tiles (heavy), a drawn keyboard (everything twice), columns (two reading paths), a tinted fill (too faint in light), one card (subheadings carry all the grouping).
- **Hyper shown on every row** (HELM-14). Lost: said once above the list, which breaks when a shortcut doesn't use Hyper.
- **Keycaps one size, one glyph, full name in a tooltip** (HELM-17). Lost: caps as wide as their words.
- **Tooltips belong to their element: above it, on hover and keyboard focus** (HELM-33). Lost: GPUI's own, which opens at the pointer and never for the keyboard.
- **Focus ring: solid violet with a gap** (HELM-35). Lost: a soft glow, too faint to see at 1.3:1.
- **A pressed button shrinks to 98%** (HELM-36). Lost: dimming (looks disabled), a key edge, a nudge down, an inner shadow (faint on dark outline buttons), a smaller fill with the label still, 99% (too little to change the height).

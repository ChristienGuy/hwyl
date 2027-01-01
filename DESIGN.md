# Hwyl's look

How Hwyl looks and moves, and why. Values are in `crates/kit/src/theme.rs`; this file says what each one is for. See them drawn with `just storybook`.

The look is called Quiet Tool. Hwyl is glanced at, not lived in: a settings window opened now and then. So:

- Near-neutral, warm surfaces. The accents are a sunset, from the app icon. Colour is kept for meaning.
- Space and alignment group things. A box is for something that floats, or something wrong.
- One primary button per view, and only when there is something to do.
- Words only where they change what someone does. What is normal goes unsaid.
- Motion shows what changed, then gets out of the way.

## Tokens

Pick by job, not by looks: two tokens that look alike today can change apart. Write each as it is here, on `cx.theme()`: `t.colors.coral`. The storybook shows these lines, so keep each to a few words.

`Theme::apply` also copies colours, corners, spacing and font families into `gpui-base`'s own tokens, for what base draws itself (scrollbars, text selection, inputs): `primary` is its primary, `accent` its ring, `accent_soft` its selection, `surface_raised` its accent. Base roles with no match here keep base's defaults.

### Colour

Accents say what kind of thing something is, the same everywhere: a gold drawing is a half or a third, a plum one a display move. The primary button is neutral, as coral and the accent are too near `red`, which it often sits beside.

- `colors.background`: Window background
- `colors.surface`: Panels set apart from the background, pop-overs
- `colors.surface_raised`: Tooltips, toasts, mini screens, hover on quiet buttons
- `colors.border`: Dividers and panel edges
- `colors.border_strong`: Edges: keycaps, outline buttons, mini screens
- `colors.track_off`: A toggle that is off
- `colors.text`: Body text
- `colors.text_muted`: Secondary text
- `colors.primary`: The primary button
- `colors.on_primary`: Text on the primary button
- `colors.accent`: Focus, selection, recording, actions in a toast
- `colors.accent_soft`: Behind the selected option
- `colors.coral`: Hyper, a toggle that is on, whole-window moves
- `colors.on_coral`: The knob of a toggle that is on
- `colors.gold`: Halves and thirds, warnings
- `colors.plum`: Display moves
- `colors.green`: Working
- `colors.red`: Not working

The water and the boat in onboarding have colours of their own, from the app icon. They are a picture: only the DMG's window uses them too, and none of them means anything.

- `sunset.water`: Three bands, back to front
- `sunset.boat`: Sail, then hull, each in light and shade

Text needs 4.5:1 against what it sits on, and a shape that carries meaning 3:1, in both themes. The ✦ counts as a shape. A shape may miss only if something beside it says the same, and the Colour page gives that reason. A colour is never the only sign: a status dot has its text.

### Type

- `fonts.ui`: Anything read as words
- `fonts.mono`: Short fixed text: letter keys, options, version numbers

Key symbols (⏎, ␣, ✦) and fractions (⅓) are set in `fonts.ui`, on their own, even beside mono text.

Sizes, smallest first:

- `text.caption`: Mono text: options, version numbers
- `text.small`: Notes, hints, tooltips, small buttons
- `text.label`: Controls and short labels: buttons, notices
- `text.body`: Shortcut names and reading text
- `text.title`: The window's name
- `text.display`: The ✦ beside it, storybook page titles
- `text.heading`: What to press, in onboarding
- `text.hero`: The same, once the window has snapped and is larger

Keycap legends, the mini screen's arrow and what floats in onboarding are sized to their drawing, not from this scale.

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
- `radius.md`: Shortcuts, segmented controls, tooltips
- `radius.lg`: Notices, toasts, pop-overs

Mini screens set their own, scaled to their size. Buttons and toggles are fully round.

### Motion

Named by what happens, not by speed. All ease out, but `motion.drain`, which eases both ways: it is one long move, watched from start to end.

- `motion.enter`: A tooltip, toast or pop-over appears
- `motion.slide`: A toggle or selected fill moves, a button eases back
- `motion.fade`: A status dot changes colour, a toast goes
- `motion.drain`: Onboarding runs out, and Settings is there

## Motion rules

- Hover, pressing a button and arrow keys show at once. They repeat, and waiting for them feels slow.
- Something moves when it changed place or state, never for decoration. Things repeated down a list stay still, unless pointed at: a snap's drawing then shows its sizes, once.
- Moving parts never push their neighbours.
- With Reduce Motion on, components land at once. `gpui_kit::base::transition` does this.
- An animation can be interrupted: it carries on from where it is.
- Every component's page says what moves, or why nothing does.

## Depth

Flat, with hairlines. Of the panels, only those over other content have a shadow: tooltips, toasts and pop-overs.

## Icon

A paper boat, on a sunset in the Dock and Finder, in one colour in the menu bar. Two layers, sail and hull, flat: macOS adds the depth, and makes the clear and tinted versions. Dark has its own background, because the automatic one recolours the hull and loses its fold.

The menu bar's boat is drawn separately, in the same proportions: the far side of the fold is at half opacity, for the app icon's second shade, and a gap parts sail from hull. Change both together.

## Toasts

For something that just happened where the eye wasn't, with a way to take it back: "Moved ✦ ← from Left half · Undo". One line, at the bottom of the window, over the last row, gone after six seconds; the pointer on it, or focus on its action, holds it. One at a time: a new one replaces it.

Not for state that stays true. That is marked on the thing itself, so it is still there after the toast goes: an unbound shortcut's dashed "Record", a changed one's Reset.

## Decided, and what lost

Reopen one with a new reason, not by taste.

- **Settings layout: open rows in groups, no containers** (HELM-14). Lost: cards and tiles (heavy), a drawn keyboard (everything twice), columns (two reading paths), a tinted fill (too faint in light), one card (subheadings carry all the grouping).
- **Settings window: one-line header, small drawings, as tall as its content** (HELM-76). The traffic lights line up with the drawings and share a line with the name. It grows when a permission is missing, which is rare. Lost: lights in a strip of their own (two header rows, lined up with nothing), drawings in a column outside the rows (kicked out of their section), a line under the header (one more in a quiet window), a fixed height (empty at the bottom nearly always).
- **A snap's other sizes: a dot where the window's edge lands for each** (HELM-76). It steps through them on hover or keyboard focus. Settings only reminds: explaining is for onboarding. Lost: "Press again for ⅓, ⅔" on each row or once above them (words for something learned once), more small drawings, the sizes as text or as presses of the key (busy), dots spread evenly (say there is more, not what), all three sizes shaded in one drawing (hides which comes first), a stack of drawings, dots on the keycap (too small).
- **Onboarding: the window teaches by being the one that moves** (HELM-77). It asks for the permissions, then for each key, and the snaps are real. It holds a fixed amount of water, so the level rises as it narrows, with the size afloat in it. Three presses on each side, to see every size. Lost: a drawn screen to practise on (says what happens, doesn't show it), one page that explains everything, teaching inside Settings (the window is too busy to start in), a round window to look through, one side only (→ is then a guess).
- **Onboarding says only what to do next** (HELM-77). Lost: naming what was just seen ("Left half"), saying what comes next, explaining ✦: Caps Lock turns into it once it has worked.
- **Onboarding drains, and Settings is there** (HELM-77). The same window, back at its first size. Lost: the water flooding it first (hides everything for a moment), the big keys shrinking into their row (busy), the boat pulling Settings in (slow).
- **Onboarding shows once** (HELM-77). Finished or skipped, a permission that goes missing later is for Settings to say. Until then "Settings…" and a relaunch lead back to it, and it is in ⌘Tab (HELM-78), as is the settings it turns into, until that window closes (HELM-98). Lost: showing it whenever one is missing (teaches people what they know), closing it or "Settings…" as a way to skip (lost by accident, for good).
- **The DMG's window: onboarding's calm sea, and an arrow to Applications** (HELM-100). Always light: a DMG has one background. Lost: the boat crossing between the icons in place of the arrow (which way is less obvious), onboarding's dark colours (dark for everyone).
- **What Hyper is: first in the app settings' pop-over** (HELM-76). Its keycap's tooltip says so too. Lost: "Hyper = Caps Lock" above the list (always there, for something learned once).
- **Hyper shown on every row** (HELM-14). Lost: said once above the list, which breaks when a shortcut doesn't use Hyper.
- **Keycaps one size, one glyph, full name in a tooltip** (HELM-17). Lost: caps as wide as their words.
- **Tooltips belong to their element: above it, on hover and keyboard focus** (HELM-33). Lost: GPUI's own, which opens at the pointer and never for the keyboard.
- **Focus ring: solid, with a gap** (HELM-35). Lost: a soft glow, too faint to see at 1.3:1.
- **A steal says so in a toast, with Undo** (HELM-19). Lost: swapping the row's note for "Moved from Left half  Undo" (changed some text, nearly unnoticed).
- **A pressed button shrinks to 98%** (HELM-36). Lost: dimming (looks disabled), a key edge, a nudge down, an inner shadow (faint on dark outline buttons), a smaller fill with the label still, 99% (too little to change the height).
- **Sunset colours, flat** (HELM-57). Lost: gradient fills on buttons and mini screens (colour is for meaning, and a gradient adds none), a glow or waves in the settings window (decoration beside the shortcuts).
- **Primary button in ink, not a sunset colour** (HELM-57). Lost: deep coral and raspberry (look like the error they sit in), bright coral (pale on the light window), apricot (gold means halves), a coral tint (barely looks primary).
- **The menu bar's boat in two shades, by opacity** (HELM-69). Lost: a gap down the hull (makes a cross), an outline (far from the app icon, busy at 1x), one side solid and the other outlined.
- **App settings in a pop-over, behind a button in the header** (HELM-58). Lost: a footer (always there, for things set once), rows after the shortcuts (the window grows), tabs (hide the shortcuts), menu bar items (away from the other settings), "Permissions granted" and the version always shown (neither is needed at a glance).
- **A new version is a small "Update" button, and "Update Hwyl" in the boat's menu** (HELM-58). Lost: a sentence with the version and how to update (long, and changes nothing), a dot on the boat (a colour in the menu bar for something that can wait).
- **An update says "Updating…", then nothing: the app restarts** (HELM-59). Lost: steps and percentages (nothing to do about them), "Updated" (nothing to do about that either). A failure is a toast with Download, once Settings is in front; until then the menu says "Update Failed, Try Again", except for automatic updates, which have no menu item. While a permission is missing, Update is hidden, but "Updating…" stays. Lost: a macOS notification, opening Settings by itself.
- **With automatic updates, Update is only beside the version number** (HELM-59). Lost: the header and menu too (asks for what happens by itself). One that can't go in by itself, as when it takes an administrator's password, is offered as without them: nobody would find it otherwise.
- **Buttons fully round** (HELM-57). Lost: 10pt corners, and the keycap's 7pt (a dark square button looks like a big keycap).

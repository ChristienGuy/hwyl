# Settings window

Lists the shortcuts, and has the switches for launch at login and updates.

## Sub-features

- `open`: the window opens.
- `controls`: switches, rebinding a shortcut, the permission banners.

## How to get to it (user POV)

- Settings… in the menu bar menu.

## Driving it with verify.sh

- **Open.** `$V open settings1 settings`. One window is listed, as `id pid x y w h`.
- **Close.** `$V stop settings1`.

## Gotchas

- This opens it with `--open-settings`, not from the menu.
- Nothing here clicks. How each state looks: `just settings-check`. Controls: by hand.
- With `--no-hyper` it can't show that shortcuts are on.
- Don't turn on Launch at login in Hwyl Verify: that would register the verify build.

# Move windows

An action moves the focused window of whatever app is in front.

## Sub-features

- `snap`: left or right half. Again for a third, then two thirds, then half.
- `maximise`: fills the screen, without covering the menu bar or Dock.
- `centre`: keeps the size.
- `restore`: back to where it was before Hwyl's first move.
- `displays`: to the display on the left or right.
- `gap`: space around windows, from the config file.

## How to get to it (user POV)

- Caps Lock + ← → Space ↓ ↑ [ ], or the keys set in Settings.

## Driving it with verify.sh

Preconditions: Hwyl Verify has Accessibility.

- **Half and back.** `$V move half snap-left,restore left-half,start`
- **Cycle.** `$V move cycle snap-right,snap-right,snap-right,snap-right right-half,right-third,right-two-thirds,right-half`
- **Maximise, centre, restore.** `$V move whole centre,maximise,restore centre,full,start`
- **Gap.** `$V move gap snap-left,maximise left-half,full 20`

Each ends in `PASS`, with one `ok` line per step.

Places: `left-` or `right-` with `half`, `third` or `two-thirds`; `full`, `centre`, `start`. Actions are the names in README.md's config file.

## Gotchas

- `centre` is worked out from the starting size. After a snap, the window keeps the snapped size, so centre first.
- Only the main display is driven. `prev-display` and `next-display` have no place names: test them by hand with two displays.
- The scratch window has no minimum size to speak of. Apps that refuse a size are covered by `crates/geometry` tests only.
- `another app's window moved too` can be the person moving one. Run it again before calling it a bug.

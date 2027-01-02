# Hyper key

Caps Lock held is ⌃⌥⇧⌘. With a bound key it moves a window, and with any other it reaches the app in front.

## Sub-features

- `chord`: Caps Lock + a bound key runs its action once.
- `pass-through`: Caps Lock + another key reaches apps as ⌃⌥⇧⌘ + key.
- `record`: click a shortcut in Settings, hold Caps Lock, press a new key.
- `pause`: Pause Hwyl gives Caps Lock back. Quitting does too.

## How to get to it (user POV)

- Hold Caps Lock. Pause Hwyl is in the menu bar menu.

## Driving it with verify.sh

Not driven: it changes the person's real keyboard. Report it as not verified, and give them the manual test at the top of `crates/platform/src/hyper.rs`.

## Gotchas

- Two copies of Hwyl fight over Caps Lock, so the installed one must be quit first.
- If Caps Lock is stuck afterwards: `just restore-caps`.

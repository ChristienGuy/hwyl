# Helm

Native macOS menu-bar utility: Caps Lock as a Hyper key (⌃⌥⇧⌘) and keyboard-driven window management.

## Default bindings

| Keys | Action |
| --- | --- |
| Hyper ← / → | Snap left / right half; repeat cycles ½ → ⅓ → ⅔ |
| Hyper Space | Maximise |
| Hyper ↓ | Centre |
| Hyper ↑ | Restore frame before last snap |
| Hyper [ / ] | Move window to display on left / right |

Personal use. Tracked in Miniban project `helm`.

## Build

Needs Rust (stable) and [`just`](https://github.com/casey/just).

```sh
just cert          # once: self-signed "Helm Dev" code-signing identity in the login keychain
just bundle        # release build -> signed target/Helm.app
just run           # bundle + launch
just install       # bundle + copy to ~/Applications/Helm.app
just storybook     # kit components, one page each; `just storybook button` opens at one
just stories-check # compare every story with its picture; `just stories-accept` keeps the new ones
just test          # every test
just lint          # formatting and clippy
just hooks         # once per clone: check that every component has a story before each push
just restore-caps  # clear the Caps Lock remap if Helm died mid-session
```

`gh stack push` hides why a push was stopped: it only says it failed. `just kit-check` gives the reason.

A stable signing identity keeps the code signature's designated requirement constant across rebuilds, so Accessibility / Input Monitoring grants survive `just bundle`. Menu-bar icon source: `scripts/make-icon.swift` (`just icon` regenerates `resources/tray*.png`).

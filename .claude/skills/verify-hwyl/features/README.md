# Hwyl verification map

What people can do with Hwyl, and how to prove that it works. `V=.claude/skills/verify-hwyl/scripts/verify.sh`.

## Before any recipe

- `$V build` since the last code change, and `$V doctor` is clean.
- The person knows that windows are about to open and move.
- Each command gets a new run name.

## Proof

- Quote `result.txt` for moves, and the log lines for config.
- Say which entry point was driven. `--action` isn't the key press.
- A step that can't be driven is reported as not verified, never as passed by another route.

## Features

- [Move windows](move-windows.md): halves, thirds, maximise, centre, restore, displays, gap.
- [Settings window](settings-window.md): opens. Its controls are tested by hand.
- [Config file](config-file.md): read at launch, and again on save.
- [Onboarding](onboarding.md): opens. Its steps are tested by hand.
- [Hyper key](hyper-key.md): Caps Lock, bindings, recording a shortcut. By hand only.

Each file has the same four sections: Sub-features, How to get to it (user POV), Driving it with verify.sh, Gotchas.

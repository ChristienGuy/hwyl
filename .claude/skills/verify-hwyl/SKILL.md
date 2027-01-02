---
name: verify-hwyl
description: Drive the real Hwyl app on macOS and prove that windows land where they should, and that settings, onboarding and the config file work. Use after changing app/, crates/geometry or crates/platform, or when asked to verify Hwyl for real rather than with tests or pictures.
---

# Verify Hwyl

`V=.claude/skills/verify-hwyl/scripts/verify.sh`. Run from anywhere in the checkout.

It drives **Hwyl Verify**: this checkout's debug build, with its own bundle id, scratch `HOME` and scratch config, always with `--no-hyper`. The installed Hwyl can stay open.

Two rules:

- Never launch Hwyl without `--no-hyper`, and never post key events. Both act on the person's real keyboard. Keys are theirs to test: [features/hyper-key.md](features/hyper-key.md).
- `move` and `open` take over the screen for a few seconds. Say so first: typing or clicking meanwhile can spoil the run, or move the wrong window.

## Launch

```sh
$V build     # again after every change to the code
$V doctor
```

`move` starts and quits Hwyl itself. `open` leaves it running until `stop`. Ready is `hwyl <version> running` in the log, which the script waits for.

First time on a Mac: `move` exits 2 until Hwyl Verify is on in System Settings → Privacy & Security → Accessibility. Ask the person to add `target/verify/Hwyl Verify.app` there with +. Later builds and other worktrees keep the permission, as `just cert`'s identity signs them all.

## Doctor

`$V doctor` changes nothing. Check that `built from` is the commit you mean, and that Hwyl Verify isn't running already. If it is, `stop` that run.

## Drive

```sh
$V move r1 snap-left,restore left-half,start
$V open r2 settings
$V config r2 'gap = 10'
$V stop r2
```

Every run needs a new name. What to run for each feature: [features/README.md](features/README.md).

## Evidence

`target/verify/runs/<run>/`, never deleted by the script:

- `result.txt`: each step, where the window should be and where it was.
- `frames.txt`: where the scratch window came to rest, from the window server.
- `hwyl.log`, `config.toml`, `caps-before.txt`, `caps-after.txt`, `others-*.txt`.
- `windows.txt`, and a screenshot if the terminal has Screen Recording.

Exit 0 passed, 1 failed, 2 couldn't be checked. Report a 2 as not verified, with its message. Hwyl's log alone is no proof of a move: quote `result.txt`.

`--action` starts where a key press has already been recognised. A pass says nothing about Caps Lock or key bindings.

## Cleanup

`move` cleans up after itself, also when it fails. After `open`, run `$V stop <run>`. Both check that the Caps Lock mapping is as it was. Only ever quit Hwyl through the script: `pkill hwyl` takes the installed one too.

# Development notes

Start with [CONTRIBUTING.md](../CONTRIBUTING.md). This page has the details you only need now and then.

## Signing

`just cert` creates a self-signed certificate called "Helm Dev" in your login keychain. Every local build is signed with it, so macOS sees each build as the same app and you keep the Accessibility and Input Monitoring permissions between builds.

Release builds are signed with a Developer ID instead. If you switch between a local build and a release, macOS asks for the permissions again.

## Onboarding

Hwyl teaches its shortcuts once, the first time it opens with a permission missing. To see it again, run `just bundle`, quit Hwyl and open the build with `--onboarding`:

```sh
open "target/Hwyl.app" --args --onboarding
```

Two empty files in `~/Library/Application Support/me.chrisguy.hwyl` remember where someone is:

- `onboarded`: they finished or skipped it, or the shortcuts already worked. Closing the window doesn't count: "Settings…" and the next launch show onboarding again. From then on a missing permission opens Settings instead.
- `setup-in-progress`: a permission was missing. The next launch opens a window even if everything is on by then, because macOS may restart Hwyl to turn on Input Monitoring.

## Git hook

`just hooks` installs a check that runs before each push and makes sure every UI component has a story. `gh stack push` only says that the push failed. Run `just kit-check` to see why.

## Icons

The generated icons are committed, so `just bundle` doesn't rebuild them.

- `just icon-menu-bar` makes `resources/tray*.png` from `scripts/make-icon.swift`.
- `just dmg-window` makes `resources/dmg/`: the background and layout of the window people see when they open the DMG. Finder doesn't complain if it can't find the background, so open a DMG from `just release-dry-run` afterwards and look. Eject other Hwyl DMGs first: a second one is mounted as "Hwyl 1", and its background isn't found.
- `just icon-app` makes `resources/Assets.car` and the fallback `AppIcon.icns` from `resources/AppIcon.icon`, which you can edit in Icon Composer. It needs Xcode. `Assets.car` is different on every run, even when the icon hasn't changed.

## Config file

The [README](../README.md) lists the settings. `cargo test` fails if its shortcuts, default settings or minimum macOS version don't match the app.

Hwyl reads `~/.config/hwyl/config.toml`, or the file named by `$HWYL_CONFIG`.

If the file has a mistake in it, a running Hwyl keeps the settings it already had. If Hwyl starts with a broken file it uses the defaults, and turns off update checks and automatic updates until the file is fixed.

### Moving from Helm

Hwyl used to be called Helm. If there's no Hwyl config file at launch, it copies the settings from `~/.config/helm/config.toml`. macOS ties permissions and Launch at login to the app, so those have to be set again. `$HELM_CONFIG` is no longer read. Use `$HWYL_CONFIG`.

`just install` quits and removes Helm. If you're installing from the DMG or Homebrew, first turn off Launch at login in Helm, quit it and delete it. Otherwise both apps will try to control Caps Lock.

## Updates

[Sparkle](https://sparkle-project.org) installs updates. The code is in `crates/platform/src/updater.rs`, and Hwyl draws its own UI instead of using Sparkle's windows. `scripts/sparkle.sh` downloads a fixed version of Sparkle and checks its SHA-256.

Only release builds include Sparkle. The hardened runtime won't load a library unless it's signed by Apple or by the same Developer ID team as the app, so local builds can't use it. A local build never checks for updates or offers one, and the Update automatically switch is off.

### Checking

With `check-for-updates` on (the default), Hwyl asks GitHub for the update feed shortly after launch and then about once a day. The request sends `User-Agent: update-check` and `Accept-Language: en`. It has no version, ID, cookie or system profile.

### Installing

Hwyl quits normally before an update is installed, so Caps Lock is given back first. If the install fails after that, the old version stays in place but doesn't reopen by itself.

With `update-automatically` on (off by default), Hwyl waits until there has been no keyboard or mouse input for 10 minutes. It also waits while something is keeping the screen on, a shortcut is being recorded or Hyper is held down. If you quit Hwyl before then, the update is installed at that point. Turning the setting off doesn't cancel an update that has already been downloaded.

Some updates always need a click (`Updater::needs_click`). This happens when replacing the app needs an administrator's password, or when the feed's signature isn't right. Sparkle may show a small progress window for these while Hwyl is closed.

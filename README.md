# Hwyl

Native macOS menu-bar utility: Caps Lock as a Hyper key (⌃⌥⇧⌘) and keyboard-driven window management. For macOS 15 or later.

## Default bindings

| Keys | Action |
| --- | --- |
| Hyper ← / → | Snap left / right half; repeat cycles ½ → ⅓ → ⅔ |
| Hyper Space | Maximise |
| Hyper ↓ | Centre |
| Hyper ↑ | Restore frame before last snap |
| Hyper [ / ] | Move window to display on left / right |

## Settings

Shortcuts are changed in the settings window. They're kept, with the gap between windows, in `~/.config/hwyl/config.toml`, or the file named by `$HWYL_CONFIG`. If there's no such file at launch and Helm (this app's old name) left one in `~/.config/helm/config.toml`, its settings are carried over. Permissions and Launch at login aren't: macOS ties them to the app, so set them again.

Shortly after launch, then about once a day, Hwyl asks GitHub whether a newer version is out, and says so in the settings window. It installs nothing: `brew upgrade` does. The request carries no version or ID. Turn it off in the settings window, or with `check-for-updates = false` at the top of the file. It's also off after a launch where the file has an error, until that is fixed. Development builds ask only the URL in `$HWYL_UPDATE_URL`, if set.

Personal use. Tracked in Miniban project `helm`.

## Build

Needs Rust (stable) and [`just`](https://github.com/casey/just).

```sh
just cert          # once: self-signed "Helm Dev" code-signing identity in the login keychain
just bundle        # release build -> signed target/Hwyl.app
just run           # bundle + launch
just install       # bundle + copy to /Applications/Hwyl.app
just release       # Developer ID signed, notarized DMG in target/dist (see Release)
just storybook     # kit components, one page each; `just storybook button` opens at one
just stories-check # compare every story with its picture; `just stories-accept` keeps the new ones
just test          # every test
just lint          # formatting and clippy
just hooks         # once per clone: check that every component has a story before each push
just restore-caps  # clear the Caps Lock remap if Hwyl died mid-session
```

`gh stack push` hides why a push was stopped: it only says it failed. `just kit-check` gives the reason.

A stable signing identity keeps the code signature's designated requirement constant across rebuilds, so Accessibility / Input Monitoring grants survive `just bundle`.

The icons are checked in. `just icon-menu-bar` regenerates the menu bar's (`resources/tray*.png`) from `scripts/make-icon.swift`. `just icon-app` regenerates the app's (`resources/Assets.car`, with `AppIcon.icns` as a fallback) from `resources/AppIcon.icon`, which opens in Icon Composer; it needs Xcode, and `Assets.car` changes on every run even if the icon didn't. `just bundle` needs neither.

## Release

`just release` builds, signs with Developer ID, makes a DMG, notarizes and staples it, then prints its path, version, architecture, oldest macOS and SHA-256. It checks the setup below before building.

Once per Mac:

1. Developer ID Application certificate: Xcode > Settings > Accounts > your team > Manage Certificates > + > Developer ID Application. The account holder has to create it.
2. App-specific password from [account.apple.com](https://account.apple.com), stored in the keychain (the command asks for it):

   ```sh
   xcrun notarytool store-credentials notary --apple-id <Apple ID> --team-id <team ID>
   ```

3. [cargo-about](https://github.com/EmbarkStudios/cargo-about), for the third-party notices: `cargo install --locked cargo-about --features cli`

Each release:

1. Bump `version` in `Cargo.toml`.
2. `cargo update --workspace`, which puts the new version in `Cargo.lock` and changes nothing else.
3. Commit both files.
4. `just release`. It refuses uncommitted changes, and a version that already has a DMG in `target/dist` or a `v<version>` tag here or on origin.
5. Publish the DMG, then tag its commit with the command `just release` printed: `git tag v<version> <commit> && git push origin v<version>`. Not earlier: `just release` takes the tag to mean the version is out.

If it stops after sending the DMG to Apple, it keeps the DMG in `target/dist/unfinished` and prints how to carry on: `just release-resume` waits, staples and verifies without building again.

- `DEVELOPER_ID=<name or SHA-1>` picks a certificate when there are several; `NOTARY_PROFILE=<name>` uses another notarytool profile.
- `just release-dry-run` makes the same DMG signed with "Helm Dev", without an Apple account or upload. For testing the packaging only.
- Licence notices for every linked crate and the Rust standard library ship in the app's Resources; `just notices` writes them to `target/notices`. A licence missing from `about.toml`, a crate without a licence text, or a licence file or notice in source comments nobody has read stops the release. What was settled by reading is in `resources/licenses/reviewed.json`, for exact crate versions, next to the texts copied from upstream; `scripts/notices.py` explains its format.
- The signature differs from a `just install` build's, so switching between them means granting Accessibility and Input Monitoring again.
- The app, DMG and volume name is `APP_NAME` in `justfile`; the oldest macOS it runs on is `MIN_MACOS`.

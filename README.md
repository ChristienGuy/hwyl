# Hwyl

Native macOS menu-bar utility: Caps Lock as a Hyper key (⌃⌥⇧⌘) and keyboard-driven window management, in Rust and GPUI.

This is the developer guide. What the app does, its keys and settings, and how to install it are in the [user guide](public/README.md), the front page of the public [ChristienGuy/homebrew-tap](https://github.com/ChristienGuy/homebrew-tap). This repo is private; users only see that one. `cargo test` fails if the guide's keys, settings file or oldest macOS differ from the app's.

Tracked in Miniban project `helm`.

## Config

`~/.config/hwyl/config.toml`, or the file named by `$HWYL_CONFIG`. If there's no such file at launch and Helm (this app's old name) left one in `~/.config/helm/config.toml`, its settings are carried over. Permissions and Launch at login aren't: macOS ties them to the app, so set them again.

Shortly after launch, then about once a day, Hwyl asks GitHub whether a newer version is out, and if so shows an Update button in the settings window and "Update Hwyl" in the menu bar menu. Both open the release page (`updates::update`). It installs nothing: `brew upgrade` does. The request carries no version or ID. Turn it off behind the settings window's sliders button, or with `check-for-updates = false` at the top of the file. It's also off after a launch where the file has an error, until that is fixed. Development builds ask only the URL in `$HWYL_UPDATE_URL`, if set.

## Build

Needs Rust (stable) and [`just`](https://github.com/casey/just).

```sh
just cert          # once: self-signed "Helm Dev" code-signing identity in the login keychain
just bundle        # release build -> signed target/Hwyl.app
just run           # bundle + launch
just install       # bundle + copy to /Applications/Hwyl.app
just release       # Developer ID signed, notarized DMG in target/dist, with its cask (see Release)
just publish 1.2.3 # put that release on GitHub, after asking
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

Two commands. `just release` works on this Mac only, apart from Apple's notarization: it builds, signs with Developer ID, makes a DMG, notarizes and staples it, and writes its Homebrew cask. `just publish` puts the result in the public [ChristienGuy/homebrew-tap](https://github.com/ChristienGuy/homebrew-tap): a GitHub release with the DMG, then the cask and the user guide. Both check what they need first.

Once per Mac:

1. Developer ID Application certificate: Xcode > Settings > Accounts > your team > Manage Certificates > + > Developer ID Application. The account holder has to create it.
2. App-specific password from [account.apple.com](https://account.apple.com), stored in the keychain (the command asks for it):

   ```sh
   xcrun notarytool store-credentials notary --apple-id <Apple ID> --team-id <team ID>
   ```

3. [GitHub CLI](https://cli.github.com), signed in as the tap's owner: `gh auth login`

4. [cargo-about](https://github.com/EmbarkStudios/cargo-about), for the third-party notices: `cargo install --locked cargo-about --features cli`

Once ever, the public repo. First turn on "Keep my email addresses private" in [GitHub's email settings](https://github.com/settings/emails), or its first commit shows yours:

```sh
gh repo create ChristienGuy/homebrew-tap --public --add-readme --description "Hwyl for macOS"
```

Each release:

1. Bump `version` in `Cargo.toml`.
2. `cargo update --workspace`, which puts the new version in `Cargo.lock` and changes nothing else.
3. Commit both files and get them onto `main`, on origin too.
4. `just release`, from there. It refuses uncommitted changes, and a version that already has a DMG in `target/dist` or a `v<version>` tag here or on origin.
5. Open the DMG in `target/dist` and try the app.
6. `just publish <version>`. It shows the release, its notes and the changes to the tap, and goes on once you type the version. It never replaces a published release: a fix is a new version.
7. Tag the commit in this repo with the command `just publish` printed: `git tag v<version> <commit> && git push origin v<version>`. Not earlier: `just release` takes the tag to mean the version is out.
8. `brew update && brew audit --cask --online ChristienGuy/tap/hwyl`, for what can only be checked once it's out. The first time, before that: `brew tap ChristienGuy/tap && brew trust --cask ChristienGuy/tap/hwyl`. `brew audit` turns on Homebrew's developer mode; `brew developer off` ends that. Add what's new to the release's notes on GitHub if there's something to say.

If `just release` stops after sending the DMG to Apple, it keeps the DMG in `target/dist/unfinished` and prints how to carry on: `just release-resume` waits, staples and verifies without building again.

If `just publish` stops halfway, run it again: it goes on from where it got to. The cask changes last, after the DMG has been downloaded from its public address and compared, so until then people get the version before.

- `target/dist/Hwyl-<version>-publish/tap` holds what goes in the tap. The cask is made from `resources/cask.rb`; the rest is `public/`, as it was when the app was built. Files that only the tap has stay, but changes made there to these are overwritten. So edit the guide here; the change goes out with the next release, and only then.
- Commits to the tap are made with the GitHub account's no-reply address, not the one in git config.
- `DEVELOPER_ID=<name or SHA-1>` picks a certificate when there are several; `NOTARY_PROFILE=<name>` uses another notarytool profile.
- `just release-dry-run` makes the same DMG and cask signed with "Helm Dev", without an Apple account or upload. For testing the packaging only: `just publish` refuses them.
- Licence notices for every linked crate and the Rust standard library ship in the app's Resources; `just notices` writes them to `target/notices`. A licence missing from `about.toml`, a crate without a licence text, or a licence file or notice in source comments nobody has read stops the release. What was settled by reading is in `resources/licenses/reviewed.json`, for exact crate versions, next to the texts copied from upstream; `scripts/notices.py` explains its format.
- The signature differs from a `just install` build's, so switching between them means granting Accessibility and Input Monitoring again.
- The app, DMG and volume name is `APP_NAME` in `justfile`; the oldest macOS it runs on is `MIN_MACOS`; a new one may need its Homebrew name in `scripts/cask.sh`. The public repo is `TAP_REPO`.

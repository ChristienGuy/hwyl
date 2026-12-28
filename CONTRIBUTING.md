# Contributing

Bug reports and ideas are welcome as [issues](https://github.com/ChristienGuy/hwyl/issues). For a security problem, see [SECURITY.md](SECURITY.md).

One person looks after Hwyl in their spare time, so a pull request may wait, or be turned down even if it's good. Small fixes have the best chance. For anything bigger, open an issue first. What you send is under the [MIT licence](LICENSE).

Before opening one, run `just test` and `just lint`. Changed something people see? Read `DESIGN.md` first, and run `just settings-check` or `just stories-check`. `AGENTS.md` has the other rules; they're for people too.

Commits and pull requests name `HELM-` issues. Those are in the maintainer's own tracker, and you don't need one. Helm is Hwyl's old name.

## Build

Needs a Mac with Apple silicon, Apple's command line tools (`xcode-select --install`), Rust (stable) and [`just`](https://github.com/casey/just). No Apple account: `just cert` makes a certificate that only this Mac uses.

To try a change, quit any Hwyl that's running, or two copies fight over Caps Lock. Then `just cert`, once, and `just run`. The first time, macOS asks for its permissions as it does for anyone.

```sh
just cert          # once: self-signed "Helm Dev" code-signing identity in the login keychain
just bundle        # release build -> signed target/Hwyl.app
just run           # bundle + launch
just install       # bundle + copy to /Applications/Hwyl.app
just release       # Developer ID signed, notarized DMG in target/dist, with its cask (see Release)
just publish 1.2.3 # put that release on GitHub, after asking
just storybook     # kit components, one page each; `just storybook button` opens at one
just stories-check # compare every story with its picture; `just stories-accept` keeps the new ones
just settings-check # the same for each state of the settings window; `just settings-accept` keeps them
just test          # every test
just lint          # formatting and clippy
just hooks         # once per clone: check that every component has a story before each push
just restore-caps  # clear the Caps Lock remap if Hwyl died mid-session
```

`gh stack push` hides why a push was stopped: it only says it failed. `just kit-check` gives the reason.

A stable signing identity keeps the code signature's designated requirement constant across rebuilds, so Accessibility / Input Monitoring grants survive `just bundle`.

The icons are checked in. `just icon-menu-bar` regenerates the menu bar's (`resources/tray*.png`) from `scripts/make-icon.swift`. `just icon-app` regenerates the app's (`resources/Assets.car`, with `AppIcon.icns` as a fallback) from `resources/AppIcon.icon`, which opens in Icon Composer; it needs Xcode, and `Assets.car` changes on every run even if the icon didn't. `just bundle` needs neither.

## Config

What the settings do is in the [user guide](README.md), and `cargo test` fails if its keys, settings file or oldest macOS differ from the app's. Beyond that:

`~/.config/hwyl/config.toml`, or the file named by `$HWYL_CONFIG`. If there's no such file at launch and Helm (this app's old name) left one in `~/.config/helm/config.toml`, its settings are carried over. Permissions and Launch at login aren't: macOS ties them to the app, so set them again. `$HELM_CONFIG` is no longer read: rename it to `$HWYL_CONFIG`.

On a Mac that still has Helm, `just install` quits and removes it. Before installing Hwyl from the DMG or Homebrew, turn off Launch at login in Helm, quit it and delete it: two copies would fight over Caps Lock.

Two settings are about updates, both behind the settings window's sliders button and at the top of the file. Both are off after a launch where the file has an error, until that is fixed.

- `check-for-updates`, on by default: shortly after launch, then about once a day, Hwyl asks GitHub whether a newer version is out. If so, there's an Update button in the settings window and "Update Hwyl" in the menu bar menu, which install it (`updates::update`; see [Updates](#updates)).
- `update-automatically`, off by default: install it without being asked. Then the button is only beside the version number, behind the sliders button, unless the update needs a click (`Updater::needs_click`: an administrator's password, or a feed that isn't signed as it should be). Turned off after a download, that version still goes in when the app next quits.

Builds without Sparkle can't install updates: "Update" opens the release page, and `update-automatically` does nothing. Development builds ask only the URL in `$HWYL_UPDATE_URL`, if set.

## Updates

[Sparkle](https://sparkle-project.org) installs them, without any of its windows: `crates/platform/src/updater.rs`. `scripts/sparkle.sh` fetches it, by version and SHA-256, and `scripts/embed-sparkle.sh` puts it in the app, for releases only. Builds signed with "Helm Dev" go without: the hardened runtime only loads libraries by the app's own Developer ID team or Apple, and turning that off isn't worth it. They look for a newer version as before, and leave installing it to you.

The app quits normally before an update goes in, so Caps Lock is given back. An automatic update waits for 10 minutes without a key, click or movement, with nothing keeping the screen on, and not while a shortcut is being recorded or Hyper is held. If the app quits first, it goes in then. If putting it in fails after quitting, the old app stays, closed until someone opens it.

If replacing the app takes an administrator's password, nothing goes in without a click. Then, and after a click that follows a lost key, Sparkle can show a small progress window while the app is closed.

Requests go to GitHub, for the feed daily and for the DMG when there's an update. They hold `User-Agent: update-check` and `Accept-Language: en`, and no version, ID, cookie or system profile.

## Release

For the maintainer. Two commands. `just release` works on your own Mac only, apart from Apple's notarization: it builds, signs with Developer ID, makes a DMG, notarizes and staples it, and writes its Homebrew cask and signed update feed. `just publish` puts the DMG and the feed in a GitHub release here, then the cask in [ChristienGuy/homebrew-tap](https://github.com/ChristienGuy/homebrew-tap), which holds nothing else. Both check what they need first.

### Set up

Once per Mac:

1. Developer ID Application certificate: Xcode > Settings > Accounts > your team > Manage Certificates > + > Developer ID Application. The account holder has to create it.
2. App-specific password from [account.apple.com](https://account.apple.com), stored in the keychain (the command asks for it):

   ```sh
   xcrun notarytool store-credentials notary --apple-id <Apple ID> --team-id <team ID>
   ```

3. [GitHub CLI](https://cli.github.com), signed in as the owner of both repos: `gh auth login`

4. The private key for updates, in the login keychain: see [The key for updates](#the-key-for-updates).

5. [cargo-about](https://github.com/EmbarkStudios/cargo-about), for the third-party notices: `cargo install --locked cargo-about --features cli`

Once ever, the key for updates, below, and the tap. First turn on "Keep my email addresses private" in [GitHub's email settings](https://github.com/settings/emails), or its first commit shows yours:

```sh
gh repo create ChristienGuy/homebrew-tap --public --add-readme --description "Homebrew tap for Hwyl"
```

### The key for updates

Apps install updates signed with it, whoever controls this repo. Only after its signature on the feed has been wrong for 20 days does the Developer ID do instead (Lost keys, below). Make it once:

```sh
scripts/sparkle.sh target/sparkle
target/sparkle/bin/generate_keys --account hwyl
```

It puts the private key in the login keychain and prints the public one. Put that, the text between `<string>` and `</string>`, in `UPDATE_PUBLIC_KEY` in `justfile`, and commit it. Then back up the private key:

```sh
(umask 077; mkdir ~/hwyl-update-key; target/sparkle/bin/generate_keys --account hwyl -x ~/hwyl-update-key/update-key.txt)
```

Copy what the file holds into your password manager, then `rm -r ~/hwyl-update-key`. Anyone who has it can sign updates. On another Mac, put it back from a file in such a folder with `-f <file>` instead of `-x`. macOS asks whether `sign_update` may use the key; that's `just release`.

**Lost keys.** Copies of Hwyl that are already out believe only this key, and Apple's Developer ID as a second way in:

- Lost the update key: make a new one, put it in `justfile`, and release. Existing copies refuse the feed, as it's signed with a key they don't know, for 20 days after they first see it. Then they show the update but don't install it automatically: someone has to click. They take it because the DMG is signed with a Developer ID of the same team; Sparkle doesn't look at notarization. Later updates work as before. Homebrew and the DMG work all along.
- Lost the Developer ID, or changed team: sign with the same update key. macOS asks for the permissions again.
- Lost both, or changed both in one release: existing copies can't update themselves. People have to use Homebrew or the DMG.
- The update key got out: it lets someone sign an update, but they also need to get it into a release here. Make a new key and release at once.

So never change both in one release.

### Each release

1. Bump `version` in `Cargo.toml`.
2. `cargo update --workspace`, which puts the new version in `Cargo.lock` and changes nothing else.
3. Commit both files and get them onto `main`, on origin too.
4. `just release`, from there. It refuses uncommitted changes, a commit that isn't on origin's `main`, and a version that already has a DMG in `target/dist` or a `v<version>` tag here or on origin.
5. Open the DMG in `target/dist` and try the app.
6. `just publish <version>`. It shows the release, its notes and the changes to the tap, and goes on once you type the version. It also tags the commit `v<version>`: `just release` takes that tag to mean the version is out. It never replaces a published release: a fix is a new version.
7. `brew update && brew audit --cask --online ChristienGuy/tap/hwyl`, for what can only be checked once it's out. The first time, before that: `brew tap ChristienGuy/tap && brew trust --cask ChristienGuy/tap/hwyl`. `brew audit` turns on Homebrew's developer mode; `brew developer off` ends that. Add what's new to the release's notes on GitHub if there's something to say.

If `just release` stops after sending the DMG to Apple, it keeps the DMG in `target/dist/unfinished` and prints how to carry on: `just release-resume` waits, staples and verifies without building again.

If `just publish` stops halfway, run it again: it goes on from where it got to. The release first goes out without being the latest. Only once its files have been downloaded from their public addresses and compared is it marked as the latest, which is what apps look at, and then the cask changes. Until then people get the version before. Only the very first release can be offered to apps sooner: GitHub takes the only release for the latest.

- `target/dist/Hwyl-<version>-publish/tap` holds what goes in the tap. The cask is made from `resources/cask.rb`; its README is `resources/tap.md`, as it was when the app was built. Files that only the tap has stay, but changes made there to these are overwritten. The update feed (`appcast.xml`), next to it, is made by `scripts/appcast.sh`.
- Commits to the tap are made with the GitHub account's no-reply address, not the one in git config.
- `DEVELOPER_ID=<name or SHA-1>` picks a certificate when there are several; `NOTARY_PROFILE=<name>` uses another notarytool profile.
- `just release-dry-run` makes the same DMG, cask and feed, signed with "Helm Dev" and an update key it throws away, without an Apple account or upload. For testing the packaging only: `just publish` refuses them.
- Licence notices for every linked crate, the Rust standard library and Sparkle ship in the app's Resources; `just notices` writes them to `target/notices`. A licence missing from `about.toml`, a crate without a licence text, or a licence file or notice in source comments nobody has read stops the release. What was settled by reading is in `resources/licenses/reviewed.json`, for exact crate versions, next to the texts copied from upstream; `scripts/notices.py` explains its format.
- The signature differs from a `just install` build's, so switching between them means granting Accessibility and Input Monitoring again.
- Apps look for updates at `FEED_URL` in `justfile`, for as long as they're installed. It names a file of the latest release here, so every release needs its `appcast.xml`, and none that isn't Hwyl's can be the latest. Moving it cuts them off.
- The app, DMG and volume name is `APP_NAME` in `justfile`; the oldest macOS it runs on is `MIN_MACOS`; a new one may need its Homebrew name in `scripts/cask.sh`. This repo is `REPO`, the tap `TAP_REPO`.

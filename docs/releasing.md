# Releasing

These are the maintainer's notes for putting out a new version. There are two commands.

- `just release` builds the app, signs it, has Apple notarize it, and makes the DMG, Homebrew cask and update feed. Apart from notarization, everything stays on your Mac.
- `just publish <version>` puts the DMG and the feed in a GitHub release, then updates the cask in [ChristienGuy/homebrew-tap](https://github.com/ChristienGuy/homebrew-tap).

Both check that everything they need is there before they start.

## Release a version

1. Change `version` in `Cargo.toml`.
2. Run `cargo update --workspace` to put the new version in `Cargo.lock`.
3. Commit both files and merge them to `main` on GitHub.
4. On that commit, run `just release`.
5. Open the DMG in `target/dist` and try the app.
6. Run `just publish <version>`. It shows you what it will do and waits for you to type the version. It also tags the commit `v<version>`.
7. Run `brew update && brew audit --cask --online ChristienGuy/tap/hwyl`.
8. Add release notes on GitHub if there's something worth saying.

`just release` stops if you have uncommitted changes, if the commit isn't on GitHub's `main`, or if that version already has a DMG or a tag.

Before the first `brew audit`, run `brew tap ChristienGuy/tap && brew trust --cask ChristienGuy/tap/hwyl`. The audit turns on Homebrew's developer mode, which you can turn off with `brew developer off`.

A published release is never replaced. To fix one, release a new version.

### If it stops halfway

If `just release` stops after sending the DMG to Apple, run `just release-resume`. It waits for Apple and finishes the release without building again. The DMG is in `target/dist/unfinished` until then.

If `just publish` stops, run it again and it carries on from where it stopped.

`just publish` first puts the release out without marking it as the latest. It downloads the files from their public addresses, compares them with the ones on your Mac, and only then marks the release as latest and updates the cask. Until that point people keep getting the previous version. The very first release is an exception, because GitHub treats the only release as the latest.

### Every release needs `appcast.xml`

Installed apps look for updates at `FEED_URL` in `justfile`, which points to `appcast.xml` in the latest release of this repo. If the latest release doesn't have that file, update checks fail for everyone. Don't mark anything other than a Hwyl release as latest, and don't change `FEED_URL`, because apps that are already installed will keep using the old address.

## Set up a Mac for releasing

1. Create a Developer ID Application certificate in Xcode, under Settings > Accounts > your team > Manage Certificates. Only the account holder can do this.
2. Create an app-specific password at [account.apple.com](https://account.apple.com) and store it in the keychain. The command asks you for the password.

   ```sh
   xcrun notarytool store-credentials notary --apple-id <Apple ID> --team-id <team ID>
   ```

3. Install the [GitHub CLI](https://cli.github.com) and run `gh auth login` as the owner of both repos.
4. Put the private update key in the login keychain, as described in [The update key](#the-update-key).
5. Install [cargo-about](https://github.com/EmbarkStudios/cargo-about), which collects the third-party licences.

   ```sh
   cargo install --locked cargo-about --features cli
   ```

The Homebrew tap only has to be created once, ever. Turn on "Keep my email addresses private" in [GitHub's email settings](https://github.com/settings/emails) first, or the tap's first commit will show your email address.

```sh
gh repo create ChristienGuy/homebrew-tap --public --add-readme --description "Homebrew tap for Hwyl"
```

## The update key

Installed copies of Hwyl only accept updates signed with this key, so nobody can push an update just by getting into the GitHub repo. There's one exception, a 20-day fallback to the Developer ID, described under [Lost keys](#lost-keys). The key was made once with these commands. Don't run them again unless the key is lost or stolen.

```sh
scripts/sparkle.sh target/sparkle
target/sparkle/bin/generate_keys --account hwyl
```

That stores the private key in the login keychain and prints the public key. The public key is the text between `<string>` and `</string>`, and it goes in `UPDATE_PUBLIC_KEY` in `justfile`.

To back up the private key, export it to a file:

```sh
(umask 077; mkdir ~/hwyl-update-key; target/sparkle/bin/generate_keys --account hwyl -x ~/hwyl-update-key/update-key.txt)
```

Copy the contents into your password manager, then run `rm -r ~/hwyl-update-key`. Anyone who has this key can sign updates.

To set up another Mac, save the key to a file in the same kind of folder and run the command with `-f <file>` instead of `-x <file>`. During `just release`, macOS asks whether `sign_update` may use the key. Allow it.

## Lost keys

**Never change the update key and the Developer ID in the same release.** Installed copies need one of the two to stay the same, or they can't update themselves.

**The update key is lost.** Make a new one, put it in `justfile`, and release. Installed copies will refuse the update for 20 days after they first see it, because they don't know the new key. After that they accept it on the strength of the Developer ID signature, but someone has to click Update. It won't install automatically. Later updates work normally.

**The Developer ID is lost, or the team has changed.** Release with the same update key. macOS will ask people for the permissions again.

**Both are lost.** Installed copies can't update themselves. People have to reinstall from Homebrew or the DMG, which work in all of these cases.

**The update key has been stolen.** Make a new key and release straight away. Whoever has the old key also needs to get their update into a release in this repo before it reaches anyone.

## Details

- `just release-dry-run` tests the packaging without an Apple account and uploads nothing. It signs with "Helm Dev" and a temporary update key, and `just publish` refuses the result.
- `DEVELOPER_ID=<name or SHA-1>` picks a certificate if you have more than one. `NOTARY_PROFILE=<name>` uses a different notarytool profile.
- `target/dist/Hwyl-<version>-publish/tap` holds the files for the Homebrew tap. The cask comes from `resources/cask.rb` and the tap's README from `resources/tap.md`, as they were when the app was built. Publishing overwrites any edits made to those two files in the tap itself. Other files in the tap are left alone.
- `scripts/appcast.sh` makes the update feed.
- Commits to the tap use the GitHub account's no-reply address, not the one in your git config.
- `APP_NAME`, `MIN_MACOS`, `REPO` and `TAP_REPO` are set in `justfile`. If you raise `MIN_MACOS`, `scripts/cask.sh` may need Homebrew's name for that macOS version.

### Third-party licences

The app includes the licence notices for every linked crate, the Rust standard library and Sparkle. `just notices` writes them to `target/notices`.

The release stops if a licence isn't listed in `about.toml`, if a crate has no licence text, or if there's a licence file or a notice in source comments that nobody has reviewed. Reviewed cases are in `resources/licenses/reviewed.json`, for exact crate versions, along with any texts copied from upstream. `scripts/notices.py` explains the format.

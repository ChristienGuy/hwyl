# Hwyl build / bundle / install. `just --list` for recipes.

# The app's name, everywhere outside the code: bundle, DMG, volume, Info.plist
export APP_NAME := "Hwyl"
# Oldest macOS it runs on: Info.plist, the binary, the icon
export MIN_MACOS := "15.0"
# This repo: source, user guide, issues, and releases with their DMGs
export REPO := "ChristienGuy/hwyl"
# Holds the Homebrew cask only
export TAP_REPO := "ChristienGuy/homebrew-tap"
# Where the app looks for updates: a file of whichever release is marked latest
export FEED_URL := "https://github.com/" + REPO + "/releases/latest/download/appcast.xml"
# Public half of the key updates are signed with. Changing it cuts off installed copies: see docs/releasing.md, "Lost keys"
export UPDATE_PUBLIC_KEY := "9lAHVe0UyWAU/ZenlUl71nt583FAvq6NCj+IjX7Zla0="
# The private half: this account's "Private key for signing Sparkle updates" in the login keychain
export UPDATE_KEY_ACCOUNT := "hwyl"
export DEV_IDENTITY := "Helm Dev"
# notarytool keychain profile for `just release`
export NOTARY_PROFILE := env("NOTARY_PROFILE", "notary")

app := "target" / APP_NAME + ".app"
installed := "/Applications" / APP_NAME + ".app"
lsregister := "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"

default:
    @just --list

# Create the self-signed "Helm Dev" code-signing identity (once; idempotent)
cert:
    scripts/cert.sh "{{DEV_IDENTITY}}"

# Release build -> signed app bundle in target/
bundle:
    scripts/bundle.sh "{{app}}" "{{DEV_IDENTITY}}"

# Developer ID signed, notarized DMG in target/dist, with its cask (setup: docs/releasing.md)
release:
    scripts/release.sh

# Finish a release that stopped after its DMG was sent to Apple, optionally by submission ID
release-resume *id:
    scripts/release.sh --resume {{id}}

# `just release` without the Apple account: signed with "Helm Dev", not notarized, nothing uploaded
release-dry-run:
    scripts/release.sh --dry-run

# Put a finished release on GitHub: its DMG and update feed, then the cask. Shows what it'll do and asks
publish version:
    scripts/publish.sh "{{version}}"

# Third-party licence notices in target/notices, as shipped by `just release` (needs cargo-about)
notices:
    scripts/sparkle.sh target/sparkle
    scripts/notices.py target/notices target/sparkle/LICENSE

# Copy the bundle to /Applications, replacing any previous copy and the old Helm.app
install: bundle
    @# As in the cask: an update waiting for the app to quit would replace it during the copy.
    pkill -f "/Autoupdate me.chrisguy.hwyl " || true
    scripts/quit-app.sh me.chrisguy.hwyl
    @# Its old name: two copies would fight over Caps Lock.
    scripts/quit-app.sh me.chrisguy.helm
    rm -rf "{{installed}}"
    ditto "{{app}}" "{{installed}}"
    @# Copies from before the rename. Unregistered too: a stale entry confuses Launch Services.
    for old in /Applications/Helm.app ~/Applications/Helm.app; do \
        if [ -e "$old" ]; then \
            {{lsregister}} -u "$old" || true; \
            rm -rf "$old" || exit 1; \
            echo "removed $old. If it launched at login, turn that on again in Hwyl's settings"; \
        fi; \
    done
    @echo "installed {{installed}}"

# Bundle and launch
run: bundle
    @# Helm, its old name, would take the Caps Lock remap with it when it quits later.
    scripts/quit-app.sh me.chrisguy.helm
    open "{{app}}"

# Kit storybook, optionally opened at a page: `just storybook button`
storybook *args:
    cargo run -p storybook -- {{args}}

# Every test, `just publish` included (against stand-ins for GitHub)
test:
    cargo test --workspace
    scripts/test-quit-app.sh
    scripts/test-publish.sh
    scripts/test-release.sh

# The kit's fast rules: every component has a story, with pictures
kit-check:
    cargo test -q -p kit -p storybook stories::

# Run `just kit-check` before every `git push` (once per clone)
hooks:
    git config core.hooksPath .githooks

# Formatting, clippy (everything, then the app as it ships: the rest turns on the kit's stories and pictures), doc links, unused dependencies, scripts and CI
lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --features hwyl/snapshot -- -D warnings
    cargo clippy -p hwyl -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --features hwyl/snapshot --no-deps --document-private-items
    cargo shear
    shellcheck --severity=warning scripts/*.sh .githooks/*
    actionlint

# Compare every kit story with its baseline PNG (diffs go to target/stories)
stories-check:
    cargo run -q -p storybook -- --check

# Keep the current renders as the new baselines
stories-accept:
    cargo run -q -p storybook -- --accept

# Compare every state of the settings window and onboarding with its baseline PNG (diffs go to target/settings)
settings-check:
    cargo run -q -p hwyl --features snapshot -- --settings-check

# Keep the current renders of the settings window and onboarding as the new baselines
settings-accept:
    cargo run -q -p hwyl --features snapshot -- --settings-accept

# Clear Hwyl's Caps Lock remap (if Hwyl died while remapped). Other key remaps stay
restore-caps:
    cargo run -q -p hwyl -- --restore-caps

# Regenerate the menu-bar icon PNGs from scripts/make-icon.swift
icon-menu-bar:
    swift scripts/make-icon.swift resources

# Regenerate the background and layout of the DMG's window. Needs the network, for two Python libraries
dmg-window:
    python3 -m venv target/dmg-venv
    target/dmg-venv/bin/pip install --quiet --disable-pip-version-check ds_store==1.3.1 mac_alias==2.2.2
    swift scripts/make-dmg-background.swift resources/dmg/background.tiff
    target/dmg-venv/bin/python scripts/dmg-layout.py "{{APP_NAME}}" background.tiff resources/dmg/layout

# Regenerate the app icon from resources/AppIcon.icon (needs Xcode). Assets.car differs every time
icon-app:
    @mkdir -p target
    @# Absolute paths: actool runs in a daemon that keeps an older working directory.
    xcrun actool "{{justfile_directory()}}/resources/AppIcon.icon" --compile "{{justfile_directory()}}/resources" \
        --app-icon AppIcon --platform macosx --minimum-deployment-target {{MIN_MACOS}} \
        --output-partial-info-plist "{{justfile_directory()}}/target/icon.plist" \
        --errors --warnings --output-format human-readable-text

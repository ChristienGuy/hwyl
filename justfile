# Helm build / bundle / install. `just --list` for recipes.

# The app's name, everywhere outside the code: bundle, DMG, volume, Info.plist
export APP_NAME := "Helm"
export DEV_IDENTITY := "Helm Dev"
# notarytool keychain profile for `just release`
export NOTARY_PROFILE := env("NOTARY_PROFILE", "notary")

app := "target" / APP_NAME + ".app"
installed := "/Applications" / APP_NAME + ".app"

default:
    @just --list

# Create the self-signed "Helm Dev" code-signing identity (once; idempotent)
cert:
    scripts/cert.sh "{{DEV_IDENTITY}}"

# Release build -> signed app bundle in target/
bundle:
    scripts/bundle.sh "{{app}}" "{{DEV_IDENTITY}}"

# Developer ID signed, notarized DMG in target/dist (setup: README)
release:
    scripts/release.sh

# Finish a release that stopped after its DMG was sent to Apple, optionally by submission ID
release-resume *id:
    scripts/release.sh --resume {{id}}

# `just release` without the Apple account: signed with "Helm Dev", not notarized, nothing uploaded
release-dry-run:
    scripts/release.sh --dry-run

# Third-party licence notices in target/notices, as shipped by `just release` (needs cargo-about)
notices:
    scripts/notices.py target/notices

# Copy the bundle to /Applications (replacing any previous copy)
install: bundle
    -osascript -e 'tell application id "me.chrisguy.helm" to quit' 2>/dev/null
    rm -rf "{{installed}}"
    ditto "{{app}}" "{{installed}}"
    @# Old install location: a second copy confuses Launch Services.
    -[ -e ~/Applications/Helm.app ] && /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u ~/Applications/Helm.app
    rm -rf ~/Applications/Helm.app
    @echo "installed {{installed}}"

# Bundle and launch
run: bundle
    open "{{app}}"

# Kit storybook, optionally opened at a page: `just storybook button`
storybook *args:
    cargo run -p storybook -- {{args}}

# Every test. Story and snapshot tests need features the app can't be built with
test:
    cargo test --workspace
    cargo test -p helm --features snapshot
    cargo test -p kit -p storybook --features storybook/snapshot

# The kit's fast rules: every component has a story, with pictures
kit-check:
    cargo test -q -p kit -p storybook --features storybook/snapshot stories::

# Run `just kit-check` before every `git push` (once per clone)
hooks:
    git config core.hooksPath .githooks

# Formatting and clippy: the app as it ships (the storybook would turn on the kit's stories), then the storybook
lint:
    cargo fmt --all --check
    cargo clippy --workspace --exclude storybook --all-targets -- -D warnings
    cargo clippy -p storybook --all-targets -- -D warnings
    cargo clippy -p kit -p storybook --all-targets --features storybook/snapshot -- -D warnings

# Compare every kit story with its baseline PNG (diffs go to target/stories)
stories-check:
    cargo run -q -p storybook --features snapshot -- --check

# Keep the current renders as the new baselines
stories-accept:
    cargo run -q -p storybook --features snapshot -- --accept

# Clear Caps Lock -> Hyper remapping (if Helm died while remapped)
restore-caps:
    hidutil property --set '{"UserKeyMapping":[]}'

# Regenerate the menu-bar icon PNGs from scripts/make-icon.swift
icon-menu-bar:
    swift scripts/make-icon.swift resources

# Regenerate the app icon from resources/AppIcon.icon (needs Xcode). Assets.car differs every time
icon-app:
    @mkdir -p target
    @# Absolute paths: actool runs in a daemon that keeps an older working directory.
    xcrun actool "{{justfile_directory()}}/resources/AppIcon.icon" --compile "{{justfile_directory()}}/resources" \
        --app-icon AppIcon --platform macosx --minimum-deployment-target 13.0 \
        --output-partial-info-plist "{{justfile_directory()}}/target/icon.plist" \
        --errors --warnings --output-format human-readable-text

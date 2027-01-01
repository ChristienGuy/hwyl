#!/usr/bin/env bash
# Developer ID signed, notarized, stapled DMG in target/dist, and next to it what
# `just publish` needs: <name>-publish, with the signed update feed, and the public tap's files in tap/.
# Setup is in docs/releasing.md.
#
# usage: release.sh                 build, sign, notarize, verify
#        release.sh --resume [ID]   carry on after the DMG was sent to Apple
#        release.sh --dry-run       same bundle and DMG, signed with the local dev identity;
#                                   no Apple account, no upload
#
# DEVELOPER_ID    signing identity (name or SHA-1); needed only if the keychain has several
# NOTARY_PROFILE  notarytool keychain profile
# UPDATE_KEY_FILE a file with the private key for updates, instead of the one in the keychain
set -euo pipefail

: "${APP_NAME:?run this through just}" "${DEV_IDENTITY:?}" "${NOTARY_PROFILE:?}" "${MIN_MACOS:?}"
: "${FEED_URL:?}" "${UPDATE_KEY_ACCOUNT:?}"
public_key="${UPDATE_PUBLIC_KEY:-}"
sparkle=target/sparkle
DIST=target/dist

mode=release
case "${1:-}" in
    "") ;;
    --dry-run) mode=dry-run ;;
    --resume) mode=resume ;;
    *) echo "usage: release.sh [--dry-run | --resume [submission ID]]" >&2; exit 2 ;;
esac
given_id="${2:-}"

# Holds everything until the DMG has passed and moves to $DIST. Survives a failure once the DMG
# has been sent to Apple:
#   version, commit   what is being released
#   dmg-name          the DMG's file name there, different for every build: Apple's records show
#                     it, so a submission can be matched to this DMG
#   submitted         exists from just before the upload
#   submission-id     Apple's ID, once known to be for this DMG
#   public-key        of the key for updates, as in the app
#   notices/          the licence notices that went into the app
#   window/           the background and layout of the DMG's window
#   publish/          becomes $DIST/<name>-publish
work="$DIST/unfinished"
if [ $mode = dry-run ]; then work="$DIST/dry-run-work"; fi

step() { printf '\n==> %s\n' "$*"; }

# --- Prerequisites: all of them, before the slow build ---

problems=()

find_developer_id() {
    local found count
    found="$(security find-identity -v -p codesigning | grep '"Developer ID Application: ' || true)"
    if [ -n "${DEVELOPER_ID:-}" ]; then
        found="$(grep -iF -- "$DEVELOPER_ID" <<<"$found" || true)"
    fi
    count="$(grep -c . <<<"$found" || true)"
    if [ "$count" -eq 1 ]; then
        identity="$(awk '{print $2}' <<<"$found")"
        echo "signing as $(cut -d'"' -f2 <<<"$found")"
    elif [ "$count" -eq 0 ]; then
        problems+=("No valid Developer ID Application certificate${DEVELOPER_ID:+ matching \"$DEVELOPER_ID\"} in the keychain.
    Create one: Xcode > Settings > Accounts > your team > Manage Certificates > + > Developer ID Application.
    Check it:   security find-identity -v -p codesigning")
    else
        problems+=("Several Developer ID Application certificates match. Choose one by its SHA-1:
    DEVELOPER_ID=<SHA-1> just release
$found")
    fi
}

check_notary_profile() {
    local output
    # Asks Apple for past submissions: proves the profile exists and still works.
    if ! output="$(xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" 2>&1)"; then
        problems+=("notarytool can't use the keychain profile \"$NOTARY_PROFILE\". It said:
$(sed 's/^/      /' <<<"$output")
    Create it (asks for an app-specific password, made at https://account.apple.com):
      xcrun notarytool store-credentials \"$NOTARY_PROFILE\" --apple-id <Apple ID> --team-id <team ID>
    Other profile name: NOTARY_PROFILE=<name> just release")
    fi
}

# Sets $version, or reports why it can't.
check_lock() {
    local output
    if output="$(cargo metadata --locked --format-version 1 2>&1 >/dev/null)"; then
        version="$(cargo pkgid --locked -p hwyl | sed 's/.*[@#]//')"
    elif grep -qF -- --locked <<<"$output"; then
        problems+=("Cargo.lock is out of date, as after a version bump.
    Update it: cargo update --workspace
    Then commit Cargo.toml and Cargo.lock.")
    else
        problems+=("cargo can't read the workspace. It said:
$(sed 's/^/      /' <<<"$output")")
    fi
}

# `just publish` and the app's update check take nothing else.
check_version() {
    if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        problems+=("The version is \"$version\", and only ones like 1.2.3 can be published. Change \`version\` in Cargo.toml.")
    fi
}

check_not_released() {
    if [ -e "$DIST/$APP_NAME-$version.dmg" ]; then
        problems+=("$DIST/$APP_NAME-$version.dmg already exists.
    New release: bump \`version\` in Cargo.toml (see docs/releasing.md).
    Never published it? Move or delete that file first.")
    fi
}

check_no_tag() {
    local tag="v$version" remote
    if git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
        problems+=("The tag $tag already exists here, so $version has been released.
    New release: bump \`version\` in Cargo.toml (see docs/releasing.md).")
    elif ! remote="$(git ls-remote origin "refs/tags/$tag" 2>&1)"; then
        problems+=("Can't ask origin whether the tag $tag exists. Check the connection and try again. git said:
$(sed 's/^/      /' <<<"$remote")")
    elif [ -n "$remote" ]; then
        problems+=("The tag $tag already exists on origin, so $version has been released.
    New release: bump \`version\` in Cargo.toml (see docs/releasing.md).")
    fi
}

check_clean_tree() {
    local changes
    changes="$(git status --porcelain)"
    if [ -n "$changes" ]; then
        problems+=("The working tree has changes that aren't in a commit. Commit or remove them:
$(sed 's/^/      /' <<<"$changes")")
    fi
}

# `just publish` refuses any other commit, and by then the DMG is built and notarized.
check_on_main() {
    local output
    if ! output="$(git fetch --quiet origin main 2>&1)"; then
        problems+=("Can't get origin's main branch. Check the connection and try again. git said:
$(sed 's/^/      /' <<<"$output")")
    elif ! git merge-base --is-ancestor HEAD FETCH_HEAD; then
        problems+=("This commit isn't on origin's main branch, so \`just publish\` would refuse it.
    Push or merge it, then release from main.")
    fi
}

check_nothing_unfinished() {
    if [ -e "$work/submitted" ]; then
        problems+=("$(cat "$work/version") was sent to Apple but not finished.
    Finish it:  just release-resume
    Or drop it: rm -r $work")
    fi
}

check_notices_tools() {
    local output
    if ! output="$(scripts/notices.py --check 2>&1)"; then problems+=("$output"); fi
}

get_sparkle() {
    local output
    if ! output="$(scripts/sparkle.sh "$sparkle" 2>&1)"; then
        problems+=("Can't get Sparkle, which installs updates:
$(sed 's/^/      /' <<<"$output")")
        return 1
    fi
}

# Sparkle's tool. Reads the private key from the keychain by itself.
sign_update() {
    local output
    if [ -n "${UPDATE_KEY_FILE:-}" ]; then
        if ! output="$("$sparkle/bin/sign_update" --ed-key-file "$UPDATE_KEY_FILE" "$@" 2>&1)"; then
            echo "It failed with the key in $UPDATE_KEY_FILE. What it said can hold that key, so it isn't shown." >&2
            return 1
        fi
        echo "$output"
    else
        "$sparkle/bin/sign_update" --account "$UPDATE_KEY_ACCOUNT" "$@"
    fi
}

# Signs something: with the wrong key, or none, every copy of the app would refuse the update.
check_update_key() {
    local probe output
    if [ -z "$public_key" ]; then
        problems+=("There's no key to sign updates with yet. Make it once, ever (see \"The update key\" in docs/releasing.md):
      scripts/sparkle.sh $sparkle
      $sparkle/bin/generate_keys --account $UPDATE_KEY_ACCOUNT
    Put the public key it prints, between <string> and </string>, in UPDATE_PUBLIC_KEY in justfile, and commit that.
    Then back up the private key, in a folder only you can read:
      (umask 077; mkdir ~/hwyl-update-key; $sparkle/bin/generate_keys --account $UPDATE_KEY_ACCOUNT -x ~/hwyl-update-key/update-key.txt)
    Copy what the file holds into your password manager, then: rm -r ~/hwyl-update-key")
        return
    fi
    # Before Sparkle sees it: that prints the whole file if it isn't a key.
    if [ -n "${UPDATE_KEY_FILE:-}" ] &&
        ! output="$(swift scripts/update-key.swift public "$UPDATE_KEY_FILE" 2>&1)"; then
        problems+=("Can't sign updates. $output")
        return
    fi
    get_sparkle || return 0
    probe="$(mktemp)"
    echo "$version" > "$probe"
    if ! output="$(sign_update -p "$probe" 2>&1)"; then
        problems+=("Can't sign updates. Sparkle said:
$(sed 's/^/      /' <<<"$output")
    Put the key back from its backup, in a file: $sparkle/bin/generate_keys --account $UPDATE_KEY_ACCOUNT -f <file>
    Lost it? See \"Lost keys\" in docs/releasing.md.")
    elif ! output="$(swift scripts/update-key.swift check "$public_key" "$probe" "$output" 2>&1)"; then
        problems+=("The private key for updates doesn't belong to UPDATE_PUBLIC_KEY in justfile, $public_key:
$(sed 's/^/      /' <<<"$output")")
    fi
    rm "$probe"
}

# The cask is written last, when a mistake would cost the most time.
check_cask() {
    local output
    if ! output="$(scripts/cask.sh 0 0 "$MIN_MACOS" 2>&1 >/dev/null)"; then problems+=("$output"); fi
}

identity=
version=
case $mode in
    release)
        find_developer_id
        check_notary_profile
        check_clean_tree
        check_on_main
        check_nothing_unfinished
        check_lock
        if [ -n "$version" ]; then
            check_version
            check_not_released
            check_no_tag
        fi
        check_update_key
        check_notices_tools
        check_cask
        timestamp=--timestamp
        name="$APP_NAME-$version"
        ;;
    resume)
        if ! [ -e "$work/submitted" ]; then
            echo "Nothing to resume: no DMG in $work was sent to Apple." >&2
            exit 1
        fi
        version="$(cat "$work/version")"
        public_key="$(cat "$work/public-key")"
        check_update_key
        check_notary_profile
        check_not_released
        name="$APP_NAME-$version"
        ;;
    dry-run)
        identity="$DEV_IDENTITY"
        # Without -v: a self-signed identity isn't trusted, but signs.
        if ! grep -qF "\"$DEV_IDENTITY\"" <<<"$(security find-identity -p codesigning)"; then
            problems+=("No \"$DEV_IDENTITY\" identity in the keychain. Create it: just cert")
        fi
        check_lock
        if [ -n "$version" ]; then check_version; fi
        get_sparkle || true
        check_notices_tools
        check_cask
        timestamp=--timestamp=none
        name="$APP_NAME-$version-dry-run"
        ;;
esac

if [ ${#problems[@]} -gt 0 ]; then
    echo "Can't release yet:" >&2
    printf '\n  - %s\n' "${problems[@]}" >&2
    exit 1
fi

commit="$(git rev-parse HEAD)"
dmg_name="$APP_NAME-$version-${commit:0:7}-$(date -u +%Y%m%dT%H%M%SZ)-unfinished.dmg"
if [ $mode = resume ]; then
    commit="$(cat "$work/commit")"
    dmg_name="$(cat "$work/dmg-name")"
fi
dmg="$work/$dmg_name"
mount="$(mktemp -d)"
mounted=false
rejected=false
finished=false

unmount() {
    if $mounted; then hdiutil detach "$mount" -quiet || hdiutil detach "$mount" -force; fi
    mounted=false
}

how_to_resume() {
    local resume="NOTARY_PROFILE=$NOTARY_PROFILE just release-resume" id
    printf '\nNot finished. The DMG is kept as %s\n' "$PWD/$dmg"
    if $rejected; then
        echo "Apple rejected it (log above). Fix that and commit, then delete it and release again:"
        echo "    rm -r $work"
    elif [ -s "$work/submission-id" ]; then
        id="$(cat "$work/submission-id")"
        echo "Submission ID: $id"
        echo "    status:   xcrun notarytool info $id --keychain-profile $NOTARY_PROFILE"
        echo "    carry on: $resume"
    else
        echo "No submission ID saved for it. See if Apple lists the name $dmg_name:"
        echo "    xcrun notarytool history --keychain-profile $NOTARY_PROFILE"
        echo "    listed:     $resume <its ID>"
        echo "    not listed: $resume    (uploads it again)"
    fi
}

cleanup() {
    unmount
    rmdir "$mount" 2>/dev/null || true
    if ! $finished && [ $mode != dry-run ] && [ -e "$work/submitted" ]; then
        how_to_resume >&2
    else
        rm -rf "${work:?}"
    fi
}
trap cleanup EXIT

# --- Steps ---

# Panic messages name source files: without this, by their path in the builder's home folder.
# Adds to the rustflags cargo would use, whose sources replace each other in this order. Flags under
# [target] in a cargo config would hide this one: verify() then stops the release.
hide_home_folder() {
    local flag="--remap-path-prefix=$HOME=/build"
    if [ -n "${CARGO_ENCODED_RUSTFLAGS:-}" ]; then
        export CARGO_ENCODED_RUSTFLAGS="$CARGO_ENCODED_RUSTFLAGS"$'\x1f'"$flag"
    elif [ -n "${RUSTFLAGS:-}" ]; then
        export RUSTFLAGS="$RUSTFLAGS $flag"
    else
        export BUNDLE_CARGO_CONFIG="build.rustflags=[\"$flag\"]"
    fi
}

build() {
    local stage="$work/root" notices="$work/notices" app bundle_id
    rm -rf "${work:?}"
    mkdir -p "$stage"
    echo "$version" > "$work/version"
    echo "$commit" > "$work/commit"
    echo "$dmg_name" > "$work/dmg-name"
    # With the build, as a resumed release may find it changed.
    mkdir -p "$work/publish/tap"
    cp resources/tap.md "$work/publish/tap/README.md"
    if [ $mode = dry-run ]; then
        # Thrown away with $work, so no app will ever take an update signed with it.
        UPDATE_KEY_FILE="$work/update-key"
        openssl rand -base64 32 > "$UPDATE_KEY_FILE"
        public_key="$(swift scripts/update-key.swift public "$UPDATE_KEY_FILE")"
    fi
    echo "$public_key" > "$work/public-key"

    # First: quick, and a licence problem stops the release.
    step "Third-party notices"
    scripts/notices.py "$notices" "$sparkle/LICENSE"

    step "Bundle"
    app="$stage/$APP_NAME.app"
    # Own target folder: other flags than `just bundle`, and sharing one would rebuild it all
    # on every switch.
    export CARGO_TARGET_DIR=target/release-build
    hide_home_folder
    EXTRA_RESOURCES="$notices" UPDATE_KEY="$public_key" SPARKLE="$sparkle" \
        scripts/bundle.sh "$app" "$identity" "$timestamp"
    bundle_id="$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")"

    step "Disk image"
    ln -s /Applications "$stage/Applications"
    # With the build, as a resumed release may find them changed.
    mkdir "$work/window" "$stage/.background"
    cp resources/dmg/background.tiff resources/dmg/layout "$work/window/"
    cp "$work/window/background.tiff" "$stage/.background/"
    cp "$work/window/layout" "$stage/.DS_Store"
    hdiutil create -volname "$APP_NAME" -srcfolder "$stage" -format UDZO -ov "$dmg"
    codesign --force "$timestamp" --sign "$identity" --identifier "$bundle_id.dmg" "$dmg"
    rm -rf "${stage:?}"
}

# The rest of what `just publish` needs. After stapling, which changes the DMG.
write_publish_files() {
    local files="$work/publish" cask="$work/publish/tap/Casks/hwyl.rb" cask_version="$version"
    local feed="$work/publish/appcast.xml" signature
    step "Cask and update feed"
    sha256="$(shasum -a 256 "$dmg" | cut -d' ' -f1)"
    mkdir -p "$files/tap/Casks"
    # Leads to a release that never exists, should it get out.
    if [ $mode = dry-run ]; then cask_version="$version-dry-run"; fi
    {
        if [ $mode = dry-run ]; then
            echo "# DRY RUN. Not for publishing: its DMG is neither notarized nor on GitHub."
        fi
        scripts/cask.sh "$cask_version" "$sha256" "$min_macos"
    } > "$cask"
    signature="$(sign_update -p "$dmg")"
    scripts/appcast.sh "$version" "$signature" "$(stat -f %z "$dmg")" "$min_macos" "$cask_version" > "$feed"
    sign_update "$feed"
    # As the app will.
    swift scripts/update-key.swift check-update "$public_key" "$dmg" "$feed" "$app_id" "$min_macos"
    if [ $mode != dry-run ]; then
        echo "$version" > "$files/version"
        echo "$commit" > "$files/commit"
        echo "$sha256" > "$files/sha256"
        echo "$public_key" > "$files/public-key"
        echo "$app_id" > "$files/bundle-id"
        echo "$min_macos" > "$files/min-macos"
    fi
}

json_field() { plutil -extract "$1" raw - 2>/dev/null || true; }

submit() {
    local result id
    step "Send to Apple"
    # From here on a failure keeps the DMG: Apple may have it even if the answer gets lost.
    touch "$work/submitted"
    if ! result="$(xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --output-format json)"; then
        echo "The upload failed. notarytool said: $result" >&2
        exit 1
    fi
    id="$(json_field id <<<"$result")"
    if [ -z "$id" ]; then
        echo "No submission ID in notarytool's answer: $result" >&2
        exit 1
    fi
    echo "$id" > "$work/submission-id"
}

# Someone typed this ID: another DMG's would staple nothing, or blame its rejection on this one.
use_given_id() {
    local result name
    step "Check submission $given_id"
    if ! result="$(xcrun notarytool info "$given_id" --keychain-profile "$NOTARY_PROFILE" --output-format json)"; then
        echo "Couldn't look up submission $given_id, so it isn't used. notarytool said: $result" >&2
        exit 1
    fi
    name="$(json_field name <<<"$result")"
    if [ "$name" != "$dmg_name" ]; then
        echo "Submission $given_id is for \"${name:-unknown}\", not this DMG, so it isn't used." >&2
        exit 1
    fi
    echo "$given_id" > "$work/submission-id"
}

wait_for_apple() {
    local id result status
    id="$(cat "$work/submission-id")"
    step "Notarize (usually minutes, sometimes an hour)"
    echo "submission ID: $id"
    # The status decides, not only the exit code.
    result="$(xcrun notarytool wait "$id" --keychain-profile "$NOTARY_PROFILE" --output-format json)" || true
    echo "$result"
    status="$(json_field status <<<"$result")"
    case "$status" in
        Accepted) ;;
        Invalid | Rejected)
            rejected=true
            echo "Not notarized: $status. Apple's log:" >&2
            xcrun notarytool log "$id" --keychain-profile "$NOTARY_PROFILE" >&2 || true
            exit 1
            ;;
        *)
            echo "No answer from Apple yet: status \"${status:-unknown}\"." >&2
            exit 1
            ;;
    esac
}

staple() {
    local attempt
    step "Staple"
    # Apple's ticket can take a moment to appear.
    for attempt in 1 2 3 4 5; do
        if [ "$attempt" -gt 1 ]; then sleep 20; fi
        if xcrun stapler staple "$dmg"; then return; fi
    done
    echo "Couldn't staple the ticket after $attempt tries." >&2
    exit 1
}

# A missing icon breaks nothing else: Finder and the permission lists show a generic one.
check_icon() {
    local plist="$1/Contents/Info.plist" resources="$1/Contents/Resources" file name assets
    file="$(plutil -extract CFBundleIconFile raw "$plist")"
    name="$(plutil -extract CFBundleIconName raw "$plist")"
    assets="$(xcrun assetutil --info "$resources/Assets.car")" || assets=
    if ! [ -s "$resources/$file.icns" ] || ! grep -qF "\"Name\" : \"$name\"" <<<"$assets"; then
        echo "The app icon is missing from the app: $file.icns, or $name in Assets.car." >&2
        exit 1
    fi
}

# Info.plist decides where macOS opens the app, the binary where it loads.
check_min_macos() {
    local promised built
    promised="$(plutil -extract LSMinimumSystemVersion raw "$1/Contents/Info.plist")"
    built="$(xcrun vtool -show-build "$1/Contents/MacOS/hwyl" | awk '$1 == "minos" { print $2 }' | sort -u)"
    if [ "$built" != "$promised" ]; then
        echo "Info.plist says macOS $promised or later, but the binary is built for ${built:-an unknown version}." >&2
        exit 1
    fi
}

# Without a mistake here showing: the app would only stop finding or installing updates.
check_updates() {
    local app="$1" framework="$1/Contents/Frameworks/Sparkle.framework" code details team
    local expected found
    # All of them, so that one nobody meant to add stops the release too. What each does is in
    # embed-sparkle.sh.
    expected="  \"SUAllowsAutomaticUpdates\" => true
  \"SUAllowsPackageUpdates\" => false
  \"SUAutomaticallyUpdate\" => true
  \"SUEnableAutomaticChecks\" => false
  \"SUFeedURL\" => \"$FEED_URL\"
  \"SUPublicEDKey\" => \"$public_key\"
  \"SURequireFeedBundleIdentifier\" => true
  \"SURequireSignedFeed\" => true
  \"SUVerifyUpdateBeforeExtraction\" => true"
    found="$(plutil -p "$app/Contents/Info.plist" | grep '^  "SU' | LC_ALL=C sort)" || true
    if [ "$found" != "$expected" ]; then
        printf 'The app has other settings for updates than this release should:\n%s\n' \
            "$(diff <(echo "$expected") <(echo "$found"))" >&2
        exit 1
    fi
    team="$(codesign -dvv "$app" 2>&1 | grep '^TeamIdentifier=')"
    for code in "$app" "$framework" "$framework/Versions/B/Autoupdate" "$framework/Versions/B/Updater.app"; do
        codesign --verify --strict --verbose=2 "$code"
        details="$(codesign -dvv "$code" 2>&1)"
        # Different teams, and macOS won't load it. Not the hardened runtime, and Apple refuses it.
        if ! grep -qxF "$team" <<<"$details" || ! grep -q '^CodeDirectory .*flags=.*runtime' <<<"$details"; then
            echo "$code isn't signed like the app, or without the hardened runtime." >&2
            exit 1
        fi
        if [ -n "$(codesign -d --entitlements - --xml "$code" 2>/dev/null)" ]; then
            echo "$code has entitlements. Hwyl needs none, and each takes away a protection." >&2
            exit 1
        fi
    done
    clang -fobjc-arc -Wall -Werror -framework Foundation -o "$work/try-sparkle" scripts/try-sparkle.m
    "$work/try-sparkle" "$app"
}

# What people will download. Before the upload, all but Apple's part: a DMG that fails here is
# deleted, not sent. After stapling, everything on the final file.
verify() {
    local app="$mount/$APP_NAME.app" file
    step "Verify${1:+ ($1)}"
    hdiutil verify -quiet "$dmg"
    codesign --verify --strict --verbose=2 "$dmg"
    hdiutil attach "$dmg" -readonly -nobrowse -noautoopen -mountpoint "$mount" -quiet
    mounted=true
    codesign --verify --deep --strict --verbose=2 "$app"
    [ "$(readlink "$mount/Applications")" = /Applications ]
    cmp "$work/window/background.tiff" "$mount/.background/background.tiff"
    cmp "$work/window/layout" "$mount/.DS_Store"
    [ "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$version" ]
    check_icon "$app"
    check_min_macos "$app"
    check_updates "$app"
    for file in "$work/notices"/*; do
        cmp "$file" "$app/Contents/Resources/$(basename "$file")"
    done
    if grep -rlaF -- "$HOME" "$app"; then
        echo "The files above contain your home folder's path, $HOME." >&2
        exit 1
    fi
    if [ "${1:-}" = notarized ]; then
        xcrun stapler validate "$dmg"
        spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
        spctl --assess --type execute --verbose=2 "$app"
    fi
    min_macos="$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")"
    app_id="$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")"
    arch="$(lipo -archs "$app/Contents/MacOS/hwyl")"
    unmount
}

# --- Run ---

# An older dry run would look like this one, should it fail.
if [ $mode = dry-run ]; then rm -rf "${DIST:?}/${name:?}.dmg" "${DIST:?}/${name:?}-publish"; fi
if [ $mode != resume ]; then
    build
    verify
fi
if [ $mode != dry-run ]; then
    if [ -n "$given_id" ]; then use_given_id; fi
    if ! [ -s "$work/submission-id" ]; then submit; fi
    wait_for_apple
    staple
    verify notarized
fi

write_publish_files
# The DMG last: once it's there, this version counts as released.
rm -rf "${DIST:?}/${name:?}-publish"
mv "$work/publish" "$DIST/$name-publish"
mv "$dmg" "$DIST/$name.dmg"
finished=true

step "Done"
if [ $mode = dry-run ]; then
    echo "Dry run: not Developer ID signed, not notarized. Don't share this DMG or its cask."
fi
echo "dmg      $PWD/$DIST/$name.dmg"
echo "feed     $PWD/$DIST/$name-publish/appcast.xml"
echo "tap      $PWD/$DIST/$name-publish/tap"
echo "version  $version"
echo "commit   $commit"
echo "arch     $arch"
echo "macOS    $min_macos or later"
echo "sha256   $sha256"
if [ $mode != dry-run ]; then
    printf '\nTry the DMG, then publish it (this shows what it will do, and asks):\n'
    echo "    just publish $version"
fi

#!/usr/bin/env bash
# Developer ID signed, notarized, stapled DMG in target/dist. Setup is in README.md.
# --dry-run: same bundle and DMG, signed with the local dev identity; no Apple account, no upload.
#
# DEVELOPER_ID    signing identity (name or SHA-1); needed only if the keychain has several
# NOTARY_PROFILE  notarytool keychain profile
set -euo pipefail

: "${APP_NAME:?run this through just}" "${DEV_IDENTITY:?}" "${NOTARY_PROFILE:?}"
DIST=target/dist

dry_run=false
case "${1:-}" in
    "") ;;
    --dry-run) dry_run=true ;;
    *) echo "usage: release.sh [--dry-run]" >&2; exit 2 ;;
esac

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

if $dry_run; then
    identity="$DEV_IDENTITY"
    timestamp=--timestamp=none
    suffix=-dry-run
    # Without -v: a self-signed identity isn't trusted, but signs.
    if ! grep -qF "\"$DEV_IDENTITY\"" <<<"$(security find-identity -p codesigning)"; then
        problems+=("No \"$DEV_IDENTITY\" identity in the keychain. Create it: just cert")
    fi
else
    identity=
    timestamp=--timestamp
    suffix=
    find_developer_id
    check_notary_profile
fi

if [ ${#problems[@]} -gt 0 ]; then
    echo "Can't release yet:" >&2
    printf '\n  - %s\n' "${problems[@]}" >&2
    exit 1
fi

# --- Build ---

# The DMG only gets its final name in $DIST once everything has passed.
work="$DIST/work"
stage="$work/root"
mount="$(mktemp -d)"
mounted=false
unmount() {
    if $mounted; then hdiutil detach "$mount" -quiet || hdiutil detach "$mount" -force; fi
    mounted=false
}
cleanup() {
    unmount
    rmdir "$mount" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

rm -rf "$work"
mkdir -p "$stage"

step "Bundle"
app="$stage/$APP_NAME.app"
scripts/bundle.sh "$app" "$identity" "$timestamp"
version="$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")"
bundle_id="$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")"

step "Disk image"
name="$APP_NAME-$version$suffix.dmg"
dmg="$work/$name"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "$APP_NAME" -srcfolder "$stage" -format UDZO -ov "$dmg"
codesign --force "$timestamp" --sign "$identity" --identifier "$bundle_id.dmg" "$dmg"

# --- Notarize ---

if ! $dry_run; then
    step "Notarize (usually minutes, sometimes an hour)"
    status=
    id=
    # The JSON arrives once Apple has finished; its status decides, not just the exit code.
    result="$(xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" \
        --wait --output-format json)" || true
    echo "$result"
    status="$(plutil -extract status raw - <<<"$result" 2>/dev/null)" || status=
    id="$(plutil -extract id raw - <<<"$result" 2>/dev/null)" || id=
    if [ "$status" != Accepted ]; then
        echo "Not notarized: status \"${status:-none}\"." >&2
        if [ -n "$id" ]; then
            xcrun notarytool log "$id" --keychain-profile "$NOTARY_PROFILE" >&2 || true
        fi
        exit 1
    fi
    xcrun stapler staple "$dmg"
fi

# --- Verify what people will download ---

step "Verify"
hdiutil verify -quiet "$dmg"
codesign --verify --strict --verbose=2 "$dmg"
hdiutil attach "$dmg" -readonly -nobrowse -noautoopen -mountpoint "$mount" -quiet
mounted=true
codesign --verify --deep --strict --verbose=2 "$mount/$APP_NAME.app"
[ "$(readlink "$mount/Applications")" = /Applications ]
if ! $dry_run; then
    xcrun stapler validate "$dmg"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
    spctl --assess --type execute --verbose=2 "$mount/$APP_NAME.app"
fi
arch="$(lipo -archs "$mount/$APP_NAME.app/Contents/MacOS/helm")"
unmount
mv -f "$dmg" "$DIST/$name"
dmg="$PWD/$DIST/$name"

step "Done"
if $dry_run; then
    echo "Dry run: not Developer ID signed, not notarized. Don't share this DMG."
fi
echo "dmg      $dmg"
echo "version  $version"
echo "arch     $arch"
# Taken after stapling, which changes the file.
echo "sha256   $(shasum -a 256 "$dmg" | cut -d' ' -f1)"

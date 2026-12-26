#!/usr/bin/env bash
# Writes the Homebrew cask for one release to stdout, from resources/cask.rb.
# usage: cask.sh <version> <sha256> <oldest macOS>
set -euo pipefail

: "${APP_NAME:?run this through just}" "${TAP_REPO:?}"
VERSION="$1"
SHA256="$2"
MACOS="$3"

# Casks name the oldest macOS, and can't ask for more than a whole release.
# Names: RELEASES in Homebrew's macos_version.rb.
case "$MACOS" in
    15 | 15.0) macos_name=sequoia ;;
    26 | 26.0) macos_name=tahoe ;;
    27 | 27.0) macos_name=golden_gate ;;
    *)
        echo "No Homebrew name for macOS $MACOS. Add it to scripts/cask.sh if it's a whole release;" >&2
        echo "a cask can't require anything finer." >&2
        exit 1
        ;;
esac

bundle_id="$(plutil -extract CFBundleIdentifier raw resources/Info.plist)"
sed -e "s/__VERSION__/$VERSION/g" -e "s/__SHA256__/$SHA256/g" -e "s/__MACOS_NAME__/$macos_name/g" \
    -e "s/__APP_NAME__/$APP_NAME/g" -e "s/__BUNDLE_ID__/$bundle_id/g" -e "s|__TAP_REPO__|$TAP_REPO|g" \
    resources/cask.rb

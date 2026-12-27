#!/usr/bin/env bash
# Release build -> signed app bundle. Shared by `just bundle` and scripts/release.sh.
# usage: bundle.sh <out.app> <signing identity> [extra codesign flags...]
# BUNDLE_CARGO_CONFIG: extra cargo config, as `key=value`
# UPDATE_KEY, SPARKLE: public key for updates, and the folder from sparkle.sh. Without them, as for
#   `just bundle`, the app can't install updates: signed with "Helm Dev", the hardened runtime
#   wouldn't let it load Sparkle, and a release would replace the build being worked on
# EXTRA_RESOURCES: folder whose files also go in the app's Resources (the release's notices)
set -euo pipefail

: "${APP_NAME:?run this through just}" "${MIN_MACOS:?}"
APP="$1"
IDENTITY="$2"
shift 2

export MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS"
cargo ${BUNDLE_CARGO_CONFIG:+--config "$BUNDLE_CARGO_CONFIG"} build --release -p hwyl
version="$(cargo pkgid -p hwyl | sed 's/.*[@#]//')"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "${CARGO_TARGET_DIR:-target}/release/hwyl" "$APP/Contents/MacOS/hwyl"
cp resources/AppIcon.icns resources/Assets.car "$APP/Contents/Resources/"
sed -e "s/__VERSION__/$version/g" -e "s/__APP_NAME__/$APP_NAME/g" \
    -e "s/__MIN_MACOS__/$MIN_MACOS/g" resources/Info.plist > "$APP/Contents/Info.plist"
if [ -n "${EXTRA_RESOURCES:-}" ]; then
    cp "$EXTRA_RESOURCES"/* "$APP/Contents/Resources/"
fi
if [ -n "${UPDATE_KEY:-}" ]; then
    scripts/embed-sparkle.sh "$APP" "$SPARKLE" "$UPDATE_KEY" "${FEED_URL:?}" "$IDENTITY" "$@"
fi
plutil -lint "$APP/Contents/Info.plist"

codesign --force --options runtime "$@" --sign "$IDENTITY" "$APP"
codesign --verify --strict "$APP"
echo "built $APP"

#!/usr/bin/env bash
# Puts Sparkle in an app and signs it, so that the app can install its own updates. Leaves signing
# the app itself, which has to come after.
# usage: embed-sparkle.sh <app> <folder from sparkle.sh> <public key> <feed URL> <signing identity> [codesign flags...]
set -euo pipefail

app="$1" sparkle="$2" key="$3" feed="$4" identity="$5"
shift 5
framework="$app/Contents/Frameworks/Sparkle.framework"
inside="$framework/Versions/B"
plist="$app/Contents/Info.plist"

mkdir -p "$app/Contents/Frameworks"
ditto "$sparkle/Sparkle.framework" "$framework"

# What only a sandboxed app, a developer, or Sparkle's own windows need. The app shows none.
for part in XPCServices Headers PrivateHeaders Modules; do
    rm -r "${inside:?}/$part" "${framework:?}/$part"
done
find "$inside/Resources" -mindepth 1 -maxdepth 1 ! -name Info.plist -exec rm -r {} +

# Its Intel half, unless the app has one.
archs="$(lipo -archs "$app/Contents/MacOS/$(plutil -extract CFBundleExecutable raw "$plist")")"
if [[ "$archs" != *" "* ]]; then
    for code in Sparkle Autoupdate Updater.app/Contents/MacOS/Updater; do
        lipo "$inside/$code" -thin "$archs" -output "$inside/$code"
    done
fi

set_key() { plutil -replace "$1" "-$2" "$3" "$plist"; }
set_key SUFeedURL string "$feed"
set_key SUPublicEDKey string "$key"
# The app decides when to check, and whether to go on (crates/platform/src/updater.rs). These make
# Sparkle ask nobody, check only when told, and download without its windows.
set_key SUEnableAutomaticChecks bool false
set_key SUAllowsAutomaticUpdates bool true
set_key SUAutomaticallyUpdate bool true
# Nothing is opened, or believed, before its signature is checked. Without the private key there
# is still a way to update: "Lost keys" in docs/releasing.md.
set_key SUVerifyUpdateBeforeExtraction bool true
set_key SURequireSignedFeed bool true
set_key SURequireFeedBundleIdentifier bool true
set_key SUAllowsPackageUpdates bool false

# Inside out, and never with --deep: https://sparkle-project.org/documentation/sandboxing/#code-signing
for code in "$inside/Autoupdate" "$inside/Updater.app" "$framework"; do
    codesign --force --options runtime "$@" --sign "$identity" "$code"
done

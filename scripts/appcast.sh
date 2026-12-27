#!/usr/bin/env bash
# Writes the update feed for one release to stdout, not yet signed. Only the newest is in it: the
# app never goes to an older one.
# usage: appcast.sh <version> <DMG signature> <DMG size in bytes> <oldest macOS> [version in the download's address]
set -euo pipefail

: "${APP_NAME:?run this through just}" "${TAP_REPO:?}"
version="$1" signature="$2" size="$3" macos="$4" published="${5:-$1}"
# Sparkle compares all three numbers.
while [[ "$macos" != *.*.* ]]; do macos="$macos.0"; done
bundle_id="$(plutil -extract CFBundleIdentifier raw resources/Info.plist)"

cat <<END
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
    <channel>
        <title>$APP_NAME</title>
        <sparkle:bundleIdentifier>$bundle_id</sparkle:bundleIdentifier>
        <item>
            <title>$APP_NAME $version</title>
            <link>https://github.com/$TAP_REPO/releases/tag/v$published</link>
            <sparkle:version>$version</sparkle:version>
            <sparkle:shortVersionString>$version</sparkle:shortVersionString>
            <sparkle:minimumSystemVersion>$macos</sparkle:minimumSystemVersion>
            <sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
            <enclosure url="https://github.com/$TAP_REPO/releases/download/v$published/$APP_NAME-$published.dmg" length="$size" type="application/octet-stream" sparkle:edSignature="$signature"/>
        </item>
    </channel>
</rss>
END

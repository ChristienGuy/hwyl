#!/usr/bin/env bash
# Puts Sparkle, which installs the app's updates, in a folder: the framework, its tools in bin/,
# and its licence. Downloads it once; what is used is checked every time.
# usage: sparkle.sh <folder, replaced>
#
# New version: get the SHA-256 from its release on GitHub, read its changelog, then redo the
# checks in embed-sparkle.sh and try a real update.
set -euo pipefail

VERSION=2.11.1
SHA256=d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98
out="$1"
cache="target/downloads"
archive="$cache/Sparkle-$VERSION.tar.xz"

matches() { [ "$(shasum -a 256 "$1" | cut -d' ' -f1)" = "$SHA256" ]; }

if ! [ -f "$archive" ] || ! matches "$archive"; then
    mkdir -p "$cache"
    curl --fail --silent --show-error --location --output "$archive.part" \
        "https://github.com/sparkle-project/Sparkle/releases/download/$VERSION/Sparkle-$VERSION.tar.xz"
    if ! matches "$archive.part"; then
        echo "The downloaded Sparkle $VERSION isn't the one expected: its SHA-256 isn't $SHA256." >&2
        rm "$archive.part"
        exit 1
    fi
    mv "$archive.part" "$archive"
fi
rm -rf "${out:?}"
mkdir -p "$out"
tar -xf "$archive" -C "$out" ./Sparkle.framework ./bin ./LICENSE

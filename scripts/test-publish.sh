#!/usr/bin/env bash
# Tests publish.sh and cask.sh without GitHub: `gh` and the other tools it calls are stubs, and the
# tap is a local bare repo.
set -euo pipefail

# shellcheck disable=SC2046 # a list of names
# Run from a git hook or `git rebase --exec`, git's own variables name that repo, and override -C.
unset $(git rev-parse --local-env-vars)

root="$PWD"
sandbox="$(mktemp -d)"
trap 'rm -rf "$sandbox"' EXIT

export APP_NAME=Hwyl TAP_REPO=ChristienGuy/homebrew-tap
export GITHUB="$sandbox/github" REMOTE="$sandbox/tap.git"
PERSONAL=someone@personal.example
EMAIL=42+ChristienGuy@users.noreply.github.com

# git as on a Mac with a personal address, which must not get out.
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="$sandbox/gitconfig" GIT_TERMINAL_PROMPT=0
export GIT_AUTHOR_EMAIL="$PERSONAL" GIT_COMMITTER_EMAIL="$PERSONAL"
git config --global user.name Someone
git config --global user.email "$PERSONAL"
git config --global init.defaultBranch main
# As with signing set up: the key can hold the personal address. Here signing fails.
git config --global commit.gpgsign true
git config --global gpg.program false

# --- Stubs. A file in $GITHUB named fail-<step> makes that step fail once. ---

stubs="$sandbox/stubs"
mkdir "$stubs"
stub() { cat > "$stubs/$1"; chmod +x "$stubs/$1"; }

# $GITHUB/release holds the release: draft or public in `state`, and the DMG. $GITHUB/latest is the
# tag of the latest one.
stub gh <<'END'
#!/usr/bin/env bash
set -euo pipefail
echo "gh $*" >> "$GITHUB/calls"
fail_once() { if [ -e "$GITHUB/fail-$1" ]; then rm "$GITHUB/fail-$1"; echo "stub: $1 failed" >&2; exit 1; fi; }
release="$GITHUB/release"
digest() {
    if [ -e "$release/$1" ]; then echo "sha256:$(shasum -a 256 "$release/$1" | cut -d' ' -f1)"; else echo none; fi
}
flag() { grep -qF -- " $1 " <<<" $args "; }
args="$*"
publish() { echo public > "$release/state"; git --git-dir="$REMOTE" tag "$1"; }
attach() {
    cp "$1" "$release/"
    if [ -e "$GITHUB/corrupt-upload" ]; then rm "$GITHUB/corrupt-upload"; echo more >> "$release/$DMG_NAME"; fi
}
case "$1 $2" in
    "repo view")
        if [ -e "$GITHUB/no-tap" ]; then
            echo "GraphQL: Could not resolve to a Repository with the name '$3'. (repository)" >&2; exit 1
        fi
        cat "$GITHUB/tap" ;;
    "api user") echo "ChristienGuy 42" ;;
    "release view")
        if [ "$3" = -R ]; then
            if [ -e "$GITHUB/latest" ]; then cat "$GITHUB/latest"; exit; fi
            echo "release not found" >&2; exit 1
        fi
        if ! [ -d "$release" ]; then echo "release not found" >&2; exit 1; fi
        case "$*" in
            *isDraft*)
                if [ "$(cat "$release/state")" = draft ]; then draft=true; else draft=false; fi
                echo "$draft $(digest "$DMG_NAME")" ;;
            *) digest "$DMG_NAME" ;;
        esac ;;
    "release create")
        fail_once create
        mkdir "$release"
        if flag --draft; then echo draft > "$release/state"; else publish "$3"; fi
        fail_once upload
        attach "${*: -1}" ;;
    "release upload")
        if [ -e "$release/$DMG_NAME" ] && ! flag --clobber; then
            echo "asset under the same name already exists: [$DMG_NAME]" >&2; exit 1
        fi
        attach "${*: -1}" ;;
    "release edit")
        fail_once edit
        if flag --draft=false; then publish "$3"; fi
        if flag --latest; then echo "$3" > "$GITHUB/latest"; fi ;;
    *) echo "stub gh: unexpected: $*" >&2; exit 1 ;;
esac
END

stub curl <<'END'
#!/usr/bin/env bash
set -euo pipefail
echo "curl ${*: -1}" >> "$GITHUB/calls"
if [ -e "$GITHUB/fail-download" ] || [ "$(cat "$GITHUB/release/state")" != public ]; then exit 22; fi
while [ "$1" != --output ]; do shift; done
cp "$GITHUB/release/$DMG_NAME" "$2"
if [ -e "$GITHUB/bad-download" ]; then echo more >> "$2"; fi
END

stub spctl <<'END'
#!/usr/bin/env bash
if [ -e "$GITHUB/not-notarized" ]; then echo "rejected"; exit 3; fi
END
for tool in codesign xcrun sleep; do stub $tool <<<'#!/bin/sh'; done
# Not a stand-in: the real check, compiled once because this runs it often.
swiftc -o "$sandbox/update-key" scripts/update-key.swift
stub swift <<'END'
#!/bin/sh
shift
exec "$GITHUB/../update-key" "$@"
END
# Signs as Sparkle's sign_update does. Prints the public key of the first key.
# usage: sign <key for the feed: any 32 letters> <key for the DMG> <DMG> <feed with __SIGNATURE__>
cat > "$sandbox/sign.swift" <<'END'
import CryptoKit
import Foundation
let args = CommandLine.arguments
let keys = try args[1...2].map { try Curve25519.Signing.PrivateKey(rawRepresentation: Data($0.utf8)) }
let dmg = try keys[1].signature(for: Data(contentsOf: URL(fileURLWithPath: args[3]))).base64EncodedString()
let feed = try String(contentsOfFile: args[4], encoding: .utf8).replacingOccurrences(of: "__SIGNATURE__", with: dmg)
let signature = try keys[0].signature(for: Data(feed.utf8)).base64EncodedString()
try (feed + "<!-- sparkle-signatures:\nedSignature: \(signature)\nlength: \(feed.utf8.count)\n-->\n")
    .write(toFile: args[4], atomically: true, encoding: .utf8)
print(keys[0].publicKey.rawRepresentation.base64EncodedString())
END
swiftc -o "$sandbox/sign" "$sandbox/sign.swift"
OUR_KEY=ours-ours-ours-ours-ours-ours-32
OTHER_KEY=other-other-other-other-other-32
export PATH="$stubs:$PATH"
[ "$(command -v gh)" = "$stubs/gh" ]

# --- Helpers ---

name=
failures=0
fail() { echo "FAIL $name: $*"; sed 's/^/    /' "$sandbox/out"; failures=$((failures + 1)); }
status() { if [ "$1" -eq 0 ]; then echo ok; else echo stopped; fi; }

# feed <key> [version] [size] [another key for the DMG] [sed script]: the update feed in $files, signed
feed() {
    (cd "$root" && scripts/appcast.sh "${2:-$version}" __SIGNATURE__ \
        "${3:-$(stat -f %z "$sandbox/repo/$dist/$DMG_NAME")}" 15.0) | sed "${5:-}" > "$files/tap/appcast.xml"
    "$sandbox/sign" "$1" "${4:-$1}" "$dist/$DMG_NAME" "$files/tap/appcast.xml"
}

# A finished release of $1, as release.sh leaves it, and a tap holding a README.
setup() {
    name="$1"
    version="${2:-0.2.0}"
    export DMG_NAME="Hwyl-$version.dmg"
    rm -rf "$GITHUB" "$REMOTE" "$sandbox/repo" "$sandbox/seed"
    mkdir -p "$GITHUB" "$sandbox/repo/target/dist"
    cd "$sandbox/repo"
    dist=target/dist
    files="$dist/Hwyl-$version-publish"
    echo "dmg of $version" > "$dist/$DMG_NAME"
    sha="$(shasum -a 256 "$dist/$DMG_NAME" | cut -d' ' -f1)"
    mkdir -p "$files/tap/Casks"
    echo "$version" > "$files/version"
    echo 1234567890abcdef > "$files/commit"
    echo "$sha" > "$files/sha256"
    echo "the guide" > "$files/tap/README.md"
    (cd "$root" && scripts/cask.sh "$version" "$sha" 15.0) > "$files/tap/Casks/hwyl.rb"
    feed "$OUR_KEY" > "$files/public-key"
    echo me.chrisguy.hwyl > "$files/bundle-id"
    echo 15.0 > "$files/min-macos"
    printf '%s\n' PUBLIC false ADMIN "$REMOTE" > "$GITHUB/tap"
    git init --quiet --bare "$REMOTE"
    git init --quiet "$sandbox/seed"
    echo hello > "$sandbox/seed/README.md"
    echo theirs > "$sandbox/seed/LICENSE"
    commit_seed
}
commit_seed() {
    git -C "$sandbox/seed" add -A
    GIT_AUTHOR_EMAIL=x@example.com GIT_COMMITTER_EMAIL=x@example.com \
        git -C "$sandbox/seed" -c commit.gpgsign=false commit --quiet -m seed
    git -C "$sandbox/seed" push --quiet "$REMOTE" main
}

# publish <typed answer> <expected: ok or stopped> [text it must say]
publish() {
    local code=0
    "$root/scripts/publish.sh" "$version" <<<"$1" > "$sandbox/out" 2>&1 || code=$?
    if [ "$(status $code)" != "$2" ]; then fail "expected $2, exit code $code"; fi
    if [ -n "${3:-}" ] && ! grep -qF -- "$3" "$sandbox/out"; then fail "didn't say: $3"; fi
}
in_tap() { git --git-dir="$REMOTE" show "main:$1" 2>/dev/null || true; }
published() {
    [ "$(cat "$GITHUB/release/state" 2>/dev/null)" = public ] || fail "release isn't public"
    [ "$(cat "$GITHUB/latest" 2>/dev/null)" = "v$version" ] || fail "release isn't the latest"
    [ "$(in_tap Casks/hwyl.rb)" = "$(cat "$files/tap/Casks/hwyl.rb")" ] || fail "cask isn't in the tap"
    [ "$(in_tap appcast.xml)" = "$(cat "$files/tap/appcast.xml")" ] || fail "update feed isn't in the tap"
    [ "$(in_tap README.md)" = "the guide" ] || fail "guide isn't in the tap"
    [ "$(in_tap LICENSE)" = theirs ] || fail "the tap's own file is gone"
    [ "$(git --git-dir="$REMOTE" log -1 --format='%ae %ce' main)" = "$EMAIL $EMAIL" ] || fail "wrong author"
    if grep -qF "$PERSONAL" <<<"$(git --git-dir="$REMOTE" log --format='%an %ae %cn %ce %B' main)"; then
        fail "the personal address got out"
    fi
}
# Nothing was changed on GitHub.
untouched() {
    if grep -qE '^gh release (create|upload|edit)' "$GITHUB/calls" 2>/dev/null; then fail "changed a release"; fi
    old_cask
}
still_draft() { [ "$(cat "$GITHUB/release/state")" = draft ] || fail "release went public too early"; }
old_cask() { [ -z "$(in_tap Casks/hwyl.rb)$(in_tap appcast.xml)" ] || fail "changed the tap"; }

# --- Publishing ---

setup "publishes the release, then the cask"
publish "$version" ok "git tag v0.2.0 1234567890abcdef"
published
[ "$(grep -nE 'release edit|^curl' "$GITHUB/calls" | cut -d: -f2 | cut -d' ' -f1 | tr '\n' ' ')" = "gh curl " ] ||
    fail "didn't check the download after publishing"
for shown in "file     $PWD/$dist/$DMG_NAME" "sha256   $sha" "+  version \"0.2.0\"" "$EMAIL" \
    "brew install --cask ChristienGuy/tap/hwyl" "brew upgrade --cask ChristienGuy/tap/hwyl" "+the guide"; do
    grep -qF -- "$shown" "$sandbox/out" || fail "didn't show: $shown"
done

name="again: nothing left to do"
before="$(git --git-dir="$REMOTE" rev-parse main)"
publish "" ok "already published"
[ "$(git --git-dir="$REMOTE" rev-parse main)" = "$before" ] || fail "committed again"

setup "run from another repo's hook"
rm -rf "$sandbox/other"
git init --quiet "$sandbox/other"
export GIT_DIR="$sandbox/other/.git" GIT_INDEX_FILE="$sandbox/other/.git/index"
publish "$version" ok
unset GIT_DIR GIT_INDEX_FILE
published
if [ -n "$(git -C "$sandbox/other" rev-list --all)" ] || [ -e "$sandbox/other/.git/index" ]; then
    fail "changed the other repo"
fi

for answer in "" y no 0.1.0; do
    setup "not confirmed: \"$answer\""
    publish "$answer" stopped "Nothing was published"
    untouched
done

# --- Going on after a failure ---

for step in create upload edit; do
    setup "$step fails, then goes on"
    touch "$GITHUB/fail-$step"
    publish "$version" stopped
    if [ "$step" != create ]; then still_draft; fi
    old_cask
    publish "$version" ok
    published
done

setup "upload arrives damaged, then goes on"
touch "$GITHUB/corrupt-upload"
publish "$version" stopped "GitHub has another file"
still_draft
old_cask
publish "$version" ok
published

setup "download isn't there yet, then goes on"
touch "$GITHUB/fail-download"
publish "$version" stopped "The tap still has the old cask and feed"
old_cask
rm "$GITHUB/fail-download"
publish "$version" ok "is out already"
published

setup "push fails, then goes on"
printf '#!/bin/sh\nexit 1\n' > "$REMOTE/hooks/pre-receive"
chmod +x "$REMOTE/hooks/pre-receive"
publish "$version" stopped
old_cask
rm "$REMOTE/hooks/pre-receive"
publish "$version" ok
published

# --- Refusals ---

setup "download differs"
touch "$GITHUB/bad-download"
publish "$version" stopped "isn't the DMG this published"
old_cask

setup "only a dry run"
mv "$dist/$DMG_NAME" "$dist/Hwyl-$version-dry-run.dmg"
mv "$files" "$dist/Hwyl-$version-dry-run-publish"
publish "$version" stopped "Only a dry run"
untouched
version="$version-dry-run"
publish "$version" stopped "a dry run never can"
untouched

setup "a dry-run DMG under a release's name"
touch "$GITHUB/not-notarized"
publish "$version" stopped "isn't signed and notarized"
untouched

setup "nothing released"
rm -r "$dist"
publish "$version" stopped "just release"
untouched

setup "DMG changed"
echo more >> "$dist/$DMG_NAME"
publish "$version" stopped "has changed since"
untouched

setup "cask with another SHA-256"
sed -i '' 's/^  sha256 .*/  sha256 "0000"/' "$files/tap/Casks/hwyl.rb"
publish "$version" stopped "another SHA-256"
untouched

setup "cask for another version"
sed -i '' 's/^  version .*/  version "0.1.0"/' "$files/tap/Casks/hwyl.rb"
publish "$version" stopped "isn't for version"
untouched

setup "no update feed"
rm "$files/tap/appcast.xml"
publish "$version" stopped "appcast.xml is missing"
untouched

setup "feed and DMG signed with another key"
feed "$OTHER_KEY" > /dev/null
publish "$version" stopped "appcast.xml isn't signed with the private key"
untouched

setup "DMG signed with another key"
feed "$OUR_KEY" "" "" "$OTHER_KEY" > /dev/null
publish "$version" stopped "$DMG_NAME isn't signed with the private key"
untouched

setup "feed changed after signing"
sed -i '' 's/<title>Hwyl /<title>Howl /' "$files/tap/appcast.xml"
publish "$version" stopped "appcast.xml isn't signed with the private key"
untouched

setup "feed without a signature"
sed -i '' '/sparkle-signatures/,$d' "$files/tap/appcast.xml"
publish "$version" stopped "appcast.xml isn't signed."
untouched

setup "feed for another version"
feed "$OUR_KEY" 0.3.0 > /dev/null
publish "$version" stopped "offers something else"
untouched

setup "feed with another size"
feed "$OUR_KEY" "$version" 1 > /dev/null
publish "$version" stopped "has 1 bytes"
untouched

for change in "/bundleIdentifier/d" "s/me.chrisguy.hwyl/com.example.other/" "/minimumSystemVersion/d" \
    "s/15.0.0/14.0.0/" "/hardwareRequirements/d" "s/arm64/x86_64/"; do
    setup "feed with other requirements: $change"
    feed "$OUR_KEY" "" "" "" "$change" > /dev/null
    publish "$version" stopped "appcast.xml has "
    untouched
done

setup "someone else's release"
mkdir "$GITHUB/release"
echo public > "$GITHUB/release/state"
echo other > "$GITHUB/release/$DMG_NAME"
publish "$version" stopped "already has a release v0.2.0"
untouched

setup "someone else's draft"
mkdir "$GITHUB/release"
echo draft > "$GITHUB/release/state"
publish "$version" stopped "didn't make"
untouched

setup "tag without a release"
git --git-dir="$REMOTE" tag v0.2.0 main
publish "$version" stopped "already has a tag v0.2.0"
untouched

setup "tap has a newer version"
mkdir "$sandbox/seed/Casks"
sed 's/^  version .*/  version "0.10.0"/' "$files/tap/Casks/hwyl.rb" > "$sandbox/seed/Casks/hwyl.rb"
commit_seed
publish "$version" stopped "already has 0.10.0"
if grep -qE '^gh release (create|upload|edit)' "$GITHUB/calls"; then fail "changed a release"; fi

setup "a newer release, though the tap doesn't have it"
echo v0.10.0 > "$GITHUB/latest"
publish "$version" stopped "already has the release v0.10.0"
untouched

setup "an older release"
echo v0.1.9 > "$GITHUB/latest"
publish "$version" ok
published

setup "no tap repo"
touch "$GITHUB/no-tap"
publish "$version" stopped "gh repo create ChristienGuy/homebrew-tap --public"
untouched

for tap in "PRIVATE false ADMIN" "PUBLIC true ADMIN" "PUBLIC false READ"; do
    setup "tap that won't do: $tap"
    # shellcheck disable=SC2086 # three lines
    printf '%s\n' $tap "$REMOTE" > "$GITHUB/tap"
    publish "$version" stopped
    untouched
done

# --- Cask ---

cd "$root"
name="cask for a macOS without a Homebrew name"
if scripts/cask.sh 0.2.0 0 15.4 > "$sandbox/out" 2>&1; then fail "accepted it"; fi
name="cask has no placeholder left"
scripts/cask.sh 0.2.0 0 15.0 > "$sandbox/out"
if grep -q __ "$sandbox/out"; then fail "left one"; fi

if [ $failures -gt 0 ]; then echo "$failures failed"; exit 1; fi
echo "publish: ok"

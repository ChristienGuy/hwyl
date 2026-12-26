#!/usr/bin/env bash
# Publishes what `just release` made: a GitHub release holding the DMG, then the cask, the user guide
# and the feed that apps update from, all in the public tap repo. Shows what it will do and asks first.
#
# usage: publish.sh <version>
#
# Safe to run again after it stopped: it goes on from where it got to.
set -euo pipefail

# shellcheck disable=SC2046 # a list of names
# Run from a git hook or `git rebase --exec`, git's own variables name that repo, and override -C.
unset $(git rev-parse --local-env-vars)

: "${APP_NAME:?run this through just}" "${TAP_REPO:?}"
version="${1:?usage: publish.sh <version>}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "\"$version\" isn't a version that can be published. It looks like 1.2.3; a dry run never can." >&2
    exit 1
fi
tag="v$version"
DIST=target/dist
name="$APP_NAME-$version.dmg"
dmg="$DIST/$name"
# From release.sh: version, commit, sha256, public-key, bundle-id and min-macos in files, and tap/,
# which goes in the tap repo.
# This script adds `started` just before it creates the release.
files="$DIST/$APP_NAME-$version-publish"
download="https://github.com/$TAP_REPO/releases/download/$tag/$name"

step() { printf '\n==> %s\n' "$*"; }
stop() { printf '%s\n' "$@" >&2; exit 1; }
indent() { sed 's/^/      /'; }
newer() { [ "$1" != "$2" ] && [ "$(printf '%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# --- What `just release` made ---

check_files() {
    local cask="$files/tap/Casks/hwyl.rb" name offered
    if ! [ -f "$dmg" ] || ! [ -d "$files" ]; then
        if [ -e "$DIST/$APP_NAME-$version-dry-run.dmg" ]; then
            stop "Only a dry run of $version is in $DIST, and those can't be published. Make a real one: just release"
        fi
        stop "No finished release of $version in $DIST (it needs $dmg and $files). Make it: just release"
    fi
    for name in version commit sha256 public-key bundle-id min-macos tap/README.md tap/appcast.xml tap/Casks/hwyl.rb; do
        [ -s "$files/$name" ] || stop "$files/$name is missing, so this isn't a finished release."
    done
    commit="$(cat "$files/commit")"
    sha="$(cat "$files/sha256")"
    if [ "$(cat "$files/version")" != "$version" ] || ! grep -qxF "  version \"$version\"" "$cask"; then
        stop "$files isn't for version $version. Not published."
    fi
    if [ "$(sha256 "$dmg")" != "$sha" ]; then
        stop "$dmg has changed since \`just release\` made it: its SHA-256 isn't $sha. Not published."
    fi
    if ! grep -qxF "  sha256 \"$sha\"" "$cask"; then
        stop "The cask in $files has another SHA-256 than $dmg. Not published."
    fi
    # Apps would refuse it, or worse, be sent somewhere else.
    if ! offered="$(swift "$(dirname "$0")/update-key.swift" check-update "$(cat "$files/public-key")" "$dmg" \
        "$files/tap/appcast.xml" "$(cat "$files/bundle-id")" "$(cat "$files/min-macos")" 2>&1)"; then
        stop "Apps couldn't update to this. Not published. The check said:" "$(indent <<<"$offered")"
    fi
    if [ "$offered" != "$version $download" ]; then
        stop "The update feed in $files offers something else than $version $download: $offered. Not published."
    fi
}

sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }

# A dry-run DMG fails here, whatever it's called.
check_notarized() {
    local output
    if ! output="$(codesign --verify --strict "$dmg" 2>&1 && xcrun stapler validate "$dmg" 2>&1 &&
        spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg" 2>&1)"; then
        stop "$dmg isn't signed and notarized, so people couldn't open it. Not published. macOS said:" \
            "$(indent <<<"$output")"
    fi
}

# --- What is on GitHub ---

check_tap() {
    local output fields
    if ! output="$(gh repo view "$TAP_REPO" --json visibility,isEmpty,viewerPermission,sshUrl \
        --jq '.visibility, .isEmpty, .viewerPermission, .sshUrl' 2>&1)"; then
        if grep -q "Could not resolve to a Repository" <<<"$output"; then
            stop "There's no $TAP_REPO on GitHub, or this gh account can't see it. First turn on" \
                "\"Keep my email addresses private\" at https://github.com/settings/emails, or its first commit shows" \
                "yours. Then create it, and try again:" \
                "    gh repo create $TAP_REPO --public --add-readme --description \"$APP_NAME for macOS\""
        fi
        stop "gh can't look at $TAP_REPO. It said:" "$(indent <<<"$output")"
    fi
    fields=()
    while IFS= read -r output; do fields+=("$output"); done <<<"$output"
    [ "${#fields[@]}" -eq 4 ] || stop "Unexpected answer from gh about $TAP_REPO: ${fields[*]}"
    [ "${fields[0]}" = PUBLIC ] || stop "$TAP_REPO is ${fields[0]}, not public: nobody could download from it."
    if [ "${fields[1]}" = true ]; then
        stop "$TAP_REPO has no commits yet, and a release needs one. Add a README on its GitHub page, then try again."
    fi
    case "${fields[2]}" in
        ADMIN | MAINTAIN | WRITE) ;;
        *) stop "This gh account can't write to $TAP_REPO. Switch with: gh auth switch" ;;
    esac
    tap_url="${fields[3]}"
}

# The account's no-reply address. The one in git config is personal, and commits here are public.
find_author() {
    local output
    output="$(gh api user --jq '"\(.login) \(.id)"' 2>&1)" || stop "gh can't say whose account this is: $output"
    [[ "$output" =~ ^([A-Za-z0-9-]+)\ ([0-9]+)$ ]] || stop "Unexpected answer from gh about this account: $output"
    author="${BASH_REMATCH[1]}"
    email="${BASH_REMATCH[2]}+$author@users.noreply.github.com"
}

# Sets $release: new, unfinished (a draft this script began) or out.
# Anything else with this tag isn't ours to touch.
check_release() {
    local output draft digest
    if output="$(gh release view "$tag" -R "$TAP_REPO" --json isDraft,assets \
        --jq "\"\\(.isDraft) \" + ([.assets[] | select(.name == \"$name\") | .digest] | first // \"none\")" 2>&1)"; then
        read -r draft digest <<<"$output"
        if [ "$draft" = true ] && [ "$(cat "$files/started" 2>/dev/null)" = "$sha" ]; then
            release=unfinished
        elif [ "$draft" = false ] && [ "$digest" = "sha256:$sha" ]; then
            release=out
        elif [ "$draft" = true ]; then
            stop "$TAP_REPO has a draft release $tag that this command didn't make. Delete it on GitHub, then try again."
        else
            stop "$TAP_REPO already has a release $tag, with another DMG than $dmg. Never replace a published one:" \
                "bump \`version\` in Cargo.toml and run \`just release\`."
        fi
    elif ! grep -qi "release not found" <<<"$output"; then
        stop "gh can't look for release $tag. It said:" "$(indent <<<"$output")"
    elif git -C "$work/tap" rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
        stop "$TAP_REPO already has a tag $tag without a release. Delete the tag, or bump the version."
    else
        release=new
    fi
}

# Publishing would make this version the latest again. The tap can be behind, if its push failed.
check_latest() {
    local output
    if output="$(gh release view -R "$TAP_REPO" --json tagName --jq .tagName 2>&1)"; then
        if newer "${output#v}" "$version"; then
            stop "$TAP_REPO already has the release $output, which is newer than $version. Not published."
        fi
    elif ! grep -qi "release not found" <<<"$output"; then
        stop "gh can't look for the latest release. It said:" "$(indent <<<"$output")"
    fi
}

# Puts the new files in the clone, and stages them. Files only the tap has stay.
prepare_tap() {
    local cask="$work/tap/Casks/hwyl.rb" now=
    if [ -f "$cask" ]; then now="$(sed -n 's/^  version "\(.*\)"$/\1/p' "$cask")"; fi
    if [ -n "$now" ] && newer "$now" "$version"; then
        stop "The tap already has $now, which is newer than $version. Not published."
    fi
    cp -R "$files/tap/." "$work/tap/"
    git -C "$work/tap" add -A
    if git -C "$work/tap" diff --cached --quiet; then tap=current; else tap=new; fi
}

# --- Steps ---

create_release() {
    local digest
    if [ $release = new ]; then
        step "Create the release, as a draft"
        # From here on a draft with this tag is ours.
        echo "$sha" > "$files/started"
        gh release create "$tag" -R "$TAP_REPO" --draft --title "$APP_NAME $version" --notes-file "$work/notes" "$dmg"
    else
        step "Upload the DMG to the draft again"
        gh release upload "$tag" -R "$TAP_REPO" --clobber "$dmg"
    fi
    digest="$(gh release view "$tag" -R "$TAP_REPO" --json assets \
        --jq "[.assets[] | select(.name == \"$name\") | .digest] | first // \"none\"")"
    if [ "$digest" != "sha256:$sha" ]; then
        stop "GitHub has another file than $dmg: $digest. The release is still a draft. Run this again."
    fi
    step "Publish the release"
    gh release edit "$tag" -R "$TAP_REPO" --draft=false --latest
}

# As Homebrew will, without an account: the cask mustn't point at a file people can't get.
check_download() {
    local attempt
    step "Check the download"
    for attempt in 1 2 3 4 5; do
        if [ "$attempt" -gt 1 ]; then sleep 10; fi
        if curl --fail --silent --show-error --location --output "$work/download" "$download"; then
            [ "$(sha256 "$work/download")" = "$sha" ] ||
                stop "$download isn't the DMG this published. The tap still has the old cask and feed."
            echo "$download"
            return
        fi
    done
    stop "Can't download $download yet. The tap still has the old cask and feed. Run this again in a few minutes."
}

update_tap() {
    step "Update the tap"
    # In the environment, which git puts before any config.
    GIT_AUTHOR_NAME="$author" GIT_AUTHOR_EMAIL="$email" \
        GIT_COMMITTER_NAME="$author" GIT_COMMITTER_EMAIL="$email" \
        git -C "$work/tap" -c commit.gpgsign=false commit --quiet -m "$APP_NAME $version"
    if [ "$(git -C "$work/tap" log -1 --format='%ae %ce')" != "$email $email" ]; then
        stop "The commit has another address than $email. Not pushed."
    fi
    git -C "$work/tap" push --quiet origin HEAD
}

# --- Run ---

check_files
check_notarized
check_tap
find_author
git clone --quiet "$tap_url" "$work/tap"
check_release
check_latest
prepare_tap

if [ $release = out ] && [ $tap = current ]; then
    echo "$APP_NAME $version is already published."
else
    cat > "$work/notes" <<END
Install: \`brew install --cask ${TAP_REPO/\/homebrew-//}/hwyl\`
Update: \`brew upgrade --cask ${TAP_REPO/\/homebrew-//}/hwyl\`

Or download \`$name\` below, open it, and drag $APP_NAME onto Applications.

SHA-256: \`$sha\`
END
    echo "This will publish $APP_NAME $version, for anyone to see, as $author <$email>."
    echo
    case $release in
        new) echo "1. Create the release $tag in $TAP_REPO, with this DMG:" ;;
        unfinished) echo "1. Finish the draft release $tag in $TAP_REPO, uploading this DMG again:" ;;
        out) echo "1. Nothing: the release $tag is out already, with this DMG:" ;;
    esac
    echo "      file     $PWD/$dmg"
    echo "      sha256   $sha"
    echo "      commit   $commit"
    if [ $release != out ]; then
        echo "   Its notes:"
        indent < "$work/notes"
    fi
    echo "2. Download it as Homebrew would, and compare."
    if [ $tap = new ]; then
        echo "3. Commit and push to $TAP_REPO:"
        git -C "$work/tap" diff --cached --stat | indent
        echo
        git -C "$work/tap" diff --cached | indent
    else
        echo "3. Nothing: the tap has these files already."
    fi
    printf '\nA published version can'"'"'t be taken back. Type %s to go on: ' "$version"
    read -r answer || answer=
    [ "$answer" = "$version" ] || stop "" "Stopped. Nothing was published."

    if [ $release != out ]; then create_release; fi
    check_download
    if [ $tap = new ]; then update_tap; fi
    step "Published"
    echo "Apps find it at their next daily check. GitHub can keep giving out the old feed for 5 minutes."
    echo "https://github.com/$TAP_REPO/releases/tag/$tag"
fi

# The private repo's record that this version is out: `just release` refuses it from then on.
printf '\nIf you haven'"'"'t yet, tag the commit it was built from:\n'
echo "    git tag $tag $commit && git push origin $tag"

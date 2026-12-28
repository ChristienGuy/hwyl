#!/usr/bin/env bash
# Publishes what `just release` made: a GitHub release holding the DMG and the feed that apps update
# from, then the cask in the tap repo. Shows what it will do and asks first.
#
# usage: publish.sh <version>
#
# Safe to run again after it stopped: it goes on from where it got to.
set -euo pipefail

# shellcheck disable=SC2046 # a list of names
# Run from a git hook or `git rebase --exec`, git's own variables name that repo, and override -C.
unset $(git rev-parse --local-env-vars)

: "${APP_NAME:?run this through just}" "${REPO:?}" "${TAP_REPO:?}" "${FEED_URL:?}"
version="${1:?usage: publish.sh <version>}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "\"$version\" isn't a version that can be published. It looks like 1.2.3; a dry run never can." >&2
    exit 1
fi
tag="v$version"
DIST=target/dist
name="$APP_NAME-$version.dmg"
dmg="$DIST/$name"
# From release.sh: version, commit, sha256, public-key, bundle-id and min-macos in files, the update
# feed, and tap/, which goes in the tap repo.
# This script adds `started` just before it creates the release.
files="$DIST/$APP_NAME-$version-publish"
feed="$files/appcast.xml"
downloads="https://github.com/$REPO/releases/download/$tag"

step() { printf '\n==> %s\n' "$*"; }
stop() { printf '%s\n' "$@" >&2; exit 1; }
indent() { sed 's/^/      /'; }
newer() { [ "$1" != "$2" ] && [ "$(printf '%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# --- What `just release` made ---

check_files() {
    local cask="$files/tap/Casks/hwyl.rb" part offered
    if ! [ -f "$dmg" ] || ! [ -d "$files" ]; then
        if [ -e "$DIST/$APP_NAME-$version-dry-run.dmg" ]; then
            stop "Only a dry run of $version is in $DIST, and those can't be published. Make a real one: just release"
        fi
        stop "No finished release of $version in $DIST (it needs $dmg and $files). Make it: just release"
    fi
    for part in version commit sha256 public-key bundle-id min-macos appcast.xml tap/README.md tap/Casks/hwyl.rb; do
        [ -s "$files/$part" ] || stop "$files/$part is missing, so this isn't a finished release."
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
        "$feed" "$(cat "$files/bundle-id")" "$(cat "$files/min-macos")" 2>&1)"; then
        stop "Apps couldn't update to this. Not published. The check said:" "$(indent <<<"$offered")"
    fi
    if [ "$offered" != "$version $downloads/$name" ]; then
        stop "The update feed in $files offers something else than $version $downloads/$name: $offered. Not published."
    fi
    feed_sha="$(sha256 "$feed")"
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

# Sets $clone_url.
check_repo() {
    local repo="$1" output fields
    if ! output="$(gh repo view "$repo" --json visibility,isEmpty,viewerPermission,sshUrl \
        --jq '.visibility, .isEmpty, .viewerPermission, .sshUrl' 2>&1)"; then
        if [ "$repo" = "$TAP_REPO" ] && grep -q "Could not resolve to a Repository" <<<"$output"; then
            stop "There's no $TAP_REPO on GitHub, or this gh account can't see it. First turn on" \
                "\"Keep my email addresses private\" at https://github.com/settings/emails, or its first commit shows" \
                "yours. Then create it, and try again:" \
                "    gh repo create $TAP_REPO --public --add-readme --description \"Homebrew tap for $APP_NAME\""
        fi
        stop "gh can't look at $repo. It said:" "$(indent <<<"$output")"
    fi
    fields=()
    while IFS= read -r output; do fields+=("$output"); done <<<"$output"
    [ "${#fields[@]}" -eq 4 ] || stop "Unexpected answer from gh about $repo: ${fields[*]}"
    [ "${fields[0]}" = PUBLIC ] || stop "$repo is ${fields[0]}, not public: nobody could download from it."
    if [ "${fields[1]}" = true ]; then
        stop "$repo has no commits yet, and a release needs one. Add a README on its GitHub page, then try again."
    fi
    case "${fields[2]}" in
        ADMIN | MAINTAIN | WRITE) ;;
        *) stop "This gh account can't write to $repo. Switch with: gh auth switch" ;;
    esac
    clone_url="${fields[3]}"
}

# The release's tag goes on it, and people should find the source of what they run.
check_commit() {
    local output
    output="$(gh api "repos/$REPO/compare/HEAD...$commit" --jq .status 2>&1)" ||
        stop "gh can't find the commit this was built from, $commit, in $REPO. It said:" "$(indent <<<"$output")"
    case "$output" in
        identical | behind) ;;
        *) stop "The commit this was built from, $commit, isn't on $REPO's main branch. Not published." ;;
    esac
}

# The account's no-reply address. The one in git config is personal, and commits here are public.
find_author() {
    local output
    output="$(gh api user --jq '"\(.login) \(.id)"' 2>&1)" || stop "gh can't say whose account this is: $output"
    [[ "$output" =~ ^([A-Za-z0-9-]+)\ ([0-9]+)$ ]] || stop "Unexpected answer from gh about this account: $output"
    author="${BASH_REMATCH[1]}"
    email="${BASH_REMATCH[2]}+$author@users.noreply.github.com"
}

# Sets $tagged: the commit the release's tag is on, or nothing without that tag.
find_tag() {
    local output
    if output="$(gh api "repos/$REPO/commits/tags/$tag" --jq .sha 2>&1)"; then
        tagged="$output"
    elif grep -q "No commit found for SHA" <<<"$output"; then
        tagged=
    else
        stop "gh can't look for the tag $tag. It said:" "$(indent <<<"$output")"
    fi
}

# Whether the release is a draft, then the digests of its DMG and its feed.
view_release() {
    gh release view "$tag" -R "$REPO" --json isDraft,assets --jq "[(.isDraft | tostring),
        ((\"$name\", \"appcast.xml\") as \$name | [.assets[] | select(.name == \$name) | .digest] | first // \"none\")
        ] | join(\" \")"
}

# Sets $release: new, unfinished (a draft this script began) or out.
# Anything else with this tag isn't ours to touch.
check_release() {
    local output draft digests
    find_tag
    if output="$(view_release 2>&1)"; then
        read -r draft digests <<<"$output"
        if [ "$draft" = true ] && [ "$(cat "$files/started" 2>/dev/null)" = "$sha" ]; then
            release=unfinished
        elif [ "$draft" = false ] && [ "$digests" = "sha256:$sha sha256:$feed_sha" ]; then
            release=out
        elif [ "$draft" = true ]; then
            stop "$REPO has a draft release $tag that this command didn't make. Delete it on GitHub, then try again."
        else
            stop "$REPO already has a release $tag, with other files than $dmg and $feed. Never replace a" \
                "published one: bump \`version\` in Cargo.toml and run \`just release\`."
        fi
        # A draft has no tag yet. GitHub would use one that turned up since, wherever it is.
        if [ -n "$tagged" ] && [ "$tagged" != "$commit" ]; then
            stop "The tag $tag in $REPO is on $tagged, but this was built from $commit. Not published." \
                "Put the tag on that commit, then try again."
        fi
    elif ! grep -qi "release not found" <<<"$output"; then
        stop "gh can't look for release $tag. It said:" "$(indent <<<"$output")"
    elif [ -n "$tagged" ]; then
        stop "$REPO already has a tag $tag without a release. Delete the tag, or bump the version."
    else
        release=new
    fi
}

# Publishing would make this version the latest again. The tap can be behind, if its push failed.
# Sets $latest: whether apps are offered this version already, and $first: whether nothing else is out.
check_latest() {
    local output
    latest=false first=false
    if output="$(gh release view -R "$REPO" --json tagName --jq .tagName 2>&1)"; then
        if newer "${output#v}" "$version"; then
            stop "$REPO already has the release $output, which is newer than $version. Not published."
        fi
        if [ "$output" = "$tag" ]; then latest=true; fi
    elif ! grep -qi "release not found" <<<"$output"; then
        stop "gh can't look for the latest release. It said:" "$(indent <<<"$output")"
    else
        first=true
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
    local digests
    if [ $release = new ]; then
        step "Create the release, as a draft"
        # From here on a draft with this tag is ours.
        echo "$sha" > "$files/started"
        gh release create "$tag" -R "$REPO" --draft --target "$commit" --title "$APP_NAME $version" \
            --notes-file "$work/notes" "$dmg" "$feed"
    else
        step "Upload the files to the draft again"
        gh release upload "$tag" -R "$REPO" --clobber "$dmg" "$feed"
    fi
    digests="$(view_release)"
    if [ "$digests" != "true sha256:$sha sha256:$feed_sha" ]; then
        stop "GitHub has other files than $dmg and $feed: $digests. The release is still a draft. Run this again."
    fi
    # Not the latest yet: that offers it to every app, and nobody has downloaded it so far.
    # GitHub can still take the only release for the latest.
    step "Publish the release"
    gh release edit "$tag" -R "$REPO" --draft=false --latest=false --target "$commit"
}

# As apps and Homebrew will, without an account.
# usage: check_download <address> <SHA-256> <what's still true if it fails>
check_download() {
    local attempt
    for attempt in 1 2 3 4 5; do
        if [ "$attempt" -gt 1 ]; then sleep 10; fi
        # Gives up on a connection that stalls, not on a slow one.
        if curl --fail --silent --show-error --location --connect-timeout 20 --speed-limit 1000 --speed-time 30 \
            --output "$work/download" "$1" &&
            [ "$(sha256 "$work/download")" = "$2" ]; then
            echo "$1"
            return
        fi
    done
    stop "$1 can't be downloaded yet, or isn't what this published. $3 Run this again in a few minutes."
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
check_repo "$REPO"
check_commit
check_repo "$TAP_REPO"
find_author
git clone --quiet "$clone_url" "$work/tap"
check_release
check_latest
prepare_tap

if [ $release = out ] && [ $latest = true ] && [ $tap = current ]; then
    check_download "$FEED_URL" "$feed_sha" "The release and the cask are out."
    echo "$APP_NAME $version is already published."
    exit
fi

cat > "$work/notes" <<END
Install: \`brew install --cask ${TAP_REPO/\/homebrew-//}/hwyl\`
Update: \`brew upgrade --cask ${TAP_REPO/\/homebrew-//}/hwyl\`

Or download \`$name\` below, open it, and drag $APP_NAME onto Applications.

SHA-256: \`$sha\`
END
echo "This will publish $APP_NAME $version, for anyone to see, as $author <$email>."
echo
case $release in
    new) echo "1. Create the release $tag in $REPO, with this DMG and its update feed:" ;;
    unfinished) echo "1. Finish the draft release $tag in $REPO, uploading this DMG and its update feed again:" ;;
    out) echo "1. Nothing: the release $tag is out already, with this DMG and its update feed:" ;;
esac
echo "      file     $PWD/$dmg"
echo "      sha256   $sha"
echo "      commit   $commit, which gets the tag $tag"
if [ $release != out ]; then
    echo "   Its notes:"
    indent < "$work/notes"
fi
echo "2. Download both as people will, and compare."
if [ $latest = true ]; then
    echo "3. Mark it as the latest release, though apps are offered this version already."
else
    echo "3. Mark it as the latest release, which offers it to every app."
fi
if [ $tap = new ]; then
    echo "4. Commit and push to $TAP_REPO:"
    git -C "$work/tap" diff --cached --stat | indent
    echo
    git -C "$work/tap" diff --cached | indent
else
    echo "4. Nothing: the tap has these files already."
fi
printf '\nA published version can'"'"'t be taken back. Type %s to go on: ' "$version"
read -r answer || answer=
[ "$answer" = "$version" ] || stop "" "Stopped. Nothing was published."

if [ $release != out ]; then create_release; fi
find_tag
if [ "$tagged" != "$commit" ]; then
    stop "The tag $tag in $REPO is on ${tagged:-no commit}, but this was built from $commit. The release is public." \
        "Put the tag on that commit, then run this again."
fi
step "Check the downloads"
if [ $latest = true ]; then
    still="Apps are offered it already."
elif [ $first = true ]; then
    still="Homebrew doesn't have it yet."
else
    still="Apps and Homebrew still have the version before."
fi
check_download "$downloads/$name" "$sha" "$still"
check_download "$downloads/appcast.xml" "$feed_sha" "$still"
# Even if GitHub says it's the latest: it may only have taken it for that. Unless one release was marked,
# the next could be offered to apps before its downloads are checked.
step "Offer it to apps"
gh release edit "$tag" -R "$REPO" --latest
if [ $tap = new ]; then update_tap; fi
step "Check what apps are offered"
check_download "$FEED_URL" "$feed_sha" "The release and the cask are out."
step "Published"
echo "Apps find it at their next daily check."
echo "https://github.com/$REPO/releases/tag/$tag"

#!/usr/bin/env bash
# Tests that release.sh wants a commit on origin's main branch. Only its first checks run: the stubs have
# no signing identity, so it always stops before it builds.
set -euo pipefail

# shellcheck disable=SC2046 # a list of names
# Run from a git hook or `git rebase --exec`, git's own variables name that repo, and override -C.
unset $(git rev-parse --local-env-vars)

sandbox="$(mktemp -d)"
trap 'rm -rf "$sandbox"' EXIT

export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="$sandbox/gitconfig" GIT_TERMINAL_PROMPT=0
git config --global user.name Someone
git config --global user.email someone@personal.example
git config --global init.defaultBranch main

mkdir "$sandbox/stubs"
for tool in security xcrun cargo swift; do
    printf '#!/bin/sh\nexit 0\n' > "$sandbox/stubs/$tool"
    chmod +x "$sandbox/stubs/$tool"
done
export PATH="$sandbox/stubs:$PATH"
[ "$(command -v security)" = "$sandbox/stubs/security" ]

export APP_NAME=Hwyl DEV_IDENTITY=none NOTARY_PROFILE=none MIN_MACOS=15.0 FEED_URL=https://example.com/appcast.xml
export UPDATE_KEY_ACCOUNT=none UPDATE_PUBLIC_KEY=
unset DEVELOPER_ID UPDATE_KEY_FILE

git init --quiet --bare "$sandbox/origin.git"
git init --quiet "$sandbox/repo"
cp -R scripts resources "$sandbox/repo/"
cd "$sandbox/repo"
git remote add origin "$sandbox/origin.git"
git add -A
git commit --quiet -m one
git push --quiet origin main

name=
failures=0
fail() { echo "FAIL $name: $*"; sed 's/^/    /' "$sandbox/out"; failures=$((failures + 1)); }
# release <what is tested> [what it must say about main; nothing if the commit is fine]
release() {
    name="$1"
    if scripts/release.sh > "$sandbox/out" 2>&1; then fail "didn't stop"; fi
    grep -qF "No valid Developer ID" "$sandbox/out" || fail "the checks didn't run"
    if [ -n "${2:-}" ]; then
        grep -qF -- "$2" "$sandbox/out" || fail "didn't say: $2"
    elif grep -qF "origin's main branch" "$sandbox/out"; then
        fail "refused the commit"
    fi
}

release "on main"
git commit --quiet --allow-empty -m two
release "main isn't pushed" "isn't on origin's main branch"
git push --quiet origin main
release "pushed since"
git checkout --quiet --detach HEAD~1
release "an older commit of main"
git checkout --quiet -b other
git commit --quiet --allow-empty -m three
git push --quiet origin other
release "another branch, pushed" "isn't on origin's main branch"
git remote set-url origin "$sandbox/gone.git"
release "origin can't be reached" "Can't get origin's main branch"

if [ $failures -gt 0 ]; then echo "$failures failed"; exit 1; fi
echo "release: ok"

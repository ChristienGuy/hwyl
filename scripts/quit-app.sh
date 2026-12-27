#!/usr/bin/env bash
# Quits an app if it's running, and waits until it has exited: Caps Lock is given back on the way out.
# Fails if it's still running after a while, so nothing removes an app that holds Caps Lock.
# usage: quit-app.sh <bundle id>
set -euo pipefail

ID="$1"
running() {
    local found
    # Spelled out: `set -e` is off inside `if`, and "can't tell" mustn't pass for "not running".
    found="$(lsappinfo find "bundleid=$ID")" || { echo "Can't tell whether $ID is running." >&2; exit 1; }
    [ -n "$found" ]
}

if ! running; then exit 0; fi
osascript -e "tell application id \"$ID\" to quit" || true
for _ in {1..50}; do
    if ! running; then exit 0; fi
    sleep 0.2
done
echo "$ID is still running. Quit it from its menu, then try again." >&2
exit 1

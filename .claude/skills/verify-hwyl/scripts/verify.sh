#!/usr/bin/env bash
# Drives a real Hwyl, and leaves the installed one, its settings and Caps Lock alone.
#   verify.sh build                                   Hwyl Verify.app and the probe, from this checkout
#   verify.sh doctor                                  can it be driven? changes nothing
#   verify.sh move RUN ACTIONS PLACES [GAP]           e.g. move r1 snap-left,restore left-half,start
#   verify.sh open RUN settings|onboarding            opens that window, and leaves Hwyl running
#   verify.sh config RUN 'TOML'                       saves it as the running Hwyl's config file
#   verify.sh stop RUN                                quits that Hwyl
# Evidence: target/verify/RUN/. Exit codes: 0 passed, 1 failed, 2 couldn't be checked.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../../../.."
ROOT="$PWD/target/verify"
APP="$ROOT/Hwyl Verify.app"
BIN="$APP/Contents/MacOS/hwyl"
PROBE="$ROOT/probe"
# Its own bundle id: macOS keeps permissions by id, and a local build that asked as
# me.chrisguy.hwyl would take the installed app's.
ID=me.chrisguy.hwyl.verify
IDENTITY="Helm Dev"

blocked() { echo "CAN'T CHECK: $*" >&2; exit 2; }
failed() { echo "FAIL: $*" >&2; exit 1; }

# This checkout's Hwyl Verify, by its full path. Never the installed app.
ours() { pgrep -f "^$BIN" || true; }
caps() { hidutil property --get UserKeyMapping; }
places() { "$PROBE" windows | sort; }

# wait_for SECONDS COMMAND...
wait_for() {
    local tries=$(($1 * 10))
    shift
    while ! "$@"; do
        tries=$((tries - 1))
        [ "$tries" -gt 0 ] || return 1
        sleep 0.1
    done
}
gone() { [ -z "$(ours)" ]; }
in_front() { [ "$("$PROBE" frontmost)" = "$1" ]; }
has_window() { "$PROBE" windows | awk -v pid="$1" '$2 == pid { found = 1 } END { exit !found }'; }
logged() { grep -qF -- "$1" "$LOG"; }

use_run() {
    [[ "${1:-}" =~ ^[A-Za-z0-9_-]+$ ]] || blocked "name the run with letters, digits, - and _"
    RUN="$ROOT/runs/$1"
    LOG="$RUN/hwyl.log"
}

new_run() {
    use_run "$1"
    [ ! -e "$RUN" ] || blocked "$RUN is there already: pick another name, its evidence stays"
    [ -x "$BIN" ] && [ -x "$PROBE" ] || blocked "not built: run verify.sh build"
    gone || blocked "Hwyl Verify is running already: verify.sh stop its run first"
    mkdir -p "$RUN/home"
    : >"$LOG"
    caps >"$RUN/caps-before.txt"
}

# --no-hyper: no Caps Lock remap and no key tap. `open`: macOS then asks Hwyl Verify for
# permissions, not the terminal. -g: it stays behind the scratch window.
launch() {
    open -g -n --env "HOME=$RUN/home" --env "HWYL_CONFIG=$RUN/config.toml" \
        --stderr "$LOG" "$APP" --args --no-hyper "$@"
}

quit_ours() {
    local pid
    for pid in $(ours); do kill "$pid"; done
    wait_for 5 gone || failed "Hwyl Verify didn't quit: $(ours)"
}

# However `move` ends.
clean_up() {
    local pid
    kill "$SCRATCH" 2>/dev/null || true
    for pid in $(ours); do kill "$pid"; done
}

caps_unchanged() {
    caps >"$RUN/caps-after.txt"
    cmp -s "$RUN/caps-before.txt" "$RUN/caps-after.txt" ||
        failed "the Caps Lock mapping changed: compare caps-before.txt and caps-after.txt in $RUN"
}

build() {
    grep -qF "\"$IDENTITY\"" <<<"$(security find-identity -p codesigning)" || blocked "run \`just cert\` first"
    cargo build -p hwyl
    local version
    version="$(cargo pkgid -p hwyl | sed 's/.*[@#]//')"
    gone || blocked "Hwyl Verify is running: verify.sh stop its run first"
    rm -rf "$APP"
    mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
    cp "${CARGO_TARGET_DIR:-target}/debug/hwyl" "$BIN"
    cp resources/AppIcon.icns resources/Assets.car "$APP/Contents/Resources/"
    sed -e "s/__VERSION__/$version/g" -e "s/__APP_NAME__/Hwyl Verify/g" -e "s/__MIN_MACOS__/15.0/g" \
        -e "s/me\.chrisguy\.hwyl/$ID/" resources/Info.plist >"$APP/Contents/Info.plist"
    codesign --force --options runtime --sign "$IDENTITY" "$APP"
    codesign --verify --strict "$APP"
    swiftc -O -o "$PROBE" .claude/skills/verify-hwyl/scripts/probe.swift
    { git rev-parse HEAD; git status --short; } >"$ROOT/built-from.txt"
    echo "built $APP"
}

doctor() {
    [ -x "$BIN" ] && [ -x "$PROBE" ] || blocked "not built: run verify.sh build"
    echo "built from:    $(head -1 "$ROOT/built-from.txt") (now at $(git rev-parse HEAD))"
    codesign --verify --strict "$APP" && echo "signature:     fine"
    echo "Hwyl Verify:   $(gone && echo "not running" || echo "running, pid $(ours)")"
    echo "main display:  a maximised window is $("$PROBE" expected full 0 0 0 0 0)"
    echo "screenshots:   $("$PROBE" can-screenshot && echo yes || echo "no: this terminal lacks Screen Recording")"
    echo "Accessibility: only \`move\` can tell. It stops, and says so, if it's off"
}

move() {
    local actions="$2" gap="${4:-0}" scratch watcher start moved i=0 place want got bad=0
    local -a names
    IFS=, read -ra names <<<"$3"
    new_run "$1"
    echo "gap = $gap" >"$RUN/config.toml"

    "$PROBE" scratch &
    scratch=$!
    SCRATCH="$scratch"
    trap clean_up EXIT
    wait_for 5 in_front "$scratch" || blocked "the scratch window didn't come to the front"
    wait_for 5 has_window "$scratch" || blocked "the scratch window didn't open"
    "$PROBE" watch "$scratch" >"$RUN/frames.txt" &
    watcher=$!
    wait_for 5 test -s "$RUN/frames.txt" || blocked "the scratch window never settled"
    start="$(head -1 "$RUN/frames.txt")"
    places | awk -v pid="$scratch" '$2 != pid' >"$RUN/others-before.txt"

    in_front "$scratch" || blocked "something else came to the front: nothing was moved"
    launch "--action=$actions" --exit-after-actions
    wait_for 10 logged " running" || blocked "Hwyl didn't start: see $LOG"
    wait_for 30 gone || failed "Hwyl didn't finish: see $LOG"
    sleep 0.3
    in_front "$scratch" || blocked "focus moved during the run, so another window may have moved: see $LOG"
    places | awk -v pid="$scratch" '$2 != pid' >"$RUN/others-after.txt"
    kill "$scratch"
    wait "$scratch" 2>/dev/null || true # or bash reports the kill
    wait "$watcher" || true
    caps_unchanged

    if logged "needs Accessibility"; then
        blocked "turn on Hwyl Verify in System Settings → Privacy & Security → Accessibility"
    fi
    moved="$(awk 'NR == FNR { at[$1] = $0; next } $1 in at && at[$1] != $0' \
        "$RUN/others-before.txt" "$RUN/others-after.txt")"
    [ -z "$moved" ] || failed "another app's window moved too: $moved"

    # A step that leaves the window where it was adds no line to frames.txt.
    {
        echo "actions: $actions  gap: $gap"
        echo "start: $start"
        got="$start"
        for place in "${names[@]}"; do
            # shellcheck disable=SC2086 # four numbers
            want="$("$PROBE" expected "$place" $start "$gap")"
            if ! near "$want" "$got"; then
                i=$((i + 1))
                got="$(sed -n "$((i + 1))p" "$RUN/frames.txt")"
            fi
            if near "$want" "$got"; then
                echo "ok   $place: $got"
            else
                echo "FAIL $place: wanted $want, got ${got:-no move}"
                bad=1
            fi
        done
        if [ "$(wc -l <"$RUN/frames.txt")" -ne $((i + 1)) ]; then
            echo "FAIL moves that weren't expected: see frames.txt"
            bad=1
        fi
    } >"$RUN/result.txt"
    cat "$RUN/result.txt"
    [ "$bad" = 0 ] || failed "evidence in $RUN"
    echo "PASS: evidence in $RUN"
}

# Within a point of each other, for rounding.
near() {
    awk -v a="$1" -v b="$2" 'BEGIN {
        if (split(a, p) != 4 || split(b, q) != 4) exit 1
        for (i = 1; i <= 4; i++) if (p[i] - q[i] > 1 || q[i] - p[i] > 1) exit 1
    }'
}

open_window() {
    local flag id
    case "${2:-}" in
    settings) flag=--open-settings ;;
    onboarding) flag=--onboarding ;;
    *) blocked "open settings or onboarding" ;;
    esac
    new_run "$1"
    launch "$flag"
    wait_for 10 logged " running" || failed "Hwyl didn't start: see $LOG"
    wait_for 5 has_window "$(ours)" || failed "no window opened: see $LOG"
    "$PROBE" windows | awk -v pid="$(ours)" '$2 == pid' | tee "$RUN/windows.txt"
    if "$PROBE" can-screenshot; then
        sleep 0.5
        id="$(awk 'NR == 1 { print $1 }' "$RUN/windows.txt")"
        screencapture -x -o -l "$id" "$RUN/$2.png"
        echo "screenshot: $RUN/$2.png"
    else
        echo "no screenshot: this terminal lacks Screen Recording"
    fi
    echo "open: verify.sh stop $1 when done"
}

config() {
    use_run "$1"
    [ -d "$RUN" ] && ! gone || blocked "that run isn't open: verify.sh open $1 settings"
    local before after
    before="$(wc -l <"$LOG")"
    printf '%s\n' "$2" >"$RUN/config.toml"
    sleep 1.5
    after="$(tail -n "+$((before + 1))" "$LOG" | grep -F config || true)"
    [ -n "$after" ] || failed "Hwyl said nothing about its config. The same settings as before?"
    echo "$after"
}

stop() {
    use_run "$1"
    [ -d "$RUN" ] || blocked "no such run: $1"
    quit_ours
    caps_unchanged
    echo "stopped. Evidence in $RUN"
}

case "${1:-}" in
build | doctor) "$1" ;;
move) [ $# -ge 4 ] || blocked "move RUN ACTIONS PLACES [GAP]"; shift; move "$@" ;;
open) [ $# -eq 3 ] || blocked "open RUN settings|onboarding"; shift; open_window "$@" ;;
config) [ $# -eq 3 ] || blocked "config RUN 'TOML'"; shift; config "$@" ;;
stop) [ $# -eq 2 ] || blocked "stop RUN"; shift; stop "$@" ;;
*) sed -n '2,10p' "${BASH_SOURCE[0]}"; exit 2 ;;
esac

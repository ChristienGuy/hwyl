#!/usr/bin/env bash
# Tests quit-app.sh against stand-ins for macOS's commands: no real app is looked at or quit.
set -euo pipefail
cd "$(dirname "$0")"

FAKES="$(mktemp -d)"
trap 'rm -rf "$FAKES"' EXIT
export FAKES

# The app is running while `$FAKES/running` has text in it.
cat >"$FAKES/lsappinfo" <<'EOF'
#!/bin/bash
[ -z "${LSAPPINFO_FAILS:-}" ] || exit 1
cat "$FAKES/running"
EOF
cat >"$FAKES/osascript" <<'EOF'
#!/bin/bash
echo asked >>"$FAKES/asked"
[ -n "${NEVER_QUITS:-}" ] || : >"$FAKES/running"
EOF
printf '#!/bin/bash\n' >"$FAKES/sleep"
chmod +x "$FAKES"/{lsappinfo,osascript,sleep}

# check <name> <expected status> <asked to quit: yes|no> <running: yes|no> [VAR=value]
check() {
    local name="$1" status="$2" asked="$3" running="$4" got=0 got_asked=no
    shift 4
    : >"$FAKES/asked"
    if [ "$running" = yes ]; then echo ASN >"$FAKES/running"; else : >"$FAKES/running"; fi
    env "$@" PATH="$FAKES:$PATH" ./quit-app.sh test.app 2>/dev/null || got=$?
    if [ -s "$FAKES/asked" ]; then got_asked=yes; fi
    if [ "$got" != "$status" ] || [ "$got_asked" != "$asked" ]; then
        echo "FAILED: $name: exit $got (expected $status), asked to quit: $got_asked (expected $asked)" >&2
        exit 1
    fi
    echo "ok: $name"
}

check "not running" 0 no no
check "quits when asked" 0 yes yes
check "never quits" 1 yes yes NEVER_QUITS=1
check "can't tell whether it's running" 1 no yes LSAPPINFO_FAILS=1

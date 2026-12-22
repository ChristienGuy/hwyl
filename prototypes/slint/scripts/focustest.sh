#!/bin/zsh
S=$(cd "$(dirname "$0")" && pwd)
# build sampler first: swiftc -O front.swift -o front
BIN=$S/../target/release/helm-slint
$BIN --no-tray --delay 8 "$@" > /tmp/helm-slint-focus.log 2>&1 &
P=$!
sleep 5
open -a TextEdit
sleep 1
$S/front 4.5 $P
echo "--- app log"; cat /tmp/helm-slint-focus.log
kill $P

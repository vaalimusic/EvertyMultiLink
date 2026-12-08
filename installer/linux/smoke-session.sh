#!/bin/sh
set -eu
openbox >/tmp/everty-openbox.log 2>&1 &
wm_pid=$!
trap 'kill "$wm_pid" 2>/dev/null || true' EXIT
python3 "$(dirname "$0")/smoke.py"

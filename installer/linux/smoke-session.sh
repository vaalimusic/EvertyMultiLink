#!/bin/sh
set -eu
unset WAYLAND_DISPLAY
runtime_dir="$(mktemp -d /tmp/everty-runtime.XXXXXX)"
chmod 700 "$runtime_dir"
export XDG_RUNTIME_DIR="$runtime_dir"
openbox >/tmp/everty-openbox.log 2>&1 &
wm_pid=$!
trap 'kill "$wm_pid" 2>/dev/null || true; rm -rf "$runtime_dir"' EXIT
i=0
while ! wmctrl -m >/dev/null 2>&1; do
  if ! kill -0 "$wm_pid" 2>/dev/null; then
    cat /tmp/everty-openbox.log >&2 || true
    echo 'openbox exited before becoming ready' >&2
    exit 1
  fi
  i=$((i + 1))
  if [ "$i" -ge 40 ]; then
    cat /tmp/everty-openbox.log >&2 || true
    echo 'openbox did not become ready in time' >&2
    exit 1
  fi
  sleep 0.25
done
python3 "$(dirname "$0")/smoke.py"

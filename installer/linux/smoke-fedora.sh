#!/bin/bash
set -euo pipefail
dnf install -y /source/artifacts/linux/*.rpm python3 xorg-x11-server-Xvfb dbus-daemon gnome-keyring openbox wmctrl procps-ng dejavu-sans-fonts shadow-utils util-linux
useradd --create-home ci
install -d -o ci -g ci -m700 /tmp/everty-runtime
exec su -s /bin/bash ci -c 'export XDG_RUNTIME_DIR=/tmp/everty-runtime; Xvfb :99 -screen 0 1280x850x24 >/tmp/everty-xvfb.log 2>&1 & export DISPLAY=:99; sleep 2; exec dbus-run-session -- bash /source/installer/linux/smoke-session.sh'

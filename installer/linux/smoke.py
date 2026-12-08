#!/usr/bin/env python3
"""Disposable CI desktop test: run inside dbus-run-session and Xvfb."""
import os
import pathlib
import signal
import subprocess
import time

if os.environ.get('GITHUB_ACTIONS') != 'true' or os.geteuid() == 0:
    raise SystemExit('Run only as an unprivileged user in a disposable CI environment')
app = '/usr/lib/everty-multilink/multilink-app'
core = '/usr/lib/everty-multilink/mihomo'
assert pathlib.Path(app).is_file() and pathlib.Path(core).is_file()
caps = subprocess.check_output(['getcap', core], text=True)
assert 'cap_net_admin' in caps and 'cap_net_raw' in caps and 'ep' in caps
assert not subprocess.check_output(['getcap', app], text=True).strip()
subprocess.run(['gnome-keyring-daemon', '--unlock', '--components=secrets'], input=b'everty-disposable-ci-keyring', check=True, stdout=subprocess.DEVNULL)
attrs = ['application', 'ru.everty.multilink', 'account', 'ci-smoke']
secret = b'non-secret-ci-roundtrip'
subprocess.run(['secret-tool', 'store', '--label=Everty CI'] + attrs, input=secret, check=True)
assert subprocess.check_output(['secret-tool', 'lookup'] + attrs).rstrip(b'\n') == secret
subprocess.run(['secret-tool', 'clear'] + attrs, check=True)
process = subprocess.Popen([app], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
try:
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise AssertionError(f'Window process exited: {process.returncode}; {process.stderr.read().decode(errors="replace")}')
        # An empty Xvfb desktop may not expose _NET_CLIENT_LIST yet.
        # Wait for the first mapped window instead of failing before it exists.
        windows = subprocess.run(['wmctrl', '-l'], text=True, capture_output=True)
        if windows.returncode == 0 and 'Everty MultiLink' in windows.stdout:
            break
        time.sleep(0.25)
    else:
        raise AssertionError('Everty MultiLink window did not appear')
    # Closing the window must end the Linux process (there is no Linux tray yet).
    subprocess.run(['wmctrl', '-c', 'Everty MultiLink'], check=True)
    assert process.wait(timeout=15) == 0
finally:
    if process.poll() is None:
        process.send_signal(signal.SIGTERM)
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
print('Linux package, keyring, native window and close: passed')

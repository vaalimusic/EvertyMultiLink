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


def apply_env_output(output: bytes) -> None:
    for line in output.decode(errors='replace').splitlines():
        if '=' in line:
            key, value = line.split('=', 1)
            if key:
                os.environ[key] = value


unlocked = subprocess.run(
    ['gnome-keyring-daemon', '--replace', '--unlock', '--components=secrets'],
    input=b'everty-disposable-ci-keyring\n',
    check=True,
    stdout=subprocess.PIPE,
    timeout=15,
)
apply_env_output(unlocked.stdout)
started = subprocess.run(
    ['gnome-keyring-daemon', '--start', '--components=secrets'],
    check=True,
    stdout=subprocess.PIPE,
    timeout=15,
)
apply_env_output(started.stdout)

attrs = ['application', 'ru.everty.multilink', 'account', 'ci-smoke']
secret = b'non-secret-ci-roundtrip'
subprocess.run(['secret-tool', 'store', '--label=Everty CI'] + attrs, input=secret, check=True, timeout=15)
assert subprocess.check_output(['secret-tool', 'lookup'] + attrs, timeout=15).rstrip(b'\n') == secret
subprocess.run(['secret-tool', 'clear'] + attrs, check=True, timeout=15)
process = subprocess.Popen([app], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
try:
    deadline = time.monotonic() + 30
    last_windows = None
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise AssertionError(f'Window process exited: {process.returncode}; {process.stderr.read().decode(errors="replace")}')
        # An empty Xvfb desktop may not expose _NET_CLIENT_LIST yet.
        # Wait for the first mapped window instead of failing before it exists.
        last_windows = subprocess.run(['wmctrl', '-l'], text=True, capture_output=True)
        if last_windows.returncode == 0 and 'Everty MultiLink' in last_windows.stdout:
            break
        time.sleep(0.25)
    else:
        wm_info = subprocess.run(['wmctrl', '-m'], text=True, capture_output=True)
        openbox_log = pathlib.Path('/tmp/everty-openbox.log').read_text(errors='replace') if pathlib.Path('/tmp/everty-openbox.log').is_file() else ''
        ps_out = subprocess.run(['ps', '-ef'], text=True, capture_output=True).stdout
        ps_lines = '\n'.join(
            line for line in ps_out.splitlines()
            if any(token in line for token in ('multilink', 'secret-tool', 'gnome-keyring', 'openbox', 'Xvfb'))
        )
        process.send_signal(signal.SIGTERM)
        try:
            _, stderr = process.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            _, stderr = process.communicate()
        raise AssertionError(
            'Everty MultiLink window did not appear\n'
            f'wmctrl -m ({wm_info.returncode}): {wm_info.stdout!r} {wm_info.stderr!r}\n'
            f'wmctrl -l ({last_windows.returncode if last_windows else None}): '
            f'{last_windows.stdout if last_windows else None!r} '
            f'{last_windows.stderr if last_windows else None!r}\n'
            f'openbox log: {openbox_log!r}\n'
            f'app stderr: {stderr.decode(errors="replace")!r}\n'
            f'processes:\n{ps_lines}'
        )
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

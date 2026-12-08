#!/usr/bin/env python3
"""Offline, contextual ineligible field patch for macOS. No third-party modules."""
import argparse
import hashlib
import fcntl
import json
import os
from pathlib import Path
import re
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import time

ORIGINAL = b'ineligible'
PATCHED = b'inexigible'
DEFAULT_PATHS = [Path('/Applications/Antigravity.app/Contents/Resources/bin/language_server'),
                 Path('~/Applications/Antigravity.app/Contents/Resources/bin/language_server').expanduser(),
                 Path('~/.gemini/bin/agy').expanduser()]



def sealed_app_bundle(path):
    # Resolve aliases too: a CLI symlink must not bypass the enclosing app seal.
    bundles = [parent for parent in path.expanduser().resolve().parents
               if parent.suffix.lower() == '.app'
               and (parent / 'Contents/_CodeSignature/CodeResources').is_file()]
    return bundles[-1] if bundles else None


def digest(data):
    return hashlib.sha256(data).hexdigest()


def macho_slices(data):
    """Return independently validated arm64/x86_64 Mach-O slices (also fat64)."""
    if len(data) < 8:
        raise ValueError('Not a Mach-O binary')
    magic = data[:4]
    if magic in (b'\xca\xfe\xba\xbe', b'\xbe\xba\xfe\xca', b'\xca\xfe\xba\xbf', b'\xbf\xba\xfe\xca'):
        endian = '>' if magic[0] == 0xca else '<'
        wide = magic in (b'\xca\xfe\xba\xbf', b'\xbf\xba\xfe\xca')
        count = struct.unpack_from(endian + 'I', data, 4)[0]
        size = 32 if wide else 20
        if not 1 <= count <= 32 or 8 + count * size > len(data):
            raise ValueError('Invalid Universal Mach-O header')
        result = []
        for i in range(count):
            entry = 8 + i * size
            offset, length = struct.unpack_from(endian + ('QQ' if wide else 'II'), data, entry + 8)
            if offset < 8 + count * size or length < 32 or offset + length > len(data):
                raise ValueError('Invalid Universal Mach-O slice')
            for previous, end, _ in result:
                if offset < end and previous < offset + length:
                    raise ValueError('Overlapping Mach-O slices')
            thin = macho_slices(data[offset:offset + length])
            if len(thin) != 1 or thin[0][0] != 0:
                raise ValueError('Nested fat binary is unsupported')
            cpu = struct.unpack_from(endian + 'I', data, entry)[0]
            if cpu != {'arm64': 0x100000c, 'x86_64': 0x1000007}[thin[0][2]]:
                raise ValueError('Architecture mismatch in fat header')
            result.append((offset, offset + length, thin[0][2]))
        return result
    if magic not in (b'\xcf\xfa\xed\xfe', b'\xfe\xed\xfa\xcf') or len(data) < 32:
        raise ValueError('Expected a 64-bit Mach-O binary, not a launcher script')
    endian = '<' if magic[0] == 0xcf else '>'
    cpu = struct.unpack_from(endian + 'I', data, 4)[0]
    arch = {0x100000c: 'arm64', 0x1000007: 'x86_64'}.get(cpu)
    if arch is None:
        raise ValueError('Unsupported Mach-O architecture')
    return [(0, len(data), arch)]


def field_offsets(data, word):
    """Only protobuf name/json_name strings and matching Go protobuf/json tags.

    This is intentionally narrower than upstream's global replace_all. Field names
    in descriptors have their protobuf wire tag and exact string length. Go tags
    must belong to a protobuf-tagged field and have a matching json field name.
    """
    descriptors, tags = set(), set()
    for suffix in (b'', b'_tiers', b'Tiers'):
        name = word + suffix
        for tag in (b'\x0a', b'\x52'):  # FieldDescriptorProto.name / json_name
            pattern = tag + bytes([len(name)]) + name
            for match in re.finditer(re.escape(pattern), data):
                # A following FieldDescriptorProto field must be a known wire key.
                end = match.end()
                if end < len(data) and data[end] in (0x00, 0x0a, 0x12, 0x18, 0x20, 0x28, 0x30, 0x32, 0x3a, 0x42, 0x48, 0x52, 0x58, 0x62, 0x72):
                    descriptors.add(match.start() + 2)
    pattern = rb'protobuf:"[^"\x00\r\n]{1,512}"(?: [a-zA-Z0-9_]+:"[^"\x00\r\n]{0,512}"){0,8}'
    for match in re.finditer(pattern, data):
        block = match.group()
        for suffix in (b'', b'_tiers'):
            name = word + suffix
            name_match = re.search(rb'(?:,|:)name=(' + re.escape(name) + rb')(?=,|")', block)
            json_match = re.search(rb'json:"(' + re.escape(name) + rb')(?=,|")', block)
            oneof = b',oneof" reflect:"unexport"' in block
            if name_match and (json_match or oneof):
                tags.add(match.start() + name_match.start(1))
                if json_match:
                    tags.add(match.start() + json_match.start(1))
            # json=foo inside the protobuf tag is also used for snake_case fields.
            if name_match:
                for extra in re.finditer(rb',json=(' + re.escape(word) + rb'(?:Tiers)?)(?=,|")', block):
                    tags.add(match.start() + extra.start(1))
    return descriptors, tags


def analyze(data):
    slices = macho_slices(data)
    original, patched = [], []
    for begin, end, arch in slices:
        part = data[begin:end]
        before_desc, before_tags = field_offsets(part, ORIGINAL)
        after_desc, after_tags = field_offsets(part, PATCHED)
        desc, tags = before_desc | after_desc, before_tags | after_tags
        if not desc or not tags:
            raise ValueError(f'{arch}: expected protobuf descriptor and matching Go tags were not found; file unchanged')
        original.extend(begin + offset for offset in before_desc | before_tags)
        patched.extend(begin + offset for offset in after_desc | after_tags)
    return {'architectures': [s[2] for s in slices], 'original': sorted(set(original)),
            'patched': sorted(set(patched)), 'state': 'partial' if original and patched else 'not_patched' if original else 'patched'}


def run(*args):
    result = subprocess.run(args, capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f'{args[0]} failed: {result.stderr.strip()}')
    return result.stdout


def processes(path):
    output = run('/bin/ps', '-axo', 'pid=,comm=')
    result = []
    bundle = sealed_app_bundle(path)
    for line in output.splitlines():
        fields = line.strip().split(None, 1)
        if len(fields) != 2:
            continue
        pid, command = int(fields[0]), fields[1]
        if pid != os.getpid() and (command == str(path) or (bundle and command.startswith(str(bundle) + '/Contents/'))):
            result.append((pid, command))
    return result


def stop_running(path, args):
    running = processes(path)
    if not running:
        return
    if not args.stop_processes:
        raise RuntimeError('Close Antigravity first, or pass --stop-processes to request termination')
    if not args.yes:
        if not sys.stdin.isatty() or input('Stop running Antigravity processes? [y/N] ').strip().lower() != 'y':
            raise RuntimeError('Process termination was not approved')
    for pid, command in running:
        # Recheck the process identity immediately before sending a signal.
        if (pid, command) in processes(path):
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    deadline = time.monotonic() + 10
    while processes(path):
        if time.monotonic() >= deadline:
            raise RuntimeError('Antigravity is still running; original file unchanged')
        time.sleep(0.1)


def synced_write(path, data, mode=0o600):
    with open(path, 'xb') as handle:
        os.fchmod(handle.fileno(), mode)
        handle.write(data)
        handle.flush()
        os.fsync(handle.fileno())


def atomic_install(path, data, metadata, sign, expected_hash, before_replace=None):
    fd, name = tempfile.mkstemp(prefix='.' + path.name + '.everty-', dir=path.parent)
    temp = Path(name)
    try:
        with os.fdopen(fd, 'wb') as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
            os.fchmod(handle.fileno(), stat.S_IMODE(metadata.st_mode))
            os.fchown(handle.fileno(), metadata.st_uid if os.geteuid() == 0 else -1, metadata.st_gid)
        if sign:
            run('/usr/bin/codesign', '--force', '--sign', '-', '--preserve-metadata=identifier,entitlements,flags', '--timestamp=none', str(temp))
            run('/usr/bin/codesign', '--verify', '--strict', str(temp))
            status = analyze(temp.read_bytes())
            if status['state'] != 'patched':
                raise RuntimeError('Post-signing field verification failed')
        if digest(path.read_bytes()) != expected_hash:
            raise RuntimeError('Binary changed during operation; refusing replacement')
        result_hash = digest(temp.read_bytes())
        if before_replace is not None:
            before_replace(result_hash)
        os.replace(temp, path)
        directory = os.open(path.parent, os.O_RDONLY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
        return result_hash
    finally:
        temp.unlink(missing_ok=True)


def _operate_locked(path, args):
    path = path.expanduser().resolve(strict=True)
    if not path.is_file():
        raise ValueError('Expected a regular file')
    data = path.read_bytes()
    metadata = path.stat()
    backup = path.with_name(path.name + '.everty-original')
    manifest = path.with_name(path.name + '.everty-patch.json')
    if args.mode == 'restore':
        saved = json.loads(manifest.read_text())
        original = backup.read_bytes()
        if saved['path'] != str(path) or digest(original) != saved['original_sha256']:
            raise RuntimeError('Backup integrity check failed')
        if digest(data) == digest(original):
            return {'path': str(path), 'state': 'restored', 'changed': False}
        # An application update must never be replaced with an obsolete backup.
        if digest(data) != saved.get('patched_sha256'):
            raise RuntimeError('Binary changed since patching; refusing to restore an obsolete backup')
        stop_running(path, args)
        atomic_install(path, original, metadata, False, digest(data))
        return {'path': str(path), 'state': 'restored', 'changed': True}
    info = analyze(data)
    report = {'path': str(path), **info, 'backup': backup.is_file(), 'changed': False,
              'patch_supported': sealed_app_bundle(path) is None}
    if args.mode in ('status', 'dry-run'):
        return report
    if info['state'] == 'patched':
        run('/usr/bin/codesign', '--verify', '--strict', str(path))
        return report
    stop_running(path, args)
    changed = bytearray(data)
    for offset in info['original']:
        if changed[offset:offset + 10] != ORIGINAL:
            raise RuntimeError('Unexpected bytes at patch offset')
        changed[offset + 3] = 0x78
    if len(changed) != len(data) or analyze(changed)['state'] != 'patched':
        raise RuntimeError('Patch validation failed')
    saved = {'path': str(path), 'original_sha256': digest(data), 'mode': stat.S_IMODE(metadata.st_mode)}
    if backup.exists() or manifest.exists():
        previous = json.loads(manifest.read_text())
        if previous.get('path') != str(path) or previous.get('original_sha256') != digest(backup.read_bytes()):
            raise RuntimeError('Existing backup is invalid; refusing to overwrite it')
        if digest(data) != previous['original_sha256']:
            raise RuntimeError('An older backup exists; original file unchanged')
        saved = previous
    else:
        # Both backup and manifest are durable before the binary can change.
        synced_write(backup, data, stat.S_IMODE(metadata.st_mode))
        synced_write(manifest, json.dumps(saved).encode())
    def record_signed_hash(signed_hash):
        # Persist the hash before replacing the binary, so restore remains usable
        # even if the process exits immediately after the final rename.
        saved['patched_sha256'] = signed_hash
        fd, temporary = tempfile.mkstemp(prefix='.everty-manifest-', dir=path.parent)
        try:
            with os.fdopen(fd, 'w') as handle:
                json.dump(saved, handle)
                handle.flush()
                os.fsync(handle.fileno())
            os.replace(temporary, manifest)
        finally:
            Path(temporary).unlink(missing_ok=True)
    atomic_install(path, bytes(changed), metadata, True, digest(data), record_signed_hash)
    return {**report, 'state': 'patched', 'changed': True, 'backup': str(backup)}



# Bundle transactions keep ALL recovery files outside the sealed app.
def bundle_store(app, args):
    root = getattr(args, 'backup_dir', None)
    root = Path(root).expanduser() if root else Path.home() / 'Library/Application Support/Everty/MultiLink/antigravity-bundles'
    store = root / digest(os.fsencode(str(app)))[:24]
    store.mkdir(parents=True, exist_ok=True, mode=0o700)
    os.chmod(store, 0o700)
    return store


def tree_snapshot(app):
    result = {}
    for path in [app] + sorted(app.rglob('*')):
        if path.name == '.DS_Store':
            continue
        metadata = path.lstat()
        mode = stat.S_IMODE(metadata.st_mode)
        if path.is_symlink():
            value = ['link', os.readlink(path)]
        elif path.is_dir():
            value = ['dir']
        elif path.is_file():
            h = hashlib.sha256()
            with path.open('rb') as handle:
                for block in iter(lambda: handle.read(1024 * 1024), b''):
                    h.update(block)
            value = ['file', h.hexdigest()]
        else:
            raise RuntimeError(f'Unsupported entry inside app: {path.name}')
        result[str(path.relative_to(app))] = [mode, metadata.st_uid, metadata.st_gid] + value
    return result


def snapshot_digest(snapshot):
    return digest(json.dumps(snapshot, sort_keys=True, separators=(',', ':')).encode())


def atomic_json(path, value):
    fd, temporary = tempfile.mkstemp(prefix='.manifest-', dir=path.parent)
    try:
        with os.fdopen(fd, 'w') as handle:
            json.dump(value, handle)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
        directory = os.open(path.parent, os.O_RDONLY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
    finally:
        Path(temporary).unlink(missing_ok=True)


def swap_bundles(left, right):
    """Darwin atomically exchanges existing directories on the same filesystem."""
    import ctypes
    library = ctypes.CDLL(None, use_errno=True)
    function = library.renameatx_np
    function.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
    function.restype = ctypes.c_int
    if function(-2, os.fsencode(left), -2, os.fsencode(right), 2) != 0:  # AT_FDCWD, RENAME_SWAP
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error))


def verify_bundle(app):
    run('/usr/bin/codesign', '--verify', '--deep', '--strict', str(app))


def read_bundle_manifest(store, app):
    path = store / 'manifest.json'
    if not path.exists():
        return None
    saved = json.loads(path.read_text())
    if saved.get('bundle') != str(app) or saved.get('version') != 1:
        raise RuntimeError('Bundle backup manifest does not match this application')
    backup = (store / saved['backup']).resolve(strict=True)
    if store.resolve() not in backup.parents:
        raise RuntimeError('Backup path escapes its recovery directory')
    return saved



def app_entitlements(app):
    import plistlib
    output = run('/usr/bin/codesign', '-d', '--entitlements', ':-', str(app)).strip()
    if not output:
        return {}
    start = output.find('<?xml')
    raw = output[start:].encode() if start >= 0 else output.encode()
    value = plistlib.loads(raw)
    if not isinstance(value, dict):
        raise RuntimeError('Invalid application entitlements')
    return value

def bundle_operation(path, app, args):
    import plistlib
    import shutil
    original_entitlements = app_entitlements(app)
    needs_library_exception = ((app / 'Contents/Frameworks/Electron Framework.framework').exists()
                               and not original_entitlements.get('com.apple.security.cs.disable-library-validation'))
    if args.mode == 'patch' and needs_library_exception and not getattr(args, 'allow_local_libraries', False):
        raise RuntimeError('Electron requires an explicit --allow-local-libraries opt-in with ad-hoc signing. '
                           'This weakens library validation only for this app; Hardened Runtime is preserved. Original app unchanged.')
    store = bundle_store(app, args)
    # Unlike a lock next to language_server, this does not change the app seal.
    fd = os.open(store / 'operation.lock', os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        relative = path.relative_to(app)
        original_bytes = path.read_bytes()
        report = analyze(original_bytes)
        saved = read_bundle_manifest(store, app)
        current = tree_snapshot(app)
        current_hash = snapshot_digest(current)
        if args.mode == 'restore':
            if not saved:
                raise RuntimeError('Full application backup not found; restore the app from its original installer')
            backup = store / saved['backup']
            if snapshot_digest(tree_snapshot(backup)) != saved['original_bundle_sha256']:
                raise RuntimeError('Full application backup integrity check failed')
            if current_hash == saved['original_bundle_sha256']:
                verify_bundle(app)
                return {'path': str(path), 'bundle': str(app), 'state': 'restored', 'changed': False}
            if current_hash != saved.get('patched_bundle_sha256'):
                raise RuntimeError('Application changed since patching; refusing an obsolete bundle restore')
            source = backup
            desired_hash = saved['original_bundle_sha256']
        else:
            if report['state'] == 'patched':
                if needs_library_exception:
                    raise RuntimeError('Restore this earlier patch first, then apply with the new signing options')
                verify_bundle(app)
                if not saved or current_hash != saved.get('patched_bundle_sha256'):
                    raise RuntimeError('Patched application has no matching verified full backup')
                return {'path': str(path), **report, 'bundle': str(app), 'backup': True, 'changed': False}
            if report['state'] != 'not_patched':
                raise RuntimeError('Partially modified application; restore an original copy before patching')
            verify_bundle(app)
            source = app
            desired_hash = None
        stop_running(path, args)
        # Staging is a sibling, guaranteeing RENAME_SWAP stays on one filesystem.
        temporary = Path(tempfile.mkdtemp(prefix='.everty-antigravity-', dir=app.parent))
        staged = temporary / app.name
        exchanged = False
        preserve_staging = False
        try:
            run('/usr/bin/ditto', str(source), str(staged))
            if tree_snapshot(staged) != (current if args.mode == 'patch' else tree_snapshot(source)):
                raise RuntimeError('Application copy did not preserve original files and permissions')
            if args.mode == 'patch':
                backup_relative = Path('versions') / current_hash / app.name
                backup = store / backup_relative
                if backup.exists():
                    if tree_snapshot(backup) != current:
                        raise RuntimeError('Existing application backup integrity check failed')
                else:
                    backup.parent.mkdir(parents=True, mode=0o700)
                    run('/usr/bin/ditto', str(app), str(backup))
                    if tree_snapshot(backup) != current:
                        raise RuntimeError('Full application backup verification failed')
                changed = bytearray(original_bytes)
                for offset in report['original']:
                    if changed[offset:offset + 10] != ORIGINAL:
                        raise RuntimeError('Unexpected bytes at contextual patch offset')
                    changed[offset + 3] = 0x78
                if len(changed) != len(original_bytes) or analyze(changed)['state'] != 'patched':
                    raise RuntimeError('Contextual byte replacement validation failed')
                target = staged / relative
                atomic_install(target, bytes(changed), target.stat(), True, digest(original_bytes))
                # Sign from the inside out; keep other helpers' original signatures.
                expected_entitlements = dict(original_entitlements)
                sign_args = ['/usr/bin/codesign', '--force', '--sign', '-', '--timestamp=none']
                if needs_library_exception:
                    expected_entitlements['com.apple.security.cs.disable-library-validation'] = True
                    entitlements_file = temporary / 'entitlements.plist'
                    synced_write(entitlements_file, plistlib.dumps(expected_entitlements))
                    sign_args += ['--preserve-metadata=identifier,flags', '--entitlements', str(entitlements_file)]
                else:
                    sign_args += ['--preserve-metadata=identifier,entitlements,flags']
                run(*sign_args, str(staged))
                verify_bundle(staged)
                if app_entitlements(staged) != expected_entitlements:
                    raise RuntimeError('Application entitlements changed unexpectedly')
                after = tree_snapshot(staged)
                plist = plistlib.loads((staged / 'Contents/Info.plist').read_bytes())
                allowed = {str(relative), 'Contents/MacOS/' + plist['CFBundleExecutable'],
                           'Contents/_CodeSignature/CodeResources'}
                differences = {name for name in set(current) | set(after) if current.get(name) != after.get(name)}
                if differences - allowed:
                    raise RuntimeError('Signing changed unexpected application files: ' + ', '.join(sorted(differences - allowed)))
                for name in allowed:
                    if current.get(name, [])[:3] != after.get(name, [])[:3]:
                        raise RuntimeError('Signing changed file ownership or permissions')
                desired_hash = snapshot_digest(after)
                saved = {'version': 1, 'bundle': str(app), 'binary': str(relative),
                         'backup': str(backup_relative), 'original_bundle_sha256': current_hash,
                         'patched_bundle_sha256': desired_hash, 'original_binary_sha256': digest(original_bytes),
                         'patched_binary_sha256': digest(target.read_bytes()), 'state': 'prepared',
                         'library_validation_exception': needs_library_exception}
                # Recovery remains possible if the process exits immediately after the swap.
                atomic_json(store / 'manifest.json', saved)
            else:
                verify_bundle(staged)
                if snapshot_digest(tree_snapshot(staged)) != desired_hash:
                    raise RuntimeError('Staged original application does not match the backup')
            if tree_snapshot(app) != current or processes(path):
                raise RuntimeError('Application changed or restarted during operation; original app unchanged')
            swap_bundles(app, staged)
            exchanged = True
            verify_bundle(app)
            if snapshot_digest(tree_snapshot(app)) != desired_hash:
                raise RuntimeError('Installed application did not pass post-install validation')
            saved['state'] = 'restored' if args.mode == 'restore' else 'patched'
            atomic_json(store / 'manifest.json', saved)
            return {'path': str(path), 'bundle': str(app), 'state': saved['state'], 'changed': True,
                    'backup': str(store / saved['backup']), 'signature': 'original' if args.mode == 'restore' else 'ad-hoc'}
        except BaseException:
            if exchanged:
                try:
                    swap_bundles(app, staged)
                    exchanged = False
                    verify_bundle(app)
                except BaseException as error:
                    preserve_staging = True
                    raise RuntimeError(f'Rollback needs manual recovery; preserved staging at {temporary} and full backup at {store}') from error
            raise
        finally:
            # On a failed exchange rollback, retain both copies for recovery.
            if not preserve_staging:
                shutil.rmtree(temporary, ignore_errors=True)
    finally:
        os.close(fd)


def bundle_status(path, app, args):
    store_root = getattr(args, 'backup_dir', None)
    root = Path(store_root).expanduser() if store_root else Path.home() / 'Library/Application Support/Everty/MultiLink/antigravity-bundles'
    store = root / digest(os.fsencode(str(app)))[:24]
    saved = read_bundle_manifest(store, app) if store.exists() else None
    report = analyze(path.read_bytes())
    try:
        verify_bundle(app)
        signature_valid = True
    except RuntimeError:
        signature_valid = False
        report['state'] = 'partial'
    return {'path': str(path), **report, 'bundle': str(app), 'patch_supported': True,
            'signature_valid': signature_valid, 'backup': bool(saved),
            'library_validation_exception': bool(app_entitlements(app).get('com.apple.security.cs.disable-library-validation')),
            'backup_scope': 'application', 'changed': False}


def operate(path, args):
    path = path.expanduser().resolve(strict=True)
    app = sealed_app_bundle(path)
    if app:
        if args.mode in ('status', 'dry-run'):
            return bundle_status(path, app, args)
        return bundle_operation(path, app, args)
    if args.mode in ('status', 'dry-run'):
        return _operate_locked(path, args)
    lock = path.with_name(path.name + '.everty-lock')
    fd = os.open(lock, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return _operate_locked(path, args)
    finally:
        os.close(fd)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['status', 'patch', 'restore', 'dry-run'])
    parser.add_argument('path', nargs='?', type=Path, help='Explicit Mach-O binary path')
    parser.add_argument('--allow-local-libraries', action='store_true',
                        help='Explicitly allow non-matching library Team IDs in this modified app; preserves Hardened Runtime')
    parser.add_argument('--backup-dir', type=Path, help='External recovery directory for full app backups')
    parser.add_argument('--stop-processes', action='store_true', help='Request permission to terminate Antigravity')
    parser.add_argument('--yes', action='store_true', help='Explicitly approve requested process termination')
    args = parser.parse_args()
    if sys.platform != 'darwin':
        parser.error('This patcher requires macOS')
    paths = [args.path] if args.path else [p for p in DEFAULT_PATHS if p.is_file()]
    if not paths:
        parser.error('Antigravity binary not found; specify its path manually')
    # Resolve duplicate symlink aliases to the same binary only once.
    paths = list(dict.fromkeys(p.expanduser().resolve(strict=True) for p in paths))
    try:
        for path in paths:
            print(json.dumps(operate(path, args), ensure_ascii=False))
        return 0
    except (OSError, ValueError, RuntimeError, KeyError) as error:
        print(json.dumps({'error': str(error)}, ensure_ascii=False), file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())

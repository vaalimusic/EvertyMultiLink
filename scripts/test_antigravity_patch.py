import argparse
import importlib.util
from pathlib import Path
import struct
import plistlib
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('patcher', Path(__file__).with_name('antigravity_patch.py'))
p = importlib.util.module_from_spec(spec)
spec.loader.exec_module(p)


def fixture(cpu=0x100000c):
    header = struct.pack('<IIIIIIII', 0xfeedfacf, cpu, 0, 2, 0, 0, 0, 0)
    return header + (b'UNRELATED ineligible https_proxy\0'
                     b'\x0a\x0aineligible\x18\x05\x20\x01\x28\x08\x52\x0aineligible\x12'
                     b'\0protobuf:"varint,5,opt,name=ineligible,proto3" json:"ineligible,omitempty"\0')


class PatcherTests(unittest.TestCase):
    def bundle_fixture(self, temp):
        temp = Path(temp).resolve()
        app = temp / 'Antigravity.app'
        target = app / 'Contents/Resources/bin/language_server'
        target.parent.mkdir(parents=True)
        target.write_bytes(fixture())
        target.chmod(0o751)
        main = app / 'Contents/MacOS/Antigravity'
        main.parent.mkdir(parents=True)
        main.write_bytes(b'original executable and signature')
        seal = app / 'Contents/_CodeSignature/CodeResources'
        seal.parent.mkdir(parents=True)
        seal.write_bytes(b'original resource seal')
        (app / 'Contents/Info.plist').write_bytes(plistlib.dumps({'CFBundleExecutable':'Antigravity'}))
        args = argparse.Namespace(mode='patch', stop_processes=False, yes=False,
                                  backup_dir=Path(temp)/'recovery', allow_local_libraries=False)
        return app, target, args

    def fake_bundle_run(self, *args):
        if args[0] == '/usr/bin/ditto':
            shutil.copytree(args[1],args[2],symlinks=True,dirs_exist_ok=True)
        elif '--force' in args and str(args[-1]).endswith('.app'):
            app = Path(args[-1])
            main = app / 'Contents/MacOS/Antigravity'
            main.write_bytes(main.read_bytes()+b'local-signature')
            seal = app / 'Contents/_CodeSignature/CodeResources'
            seal.write_bytes(b'local resource seal')
        return ''

    def test_electron_requires_explicit_library_exception_before_changes(self):
        with tempfile.TemporaryDirectory() as temp:
            app,target,args = self.bundle_fixture(temp)
            (app/'Contents/Frameworks/Electron Framework.framework').mkdir(parents=True)
            before=p.tree_snapshot(app)
            with patch.object(p,'run',return_value=''), patch.object(p,'stop_running') as stop:
                with self.assertRaisesRegex(RuntimeError,'explicit --allow-local-libraries'):
                    p.operate(target,args)
                stop.assert_not_called()
            self.assertEqual(p.tree_snapshot(app),before)
            self.assertFalse(args.backup_dir.exists())

    @unittest.skipUnless(sys.platform == 'darwin', 'requires atomic Darwin directory exchange')
    def test_bundle_patch_is_idempotent_and_restores_whole_original(self):
        with tempfile.TemporaryDirectory() as temp:
            app,target,args = self.bundle_fixture(temp)
            before=p.tree_snapshot(app)
            with patch.object(p,'processes',return_value=[]), patch.object(p,'run',side_effect=self.fake_bundle_run):
                result=p.operate(target,args)
                self.assertEqual(result['state'],'patched')
                self.assertEqual(p.analyze(target.read_bytes())['state'],'patched')
                self.assertFalse(p.operate(target,args)['changed'])
                self.assertFalse(list(app.rglob('*.everty-*')))
                args.mode='restore'
                self.assertTrue(p.operate(target,args)['changed'])
                self.assertEqual(p.tree_snapshot(app),before)
                self.assertFalse(p.operate(target,args)['changed'])

    @unittest.skipUnless(sys.platform == 'darwin', 'requires atomic Darwin directory exchange')
    def test_bundle_sign_failure_does_not_modify_original(self):
        with tempfile.TemporaryDirectory() as temp:
            app,target,args = self.bundle_fixture(temp)
            before=p.tree_snapshot(app)
            def fail(*command):
                if '--force' in command and str(command[-1]).endswith('.app'):
                    raise RuntimeError('bundle sign failed')
                return self.fake_bundle_run(*command)
            with patch.object(p,'processes',return_value=[]), patch.object(p,'run',side_effect=fail):
                with self.assertRaisesRegex(RuntimeError,'bundle sign failed'):p.operate(target,args)
            self.assertEqual(p.tree_snapshot(app),before)

    @unittest.skipUnless(sys.platform == 'darwin', 'requires atomic Darwin directory exchange')
    def test_post_swap_validation_failure_rolls_back_original(self):
        with tempfile.TemporaryDirectory() as temp:
            app,target,args = self.bundle_fixture(temp)
            before=p.tree_snapshot(app)
            count=0
            def fail(*command):
                nonlocal count
                if '--verify' in command and command[-1]==str(app):
                    count+=1
                    if count==2:raise RuntimeError('post-install validation failed')
                return self.fake_bundle_run(*command)
            with patch.object(p,'processes',return_value=[]), patch.object(p,'run',side_effect=fail):
                with self.assertRaisesRegex(RuntimeError,'post-install validation failed'):p.operate(target,args)
            self.assertEqual(p.tree_snapshot(app),before)

    @unittest.skipUnless(sys.platform == 'darwin', 'requires atomic Darwin directory exchange')
    def test_updated_app_cannot_be_replaced_by_obsolete_bundle_backup(self):
        with tempfile.TemporaryDirectory() as temp:
            app,target,args=self.bundle_fixture(temp)
            with patch.object(p,'processes',return_value=[]),patch.object(p,'run',side_effect=self.fake_bundle_run):
                p.operate(target,args)
                main=app/'Contents/MacOS/Antigravity'
                main.write_bytes(b'new application version')
                before=p.tree_snapshot(app)
                args.mode='restore'
                with self.assertRaisesRegex(RuntimeError,'obsolete bundle restore'):p.operate(target,args)
                self.assertEqual(p.tree_snapshot(app),before)

    @unittest.skipUnless(sys.platform == 'darwin', 'requires atomic Darwin directory exchange')
    def test_rollback_failure_retains_original_stage_and_full_backup(self):
        with tempfile.TemporaryDirectory() as temp:
            app,target,args=self.bundle_fixture(temp)
            before=p.tree_snapshot(app)
            real_swap=p.swap_bundles
            swaps=0
            checks=0
            def swap(left,right):
                nonlocal swaps
                swaps+=1
                if swaps==2:raise OSError('simulated rollback filesystem failure')
                return real_swap(left,right)
            def run(*command):
                nonlocal checks
                if '--verify' in command and command[-1]==str(app):
                    checks+=1
                    if checks==2:raise RuntimeError('post-install validation failed')
                return self.fake_bundle_run(*command)
            with patch.object(p,'processes',return_value=[]),patch.object(p,'run',side_effect=run),patch.object(p,'swap_bundles',side_effect=swap):
                with self.assertRaisesRegex(RuntimeError,'manual recovery'):p.operate(target,args)
            staging=list(app.parent.glob('.everty-antigravity-*/Antigravity.app'))
            self.assertEqual(len(staging),1)
            self.assertEqual(p.tree_snapshot(staging[0]),before)
            store=p.bundle_store(app,args)
            saved=p.read_bundle_manifest(store,app)
            self.assertEqual(p.tree_snapshot(store/saved['backup']),before)

    def test_only_contextual_offsets_change(self):
        source = fixture()
        report = p.analyze(source)
        self.assertEqual(len(report['original']), 4)
        changed = bytearray(source)
        for offset in report['original']:
            changed[offset + 3] = 0x78
        self.assertEqual(len(source), len(changed))
        self.assertIn(b'UNRELATED ineligible https_proxy', changed)
        self.assertEqual(p.analyze(changed)['state'], 'patched')
        self.assertEqual(sum(a != b for a, b in zip(source, changed)), 4)

    def test_universal_requires_both_slices(self):
        arm, intel = fixture(), fixture(0x1000007)
        header = struct.pack('>II', 0xcafebabe, 2)
        header += struct.pack('>IIIII', 0x100000c, 0, 48, len(arm), 0)
        header += struct.pack('>IIIII', 0x1000007, 0, 48 + len(arm), len(intel), 0)
        report = p.analyze(header + arm + intel)
        self.assertEqual(report['architectures'], ['arm64', 'x86_64'])
        self.assertEqual(len(report['original']), 8)

    def test_go_oneof_reflect_tag_is_contextual(self):
        data = fixture() + b'protobuf:"bytes,3,opt,name=ineligible,proto3,oneof" reflect:"unexport"\0'
        self.assertEqual(len(p.analyze(data)['original']), 5)

    def test_unrelated_occurrences_are_not_a_patch(self):
        with self.assertRaises(ValueError):
            p.analyze(fixture()[:32] + b'ineligible https_proxy')
        with self.assertRaises(ValueError):
            p.analyze(b'#!/bin/sh\necho ineligible')

    def test_failure_leaves_original_and_restore_is_byte_exact(self):
        with tempfile.TemporaryDirectory() as temp:
            target = Path(temp) / 'language_server'
            source = fixture()
            target.write_bytes(source)
            target.chmod(0o751)
            args = argparse.Namespace(mode='patch', stop_processes=False, yes=False)
            with patch.object(p, 'processes', return_value=[]), patch.object(p, 'run', side_effect=RuntimeError('sign failure')):
                with self.assertRaises(RuntimeError):
                    p.operate(target, args)
            self.assertEqual(target.read_bytes(), source)
            with patch.object(p, 'processes', return_value=[]), patch.object(p, 'run', return_value=''):
                self.assertTrue(p.operate(target, args)['changed'])
                self.assertFalse(p.operate(target, args)['changed'])
                self.assertEqual(target.stat().st_mode & 0o777, 0o751)
                args.mode = 'restore'
                self.assertTrue(p.operate(target, args)['changed'])
                self.assertEqual(target.read_bytes(), source)

    def test_backup_cannot_replace_updated_binary(self):
        with tempfile.TemporaryDirectory() as temp:
            target = Path(temp) / 'language_server'
            target.write_bytes(fixture())
            args = argparse.Namespace(mode='patch', stop_processes=False, yes=False)
            with patch.object(p, 'processes', return_value=[]), patch.object(p, 'run', return_value=''):
                p.operate(target, args)
                target.write_bytes(b'new application version')
                args.mode = 'restore'
                with self.assertRaises(RuntimeError):
                    p.operate(target, args)
                self.assertEqual(target.read_bytes(), b'new application version')


if __name__ == '__main__':
    unittest.main()

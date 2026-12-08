import argparse
import importlib.util
from pathlib import Path
import struct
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

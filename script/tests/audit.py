#!/usr/bin/env python3
"""Tests for script/audit.py: what a security notice does to a release, and what may be accepted.
cargo-audit's answer is a stand-in, in its own shape.

    python3 script/tests/audit.py
"""
import importlib.util
import os
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location('audit', os.path.join(ROOT, 'script', 'audit.py'))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def answer(*found):
    """cargo-audit's JSON with these notices: (number, crate, version, the versions that fix it)."""
    return {
        'database': {'advisory-count': 9}, 'lockfile': {'dependency-count': 3}, 'settings': {'ignore': []},
        'vulnerabilities': {'list': [{
            'advisory': {'id': number}, 'package': {'name': crate, 'version': version},
            'versions': {'patched': patched, 'unaffected': []}} for number, crate, version, patched in found]},
    }


ONE = ('RUSTSEC-2026-0001', 'some-crate', '1.2.0', ['>=1.2.3'])
TWO = ('RUSTSEC-2026-0002', 'another', '0.1.0', [])


def ask(what, accept=(), tries=1):
    return audit.audit('the lock', accept, ask=lambda lock: what, tries=tries, pause=0)


class Audit(unittest.TestCase):
    def test_nothing_known(self):
        ok, lines, taken = ask(answer())
        self.assertTrue(ok)
        self.assertEqual((lines, taken), (['no open security notice in 3 dependencies (9 advisories asked)'], []))

    def test_a_notice_stops_it_and_says_what_fixes_it(self):
        ok, lines, _ = ask(answer(ONE, TWO))
        self.assertIs(ok, False)
        self.assertEqual(lines, ['some-crate 1.2.0 has a security notice (RUSTSEC-2026-0001), fixed in 1.2.3 or later',
                                 'another 0.1.0 has a security notice (RUSTSEC-2026-0002), with no fixed version yet'])

    def test_only_the_notice_named_is_accepted(self):
        ok, lines, taken = ask(answer(ONE), ['RUSTSEC-2026-0001'])
        self.assertTrue(ok)
        self.assertEqual(len(taken), 1)
        ok, lines, taken = ask(answer(ONE, TWO), ['RUSTSEC-2026-0001'])
        self.assertIs(ok, False)
        self.assertEqual((len(lines), len(taken)), (1, 1))

    def test_nothing_accepts_them_all(self):
        self.assertEqual(audit.accepted(' RUSTSEC-2026-0001, RUSTSEC-2026-0002 '), ['RUSTSEC-2026-0001', 'RUSTSEC-2026-0002'])
        self.assertEqual(audit.accepted(None), [])
        for text in ['all', '*', 'RUSTSEC-*', 'RUSTSEC-2026-0001 true']:
            self.assertRaises(ValueError, audit.accepted, text)

    def test_no_answer_is_no_pass_and_is_asked_again(self):
        asked = []

        def down(lock):
            asked.append(lock)
            raise audit.NotAsked('no network')
        ok, lines, _ = audit.audit('the lock', ask=down, tries=3, pause=0)
        self.assertIsNone(ok)
        self.assertEqual(len(asked), 3)
        self.assertIn('no network', lines[0])


if __name__ == '__main__':
    unittest.main()

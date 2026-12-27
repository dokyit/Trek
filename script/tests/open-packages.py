#!/usr/bin/env python3
"""Tests for script/linux/open-packages.py, against a stand-in for Trek that says and does what each
case is about. Nothing is installed and no window opens.

    python3 script/tests/open-packages.py
"""
import contextlib
import importlib.util
import io
import os
import re
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location('open_packages', os.path.join(ROOT, 'script', 'linux', 'open-packages.py'))
op = importlib.util.module_from_spec(spec)
spec.loader.exec_module(op)

V = '0.4.90-beta.2'
UP = f'perf: startup first_frame=812.5 kit=20.1 window=400.0 at=1766650000000 version={V}'
# What the stand-in does: lines it logs as Trek does, `out:` what it only prints, `wait` or `end:<code>`.
TREK = '''
import os, sys, time
logs = os.path.join(os.environ['TREK_DATA_DIR'], 'logs')
os.makedirs(logs)
assert os.environ['TREK_PERF'] == '1' and os.environ['DO_NOT_TRACK'] == '1'
settings = open(os.path.join(os.environ['TREK_DATA_DIR'], 'settings.toml')).read()
assert 'auto_check = false' in settings
if '[onboarding]\\ncompleted = true\\nversion = 2\\n' not in settings:
    time.sleep(60)      # the first-run page: Trek never says its main window is up
for step in sys.argv[1:]:
    if step == 'wait':
        time.sleep(60)
    elif step == 'soon':
        time.sleep(0.6)
    elif step.startswith('end:'):
        sys.exit(int(step[4:]))
    elif step.startswith('out:'):
        print(step[4:], flush=True)
    else:
        with open(os.path.join(logs, 'trek.log'), 'a') as f:
            f.write('2026-12-25T10:00:00Z  INFO trek: ' + step + '\\n')
'''


class Opened(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(tmp.cleanup)
        self.tmp = tmp.name
        self.trek = os.path.join(self.tmp, 'trek.py')
        with open(self.trek, 'w') as f:
            f.write(TREK)
        display = mock.patch.dict(os.environ, {'DISPLAY': ':99'})
        display.start()
        self.addCleanup(display.stop)

    def open(self, *steps, wait=20):
        work = tempfile.mkdtemp(dir=self.tmp)
        return op.opened([sys.executable, self.trek, *steps], V, work, wait=wait, stay=1.2)

    def refused(self, why, *steps, **kw):
        with self.assertRaises(op.Refused) as e:
            self.open(*steps, **kw)
        self.assertIn(why, str(e.exception))

    def test_trek_says_its_window_is_up_and_its_version(self):
        self.assertEqual(self.open('starting', UP, 'wait'), f'its window was up after 0.8 s, and it says it is {V}')

    def test_a_process_that_is_only_there_is_no_pass(self):
        self.refused("didn't say its window was up", 'starting', 'wait', wait=2)

    def test_the_first_run_page_is_not_the_main_window(self):
        with mock.patch.object(op, 'SETTINGS', '[updates]\nauto_check = false\n'):
            self.refused("didn't say its window was up", UP, 'wait', wait=2)

    def test_only_treks_log_counts(self):
        self.refused("didn't say its window was up", 'out:' + UP, 'wait', wait=2)

    def test_a_window_without_a_version_is_no_pass(self):
        self.refused("didn't say its window was up", UP.split(' version=')[0], 'wait', wait=2)

    def test_another_version_is_no_pass(self):
        self.refused('Trek says it is 0.4.89', UP.replace(V, '0.4.89'), 'wait')

    def test_one_that_ends_before_its_window(self):
        self.refused('Trek ended (127) before its window was up', 'out:Trek needs some libraries', 'end:127')

    def test_one_that_ends_after_its_window(self):
        self.refused('Trek ended (3) after its window was up', UP, 'soon', 'end:3')

    def test_one_that_ends_at_once_after_its_window(self):
        self.refused('Trek ended (0) after its window was up', UP, 'end:0')

    def test_a_panic_is_no_pass_though_the_window_stays(self):
        self.refused('panic on thread', UP, "panic on thread 'main' at x.rs:1: no", 'wait')

    def test_no_display_is_a_failure_not_a_pass(self):
        with mock.patch.dict(os.environ):
            os.environ.pop('DISPLAY', None)
            os.environ.pop('WAYLAND_DISPLAY', None)
            self.refused('there is no display', UP, 'wait')

    def test_a_program_that_cant_be_started(self):
        with self.assertRaises(OSError):
            op.opened([os.path.join(self.tmp, 'nothing')], V, tempfile.mkdtemp(dir=self.tmp))


class Settings(unittest.TestCase):
    def test_the_first_run_page_is_over_as_trek_counts_it(self):
        with open(os.path.join(ROOT, 'crates', 'trek-core', 'src', 'settings.rs'), encoding='utf-8') as f:
            now = re.search(r'pub const ONBOARDING_VERSION: u32 = (\d+);', f.read()).group(1)
        self.assertIn(f'[onboarding]\ncompleted = true\nversion = {now}\n', op.SETTINGS)


class Packages(unittest.TestCase):
    NAMES = [f'trek_{V}_amd64.deb', f'Trek-{V}-linux-x86_64.AppImage', f'Trek-{V}-linux-x86_64.tar.gz']

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = tmp.name
        for name in self.NAMES + [f'Trek-{V}-linux-x86_64.debug.tar.gz']:
            with open(os.path.join(self.tmp, name), 'w') as f:
                f.write('x')

    def main(self, check):
        said = io.StringIO()
        with mock.patch.object(op, 'check', check), contextlib.redirect_stdout(said):
            return op.main([V, self.tmp]), said.getvalue()

    def test_each_is_found_by_the_name_its_released_under(self):
        for arch, deb in (('x86_64', 'amd64'), ('aarch64', 'arm64')):
            names = [n.replace('x86_64', arch).replace('amd64', deb) for n in self.NAMES]
            for name in names:
                with open(os.path.join(self.tmp, name), 'w') as f:
                    f.write('x')
            self.assertEqual([os.path.basename(op.package(k, self.tmp, V, arch)) for k in op.KINDS], names)

    def test_a_missing_or_empty_package_is_a_failure(self):
        os.remove(os.path.join(self.tmp, self.NAMES[0]))
        open(os.path.join(self.tmp, self.NAMES[1]), 'w').close()
        for kind in ('deb', 'AppImage'):
            with self.assertRaises(op.Refused):
                op.package(kind, self.tmp, V, 'x86_64')
        with self.assertRaises(op.Refused):     # built for the other kind of processor only
            op.package('tarball', self.tmp, V, 'aarch64')

    def test_all_three_have_to_open(self):
        self.assertEqual(self.main(lambda kind, *a: 'up')[0], 0)
        for bad in op.KINDS:
            tried = []

            def check(kind, *a):
                tried.append(kind)
                if kind == bad:
                    raise op.Refused('no window\nits log')
                return 'up'
            code, said = self.main(check)
            self.assertEqual(code, 1, bad)
            self.assertEqual(tried, list(op.KINDS))         # the others are tried all the same
            self.assertIn(f'::error::{bad}: no window\nits log', said)
            self.assertIn('2 of 3 packages opened', said)

    def test_a_check_that_couldnt_run_is_a_failure(self):
        for e in (OSError('no such program'), ValueError(), op.subprocess.TimeoutExpired('apt-get', 600)):
            def check(*a):
                raise e
            code, said = self.main(check)
            self.assertEqual(code, 1)
            self.assertIn('0 of 3 packages opened', said)
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(op.main([V]), 2)

    def test_the_install_has_to_work(self):
        with self.assertRaises(op.Refused) as e:
            op.run(sys.executable, '-c', 'print("E: Unmet dependencies"); raise SystemExit(100)')
        self.assertIn('failed (100)', str(e.exception))
        self.assertIn('Unmet dependencies', str(e.exception))

    def test_trek_mcp_has_to_be_of_the_same_version(self):
        for said, ok in ((f'trek-mcp {V}\n', True), ('trek-mcp 0.4.89\n', False), ('', False)):
            with mock.patch.object(op, 'run', lambda *a: said):
                if ok:
                    op.beside('trek-mcp', V)
                else:
                    self.assertRaises(op.Refused, op.beside, 'trek-mcp', V)

    def test_the_appimage_that_runs_is_a_copy(self):
        image, ran = os.path.join(self.tmp, self.NAMES[1]), []
        with tempfile.TemporaryDirectory() as work, mock.patch.object(op, 'run', lambda *a, **k: ran.append(a)):
            argv, _ = op.ready('AppImage', image, work)
            self.assertNotEqual(argv[0], image)
            self.assertEqual(os.path.dirname(argv[0]), work)
            self.assertNotIn(image, ran[0])

    def tarball(self, trek):
        path = os.path.join(self.tmp, self.NAMES[2])
        with tarfile.open(path, 'w:gz') as tar:
            for name, text in (('trek', trek), ('trek-mcp', f'#!/bin/sh\necho trek-mcp {V}\n')):
                info = tarfile.TarInfo(f'trek-{V}/{name}')
                info.size, info.mode = len(text), 0o755
                tar.addfile(info, io.BytesIO(text.encode()))
        return path

    def test_the_tarball_is_unpacked_where_its_programs_are(self):
        with tempfile.TemporaryDirectory() as work:
            argv, mcp = op.ready('tarball', self.tarball('x'), work)
            self.assertTrue(os.path.isfile(argv[0]) and os.path.isfile(mcp))

    @unittest.skipUnless(os.name == 'posix', 'runs the package itself, a program with a #! line')
    def test_a_whole_tarball_from_file_to_window(self):
        def trek(*steps):
            return f'#!{sys.executable}\nimport sys\nsys.argv[1:] = {list(steps)!r}\n{TREK}'
        with mock.patch.dict(os.environ, {'DISPLAY': ':99'}):
            self.tarball(trek(UP, 'wait'))
            self.assertIn(V, op.check('tarball', self.tmp, V, 'x86_64', wait=20, stay=1))
            self.tarball(trek('wait'))
            self.assertRaises(op.Refused, op.check, 'tarball', self.tmp, V, 'x86_64', wait=2, stay=1)


if __name__ == '__main__':
    unittest.main()

#!/usr/bin/env python3
"""Tests for script/ci-plan.py, which decides what a pull request's CI builds and tests: the crates
a change reaches (and everything depending on them), the platforms that compile it, and when the
full suite runs. Each case lays out a small workspace in a temporary folder.

    python3 script/tests/ci-plan.py
"""
import importlib.util
import json
import subprocess
import os
import tempfile
import textwrap
import unittest
from unittest import mock

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location('ci_plan', os.path.join(ROOT, 'script', 'ci-plan.py'))
plan_mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plan_mod)

# name -> workspace crates it depends on
CRATES = {
    'trek-core': [],
    'trek-agents': ['trek-core'],
    'trek-app': ['trek-core', 'trek-agents', 'trek-phone'],
    'trek-mcp': ['trek-core', 'trek-phone'],
    'trek-phone': [],
    'trek-parity': [],
}


class Plan(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name
        packages = []
        for name, deps in CRATES.items():
            d = os.path.join(self.root, 'crates', name)
            os.makedirs(os.path.join(d, 'src'))
            self.write(f'crates/{name}/Cargo.toml', f'[package]\nname = "{name}"\n')
            self.write(f'crates/{name}/src/lib.rs', '// root\n')
            packages.append({'id': f'{name} 0.1', 'name': name, 'manifest_path': os.path.join(d, 'Cargo.toml'),
                             'dependencies': [{'name': x} for x in deps] + [{'name': 'serde'}]})
        self.meta = {'workspace_members': [p['id'] for p in packages], 'packages': packages}

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, path, text):
        full = os.path.join(self.root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, 'w') as f:
            f.write(textwrap.dedent(text))

    def plan(self, files, event='pull_request', labels=()):
        ws = plan_mod.Workspace(self.meta, self.root)
        return plan_mod.outputs(plan_mod.plan(files, ws, event, labels))

    def platforms(self, out):
        return {p for p in plan_mod.PLATFORMS if out[p] == 'true'}

    # Which crates

    def test_an_app_change_tests_the_app_alone(self):
        out = self.plan(['crates/trek-app/src/lib.rs'])
        self.assertEqual((out['packages'], out['app'], out['others'], out['scope']),
                         ('trek-app trek-parity', 'true', '-p trek-parity', 'partial'))
        self.assertEqual(self.platforms(out), {'macos', 'windows', 'linux'})

    def test_a_core_change_tests_everything_that_depends_on_it(self):
        out = self.plan(['crates/trek-core/src/lib.rs'])
        self.assertEqual(out['packages'], 'trek-agents trek-app trek-core trek-mcp trek-parity')
        self.assertEqual(out['others'], '-p trek-agents -p trek-core -p trek-mcp -p trek-parity')
        self.assertEqual(out['arm'], 'true')

    def test_a_leaf_change_skips_the_app(self):
        out = self.plan(['crates/trek-parity/src/lib.rs', 'docs/notes.md'])
        self.assertEqual((out['packages'], out['app'], out['arm']), ('trek-parity', 'false', 'false'))

    def test_a_crate_manifest_or_asset_counts_for_its_crate(self):
        self.assertEqual(self.plan(['crates/trek-phone/Cargo.toml'])['packages'], 'trek-app trek-mcp trek-parity trek-phone')
        self.assertEqual(self.plan(['crates/trek-phone/assets/x.png'])['packages'], 'trek-app trek-mcp trek-parity trek-phone')

    # Crates that read other crates' files, and programs a crate starts

    def test_a_crate_whose_test_reads_another_crates_files_runs_with_it(self):
        # trek-phone depends on neither crate it reads.
        self.write('crates/trek-phone/src/lib.rs', 'fn t() { walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../trek-app/src")); }\n'
                   'const T: &str = include_str!("../../trek-core/assets/themes/trek.json");\n')
        self.assertIn('trek-phone', self.plan(['crates/trek-app/src/workspace.rs'])['packages'].split())
        self.assertIn('trek-phone', self.plan(['crates/trek-core/assets/themes/trek.json'])['packages'].split())
        # A file the reader doesn't name isn't read.
        self.assertNotIn('trek-phone', self.plan(['crates/trek-core/assets/themes/other.json'])['packages'].split())

    def test_a_reader_runs_on_the_platforms_that_compile_the_file(self):
        self.write('crates/trek-app/src/lib.rs', '#[cfg(windows)]\nmod win;\n')
        self.assertEqual(self.platforms(self.plan(['crates/trek-app/src/win.rs'])), {'windows'})
        self.assertIn('trek-parity', self.plan(['crates/trek-app/src/win.rs'])['packages'].split())

    def test_the_walkers_read_what_their_folders_hold(self):
        out = self.plan(['docs/parity/gates.toml'])
        self.assertEqual(out['packages'], 'trek-parity')
        self.assertEqual(self.plan(['crates/trek-core/src/lib.rs'])['others'].count('trek-parity'), 1)

    def test_a_program_the_app_starts_tests_the_app(self):
        out = self.plan(['crates/trek-mcp/src/main.rs'])
        self.assertIn('trek-app', out['packages'].split())

    def test_every_test_that_leaves_its_crate_is_accounted_for(self):
        # A test that reaches outside its crate with CARGO_MANIFEST_DIR and `..` must be in
        # WALKER_FILES: 'named' when the path it reads is whole in a string, 'walker' (and in
        # WALKERS) when it builds the path piece by piece.
        import glob, re
        found = set()
        for f in glob.glob(os.path.join(ROOT, 'crates', '**', '*.rs'), recursive=True):
            text = open(f, encoding='utf-8', errors='replace').read()
            for m in re.finditer(r'CARGO_MANIFEST_DIR', text):
                if re.search(r'"/?\.\.', text[m.start():m.start() + 200].split(';')[0]):
                    found.add(os.path.relpath(f, ROOT).replace(os.sep, '/'))
        missing = found - set(plan_mod.WALKER_FILES)
        self.assertFalse(missing, f'reads outside its crate, not in ci-plan.py WALKER_FILES: {sorted(missing)}')
        walker_crates = {f.split('/')[1] for f, how in plan_mod.WALKER_FILES.items() if how == 'walker'}
        self.assertTrue(walker_crates <= set(plan_mod.WALKERS), walker_crates)

    # What a pull request brings

    def test_a_moved_file_counts_at_both_its_paths(self):
        import subprocess
        repo = os.path.join(self.root, 'git')
        os.makedirs(os.path.join(repo, 'crates', 'trek-assets'))
        def git(*a):
            return subprocess.run(['git', *a], cwd=repo, check=True, capture_output=True, text=True).stdout
        git('init', '-q')
        git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '--allow-empty', '-m', 'root')
        with open(os.path.join(repo, 'crates', 'trek-assets', 'trek.json'), 'w') as f:
            f.write('{"a": 1, "b": 2, "c": 3}\n' * 20)
        git('add', '.')
        git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'add')
        os.makedirs(os.path.join(repo, 'docs'))
        git('mv', 'crates/trek-assets/trek.json', 'docs/trek.json')
        git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'move')
        self.assertEqual(sorted(plan_mod.changed_files(cwd=repo)), ['crates/trek-assets/trek.json', 'docs/trek.json'])

    # The full suite

    def test_what_can_affect_every_crate_runs_the_full_suite(self):
        for path in ['Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'vendor/gpui-base/src/lib.rs',
                     '.github/workflows/ci.yml', 'crates/trek-app/build.rs', 'crates/test-fixtures/src/lib.rs',
                     'script/ci-shard.py', 'script/linux/packages.sh', '.cargo/config.toml']:
            out = self.plan(['crates/trek-app/src/lib.rs', path])
            self.assertEqual(out['scope'], 'full', path)
            self.assertEqual(len(out['packages'].split()), len(CRATES), path)
            self.assertEqual(self.platforms(out), {'macos', 'windows', 'linux'}, path)
        self.assertEqual(self.plan(['Cargo.lock'])['audit'], 'true')

    def test_a_push_or_the_label_runs_the_full_suite(self):
        self.assertEqual(self.plan([], event='push')['scope'], 'full')
        self.assertEqual(self.plan([], event='workflow_dispatch')['scope'], 'full')
        self.assertEqual(self.plan(['docs/a.md'], labels=['ci:full'])['scope'], 'full')
        self.assertEqual(self.plan(['docs/a.md'], labels=['live'])['scope'], 'partial')

    def test_an_android_change_builds_the_android_app_and_no_crate(self):
        out = self.plan(['android/app/src/main/java/dev/trek/mobile/MainActivity.kt'])
        self.assertEqual((out['android'], out['rust'], out['packages'], out['scope']), ('true', 'false', '', 'partial'))

    def test_an_android_file_a_crate_only_shares_a_name_with_reaches_no_crate(self):
        # trek-assets' test writes "OFL-KaTeX.txt" (a name it expects NOT to serve); that is not a read
        # of android/OFL-KaTeX.txt, and it used to plan trek-assets and all that depends on it on Mac and Windows.
        self.write('crates/trek-core/src/lib.rs', 'fn t() { for n in ["OFL-KaTeX.txt", "katex_main_bold.ttf"] { check(n); } }\n')
        files = ['android/OFL-KaTeX.txt', 'android/app/src/main/assets/licenses/OFL-KaTeX.txt',
                 'android/app/src/main/res/font/katex_main_bold.ttf', 'android/NOTICE', 'android/tools/math-assets.py']
        out = self.plan(files)
        self.assertEqual((out['android'], out['rust'], out['packages'], out['macos'], out['windows']),
                         ('true', 'false', '', 'false', 'false'))
        # Outside android/ the name still counts, as before.
        self.assertIn('trek-core', self.plan(['other/OFL-KaTeX.txt'])['packages'])
        # A crate that names the android path is still found.
        self.write('crates/trek-core/src/lib.rs', 'const P: &str = "../../android/OFL-KaTeX.txt";\n')
        self.assertIn('trek-core', self.plan(['android/OFL-KaTeX.txt'])['packages'])

    def test_the_android_job_runs_when_its_workflow_changes(self):
        out = self.plan(['.github/workflows/ci.yml'])
        self.assertEqual((out['android'], out['full']), ('true', 'true'))

    def test_other_changes_leave_the_android_app_alone(self):
        for files in (['crates/trek-app/src/lib.rs'], ['docs/notes.md'], ['ios/Trek/App.swift'], ['.github/workflows/live.yml']):
            self.assertEqual(self.plan(files)['android'], 'false', files)

    def test_a_push_or_the_label_builds_the_android_app(self):
        self.assertEqual(self.plan([], event='push')['android'], 'true')
        self.assertEqual(self.plan(['docs/notes.md'], labels=['ci:full'])['android'], 'true')

    def test_an_ios_change_tests_the_iphone_app_and_no_crate(self):
        out = self.plan(['ios/Trek/App/TrekApp.swift'])
        self.assertEqual((out['ios'], out['rust'], out['packages'], out['scope']), ('true', 'false', '', 'partial'))
        for path in ['ios/Trek.xcodeproj/project.pbxproj', 'ios/TrekTests/LookTests.swift', 'ios/TrekPlus.storekit',
                     'ios/scripts/ci-test.sh', '.github/workflows/ci.yml']:
            self.assertEqual(self.plan([path])['ios'], 'true', path)

    def test_the_protocol_and_the_shared_fixtures_test_the_iphone_app(self):
        for path in ['crates/trek-remote/src/protocol.rs', 'crates/trek-remote/src/protocol/integrations.rs',
                     'ios/TrekTests/Fixtures/integrations-wire.jsonl', 'crates/trek-core/fixtures/viz-broken.json']:
            self.assertEqual(self.plan(['docs/notes.md', path])['ios'], 'true', path)

    def test_other_changes_leave_the_iphone_app_alone(self):
        for files in (['crates/trek-app/src/lib.rs'], ['crates/trek-core/src/lib.rs', 'docs/notes.md'],
                      ['crates/trek-remote/src/web.rs'], ['android/app/build.gradle.kts'], ['Cargo.lock'],
                      ['.github/workflows/live.yml'], ['ios/README.md', 'ios/docs/APP_STORE.md', 'ios/screenshots/a.png',
                       'ios/TrekDriver/Driver/Elements.swift']):
            self.assertEqual(self.plan(files)['ios'], 'false', files)

    def test_a_push_or_the_label_tests_the_iphone_app(self):
        self.assertEqual(self.plan([], event='push')['ios'], 'true')
        self.assertEqual(self.plan(['docs/notes.md'], labels=['ci:full'])['ios'], 'true')
        # A Linux-only run starts no Mac.
        self.assertEqual(self.plan(['ios/Trek/App/TrekApp.swift'], labels=['ci:linux'])['ios'], 'false')

    def test_every_file_the_iphone_tests_read_is_accounted_for(self):
        # What a Swift test reads outside ios/ (`root.appending(path: "crates/…")`) has to be in
        # ci-plan.py's IOS_PREFIX or IOS_EXACT, or a change to it would skip the tests that read it.
        import glob, re
        read = set()
        for f in glob.glob(os.path.join(ROOT, 'ios', 'TrekTests', '**', '*.swift'), recursive=True):
            text = open(f, encoding='utf-8').read()
            for path in re.findall(r'root\s*\.append\w*\((?:path: )?"([^"]+)"', text):
                if '\\(' in path:  # a name filled in: any file of that folder
                    path = os.path.dirname(path.split('\\(')[0]) + '/any'
                elif os.path.isdir(os.path.join(ROOT, path)):
                    path += '/any'
                if os.path.exists(os.path.join(ROOT, path.split('/')[0])):
                    read.add(path)
        self.assertIn('crates/trek-core/fixtures/viz-broken.json', read)
        missing = {p for p in read if not plan_mod.reaches_ios(p)}
        self.assertFalse(missing, f'read by the iPhone tests, not in ci-plan.py IOS_PREFIX/IOS_EXACT: {sorted(missing)}')

    def test_the_workflow_sums_up_every_job(self):
        # "CI result" needs every other job: one it left out could fail unseen.
        import re
        text = open(os.path.join(ROOT, '.github', 'workflows', 'ci.yml'), encoding='utf-8').read()
        jobs = set(re.findall(r'^  ([a-z][\w-]*):$', text.split('\njobs:\n')[1], re.M)) - {'result'}
        needs = re.search(r'\n  result:.*?needs: \[([^\]]+)\]', text, re.S).group(1)
        self.assertIn('ios', jobs)
        self.assertEqual({n.strip() for n in needs.split(',')}, jobs)

    def test_the_linux_label_plans_the_same_crates_on_linux_alone(self):
        for files in (['crates/trek-app/src/lib.rs'], ['crates/trek-core/src/lib.rs'], ['crates/trek-parity/src/lib.rs'],
                      ['crates/trek-app/src/lib.rs', 'script/tests/ci-plan.py'], ['Cargo.lock']):
            plain = self.plan(files)
            out = self.plan(files, labels=['ci:linux'])
            self.assertEqual(out['packages'], plain['packages'], files)
            self.assertEqual(self.platforms(out), {'linux'}, files)
            self.assertEqual((out['scope'], out['full']), ('linux', 'false'), files)
            self.assertEqual((out['macos'], out['windows']), ('false', 'false'), files)
            self.assertEqual(out['rust'], 'true')
            for key in ('app', 'others', 'selected', 'scripts', 'audit', 'arm'):
                self.assertEqual(out[key], plain[key], (key, files))
        # Nothing to build: nothing runs, on any platform.
        out = self.plan(['docs/a.md'], labels=['ci:linux'])
        self.assertEqual((out['packages'], out['rust'], out['scope']), ('', 'false', 'linux'))
        self.assertEqual(self.platforms(out), set())

    def test_without_the_linux_label_the_plan_is_what_it_was(self):
        # Other labels, and the label on anything but a pull request, change nothing.
        for files in (['crates/trek-app/src/lib.rs'], ['crates/trek-core/src/lib.rs'], ['Cargo.lock'], ['docs/a.md']):
            plain = self.plan(files)
            self.assertEqual(self.plan(files, labels=['live', 'ci:other']), plain, files)
            self.assertNotEqual(plain['scope'], 'linux')
        self.assertEqual(self.plan([], event='push', labels=['ci:linux'])['scope'], 'full')
        self.assertEqual(self.plan([], event='workflow_dispatch', labels=['ci:linux'])['scope'], 'full')

    def test_the_full_label_wins_over_the_linux_label(self):
        out = self.plan(['docs/a.md'], labels=['ci:linux', 'ci:full'])
        self.assertEqual(out['scope'], 'full')
        self.assertEqual(self.platforms(out), {'macos', 'windows', 'linux'})

    def test_the_workflow_runs_a_linux_only_plan_without_the_mac_and_windows_jobs(self):
        text = open(os.path.join(ROOT, '.github', 'workflows', 'ci.yml'), encoding='utf-8').read()
        # The default pull request triggers: no label starts a run, no run is named or grouped by a label.
        self.assertNotIn('labeled', text)
        self.assertNotIn('run-name', text)
        self.assertIn('group: ci-${{ github.ref }}\n', text)
        self.assertIn("name: CI result${{ needs.plan.outputs.scope == 'linux' && ' (Linux only)' || '' }}", text)
        # No macOS or Windows script job in a Linux-only run.
        self.assertEqual(text.count("needs.plan.outputs.scope != 'linux'"), 2)
        # The Plan job may read the pull request's labels from the API.
        self.assertIn('pull-requests: read', text)
        self.assertIn('GH_TOKEN: ${{ github.token }}', text)

    def test_the_plan_reads_the_labels_the_pull_request_has_now(self):
        # The event holds the labels of the moment it was made; a label given just after `gh pr create`
        # is only in the API.
        event = os.path.join(self.root, 'event.json')
        with open(event, 'w') as f:
            json.dump({'pull_request': {'number': 7, 'labels': []}}, f)
        env = {'GITHUB_REPOSITORY': 'o/r', 'GITHUB_EVENT_PATH': event, 'GH_TOKEN': 'x'}
        seen = []

        def fake_run(cmd, **kw):
            seen.append(cmd)
            return subprocess.CompletedProcess(cmd, 0, stdout='["live", "ci:linux"]')
        with mock.patch.dict(os.environ, env), mock.patch.object(plan_mod.subprocess, 'run', fake_run):
            self.assertEqual(plan_mod.current_labels(), ['live', 'ci:linux'])
        self.assertIn('repos/o/r/pulls/7', seen[0])
        # No token or no event: nothing asked, nothing added.
        with mock.patch.dict(os.environ, {'GITHUB_REPOSITORY': 'o/r', 'GITHUB_EVENT_PATH': event}, clear=True):
            self.assertEqual(plan_mod.current_labels(), [])

    def test_a_file_whose_readers_are_unknown_runs_the_full_suite(self):
        out = self.plan(['plugins/trail-notes/plugin.toml'])
        self.assertEqual(out['scope'], 'full')

    # Files outside the crates

    def test_docs_alone_build_nothing(self):
        out = self.plan(['docs/RELEASING.md', 'README.md', 'ios/Trek/App.swift', 'android/app/build.gradle.kts', 'site/index.html', '.agents/x.md'])
        self.assertEqual((out['rust'], out['packages'], out['scope']), ('false', '', 'partial'))
        self.assertEqual(self.platforms(out), set())

    def test_a_name_many_projects_have_is_no_file_of_ours(self):
        self.write('crates/trek-core/src/seek.rs', 'let map = text(&project.join("sitemap.xml"));\n')
        self.assertEqual(self.plan(['site/sitemap.xml'])['packages'], '')

    def test_a_file_a_crate_reads_counts_for_that_crate(self):
        self.write('crates/trek-parity/tests/parity.rs', 'let t = root.join("docs/parity/ledger.toml");\n')
        self.write('crates/trek-core/src/artifact.rs', 'include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../ios/Trek/Views/LivePage.swift"))\n')
        self.write('crates/trek-phone/src/fonts.rs', 'const DIR: &str = "../../assets/fonts";\n')
        self.assertEqual(self.plan(['docs/parity/ledger.toml'])['packages'], 'trek-parity')
        self.assertEqual(self.plan(['ios/Trek/Views/LivePage.swift'])['packages'], 'trek-agents trek-app trek-core trek-mcp')
        # Read at run time: only the crate that reads it. Embedded (rust-embed's folder): compiled
        # into the crate, so what depends on it too.
        self.assertEqual(self.plan(['assets/fonts/x/Regular.ttf'])['packages'], 'trek-phone')
        self.write('crates/trek-phone/src/fonts.rs', '#[derive(RustEmbed)]\n#[folder = "../../assets/fonts"]\nstruct Fonts;\n')
        self.assertEqual(self.plan(['assets/fonts/x/Regular.ttf'])['packages'], 'trek-app trek-mcp trek-phone')
        # Naming a different file in the same folder isn't reading this one.
        self.assertEqual(self.plan(['ios/Trek/App.swift'])['packages'], '')
        self.assertEqual(self.plan(['ios/Trek/Views/Other.swift'])['packages'], '')

    def test_script_changes_run_the_script_tests(self):
        out = self.plan(['script/release.sh'])
        self.assertEqual((out['scripts'], out['rust']), ('true', 'false'))
        self.assertEqual(self.plan(['site/index.html'])['scripts'], 'true')
        self.assertEqual(self.plan(['crates/trek-app/src/lib.rs'])['scripts'], 'false')

    # Platforms

    def gated(self, attrs, name='platform', parent='crates/trek-app/src/lib.rs'):
        self.write(parent, f'pub mod other;\n\n{attrs}\nmod {name};\n')
        return self.platforms(self.plan([f'crates/trek-app/src/{name}.rs']))

    def test_a_module_gated_to_one_platform_runs_only_there(self):
        self.assertEqual(self.gated('#[cfg(target_os = "windows")]'), {'windows'})
        self.assertEqual(self.gated('#[cfg(windows)]'), {'windows'})
        self.assertEqual(self.gated('#[cfg(target_os = "macos")]'), {'macos'})
        self.assertEqual(self.gated('#[cfg(unix)]'), {'macos', 'linux'})
        self.assertEqual(self.gated('#[cfg(not(windows))]'), {'macos', 'linux'})
        self.assertEqual(self.gated('#[cfg(any(target_os = "linux", target_os = "macos"))]'), {'macos', 'linux'})
        self.assertEqual(self.gated('#[cfg(all(windows, feature = "shots"))]'), {'windows'})
        self.assertEqual(self.gated('/// Docs.\n#[cfg(target_os = "linux")]\n#[allow(dead_code)]'), {'linux'})

    def test_what_the_check_cannot_follow_runs_everywhere(self):
        every = {'macos', 'windows', 'linux'}
        self.assertEqual(self.gated(''), every)
        self.assertEqual(self.gated('#[cfg(any(feature = "shots", windows))]'), every)
        self.assertEqual(self.gated('#[cfg(not(all(windows, feature = "shots")))]'), every)
        self.assertEqual(self.gated('#[cfg_attr(windows, path = "win.rs")]'), every)
        self.assertEqual(self.gated('#[path = "elsewhere.rs"]\n#[cfg(windows)]'), every)
        self.assertEqual(self.gated('#[cfg(any(\n    windows,\n    target_os = "linux"\n))]'), every)
        self.assertEqual(self.gated('#[cfg(weird stuff)]'), every)
        # No `mod` line for it anywhere: compiled somehow we can't see (include!, a macro).
        self.write('crates/trek-app/src/lib.rs', '// nothing\n')
        self.assertEqual(self.platforms(self.plan(['crates/trek-app/src/stray.rs'])), every)
        # Tests, examples and build files are compiled on every platform.
        self.assertEqual(self.platforms(self.plan(['crates/trek-app/tests/windows.rs'])), every)

    def test_gates_of_enclosing_modules_narrow_it(self):
        self.write('crates/trek-app/src/lib.rs', '#[cfg(unix)]\nmod platform;\n')
        self.write('crates/trek-app/src/platform/mod.rs', '#[cfg(target_os = "linux")]\nmod gtk;\nmod shared;\n')
        self.assertEqual(self.platforms(self.plan(['crates/trek-app/src/platform/gtk.rs'])), {'linux'})
        self.assertEqual(self.platforms(self.plan(['crates/trek-app/src/platform/shared.rs'])), {'macos', 'linux'})
        self.assertEqual(self.platforms(self.plan(['crates/trek-app/src/platform/mod.rs'])), {'macos', 'linux'})
        # A file in a gated folder that an ungated file also changes alongside: both count.
        out = self.plan(['crates/trek-app/src/platform/gtk.rs', 'crates/trek-app/src/lib.rs'])
        self.assertEqual(self.platforms(out), {'macos', 'windows', 'linux'})

    def test_a_platform_only_change_still_tests_the_crates_that_depend_on_it(self):
        self.write('crates/trek-core/src/lib.rs', '#[cfg(windows)]\nmod win;\n')
        out = self.plan(['crates/trek-core/src/win.rs'])
        self.assertEqual(self.platforms(out), {'windows'})
        self.assertEqual(out['packages'], 'trek-agents trek-app trek-core trek-mcp trek-parity')
        self.assertEqual(out['arm'], 'false')

    def test_this_repositorys_gates_read(self):
        # The real workspace: a macOS-only module of the app is found as such.
        ws = plan_mod.Workspace({'workspace_members': ['a'], 'packages': [
            {'id': 'a', 'name': 'trek-app', 'manifest_path': os.path.join(ROOT, 'crates', 'trek-app', 'Cargo.toml'),
             'dependencies': []}]}, ROOT)
        path = 'crates/trek-app/src/panels/browser_extensions/webkit.rs'
        if os.path.exists(os.path.join(ROOT, path)):
            out = plan_mod.outputs(plan_mod.plan([path], ws, 'pull_request'))
            self.assertEqual(self.platforms(out), {'macos'})


if __name__ == '__main__':
    unittest.main(verbosity=1)

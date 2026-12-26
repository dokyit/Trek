#!/usr/bin/env python3
"""Tests for script/release-flow.py: the next version of each channel, when a nightly is
dispatched, and the gate a beta passes before it becomes the stable release. Git and GitHub are a
stand-in.

    python3 script/tests/release-flow.py
"""
import datetime
import importlib.machinery
import argparse
import contextlib
import importlib.util
import io
import os
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.environ['TREK_GATE_LOG'] = '0'


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    spec = importlib.util.spec_from_loader(name, loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


flow = load('release_flow', os.path.join(ROOT, 'script', 'release-flow.py'))
cli = load('agent_cli', os.path.join(ROOT, 'bin', 'agent-cli'))

NOW = datetime.datetime(2026, 12, 4, 9, 0, tzinfo=datetime.timezone.utc)
S, B, MAIN, BUMP, OLD = 's' * 40, 'b' * 40, 'm' * 40, 'r' * 40, 'o' * 40


class Fake(flow.Repo):
    """main at MAIN; v0.4.75 released; 0.4.76-beta.1 (tag commit B) built from S, out for 30 hours,
    with everything passed. A test changes what it's about."""

    def __init__(self):
        self.slug = 'dokyit/Trek'
        self.tags = {'refs/heads/main': MAIN, 'refs/tags/v0.4.75': OLD, 'refs/tags/v0.4.76-beta.1': B}
        self.bumps = {B: S}                 # a commit that is another with only the version changed
        self.feeds = {'beta': {'version': '0.4.76-beta.1', 'pub_date': '2026-12-03T03:00:00Z',
                               'platforms': {'darwin-aarch64': {}, 'darwin-x86_64': {}, 'windows-x86_64': {},
                                             'linux-x86_64': {}, 'linux-aarch64': {}}}}
        self.ci = {S, MAIN}
        self.live = {S: 77}
        self.statuses = {B: ('success', 'check passed')}
        self.crash = (0, 0, 4)
        self.fatal = 0                      # Sentry's crashes
        self.tried = ('passed', 91, 12.0)
        self.notices = (True, ['no open security notice in 3 dependencies'], [])
        self.going = []
        self.changed = (3, ['crates/trek-app/src/main.rs'])
        self.dispatched = []
        self.missing = []                   # commits of main's that changed the release tools, not here

    def lacks(self, head, paths):
        return self.missing

    def refs(self):
        return dict(self.tags)

    def settled(self, commit):
        return self.bumps.get(commit, commit)

    def manifest(self, channel):
        return self.feeds.get(channel)

    def compare(self, base, head):
        return self.changed

    def app_code(self, files, commit):
        return flow.live_plan.app_code(files, ROOT)

    def ci_passed(self, commit):
        return commit in self.ci

    def release_runs_going(self):
        return self.going

    def live_passed(self, commits):
        return next((self.live[c] for c in commits if c in self.live), None)

    def status(self, commit, context):
        return self.statuses.get(commit)

    def crashes(self, version):
        return self.crash

    def sentry(self, version):
        return self.fatal

    def odd_texts(self, commits):
        return self.tried

    def audit(self, commit):
        return self.notices

    def dispatch(self, version, channel, notes=''):
        self.dispatched.append((version, channel, notes))


def failed(found):
    return [c['name'] for c in found['checks'] if c['ok'] is False]


class Next(unittest.TestCase):
    def test_versions(self):
        refs = Fake().refs()
        self.assertEqual(flow.next_version('stable', refs), '0.4.76')
        self.assertEqual(flow.next_version('beta', refs), '0.4.76-beta.2')
        self.assertEqual(flow.next_version('nightly', refs, NOW), '0.4.76-nightly.20261204')
        refs['refs/tags/v0.4.76'] = 'x' * 40
        self.assertEqual(flow.next_version('beta', refs), '0.4.77-beta.1')
        # Versions sort as numbers: 0.4.100 is after 0.4.99, beta.10 after beta.9.
        refs = {'refs/tags/v0.4.99': 'a', 'refs/tags/v0.4.100': 'b', 'refs/tags/v0.4.101-beta.9': 'c',
                'refs/tags/v0.4.101-beta.10': 'd'}
        self.assertEqual(flow.next_version('beta', refs), '0.4.101-beta.11')
        # A beta past stable+1 (0.4.81-beta.1 while 0.4.78 is stable, older betas of 0.4.79 and
        # 0.4.80 about): every channel follows the newest beta's version.
        refs = {'refs/tags/v0.4.78': 'a', 'refs/tags/v0.4.79-beta.2': 'b', 'refs/tags/v0.4.80-beta.1': 'c',
                'refs/tags/v0.4.81-beta.1': 'd'}
        self.assertEqual(flow.next_version('nightly', refs, NOW), '0.4.81-nightly.20261204')
        self.assertEqual(flow.next_version('beta', refs), '0.4.81-beta.2')
        self.assertEqual(flow.next_version('stable', refs), '0.4.81')
        self.assertEqual(flow.newest_beta(refs), '0.4.81-beta.1')


class Nightly(unittest.TestCase):
    def run_it(self, repo, **kw):
        return flow.nightly(repo, today=NOW, **kw)

    def test_first_nightly_goes(self):
        repo = Fake()
        dispatched, version, said = self.run_it(repo)
        self.assertTrue(dispatched, said)
        self.assertEqual(repo.dispatched, [('0.4.76-nightly.20261204', 'nightly', '')])

    def test_nothing_new(self):
        repo = Fake()
        repo.tags['refs/tags/nightly'] = 'n' * 40
        repo.bumps['n' * 40] = MAIN
        dispatched, _, said = self.run_it(repo)
        self.assertFalse(dispatched)
        self.assertIn('nothing new', said[-1])

    def test_a_release_commit_on_main_is_nothing_new(self):
        repo = Fake()
        repo.tags['refs/heads/main'] = BUMP
        repo.bumps[BUMP] = MAIN
        repo.tags['refs/tags/nightly'] = 'n' * 40
        repo.bumps['n' * 40] = MAIN
        self.assertFalse(self.run_it(repo)[0])
        self.assertEqual(repo.dispatched, [])

    def test_only_docs_changed(self):
        repo = Fake()
        repo.tags['refs/tags/nightly'] = 'n' * 40
        repo.changed = (2, ['docs/RELEASING.md', 'site/index.html'])
        dispatched, _, said = self.run_it(repo)
        self.assertFalse(dispatched)
        self.assertIn('none touching app code', said[-1])

    def test_a_cut_file_list_counts_as_app_code(self):
        repo = Fake()
        repo.tags['refs/tags/nightly'] = 'n' * 40
        repo.changed = (900, None)
        dispatched, _, _ = self.run_it(repo)
        self.assertTrue(dispatched)
        self.assertEqual(repo.dispatched[0][2], '')   # no notes: the nightly line, never 900 subjects

    def test_waits_for_ci_and_other_releases(self):
        repo = Fake()
        repo.ci = set()
        dispatched, _, said = self.run_it(repo)
        self.assertFalse(dispatched)
        self.assertIn("CI hasn't passed", said[-1])
        repo = Fake()
        repo.going = [{'id': 5}]
        dispatched, _, said = self.run_it(repo)
        self.assertFalse(dispatched)
        self.assertIn('a release run is going', said[-1])

    def test_once_a_day_and_dry_run(self):
        repo = Fake()
        repo.feeds['nightly'] = {'version': '0.4.76-nightly.20261204'}
        self.assertFalse(self.run_it(repo)[0])
        repo = Fake()
        dispatched, version, said = self.run_it(repo, dry_run=True)
        self.assertFalse(dispatched)
        self.assertEqual(version, '0.4.76-nightly.20261204')
        self.assertEqual(repo.dispatched, [])


class Gate(unittest.TestCase):
    def gate(self, repo, beta=None, **kw):
        return flow.gate(repo, beta, now=NOW, soak_hours=24, **kw)

    def test_ready(self):
        found = self.gate(Fake())
        self.assertTrue(found['ready'], flow.show(found))
        self.assertEqual((found['beta'], found['commit'], found['tag_commit']), ('0.4.76-beta.1', S, B))
        self.assertEqual([c['name'] for c in found['checks']],
                         ['beta', 'published', 'ci', 'live', 'verify', 'long run', 'audit', 'soak', 'crashes'])
        self.assertEqual(flow.show(found)[-1], '0.4.76-beta.1 is ready for stable')

    def test_each_check_holds_it_back(self):
        cases = {
            'published': lambda r: r.feeds['beta']['platforms'].pop('windows-x86_64'),
            'ci': lambda r: r.ci.discard(S),
            'live': lambda r: r.live.clear(),
            'soak': lambda r: r.feeds['beta'].update(pub_date='2026-12-04T03:00:00Z'),
            'crashes': lambda r: setattr(r, 'crash', (2, 1, 4)),
            'long run': lambda r: setattr(r, 'tried', None),
            'audit': lambda r: setattr(r, 'notices', (False, ['x 1.0.0 has a security notice'], [])),
        }
        for name, change in cases.items():
            repo = Fake()
            change(repo)
            found = self.gate(repo)
            self.assertEqual(failed(found), [name])
            self.assertFalse(found['ready'])
            self.assertEqual(flow.show(found)[-1], f'0.4.76-beta.1 is not ready for stable. Missing: {name}')

    def test_a_beta_without_one_of_its_platforms_is_held_back(self):
        for gone in (['linux-x86_64'], ['linux-aarch64'], ['linux-x86_64', 'linux-aarch64'], ['darwin-aarch64']):
            repo = Fake()
            for platform in gone:
                del repo.feeds['beta']['platforms'][platform]
            found = self.gate(repo)
            self.assertEqual(failed(found), ['published'])
            said = '\n'.join(flow.show(found))
            for platform in gone:
                self.assertIn(platform, said)
        # Intel's Mac build comes after the others and holds nothing back.
        repo = Fake()
        del repo.feeds['beta']['platforms']['darwin-x86_64']
        self.assertTrue(self.gate(repo)['ready'])

    def test_live_on_the_tag_counts(self):
        repo = Fake()
        repo.live = {B: 78}
        self.assertTrue(self.gate(repo)['ready'])

    def test_a_failed_verify_status(self):
        # A check someone ran and saw fail stands, whatever CI and Live said.
        repo = Fake()
        repo.statuses[B] = ('failure', 'check failed')
        self.assertEqual(failed(self.gate(repo)), ['verify'])

    def test_ci_and_live_cover_a_check_nobody_ran(self):
        repo = Fake()
        repo.statuses.clear()
        found = self.gate(repo)
        self.assertTrue(found['ready'], flow.show(found))
        self.assertIn('Live run 77', found['checks'][4]['why'])

    def test_without_ci_or_live_a_check_nobody_ran_is_missing(self):
        for name, change in {'ci': lambda r: r.ci.discard(S), 'live': lambda r: r.live.clear()}.items():
            repo = Fake()
            repo.statuses.clear()
            change(repo)
            self.assertEqual(failed(self.gate(repo)), [name, 'verify'])

    def test_the_long_run_must_have_passed(self):
        for tried in [('failed', 91, 3.0), ('going', 91, 0), ('short', 91, 2.0)]:
            repo = Fake()
            repo.tried = tried
            self.assertEqual(failed(self.gate(repo)), ['long run'], tried)

    def test_an_audit_nobody_could_ask_is_no_pass(self):
        repo = Fake()
        repo.notices = (None, ["couldn't be asked: no network"], [])
        self.assertEqual(failed(self.gate(repo)), ['audit'])

    def test_an_accepted_notice_is_said(self):
        repo = Fake()
        repo.notices = (True, ['no open security notice'], ['x 1.0.0 has a security notice (RUSTSEC-2026-0001)'])
        found = self.gate(repo)
        self.assertTrue(found['ready'])
        self.assertIn('accepted: x 1.0.0', '\n'.join(flow.show(found)))

    def test_nobody_ran_it_is_said_and_holds_nothing_back(self):
        repo = Fake()
        repo.crash = (0, 0, 0)
        found = self.gate(repo)
        self.assertTrue(found['ready'])
        self.assertIsNone(found['checks'][-1]['ok'])
        self.assertIn('0 installs ran it, so this proves nothing about real use', found['checks'][-1]['why'])

    def test_a_crash_only_sentry_has_holds_it_back(self):
        repo = Fake()
        repo.crash, repo.fatal = (0, 0, 0), 1
        found = self.gate(repo)
        self.assertEqual(failed(found), ['crashes'])
        self.assertIn('Sentry has 1 crash of it', found['checks'][-1]['why'])

    def test_no_keys_are_said_and_hold_nothing_back(self):
        repo = Fake()
        repo.crash, repo.fatal = 'no PostHog personal API key', 'no token'
        found = self.gate(repo)
        self.assertTrue(found['ready'])
        self.assertIsNone(found['checks'][-1]['ok'])
        self.assertIn('Sentry not asked: no token', found['checks'][-1]['why'])

    def test_the_crash_check_alone(self):
        repo = Fake()
        self.assertEqual(flow.crash_check(repo, '0.4.75'), (
            True, 'PostHog has no crash from the 4 installs that ran it. crash-free: 100% of installs. Sentry has no crashes of it'))
        repo.crash = (3, 2, 4)
        ok, why = flow.crash_check(repo, '0.4.75')
        self.assertFalse(ok)
        self.assertIn('3 crash reports from 2 installs', why)
        self.assertIn('crash-free: 50%', why)
        repo.crash, repo.fatal = 'PostHog answered 401', 'Sentry answered 401'
        self.assertIsNone(flow.crash_check(repo, '0.4.75')[0])

    def test_feed_still_on_the_last_beta(self):
        repo = Fake()
        repo.feeds['beta']['version'] = '0.4.70-beta.1'
        self.assertEqual(failed(self.gate(repo)), ['published', 'soak'])

    def test_a_later_beta_supersedes(self):
        repo = Fake()
        repo.tags['refs/tags/v0.4.76-beta.2'] = 'c' * 40
        found = self.gate(repo, '0.4.76-beta.1')
        self.assertEqual(failed(found), ['beta'])
        self.assertIn('0.4.76-beta.2 came after', found['checks'][0]['why'])

    def test_no_beta_or_an_old_one(self):
        repo = Fake()
        del repo.tags['refs/tags/v0.4.76-beta.1']
        self.assertEqual(failed(self.gate(repo)), ['beta'])
        repo = Fake()
        repo.tags['refs/tags/v0.4.76'] = 'x' * 40
        self.assertIn('no beta of 0.4.77', self.gate(repo)['checks'][0]['why'])
        self.assertIn('already released', self.gate(repo, '0.4.76-beta.1')['checks'][0]['why'])


class OddTexts(unittest.TestCase):
    """Repo.odd_texts on what GitHub's API says of the runs."""

    def ask(self, *runs):
        """Each run: (status, [(step's name, conclusion, minutes)])."""
        repo = flow.Repo('dokyit/Trek')

        def api(path):
            if 'odd-texts.yml' in path:
                if f'head_sha={B}' in path:
                    return {'workflow_runs': []}
                return {'workflow_runs': [{'id': n, 'status': status} for n, (status, _) in enumerate(runs)]}
            self.assertIn('filter=all', path)
            steps = runs[int(path.split('/runs/')[1].split('/')[0])][1]
            return {'jobs': [{'steps': [{
                'name': name, 'conclusion': end, 'started_at': '2026-12-03T03:00:00Z',
                'completed_at': f'2026-12-03T03:{minutes:02}:00Z'} for name, end, minutes in steps]}]}
        repo.api = api
        found = repo.odd_texts([S, B])
        return found and (found[0], found[1], round(found[2]))

    def test_each_end(self):
        self.assertIsNone(self.ask())
        self.assertEqual(self.ask(('completed', [('Build', 'success', 9), ('Try texts', 'success', 12)])), ('passed', 0, 12))
        self.assertEqual(self.ask(('completed', [('Try texts', 'success', 2)])), ('short', 0, 2))
        self.assertEqual(self.ask(('in_progress', [('Try texts', None, 0)])), ('going', 0, 0))

    def test_a_runner_that_failed_says_nothing_of_the_texts(self):
        self.assertIsNone(self.ask(('completed', [('Build', 'failure', 9), ('Try texts', 'skipped', 0)])))
        self.assertIsNone(self.ask(('completed', [('Try texts', 'cancelled', 5)])))

    def test_a_chosen_seed_proves_nothing_unless_it_fails(self):
        self.assertIsNone(self.ask(('completed', [('Try texts again', 'success', 30)])))
        self.assertEqual(self.ask(('completed', [('Try texts', 'success', 12)]), ('completed', [('Try texts again', 'failure', 1)])),
                         ('failed', 1, 1))

    def test_a_failure_stands_whatever_ran_since(self):
        self.assertEqual(self.ask(('completed', [('Try texts', 'success', 12)]), ('completed', [('Try texts', 'failure', 3)])),
                         ('failed', 1, 3))


class StableOk(unittest.TestCase):
    def ok(self, repo, commit, version='0.4.76'):
        return flow.stable_ok(repo, commit, version, now=NOW, soak_hours=24)

    def test_the_betas_commit_may_go(self):
        self.assertTrue(self.ok(Fake(), S)['ready'])

    def test_its_release_commit_too(self):
        repo = Fake()
        repo.bumps[BUMP] = S           # a resumed run, on "Release v0.4.76"
        self.assertTrue(self.ok(repo, BUMP)['ready'])

    def test_a_run_started_again_after_its_tag_was_pushed(self):
        repo = Fake()
        repo.tags['refs/tags/v0.4.76'] = BUMP
        repo.bumps[BUMP] = S
        self.assertTrue(self.ok(repo, BUMP)['ready'])
        self.assertFalse(flow.gate(repo, now=NOW, soak_hours=24)['ready'])   # nothing left to promote

    def test_main_with_more_on_it_may_not(self):
        found = self.ok(Fake(), MAIN)
        self.assertFalse(found['ready'])
        self.assertEqual(failed(found), ['same code'])

    def test_a_version_never_in_beta_may_not(self):
        found = self.ok(Fake(), S, '0.4.77')
        self.assertFalse(found['ready'])
        self.assertIn('no beta of 0.4.77', found['checks'][0]['why'])

    def test_a_beta_not_yet_soaked_may_not(self):
        repo = Fake()
        repo.feeds['beta']['pub_date'] = '2026-12-04T08:00:00Z'
        self.assertEqual(failed(self.ok(repo, S)), ['soak'])


class CiPassed(unittest.TestCase):
    """The real Repo.ci_passed against ci-gate's judge, which returns (others, linux) booleans: a pass
    once read as "never" because it was compared with the text 'yes', so no nightly went out and every
    beta and gate said CI hadn't passed."""

    def judged(self, verdict):
        repo = flow.Repo.__new__(flow.Repo)
        repo.ci, repo.cwd = None, ROOT
        repo.have = lambda commit: None
        real = flow.ci_gate.judge
        flow.ci_gate.judge = lambda commit, api, cwd=None: verdict
        try:
            return repo.ci_passed('abc123')
        finally:
            flow.ci_gate.judge = real

    def test_every_platform_passed(self):
        self.assertTrue(self.judged((True, True)))

    def test_linux_alone_failing_does_not_count(self):
        self.assertFalse(self.judged((True, False)))

    def test_nothing_but_a_plain_yes_counts(self):
        for verdict in ((True, None), (None, True), ('yes', 'yes'), (True, 'no')):
            self.assertFalse(self.judged(verdict), verdict)

    def test_macos_or_windows_failing_does_not(self):
        self.assertFalse(self.judged((False, True)))
        self.assertFalse(self.judged((False, False)))

    def test_the_gate_agrees_with_ci_gates_own_command(self):
        """0.4.81-beta.3: `ci-gate.py judge` said "yes yes" while the gate said CI hadn't passed."""
        head = subprocess.run(['git', 'rev-parse', 'HEAD'], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()

        class Api:
            def __init__(self, macos, linux):
                self.conclusion, self.linux = macos, linux

            def runs(self, sha, event=None):
                return [] if event else [{'id': 1, 'event': 'push', 'head_sha': sha, 'conclusion': self.conclusion}]

            def jobs(self, run_id):
                return [{'name': 'Test (macOS)', 'conclusion': self.conclusion}, {'name': 'Test (Linux)', 'conclusion': self.linux}]

            def pulls(self, commit):
                return []

            def record(self, run_id):
                return None

        for macos, linux, said in (('success', 'success', 'yes yes'), ('failure', 'success', 'no yes'),
                                   ('success', 'failure', 'yes no'), ('success', 'cancelled', 'yes no'),
                                   ('success', 'skipped', 'yes no'), ('failure', 'failure', 'no no')):
            api = Api(macos, linux)
            repo = flow.Repo.__new__(flow.Repo)
            repo.ci, repo.cwd, repo.have = api, ROOT, lambda commit: None
            real, out, cwd = flow.ci_gate.Gh, io.StringIO(), os.getcwd()
            flow.ci_gate.Gh = lambda slug: api
            os.chdir(ROOT)
            try:
                with contextlib.redirect_stdout(out):
                    flow.ci_gate.main(['judge', head])
            finally:
                flow.ci_gate.Gh = real
                os.chdir(cwd)
            self.assertEqual(out.getvalue().strip(), said)
            self.assertEqual(repo.ci_passed(head), said == 'yes yes')


class LivePassed(unittest.TestCase):
    """The real Repo.live_passed: a Live run counts when the checks passed on all three systems."""

    def passed(self, **ends):
        repo = flow.Repo.__new__(flow.Repo)
        repo.slug = 'dokyit/Trek'
        jobs = {'macOS': 'success', 'Windows': 'success', 'Linux': 'success', **ends}
        repo.api = lambda path: {'workflow_runs': [{'id': 7}]} if '/workflows/' in path else {
            'jobs': [{'name': f'Live ({system})', 'conclusion': end} for system, end in jobs.items() if end != 'absent']}
        return repo.live_passed([S])

    def test_each_system_has_to_have_passed(self):
        self.assertEqual(self.passed(), 7)
        for system in ('macOS', 'Windows', 'Linux'):
            for end in ('failure', 'cancelled', 'skipped', None, 'absent'):
                self.assertIsNone(self.passed(**{system: end}), (system, end))


class Promote(unittest.TestCase):
    """`agent-cli release promote`, on the stand-in."""

    def promote(self, repo, version=None, untested=True):
        real = cli.release_flow
        cli.release_flow = lambda: (flow, repo)
        try:
            return cli.release_promote(argparse.Namespace(version=version, untested=untested))
        finally:
            cli.release_flow = real

    def test_untested_follows_the_named_beta(self):
        # 0.4.78 stable, betas of 0.4.81 out, not soaked: 0.4.79 was once the answer.
        repo = Fake()
        repo.tags = {'refs/heads/main': MAIN, 'refs/tags/v0.4.78': OLD, 'refs/tags/v0.4.80-beta.1': OLD,
                     'refs/tags/v0.4.81-beta.2': OLD, 'refs/tags/v0.4.81-beta.3': B}
        for named, core in (('0.4.81-beta.3', '0.4.81'), ('v0.4.81-beta.3', '0.4.81'), (None, '0.4.81'),
                            # An older version's beta, not the newest's version.
                            ('0.4.80-beta.1', '0.4.80')):
            found = self.promote(repo, named)
            self.assertTrue(found['untested'])
            self.assertEqual(found['version'], core)
            self.assertIn(f'-f version={core} -f channel=stable -f skip_beta_check=true', found['commands'][-1])

    def test_untested_refuses_a_version_it_cant_release(self):
        repo = Fake()
        repo.tags['refs/tags/v0.4.75-beta.1'] = OLD
        for named, why in (('0.4.75-beta.1', 'already released'), ('0.4.76-beta.9', 'no tag'), ('0.4.76', 'not a beta version')):
            with self.assertRaisesRegex(RuntimeError, why):
                self.promote(repo, named)

    def test_a_ready_beta_goes_as_its_own_version(self):
        real = flow.hours_since
        flow.hours_since = lambda stamp, now=None: 30
        try:
            found = self.promote(Fake(), '0.4.76-beta.1', untested=False)
        finally:
            flow.hours_since = real
        self.assertEqual((found['version'], found['commit'], found['untested']), ('0.4.76', S, False))


class Verify(unittest.TestCase):
    """`release verify` records how a check that ran went, so a failure holds the gate."""

    def verify(self, rc):
        repo, posted, ran = Fake(), [], []
        real = cli.release_flow, cli.git, cli.run, cli.subprocess.run

        def check(cmd, **kw):
            ran.append(cmd)
            return subprocess.CompletedProcess(cmd, rc)

        def post(cmd, **kw):
            posted.append(next(a for a in cmd if a.startswith('state=')))
            return 0, ''

        cli.release_flow = lambda: (flow, repo)
        cli.git = lambda *a: B if a[0] == 'rev-parse' else ''
        cli.run, cli.subprocess.run = post, check
        try:
            with contextlib.redirect_stderr(io.StringIO()):
                cli.release_verify(argparse.Namespace(version=None, dry_run=False))
            said = ''
        except cli.CliError as e:
            said = str(e)
        finally:
            cli.release_flow, cli.git, cli.run, cli.subprocess.run = real
        self.assertEqual(ran[0][-2:], ['check', '--all'])
        return posted, said

    def test_a_pass_and_a_failure_are_recorded(self):
        self.assertEqual(self.verify(0)[0], ['state=success'])
        posted, said = self.verify(3)
        self.assertEqual(posted, ['state=failure'])
        self.assertIn('holds the beta back', said)

    def test_a_check_that_never_ran_records_nothing(self):
        # A busy lock or a full disk (1), an argument trek-dev doesn't know (2), an interrupt (130).
        for rc in (1, 2, 130, -9):
            self.assertEqual(self.verify(rc)[0], [], rc)


class Outdated(unittest.TestCase):
    """0.4.81-beta.3's wrong answers came from a checkout nine days behind main, from before both were fixed."""

    def test_beta_gate_and_promote_refuse(self):
        repo = Fake()
        repo.missing = ['7b1894be Release flow: read the verdict']
        real = cli.release_flow
        cli.release_flow = lambda: (flow, repo)
        try:
            for action in (cli.release_beta, cli.release_gate, cli.release_promote):
                with self.assertRaisesRegex(cli.CliError, 'behind main.*7b1894be'):
                    action(argparse.Namespace(version=None, untested=True))
        finally:
            cli.release_flow = real

    def test_only_mains_changes_to_the_tools_count(self):
        with tempfile.TemporaryDirectory() as tmp:
            def git(where, *args):
                return subprocess.run(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false',
                                       *args], cwd=where, check=True, capture_output=True, text=True).stdout.strip()

            def commit(where, path, text):
                os.makedirs(os.path.dirname(os.path.join(where, path)), exist_ok=True)
                with open(os.path.join(where, path), 'w', encoding='utf-8') as f:
                    f.write(text)
                git(where, 'add', '.')
                git(where, 'commit', '-qm', f'{path}: {text}')
                return git(where, 'rev-parse', 'HEAD')

            origin, here = os.path.join(tmp, 'origin'), os.path.join(tmp, 'here')
            os.mkdir(origin)
            git(origin, 'init', '-q', '-b', 'main')
            commit(origin, 'script/ci-gate.py', 'one')
            git(tmp, 'clone', '-q', origin, here)
            repo = flow.Repo('dokyit/Trek', cwd=here)

            def why():
                return flow.outdated(repo, repo.refs())

            self.assertIsNone(why())
            commit(here, 'script/release-flow.py', 'a branch that edits the tools')
            commit(origin, 'docs/a.md', 'main moved on, the tools did not')
            self.assertIsNone(why())
            # The same in a shallow clone, with more commits since than the flow fetches by itself.
            shallow = os.path.join(tmp, 'shallow')
            git(tmp, 'clone', '-q', '--depth', '1', f'file://{origin}', shallow)
            for n in range(5):
                commit(origin, 'docs/a.md', f'more {n}')
            in_shallow = flow.Repo('dokyit/Trek', cwd=shallow)
            self.assertIsNone(flow.outdated(in_shallow, in_shallow.refs()))
            commit(origin, 'script/ci-gate.py', 'two')
            self.assertIn('1 commit that changed them', flow.outdated(in_shallow, in_shallow.refs()))
            self.assertIn('1 commit that changed them', why())
            self.assertIn('script/ci-gate.py: two', why())


if __name__ == '__main__':
    unittest.main()

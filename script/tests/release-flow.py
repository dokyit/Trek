#!/usr/bin/env python3
"""Tests for script/release-flow.py: the next version of each channel, when a nightly is
dispatched, and the gate a beta passes before it becomes the stable release. Git and GitHub are a
stand-in.

    python3 script/tests/release-flow.py
"""
import datetime
import importlib.machinery
import importlib.util
import os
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
                               'platforms': {'darwin-aarch64': {}, 'darwin-x86_64': {}, 'windows-x86_64': {}}}}
        self.ci = {S, MAIN}
        self.live = {S: 77}
        self.statuses = {B: ('success', 'check passed')}
        self.crash = (0, 0, 4)
        self.going = []
        self.changed = (3, ['crates/trek-app/src/main.rs'])
        self.dispatched = []

    def refs(self):
        return dict(self.tags)

    def settled(self, commit):
        return self.bumps.get(commit, commit)

    def manifest(self, channel):
        return self.feeds.get(channel)

    def compare(self, base, head):
        return self.changed

    def app_code(self, files):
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
                         ['beta', 'published', 'ci', 'live', 'verify', 'soak', 'crashes'])

    def test_each_check_holds_it_back(self):
        cases = {
            'published': lambda r: r.feeds['beta']['platforms'].pop('windows-x86_64'),
            'ci': lambda r: r.ci.discard(S),
            'live': lambda r: r.live.clear(),
            'verify': lambda r: r.statuses.clear(),
            'soak': lambda r: r.feeds['beta'].update(pub_date='2026-12-04T03:00:00Z'),
            'crashes': lambda r: setattr(r, 'crash', (2, 1, 4)),
        }
        for name, change in cases.items():
            repo = Fake()
            change(repo)
            found = self.gate(repo)
            self.assertEqual(failed(found), [name])
            self.assertFalse(found['ready'])

    def test_live_on_the_tag_counts(self):
        repo = Fake()
        repo.live = {B: 78}
        self.assertTrue(self.gate(repo)['ready'])

    def test_a_failed_verify_status(self):
        repo = Fake()
        repo.statuses[B] = ('failure', 'check failed')
        self.assertEqual(failed(self.gate(repo)), ['verify'])

    def test_no_posthog_key_leaves_the_age(self):
        repo = Fake()
        repo.crash = 'no PostHog personal API key'
        found = self.gate(repo)
        self.assertTrue(found['ready'])
        self.assertIsNone(found['checks'][-1]['ok'])

    def test_the_crash_check_alone(self):
        repo = Fake()
        self.assertEqual(flow.crash_check(repo, '0.4.75'), (True, 'no crash reports from the 4 installs that ran 0.4.75 (PostHog asked)'))
        repo.crash = (3, 2, 4)
        ok, why = flow.crash_check(repo, '0.4.75')
        self.assertFalse(ok)
        self.assertIn('3 crash reports from 2 of the 4 installs', why)
        repo.crash = 'PostHog answered 401'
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

    def test_macos_and_windows_passed(self):
        self.assertTrue(self.judged((True, True)))

    def test_linux_alone_failing_still_counts(self):
        self.assertTrue(self.judged((True, False)))

    def test_macos_or_windows_failing_does_not(self):
        self.assertFalse(self.judged((False, True)))
        self.assertFalse(self.judged((False, False)))


if __name__ == '__main__':
    unittest.main()

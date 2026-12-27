#!/usr/bin/env python3
"""Trek's release flow: nightly from main, beta for a batch, stable only from a tested beta
(docs/RELEASING.md, "Nightly, beta, then stable").

    python3 script/release-flow.py next beta|nightly|stable
        The next version of that channel: stable is the latest stable release's patch plus one;
        beta is that with -beta.N (N after the betas it already has); nightly that with
        -nightly.<today, UTC>.
    python3 script/release-flow.py nightly [--dry-run]
        For .github/workflows/nightly.yml: dispatch a nightly release of main, or say why not.
        Nothing is dispatched when main has no app code the last nightly lacks, when CI hasn't
        passed on main's head, when a release run is going (its jobs would queue behind this
        one's, and a stable one pushes to main), or when today's nightly is out. --dry-run
        decides and dispatches nothing.
    python3 script/release-flow.py gate [BETA] [--json]
        Is BETA (0.4.76-beta.2; default: the newest beta of the next stable version) ready to become the stable release?
        Exit 0 when every check passed, 1 when one failed. The checks:
          beta       it is the newest beta of its version, and its tag is only the version bump
                     of a commit (the commit a stable release must be built from)
          published  the beta feed carries it, for Apple silicon, Windows and Linux (x86_64 and Arm)
          ci         CI passed on that commit, on macOS, Windows and Linux (script/ci-gate.py)
          live       the live checks passed on it, on macOS, Windows and Linux
          verify     what verify-trek's `check` proves has been proved: CI's full suite and a Live
                     run passed on it (the two checks above), or `./bin/agent-cli release verify`
                     recorded a pass as the commit status "verify-trek" on the beta's tag. A
                     recorded failure there holds it back whatever else passed
          long run   a run of odd-texts.yml tried random texts on it for 10 minutes or more and
                     nothing stopped Trek. One that failed holds it back whatever ran since
          audit      none of its dependencies has a security notice, asked now (script/audit.py)
          soak       it has been out for TREK_BETA_SOAK_HOURS (default 24)
          crashes    neither PostHog nor Sentry has a crash of this beta. Each is skipped, and said
                     so, without its key. How many installs ran the beta is said, not asked for
    python3 script/release-flow.py crashes [VERSION] [--json]
        The gate's crash check alone, of any version (default: the latest stable release): how
        many crashes PostHog and Sentry have of it, and how many installs ran it. Exit 0 with
        none, 1 with some, 2 when that says nothing (nobody ran it, or neither could be asked).
    python3 script/release-flow.py stable-ok COMMIT VERSION [--json]
        For the release workflow: may COMMIT be released as stable VERSION? Only when the newest
        beta of VERSION was built from COMMIT's code and passes the gate above.

Environment: GITHUB_REPOSITORY (default dokyit/Trek); `gh` with a token that reads actions,
contents, pull requests and commit statuses; TREK_BETA_SOAK_HOURS; for the crash check
TREK_POSTHOG_PERSONAL_KEY (phx_…; the project key in the app can only add events),
TREK_POSTHOG_PROJECT (default @current) and TREK_POSTHOG_HOST (the ingest host the app uses,
default https://us.i.posthog.com), and TREK_SENTRY_READ_TOKEN (one that reads events; the
workflow's own SENTRY_AUTH_TOKEN can only add releases); TREK_ACCEPTED_ADVISORIES. Tests: python3 script/tests/release-flow.py.
"""
import datetime
import importlib.util
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIVE_JOBS = ('Live (macOS)', 'Live (Windows)', 'Live (Linux)')
NEEDED_PLATFORMS = ('darwin-aarch64', 'windows-x86_64', 'linux-x86_64', 'linux-aarch64')
VERIFY_CONTEXT = 'verify-trek'
# The step of odd-texts.yml that tries the texts, and how long it has to have gone on for. A run
# from a chosen seed has " again" after it: it can fail a release, not pass one.
ODD_TEXTS_STEP = 'Try texts'
ODD_TEXTS_MINUTES = 10
SENTRY = 'https://us.sentry.io/api/0/organizations/toby-dok/events/'
SENTRY_PROJECT = '4512552640708608'
# What answers `agent-cli release beta|gate|promote`: a checkout whose copy of these is behind main's
# may answer wrongly (outdated()).
TOOLS = ('bin/agent-cli', 'script/release-flow.py', 'script/ci-gate.py', 'script/live-plan.py', 'script/audit.py',
         'script/lib/release-finish.sh', 'script/lib/notes.sh')
STABLE = re.compile(r'v(\d+)\.(\d+)\.(\d+)')
BETA = re.compile(r'v(\d+\.\d+\.\d+)-beta\.(\d+)')


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(ROOT, 'script', file))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


ci_gate = load('ci_gate', 'ci-gate.py')
live_plan = load('live_plan', 'live-plan.py')
audit = load('audit', 'audit.py')


def log(*parts):
    if os.environ.get('TREK_GATE_LOG', '1') != '0':
        print(*parts, file=sys.stderr)


class Repo:
    """What the flow reads and does: git here, GitHub through `gh`. The tests stand in for it."""

    def __init__(self, slug, cwd=ROOT):
        self.slug = slug
        self.cwd = cwd
        self.ci = ci_gate.Gh(slug)

    def git(self, *args, check=True):
        p = subprocess.run(['git', *args], cwd=self.cwd, capture_output=True, text=True)
        if check and p.returncode != 0:
            raise RuntimeError(f'git {" ".join(args)}: {p.stderr.strip()}')
        return p.stdout.strip() if p.returncode == 0 else None

    def api(self, path):
        return json.loads(subprocess.run(['gh', 'api', path], check=True, capture_output=True).stdout)

    def refs(self):
        """origin's main and tags, as {ref: commit} (an annotated tag peeled to its commit)."""
        out = {}
        for line in self.git('ls-remote', 'origin', 'refs/heads/main', 'refs/tags/*').splitlines():
            sha, ref = line.split('\t')
            if ref.endswith('^{}'):
                out[ref[:-3]] = sha
            else:
                out.setdefault(ref, sha)
        return out

    def have(self, commit):
        """<commit> and its parents, fetched when they aren't here (two deep in a shallow clone)."""
        if self.git('cat-file', '-e', f'{commit}^{{commit}}', check=False) is not None and all(
                self.git('cat-file', '-e', f'{p}^{{commit}}', check=False) is not None
                for p in self.git('rev-list', '--parents', '-n', '1', commit).split()[1:]):
            return
        shallow = self.git('rev-parse', '--is-shallow-repository') == 'true'
        self.git('fetch', '-q', '--no-tags', *(['--depth', '3'] if shallow else []), 'origin', commit)

    def lacks(self, head, paths):
        """The commits of <head>, newest first, that changed <paths> and aren't in this checkout."""
        # A shallow clone's oldest commit looks like one that added every file: all of it, then.
        if self.git('rev-parse', '--is-shallow-repository') == 'true':
            self.git('fetch', '-q', '--no-tags', '--unshallow', 'origin', head)
        self.have(head)
        return self.git('log', '--format=%h %s', f'HEAD..{head}', '--', *paths).splitlines()

    def settled(self, commit):
        """The commit whose code <commit> is, version aside (script/lib/release-finish.sh)."""
        self.have(commit)
        return subprocess.run([os.path.join(ROOT, 'script', 'lib', 'release-finish.sh'), 'settled', commit],
                              cwd=self.cwd, check=True, capture_output=True, text=True).stdout.strip()

    def manifest(self, channel):
        """The channel's feed (<channel>.json on its prerelease), or None."""
        p = subprocess.run(['gh', 'release', 'download', channel, '--repo', self.slug, '--pattern', f'{channel}.json',
                            '--output', '-'], capture_output=True)
        try:
            return json.loads(p.stdout) if p.returncode == 0 else None
        except ValueError:
            return None

    def compare(self, base, head):
        """(commits, files) from base to head; files is None when GitHub's list was cut short."""
        d = self.api(f'repos/{self.slug}/compare/{base}...{head}?per_page=1')
        files = [f['filename'] for f in d.get('files', [])] + [f['previous_filename'] for f in d.get('files', [])
                                                              if f.get('previous_filename')]
        return d.get('total_commits', 0), (None if len(d.get('files', [])) >= 300 else files)

    def app_code(self, files, commit):
        """Whether <files> are app code, the test-only rule reading them as <commit> has them
        (main may have moved since this checkout was made)."""
        return live_plan.app_code(files, self.cwd, live_plan.Commit(self.cwd, commit))

    def ci_passed(self, commit):
        """Whether CI passed on <commit>'s code on macOS and Windows and on Linux, as the release workflow
        requires. judge() returns booleans; its CLI prints yes/no."""
        self.have(commit)
        others, linux = ci_gate.judge(commit, self.ci, cwd=self.cwd)
        return others is True and linux is True

    def release_runs_going(self):
        runs = self.api(f'repos/{self.slug}/actions/workflows/release.yml/runs?per_page=20')['workflow_runs']
        return [r for r in runs if r.get('status') != 'completed']

    def live_passed(self, commits):
        """The id of a Live run of one of the commits that passed on every platform, or None."""
        for sha in commits:
            runs = self.api(f'repos/{self.slug}/actions/workflows/live.yml/runs?head_sha={sha}&status=completed&per_page=20')
            for run in runs['workflow_runs']:
                jobs = {j['name']: j.get('conclusion')
                        for j in self.api(f'repos/{self.slug}/actions/runs/{run["id"]}/jobs?per_page=100')['jobs']}
                if all(jobs.get(name) == 'success' for name in LIVE_JOBS):
                    return run['id']
        return None

    def odd_texts(self, commits):
        """The long run of random texts on one of the commits, as (what, run id, minutes): what is
        'failed' (a text stopped Trek, or held it: that stands whatever ran since), 'passed',
        'short' or 'going'. None without one."""
        found = {}
        for sha in commits:
            runs = self.api(f'repos/{self.slug}/actions/workflows/odd-texts.yml/runs?head_sha={sha}&per_page=50')
            for run in runs['workflow_runs']:
                if run.get('status') != 'completed':
                    found.setdefault('going', (run['id'], 0))
                # Every attempt: one run again after a failure would hide it.
                for job in self.api(f'repos/{self.slug}/actions/runs/{run["id"]}/jobs?filter=all&per_page=100')['jobs']:
                    for step in job.get('steps') or []:
                        ends = {ODD_TEXTS_STEP: ('success', 'failure'), ODD_TEXTS_STEP + ' again': ('failure',)}
                        if step.get('conclusion') not in ends.get(step.get('name'), ()):
                            continue
                        minutes = 60 * (hours_since(step['started_at']) - hours_since(step['completed_at']))
                        what = ('failed' if step['conclusion'] == 'failure' else
                                'passed' if minutes >= ODD_TEXTS_MINUTES else 'short')
                        found.setdefault(what, (run['id'], minutes))
        return next(((what, *found[what]) for what in ('failed', 'passed', 'going', 'short') if what in found), None)

    def audit(self, commit):
        """script/audit.py's answer for <commit>: (ok, lines, accepted lines)."""
        self.have(commit)
        return audit.audit(audit.lock_of(commit, self.cwd), audit.accepted(os.environ.get('TREK_ACCEPTED_ADVISORIES')))

    def status(self, commit, context):
        """The newest commit status of that context on <commit>: (state, description) or None."""
        for s in self.api(f'repos/{self.slug}/commits/{commit}/statuses?per_page=100'):
            if s.get('context') == context:
                return s.get('state'), s.get('description') or ''
        return None

    def crashes(self, version):
        """(crash events, installs that crashed, installs that ran it) for <version> from PostHog,
        or a string saying why it can't be asked."""
        key = os.environ.get('TREK_POSTHOG_PERSONAL_KEY', '').strip()
        if not key:
            return 'no PostHog personal API key (TREK_POSTHOG_PERSONAL_KEY)'
        if not re.fullmatch(r'[0-9A-Za-z.+-]+', version):
            return f'{version} is not a version'
        ingest = os.environ.get('TREK_POSTHOG_HOST') or 'https://us.i.posthog.com'
        host = ingest.replace('.i.posthog.com', '.posthog.com').rstrip('/')
        project = os.environ.get('TREK_POSTHOG_PROJECT') or '@current'
        hogql = ("SELECT countIf(event = '$exception' AND properties.crashed_version = '{v}'), "
                 "uniqIf(distinct_id, event = '$exception' AND properties.crashed_version = '{v}'), "
                 "uniqIf(distinct_id, properties.$app_version = '{v}') FROM events "
                 "WHERE timestamp > now() - INTERVAL 60 DAY").format(v=version)
        req = urllib.request.Request(f'{host}/api/projects/{project}/query/', method='POST',
                                     data=json.dumps({'query': {'kind': 'HogQLQuery', 'query': hogql}}).encode(),
                                     headers={'Authorization': f'Bearer {key}', 'Content-Type': 'application/json'})
        try:
            with urllib.request.urlopen(req, timeout=40) as r:
                row = (json.loads(r.read().decode()).get('results') or [[0, 0, 0]])[0]
        except urllib.error.HTTPError as e:
            return f'PostHog answered {e.code} ({host}, project {project})'
        except (urllib.error.URLError, OSError, ValueError) as e:
            return f'PostHog: {e}'
        return int(row[0]), int(row[1]), int(row[2])

    def sentry(self, version):
        """How many crashes of <version> Sentry has, or a string saying why it can't be asked. It has
        some PostHog never gets: a crash while quitting, or one with no next launch to report it."""
        token = os.environ.get('TREK_SENTRY_READ_TOKEN', '').strip()
        if not token:
            return 'no token that reads events (TREK_SENTRY_READ_TOKEN)'
        if not re.fullmatch(r'[0-9A-Za-z.+-]+', version):
            return f'{version} is not a version'
        # A crash is a fatal event (a panic, a signal); "error" is one Trek went on from.
        query = urllib.parse.urlencode({'dataset': 'errors', 'field': 'count()', 'project': SENTRY_PROJECT,
                                        'statsPeriod': '90d', 'query': f'release:{version} level:fatal'})
        req = urllib.request.Request(f'{SENTRY}?{query}', headers={'Authorization': f'Bearer {token}'})
        try:
            with urllib.request.urlopen(req, timeout=40) as r:
                return int(json.loads(r.read().decode())['data'][0]['count()'])
        except urllib.error.HTTPError as e:
            return f'Sentry answered {e.code}'
        except (urllib.error.URLError, OSError, ValueError, LookupError, TypeError) as e:
            return f'Sentry: {e!r}'

    def dispatch(self, version, channel, notes=''):
        cmd = ['gh', 'workflow', 'run', 'release.yml', '--repo', self.slug, '--ref', 'main',
               '-f', f'version={version}', '-f', f'channel={channel}']
        if notes:
            cmd += ['-f', f'notes={notes}']
        subprocess.run(cmd, check=True)


def stable_versions(refs):
    out = []
    for ref in refs:
        m = STABLE.fullmatch(ref.rsplit('/', 1)[-1])
        if m and ref.startswith('refs/tags/'):
            out.append(tuple(int(x) for x in m.groups()))
    return sorted(out)


def betas(refs, core=None):
    """[(core, n, commit)] of the beta tags, oldest first; of one version when core is given."""
    out = []
    for ref, sha in refs.items():
        m = BETA.fullmatch(ref.rsplit('/', 1)[-1])
        if m and ref.startswith('refs/tags/') and core in (None, m.group(1)):
            out.append((m.group(1), int(m.group(2)), sha))
    return sorted(out, key=lambda b: (tuple(int(x) for x in b[0].split('.')), b[1]))


def next_version(channel, refs, today=None):
    stable = stable_versions(refs)
    if not stable:
        raise RuntimeError('origin has no stable release tag (v1.2.3)')
    a, b, c = stable[-1]
    # The version being readied: stable+1, or a later one a beta is already out for (0.4.81-beta.1
    # while 0.4.78 is stable). Every channel follows it: a beta or nightly must sort after every
    # beta, or release.sh refuses it, and that beta's commit is the one a promotion releases.
    nxt = (a, b, c + 1)
    cores = [tuple(int(x) for x in v[0].split('.')) for v in betas(refs)]
    if cores and max(cores) > nxt:
        nxt = max(cores)
    core = '.'.join(map(str, nxt))
    if channel == 'stable':
        return core
    if channel == 'beta':
        mine = betas(refs, core)
        return f'{core}-beta.{(mine[-1][1] if mine else 0) + 1}'
    today = today or datetime.datetime.now(datetime.timezone.utc)
    return f'{core}-nightly.{today:%Y%m%d}'


def newest_beta(refs):
    """The newest beta of the next stable version, or None: the one a gate or a promotion means."""
    mine = betas(refs, next_version('stable', refs))
    return f'{mine[-1][0]}-beta.{mine[-1][1]}' if mine else None


def untested_version(refs, beta=None):
    """The stable version `release promote --untested` releases: the named beta's, or the next one."""
    if beta is None:
        return next_version('stable', refs)
    beta = beta.removeprefix('v')
    m = BETA.fullmatch('v' + beta)
    if not m:
        raise RuntimeError(f'{beta} is not a beta version (1.2.3-beta.N)')
    if f'refs/tags/v{beta}' not in refs:
        raise RuntimeError(f'origin has no tag v{beta}')
    core = m.group(1)
    if tuple(int(x) for x in core.split('.')) <= (stable_versions(refs) or [(0, 0, 0)])[-1]:
        raise RuntimeError(f'{core} (or a later version) is already released as stable')
    return core


def outdated(repo, refs):
    """Why this checkout's release tools can't be trusted to answer, or None: main has changed them
    since. (A checkout from before two fixes once failed a beta whose CI had passed, and named a
    version three betas old.) Changes of this checkout's own don't count."""
    missing = repo.lacks(refs['refs/heads/main'], TOOLS)
    if not missing:
        return None
    return (f"this checkout's release tools are behind main's, so their answer could be wrong: it lacks {len(missing)} "
            f'commit{"" if len(missing) == 1 else "s"} that changed them (newest: {missing[0]}). '
            'Run this from an up-to-date checkout of main (git pull --ff-only, or '
            'git fetch origin && git worktree add --detach ../trek-main origin/main)')


def nightly(repo, dry_run=False, today=None):
    """(dispatched, version or None, lines saying what was found)."""
    refs = repo.refs()
    head = refs.get('refs/heads/main')
    if not head:
        return False, None, ["origin has no main"]
    code = repo.settled(head)
    said = [f'main is at {head[:8]}' + ('' if code == head else f', which is {code[:8]} with only the version changed')]
    last = refs.get('refs/tags/nightly')
    if last:
        built = repo.settled(last)
        if built == code:
            return False, None, said + [f'the last nightly was built from {built[:8]} too: nothing new']
        commits, files = repo.compare(built, code)
        if files is not None and not repo.app_code(files, code):
            return False, None, said + [f'{commits} commits since the last nightly ({built[:8]}), none touching app code: nothing to ship']
        said.append(f'{commits} commits since the last nightly ({built[:8]})')
    else:
        said.append('no nightly yet')
    going = repo.release_runs_going()
    if going:
        return False, None, said + [f'a release run is going ({", ".join(str(r["id"]) for r in going)}): not adding another; tomorrow']
    if not repo.ci_passed(code):
        return False, None, said + [f"CI hasn't passed on {code[:8]} (still running, or failed): no nightly of it"]
    said.append(f'CI passed on {code[:8]}')
    version = next_version('nightly', refs, today)
    current = (repo.manifest('nightly') or {}).get('version')
    if current == version:
        return False, None, said + [f"today's nightly, {version}, is out already"]
    if dry_run:
        return False, version, said + [f'dry run: would dispatch release.yml for {version} (nightly)']
    # No notes: a nightly gets script/lib/notes.sh's nightly line, never the commit subjects.
    repo.dispatch(version, 'nightly')
    return True, version, said + [f'dispatched release.yml for {version} (nightly)']


def hours_since(stamp, now=None):
    then = datetime.datetime.strptime(stamp, '%Y-%m-%dT%H:%M:%SZ').replace(tzinfo=datetime.timezone.utc)
    return ((now or datetime.datetime.now(datetime.timezone.utc)) - then).total_seconds() / 3600


def gate(repo, beta=None, now=None, soak_hours=None, resuming=False):
    """The checks of a beta, as {'beta', 'commit', 'tag_commit', 'ready', 'checks': [{name, ok, why}]};
    ok is True, False or None (couldn't be asked: doesn't fail the gate, and says so)."""
    if soak_hours is None:
        soak_hours = float(os.environ.get('TREK_BETA_SOAK_HOURS') or 24)
    refs = repo.refs()
    checks = []
    out = {'beta': beta, 'commit': None, 'tag_commit': None, 'ready': False, 'checks': checks, 'soak_hours': soak_hours}

    def check(name, ok, why):
        checks.append({'name': name, 'ok': ok, 'why': why})
        return ok

    def done():
        out['ready'] = all(c['ok'] is not False for c in checks)
        return out

    if beta is None:
        beta = newest_beta(refs)
        if not beta:
            check('beta', False, f"no beta of {next_version('stable', refs)} has been released: cut one first (./bin/agent-cli release beta)")
            return done()
        out['beta'] = beta
    m = BETA.fullmatch('v' + beta.lstrip('v'))
    if not m:
        check('beta', False, f'{beta} is not a beta version (1.2.3-beta.N)')
        return done()
    beta = out['beta'] = beta.lstrip('v')
    core, n = m.group(1), int(m.group(2))
    mine = betas(refs, core)
    tag_commit = next((sha for _, k, sha in mine if k == n), None)
    if not tag_commit:
        check('beta', False, f'origin has no tag v{beta}')
        return done()
    if mine[-1][1] != n:
        check('beta', False, f'{core}-beta.{mine[-1][1]} came after {beta}: it is the one to promote')
        return done()
    # (Resuming: a stable run started again after its tag was pushed is still this release.)
    released = [v for v in stable_versions(refs) if not (resuming and '.'.join(map(str, v)) == core)]
    if tuple(int(x) for x in core.split('.')) <= (released or [(0, 0, 0)])[-1]:
        check('beta', False, f'{core} (or a later version) is already released as stable')
        return done()
    commit = repo.settled(tag_commit)
    out['commit'], out['tag_commit'] = commit, tag_commit
    check('beta', True, f'v{beta} ({tag_commit[:8]}) is {commit[:8]} with only the version changed, and the newest beta of {core}')

    feed = repo.manifest('beta') or {}
    platforms = sorted(feed.get('platforms') or {})
    missing = [p for p in NEEDED_PLATFORMS if p not in platforms]
    if feed.get('version') != beta:
        check('published', False, f"the beta feed carries {feed.get('version') or 'nothing'}, not {beta}: its release run hasn't published (or failed)")
    elif missing:
        check('published', False, f"the beta feed has no {' or '.join(missing)} build of {beta} yet")
    else:
        check('published', True, f"the beta feed carries {beta} for {', '.join(platforms)}")

    ci = check('ci', *((True, f'CI passed on {commit[:8]}') if repo.ci_passed(commit)
                       else (False, f"CI hasn't passed on {commit[:8]}")))

    live = repo.live_passed([commit, tag_commit])
    check('live', *((True, f'the live checks passed on macOS, Windows and Linux (run {live})') if live else
                    (False, f'no Live run passed on {commit[:8]} or v{beta}: gh workflow run live.yml --ref v{beta}')))

    # What `trek-dev check` does: the workspace's tests (CI's full suite: ci_passed takes no partial
    # run), then the app built and opened on a Mac (Live). A check someone ran and saw fail stands.
    verified = repo.status(tag_commit, VERIFY_CONTEXT)
    again = f'in a checkout of v{beta}, ./bin/agent-cli release verify'
    if verified and verified[0] == 'success':
        check('verify', True, f"verify-trek's check passed on v{beta}: {verified[1]}".rstrip(': '))
    elif verified:
        check('verify', False, f"verify-trek's check failed on v{beta}: fix it and cut a new beta, or if the failure "
                               f'was this machine\'s, run it again ({again})')
    elif ci and live:
        check('verify', True, f"covered by CI's full suite and Live run {live}, which built the app and ran it on a Mac")
    else:
        check('verify', False, f'CI and a Live run have to pass (above), or run the check: {again}')

    # Proof that asks for no users: texts nobody has tried yet, on this very code.
    tried = repo.odd_texts([commit, tag_commit])
    ask = f'gh workflow run odd-texts.yml --ref v{beta}'
    what, run, minutes = tried or (None, None, 0)
    check('long run', what == 'passed', {
        None: f'no run has tried random texts on {commit[:8]} or v{beta}: {ask}',
        'going': f'run {run} is trying random texts on it now',
        'short': f'run {run} tried random texts for {minutes:.0f} minutes, and at least {ODD_TEXTS_MINUTES} are asked: {ask}',
        'failed': f'a random text stopped Trek in run {run}: fix it and cut the next beta (its log has the seed)',
        'passed': f'random texts for {minutes:.0f} minutes, and none stopped Trek (run {run})',
    }[what])

    ok, lines, taken = repo.audit(commit)
    check('audit', ok is True, '; '.join(lines + [f'accepted: {line}' for line in taken]))

    if feed.get('version') == beta and feed.get('pub_date'):
        age = hours_since(feed['pub_date'], now)
        if age >= soak_hours:
            check('soak', True, f'out for {age:.0f} hours (at least {soak_hours:g} asked)')
        else:
            check('soak', False, f'out for {age:.1f} of {soak_hours:g} hours: ready in {soak_hours - age:.1f}')
    else:
        check('soak', False, f"{beta} isn't out yet")

    check('crashes', *crash_check(repo, beta))
    return done()


def crash_check(repo, version):
    """(ok, why) of the crashes of <version> that PostHog and Sentry know: ok is False with one, and
    None when their silence says nothing (nobody ran it, or neither could be asked)."""
    posthog, sentry = repo.crashes(version), repo.sentry(version)
    said, crashed, asked, ran = [], False, False, None
    if isinstance(posthog, str):
        said.append(f'PostHog not asked: {posthog}')
    else:
        asked, (events, hit, ran) = True, posthog
        crashed = events > 0
        if not ran:
            said.append('0 installs ran it, so this proves nothing about real use')
        elif not events:
            said.append(f'PostHog has no crash from the {ran} installs that ran it')
        if events:
            said.append(f'PostHog has {events} crash reports from {hit} installs (event $exception, crashed_version {version})')
        if ran:
            said.append(f'crash-free: {100 * max(ran - hit, 0) / ran:.0f}% of installs')
    if isinstance(sentry, str):
        said.append(f'Sentry not asked: {sentry}')
    else:
        asked = True
        crashed = crashed or sentry > 0
        said.append(f"Sentry has {sentry or 'no'} crash{'' if sentry == 1 else 'es'} of it"
                    + (f' (release:{version} level:fatal)' if sentry else ''))
    return False if crashed else True if asked and ran != 0 else None, '. '.join(said)


def stable_ok(repo, commit, version, **kw):
    """The gate for releasing <commit> as stable <version>: the newest beta of <version> must be
    that commit's code."""
    version = version.lstrip('v')
    mine = betas(repo.refs(), version)
    if not mine:
        return {'beta': None, 'commit': None, 'tag_commit': None, 'ready': False, 'checks': [{
            'name': 'beta', 'ok': False,
            'why': f'no beta of {version} was released, so nothing in it has been tested: '
                   f'./bin/agent-cli release beta, then promote it'}]}
    found = gate(repo, f'{version}-beta.{mine[-1][1]}', resuming=True, **kw)
    code = repo.settled(commit)
    if found['commit'] and found['commit'] != code:
        found['checks'].insert(1, {'name': 'same code', 'ok': False,
                                   'why': f"{code[:8]} isn't the commit {found['beta']} was built from ({found['commit'][:8]}): "
                                          f'release that commit (./bin/agent-cli release promote), or cut a beta of this one'})
        found['ready'] = False
    return found


def show(found):
    lines = []
    for c in found['checks']:
        mark = {True: 'ok  ', False: 'NO  ', None: '--  '}[c['ok']]
        lines.append(f"{mark}{c['name']:<10} {c['why']}")
    if found.get('beta'):
        missing = ', '.join(c['name'] for c in found['checks'] if c['ok'] is False)
        lines.append(f"{found['beta']} is ready for stable" if found['ready'] else
                     f"{found['beta']} is not ready for stable. Missing: {missing}")
    return lines


def main(argv):
    as_json = '--json' in argv
    dry = '--dry-run' in argv
    args = [a for a in argv if not a.startswith('--')]
    if not args or '-h' in argv or '--help' in argv:
        print(__doc__)
        return 0 if argv else 2
    repo = Repo(os.environ.get('GITHUB_REPOSITORY', 'dokyit/Trek'))
    if args[0] == 'next' and len(args) == 2 and args[1] in ('stable', 'beta', 'nightly'):
        print(next_version(args[1], repo.refs()))
        return 0
    if args[0] == 'nightly' and len(args) == 1:
        dispatched, version, said = nightly(repo, dry_run=dry)
        if as_json:
            print(json.dumps({'dispatched': dispatched, 'version': version, 'said': said}))
        else:
            print('\n'.join(said))
        return 0
    if args[0] == 'crashes' and len(args) <= 2:
        version = args[1].lstrip('v') if len(args) == 2 else '{}.{}.{}'.format(*stable_versions(repo.refs())[-1])
        ok, why = crash_check(repo, version)
        print(json.dumps({'version': version, 'ok': ok, 'why': why}) if as_json
              else f"{ {True: 'ok  ', False: 'NO  ', None: '--  '}[ok] }{'crashes':<10} {version}: {why}")
        return {True: 0, False: 1, None: 2}[ok]
    if args[0] == 'gate' and len(args) <= 2:
        found = gate(repo, args[1] if len(args) == 2 else None)
    elif args[0] == 'stable-ok' and len(args) == 3:
        found = stable_ok(repo, args[1], args[2])
    else:
        print(__doc__)
        return 2
    print(json.dumps(found) if as_json else '\n'.join(show(found)))
    return 0 if found['ready'] else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

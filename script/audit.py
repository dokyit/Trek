#!/usr/bin/env python3
"""Do Trek's dependencies have a security notice, as of now? (RustSec's advisories, by cargo-audit.)

    python3 script/audit.py [--commit REV]... [--accept RUSTSEC-2026-0001[,…]]
        Asks about the Cargo.lock of this checkout, or of each REV. Exit 0 when none has one, 1 when
        one does (a line each: which crate, which notice, which version fixes it), 2 when it
        couldn't be asked, which is no pass.

A notice can be published an hour after the last look, so this runs on every change to Cargo.lock
(ci.yml), once a day on main and on the latest stable release (nightly.yml), as a release starts and
again right before it publishes (release.yml, script/release.sh), and in the gate of the stable
release (script/release-flow.py). docs/RELEASING.md, "Security notices".

A release that must go out all the same names the notice: --accept, or TREK_ACCEPTED_ADVISORIES
(release.yml's accepted_advisories). Only those named, never all; the run's summary says which.

cargo-audit is its project's own build, pinned here by version and digest, so this takes seconds and
needs no Rust. Warnings (an unmaintained or withdrawn crate) don't count, as in `cargo audit`.
Tests: python3 script/tests/audit.py.
"""
import argparse
import hashlib
import io
import json
import os
import platform
import re
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VERSION = '0.23.0'
# GitHub's digests of the release's files (gh api repos/rustsec/rustsec/releases/tags/cargo-audit/v<version>).
BUILDS = {
    ('Darwin', 'arm64'): ('aarch64-apple-darwin', '84101204e5b8013c9a8d7251766aebdef3e7fa1a3ef040cde44d65b48b8c4056'),
    ('Darwin', 'x86_64'): ('x86_64-apple-darwin', '845ec02452dd233c292be887700ac99a38a697299423081ee0d8ea1a0c961464'),
    ('Linux', 'aarch64'): ('aarch64-unknown-linux-gnu', '00eff3158429b9629abe8748e971f29f99ee53d4cff54a25072cbb15167bdda8'),
    ('Linux', 'x86_64'): ('x86_64-unknown-linux-musl', '4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811'),
    ('Windows', 'AMD64'): ('x86_64-pc-windows-msvc', 'aafeb61206730029601a72e669a12231f8674427e6248d02f6cb382cb36d56b4'),
}
NOTICE = re.compile(r'RUSTSEC-\d{4}-\d{4}')


class NotAsked(Exception):
    """The question couldn't be put: no network, a download that isn't the pinned one."""


def accepted(text):
    """The notices named in `text`, by comma or space. Anything that isn't one's number is refused."""
    names = [n for n in re.split(r'[\s,]+', text or '') if n]
    for n in names:
        if not NOTICE.fullmatch(n):
            raise ValueError(f'{n!r} is not the number of one security notice (RUSTSEC-2026-0001)')
    return names


def cargo_audit(into):
    """The pinned cargo-audit, unpacked into <into>. Its archive is kept, and checked each time."""
    build = BUILDS.get((platform.system(), platform.machine()))
    if not build:
        raise NotAsked(f'cargo-audit has no build for {platform.system()} {platform.machine()}')
    target, digest = build
    name = f"cargo-audit-{target}-v{VERSION}.{'zip' if 'windows' in target else 'tgz'}"
    kept = os.path.join(os.environ.get('RUNNER_TEMP') or os.path.join(os.path.expanduser('~'), '.cache', 'trek'), name)
    data = open(kept, 'rb').read() if os.path.exists(kept) else b''
    if hashlib.sha256(data).hexdigest() != digest:
        url = f'https://github.com/rustsec/rustsec/releases/download/cargo-audit/v{VERSION}/{name}'
        # curl, as the workflows' other downloads: a Mac runner's Python may have no certificates.
        data = subprocess.run(['curl', '-fsSL', '--max-time', '120', url], check=True, capture_output=True).stdout
        got = hashlib.sha256(data).hexdigest()
        if got != digest:
            raise NotAsked(f'{name} is not the pinned file: its sha256 is {got}, not {digest}')
        os.makedirs(os.path.dirname(kept), exist_ok=True)
        with open(kept + f'.{os.getpid()}', 'wb') as f:
            f.write(data)
        os.replace(f.name, kept)
    program = 'cargo-audit.exe' if 'windows' in target else 'cargo-audit'
    out = os.path.join(into, program)
    if name.endswith('.zip'):
        z = zipfile.ZipFile(io.BytesIO(data))
        found = z.read(next(n for n in z.namelist() if os.path.basename(n) == program))
    else:
        t = tarfile.open(fileobj=io.BytesIO(data))
        found = t.extractfile(next(m for m in t.getmembers() if os.path.basename(m.name) == program)).read()
    with open(out, 'wb') as f:
        f.write(found)
    os.chmod(out, 0o755)
    return out


def ask(lock):
    """cargo-audit's answer about a Cargo.lock's text, with today's advisories."""
    # A folder of its own: no audit.toml that has cargo-audit pass over something.
    with tempfile.TemporaryDirectory() as tmp:
        with open(os.path.join(tmp, 'Cargo.lock'), 'w', encoding='utf-8') as f:
            f.write(lock)
        p = subprocess.run([cargo_audit(tmp), 'audit', '--json', '--file', 'Cargo.lock'], cwd=tmp,
                           capture_output=True, text=True, encoding='utf-8', timeout=180)
    try:
        answer = json.loads(p.stdout)
        answer['vulnerabilities']['list'], answer['database']['advisory-count']
    except (ValueError, KeyError, TypeError):
        raise NotAsked(f'cargo-audit ended with {p.returncode}: {(p.stderr.strip().splitlines() or ["nothing said"])[-1]}')
    if (answer.get('settings') or {}).get('ignore'):
        raise NotAsked(f"cargo-audit was told to pass over {', '.join(answer['settings']['ignore'])}")
    return answer


def notices(answer):
    """[(number, line)] of an answer: 'x 1.0.0 has a security notice (RUSTSEC-…), fixed in 1.0.1'."""
    out = []
    for v in answer['vulnerabilities']['list']:
        number, crate = v['advisory']['id'], v['package']
        fixed = [f.replace('>=', '').strip() + ' or later' if re.fullmatch(r'>=\s*[^\s,]+', f) else f
                 for f in (v.get('versions') or {}).get('patched') or []]
        out.append((number, f"{crate['name']} {crate['version']} has a security notice ({number}), "
                            + (f"fixed in {' / '.join(fixed)}" if fixed else 'with no fixed version yet')))
    return sorted(set(out))


def audit(lock, accept=(), ask=ask, tries=3, pause=10):
    """(ok, lines, accepted lines) for a Cargo.lock's text: ok is True, False, or None when it
    couldn't be asked."""
    for left in reversed(range(tries)):
        try:
            answer = ask(lock)
            break
        except (NotAsked, OSError, subprocess.SubprocessError) as e:
            if not left:
                return None, [f"couldn't be asked: {e}"], []
            time.sleep(pause)
    found = notices(answer)
    taken = [line for number, line in found if number in accept]
    open_ = [line for number, line in found if number not in accept]
    if open_:
        return False, open_, taken
    return True, [f"no open security notice in {answer['lockfile']['dependency-count']} dependencies "
                  f"({answer['database']['advisory-count']} advisories asked)"], taken


def lock_of(commit=None, cwd=ROOT):
    """The Cargo.lock of <commit>, or of this checkout."""
    if commit is None:
        with open(os.path.join(cwd, 'Cargo.lock'), encoding='utf-8') as f:
            return f.read()
    return subprocess.run(['git', 'show', f'{commit}:Cargo.lock'], cwd=cwd, check=True, capture_output=True,
                          text=True, encoding='utf-8').stdout


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--commit', action='append', metavar='REV')
    ap.add_argument('--accept', default=os.environ.get('TREK_ACCEPTED_ADVISORIES', ''), metavar='NUMBERS')
    a = ap.parse_args(argv)
    try:
        accept = accepted(a.accept)
    except ValueError as e:
        print(f'::error::{e}' if os.environ.get('GITHUB_ACTIONS') else f'audit: {e}', file=sys.stderr)
        return 2
    code, said = 0, []
    for commit in a.commit or [None]:
        ok, lines, taken = audit(lock_of(commit), accept)
        where = f'{commit}: ' if commit else ''
        said += [('' if ok else 'NO: ') + where + line for line in lines]
        said += [f'ACCEPTED for this release: {where}{line}' for line in taken]
        code = max(code, {True: 0, False: 1, None: 2}[ok])
    if code and os.environ.get('GITHUB_ACTIONS'):
        print('\n'.join(f'::error::{line[4:]}' if line.startswith('NO: ') else line for line in said))
    else:
        print('\n'.join(said))
    if os.environ.get('GITHUB_STEP_SUMMARY'):
        with open(os.environ['GITHUB_STEP_SUMMARY'], 'a', encoding='utf-8') as f:
            f.write('### Security notices\n\n' + ''.join(f'- {line}\n' for line in said) + '\n')
    return code


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

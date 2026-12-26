#!/usr/bin/env python3
"""Open a release's Linux packages before they go out: the AppImage, the .deb and the tarball that
script/release-linux.sh --build-only made for this machine's architecture.

    script/linux/headless.sh -- python3 script/linux/open-packages.py VERSION FOLDER

FOLDER is dist/release/<version>/linux-<arch>. Each package is started the way someone who
downloaded it would (the .deb installed with apt, the tarball unpacked, the AppImage run as the file
it is), on a profile of its own, and passes when Trek itself says so: with TREK_PERF=1 it logs
`perf: startup first_frame=<ms> ... version=<version>` once its main window's first frame is painted.
That line has to come, name VERSION, and be followed by a few seconds without a panic or an exit;
the trek-mcp beside it has to answer with VERSION too. A process that is only there proves nothing.

Whatever keeps a package from being checked fails it: no display, a missing package, an install
that fails, no word from Trek in time. Every package is tried, and the exit code is 0 only when all
three opened. It installs the .deb on this machine: it's for release.yml's Linux builds. Tests:
script/tests/open-packages.py.
"""
import os
import platform
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import time

KINDS = ('deb', 'AppImage', 'tarball')
DEB_ARCH = {'x86_64': 'amd64', 'aarch64': 'arm64'}
WAIT = 120  # seconds for the first frame, on a runner that draws in software
STAY = 5    # seconds it has to stay up, unharmed, after it
STARTED = re.compile(r'perf: startup first_frame=(\S+) .*?\bversion=(\S+)')
PANIC = re.compile(r'panic on thread .*')
# Set up already, as script/perf.ps1 has it: the first-run page comes before the main window and says
# nothing. No imports, and no updates (a release's AppImage replaces itself).
SETTINGS = '''[onboarding]
completed = true
version = 2

[import]
claude_code = false
codex = false
opencode = false

[updates]
auto_check = false
auto_download = false
'''


class Refused(Exception):
    """Why a package didn't pass."""


def package(kind, folder, version, arch):
    """The package's file, by the very name it's released under."""
    name = {'deb': f'trek_{version}_{DEB_ARCH.get(arch, arch)}.deb',
            'AppImage': f'Trek-{version}-linux-{arch}.AppImage',
            'tarball': f'Trek-{version}-linux-{arch}.tar.gz'}[kind]
    path = os.path.join(os.path.abspath(folder), name)
    if not os.path.isfile(path) or not os.path.getsize(path):
        raise Refused(f'there is no {name} in {folder}')
    return path


def run(*argv, cwd=None):
    done = subprocess.run(argv, cwd=cwd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors='replace', timeout=600)
    if done.returncode:
        raise Refused(f"{' '.join(argv)} failed ({done.returncode}):\n{done.stdout[-3000:]}")
    return done.stdout


def ready(kind, path, work):
    """Put the package where its user would have it: (how Trek is started, its trek-mcp)."""
    if kind == 'deb':
        root = [] if os.geteuid() == 0 else ['sudo']
        run(*root, 'apt-get', 'install', '-y', '--no-install-recommends', '--reinstall', path)
        return ['/usr/bin/trek'], '/usr/lib/trek/trek-mcp'
    if kind == 'tarball':
        with tarfile.open(path) as tar:
            # The filter, where this Python has it (3.14 wants one named).
            tar.extractall(work, **({'filter': 'tar'} if hasattr(tarfile, 'tar_filter') else {}))
        folder = os.path.join(work, os.path.basename(path).split('-linux-')[0].replace('Trek-', 'trek-', 1))
        return [os.path.join(folder, 'trek')], os.path.join(folder, 'trek-mcp')
    # A copy: the file that was signed is the one that goes out, whatever this one does.
    image = os.path.join(work, 'Trek.AppImage')
    shutil.copy(path, image)
    os.chmod(image, 0o755)
    run(image, '--appimage-extract', 'usr/bin/trek-mcp', cwd=work)
    return [image], os.path.join(work, 'squashfs-root', 'usr', 'bin', 'trek-mcp')


def logged(data):
    """All Trek has written to its log in the data folder."""
    folder, text = os.path.join(data, 'logs'), ''
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if os.path.isfile(os.path.join(folder, name)):
            with open(os.path.join(folder, name), encoding='utf-8', errors='replace') as f:
                text += f.read()
    return text


def environment(home, data):
    """This process's, with a home and a data folder of the run's own and nothing sent anywhere."""
    env = {k: v for k, v in os.environ.items()
           if k not in ('XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME', 'RUST_LOG',
                        'APPIMAGE_EXTRACT_AND_RUN') and not k.startswith('TREK_')}
    env.update(HOME=home, TREK_DATA_DIR=data, TREK_PERF='1', DO_NOT_TRACK='1')
    return env


def stop(process):
    """The program and what it started: it leads a session of its own."""
    def end(sig):
        try:
            os.killpg(process.pid, sig) if hasattr(os, 'killpg') else process.kill()
        except (ProcessLookupError, PermissionError):
            pass
    end(signal.SIGTERM)
    try:
        process.wait(10)
    except subprocess.TimeoutExpired:
        pass
    end(getattr(signal, 'SIGKILL', signal.SIGTERM))
    process.wait(10)


def opened(argv, version, work, wait=WAIT, stay=STAY):
    """Start Trek and wait for its own word that its window is up: what it said, or Refused."""
    if not (os.environ.get('DISPLAY') or os.environ.get('WAYLAND_DISPLAY')):
        raise Refused('there is no display to open a window on (script/linux/headless.sh gives one)')
    home, data = os.path.join(work, 'home'), os.path.join(work, 'data')
    os.makedirs(home)
    os.makedirs(data)
    with open(os.path.join(data, 'settings.toml'), 'w', encoding='utf-8') as f:
        f.write(SETTINGS)
    printed = os.path.join(work, 'printed.txt')

    def refuse(why):
        with open(printed, encoding='utf-8', errors='replace') as f:
            tail = (logged(data) or f.read())[-4000:].strip()
        raise Refused(f"{why}\n{tail or '(it wrote nothing)'}")

    with open(printed, 'wb') as out:
        process = subprocess.Popen(argv, cwd=home, env=environment(home, data), stdin=subprocess.DEVNULL,
                                   stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
    try:
        started, until = None, time.monotonic() + wait
        while not started:
            ended = process.poll()
            started = STARTED.search(logged(data))
            if not started and ended is not None:
                refuse(f'Trek ended ({ended}) before its window was up')
            if not started and time.monotonic() > until:
                refuse(f"Trek didn't say its window was up within {wait} seconds")
            time.sleep(0.2)
        frame, said = started.groups()
        if said != version:
            refuse(f'Trek says it is {said}, not {version}')
        until = time.monotonic() + stay
        while time.monotonic() < until:
            if process.poll() is not None:
                refuse(f'Trek ended ({process.returncode}) after its window was up')
            time.sleep(0.2)
        panic = PANIC.search(logged(data))
        if panic:
            refuse(f'Trek had a panic: {panic.group()}')
    finally:
        stop(process)
    return f'its window was up after {float(frame) / 1000:.1f} s, and it says it is {said}'


def beside(mcp, version):
    """The trek-mcp in the package runs, and is of this version."""
    said = run(mcp, '--version').strip()
    if said != f'trek-mcp {version}':
        raise Refused(f"its trek-mcp says {said!r}, not 'trek-mcp {version}'")


def check(kind, folder, version, arch, wait=WAIT, stay=STAY):
    # What Trek leaves running for a moment (its web view's helpers) may still write there.
    with tempfile.TemporaryDirectory(prefix='trek-open-', ignore_cleanup_errors=True) as work:
        argv, mcp = ready(kind, package(kind, folder, version, arch), work)
        beside(mcp, version)
        return opened(argv, version, work, wait, stay)


def main(argv):
    if len(argv) != 2 or argv[0].startswith('-'):
        print(__doc__, file=sys.stderr)
        return 2
    version, folder = argv
    passed = 0
    for kind in KINDS:
        try:
            print(f'{kind}: {check(kind, folder, version, platform.machine())}', flush=True)
            passed += 1
        except Exception as e:  # whatever it was, this package wasn't seen to open
            first, _, rest = str(e).partition('\n')
            print(f"::error::{kind}: {first or type(e).__name__}\n{rest}".rstrip(), flush=True)
    print(f'{passed} of {len(KINDS)} packages opened')
    return 0 if passed == len(KINDS) else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

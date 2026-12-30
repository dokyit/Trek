#!/usr/bin/env python3
"""Split trek-app's test targets across CI jobs.

    python3 script/ci-shard.py [--macos] SHARD COUNT    (SHARD counts from 1)

Prints the `cargo test` target options for that shard: `--test <name>` for each integration test
it runs, and `--lib --bins` in shard 1. Together the shards run every target `cargo test -p
trek-app` runs: the test targets come from `cargo metadata`, so a new tests/*.rs file lands in a
shard without anyone listing it (and `--check` fails CI if one ever didn't).

Targets go to the shard with the least work so far, heaviest first. Use Mac timings with
--macos, Windows timings (2026-10-27) otherwise. Add COMPILE for building and linking each
integration test. Targets missing from the tables count as DEFAULT.
"""
import argparse
import json
import subprocess
import sys

PACKAGE = 'trek-app'
# The unit tests in src/ (--lib --bins): the lib compiled once more as a test crate (~70 s).
UNIT = '<lib+bins>'
WEIGHTS = {
    UNIT: 60, 'long_answers': 81, 'lifecycle': 76, 'limits': 56, 'background': 54,
    'worktrees': 54, 'rewind': 51, 'flows': 50, 'ide': 47, 'orchestrate': 45, 'screens': 36,
    'remote': 35, 'changes': 32, 'pstack': 27, 'palette': 25, 'composer': 25, 'lineage': 24,
    'agent_updates': 23, 'tabs': 21, 'render': 18, 'editor_polish': 17, 'alerts': 16,
    'motion': 15, 'mcp': 14, 'activity': 14, 'machines': 13, 'terminal': 13, 'visualization': 12,
    'add_agent': 12, 'artifacts': 11, 'terminal_dock': 10, 'preview': 10, 'inbox': 10,
    'readability': 9, 'usage': 8,
}
DEFAULT = 4
COMPILE = 4

# Only the first Mac job also runs cargo test --doc. Median of five complete main runs,
# 29–30 December 2026. Common build and setup time does not change the split.
MAC_DOCS = 273
# Mac nextest seconds by target (30 December 2026). Scale each old shard's local times
# to its median run time on the last three comparable main runs. Keep the small targets
# at DEFAULT. UNIT includes the extra build of the library as a test crate.
MAC_WEIGHTS = {
    UNIT: 63 + 70,
    'machines': 134, 'bot_feel': 85, 'background': 81, 'bot_events': 80, 'muse_control': 73,
    'composer': 48, 'bot_gateway': 39, 'changes': 34, 'bot_ground': 33, 'ide': 30, 'remote': 28,
    'flows': 25, 'orchestrate': 25, 'designs': 24, 'agent_updates': 23, 'server_asks': 22,
    'steers': 21, 'bot_staff': 20, 'bot_desk': 19, 'marketplace': 19, 'accounts': 17,
    'visualization_broken': 17, 'artifacts': 16, 'limits': 16, 'worktrees': 16, 'activity': 15,
    'bot_secrets': 15, 'lineage': 15, 'tabs': 15, 'accessibility': 14, 'agent_messages': 14,
    'basecamp': 14, 'background_use': 12, 'lifecycle': 12, 'rewind': 12, 'google_accounts': 11,
    'pr_checks': 11, 'alerts': 10, 'bot_access': 10, 'bot_replies': 10, 'diff_review': 10,
    'link_payments': 10, 'motion': 10, 'password_managers': 10, 'idle_transcripts': 9, 'pr_card': 9,
    'resume': 9,
}


def targets():
    meta = json.loads(subprocess.run(['cargo', 'metadata', '--no-deps', '--format-version', '1'],
                                     check=True, capture_output=True).stdout)
    pkg = next(p for p in meta['packages'] if p['name'] == PACKAGE)
    kinds = {k for t in pkg['targets'] for k in t['kind']}
    # Anything `cargo test` would build beyond lib, bins and tests needs a place here first.
    unknown = kinds - {'lib', 'bin', 'test', 'custom-build'}
    if unknown:
        sys.exit(f'ci-shard: {PACKAGE} has {sorted(unknown)} targets; teach script/ci-shard.py about them')
    return sorted(t['name'] for t in pkg['targets'] if 'test' in t['kind'])


def plan(count, macos=False):
    weights = MAC_WEIGHTS if macos else WEIGHTS
    shards = [[] for _ in range(count)]
    load = [0] * count
    shards[0].append(UNIT)
    load[0] += weights[UNIT] + (MAC_DOCS if macos else 0)
    for name in sorted(targets(), key=lambda n: (-weights.get(n, DEFAULT), n)):
        i = min(range(count), key=lambda k: (load[k], k))
        shards[i].append(name)
        load[i] += weights.get(name, DEFAULT) + COMPILE
    return shards, load


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--macos', action='store_true', help='Use Mac timings including doc tests')
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check', action='store_true', help='Check coverage and print all shards')
    mode.add_argument('shard', nargs='?', type=int)
    parser.add_argument('count', type=int)
    options = parser.parse_args()
    shard, count = options.shard, options.count
    if count < 1 or (shard is not None and not 1 <= shard <= count):
        parser.error(f'invalid shard {shard} of {count}')
    shards, load = plan(count, options.macos)
    if options.check:
        planned = sorted(n for s in shards for n in s if n != UNIT)
        assert planned == targets() and sum(UNIT in s for s in shards) == 1, 'shards miss a target'
        for i, (s, w) in enumerate(zip(shards, load), 1):
            print(f'shard {i}/{count}: ~{w}s {" ".join(s)}')
        return
    args = []
    for name in shards[shard - 1]:
        args += ['--lib', '--bins'] if name == UNIT else ['--test', name]
    print(' '.join(args))


if __name__ == '__main__':
    main()

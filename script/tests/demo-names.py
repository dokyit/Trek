#!/usr/bin/env python3
"""Demo and test data uses made-up people (`Alex`, `Jordan`), never the author: it ends up in
everybody's screenshots. The name to look for is read from Cargo.toml's `authors`, so it isn't
written here. Credits (the licence, the site's author lines, the release files' own addresses)
are listed in `CREDITS`.

    python3 script/tests/demo-names.py
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LOOKED_IN = ['crates', 'android', 'ios', 'docs', 'script', '.agents', 'bin']
# Files that name the author on purpose, as the author.
CREDITS = ('script/site/ask/build.py', 'script/site/ask/pages.py', 'script/site/ask/content/compare-')


def pattern(first):
    # As a word or before a one-letter surname; an address such as `name-org/project` is no person.
    return re.compile(rf'(?<![A-Za-z]){re.escape(first)}[a-z]?(?![A-Za-z]|-[a-z])', re.IGNORECASE)


def found(first, text):
    return [n for n, line in enumerate(text.splitlines(), 1) if pattern(first).search(line)]


def author():
    with open(os.path.join(ROOT, 'Cargo.toml'), encoding='utf-8') as f:
        return re.search(r'authors = \["(\w+)', f.read()).group(1)


def main():
    assert found('Robin', "Robin's iPhone\nC:\\Users\\robinj\\x\nrobin-org/trek\nrobinson") == [1, 2]
    first, bad = author(), []
    files = subprocess.run(['git', 'ls-files', '-z', '--', *LOOKED_IN], cwd=ROOT, check=True,
                           capture_output=True).stdout.decode().split('\0')
    for path in filter(None, files):
        if path.startswith(CREDITS):
            continue
        try:
            with open(os.path.join(ROOT, path), encoding='utf-8') as f:
                bad += [f'{path}:{n}' for n in found(first, f.read())]
        except (UnicodeDecodeError, FileNotFoundError, IsADirectoryError):
            continue
    if bad:
        sys.exit("The author's name is in demo or test data. Use a made-up one, such as Alex:\n  "
                 + '\n  '.join(bad))
    print('ok: no real name in demo or test data')


if __name__ == '__main__':
    main()

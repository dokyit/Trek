#!/usr/bin/env python3
"""App Intent text that App Store processing refuses (ITMS-90626: it "cannot contain 'mac'").

Reads what the build extracted, not the source: every title, description, prompt, phrase and
short title in each bundle's Metadata.appintents/extract.actionsdata under the given paths (an
.app, an .xcarchive, or a folder of them). Prints each offending text and exits 1.

    python3 ios/scripts/intent-words.py /tmp/trek-testflight/Trek.xcarchive
"""
import json
import pathlib
import re
import sys

WORDS = re.compile(r'\b(mac|macos|macbook|imac|iphone|ipad|ipados|ios|apple|siri|watchos|airpods|vision ?pro)\b', re.I)
# Keys whose values are text someone reads or says (the rest are identifiers and symbols).
TEXT_KEYS = {'key', 'alternatives'}


def texts(node, under=None):
    if isinstance(node, dict):
        for k, v in node.items():
            yield from texts(v, k)
    elif isinstance(node, list):
        for v in node:
            yield from texts(v, under)
    elif isinstance(node, str) and under in TEXT_KEYS:
        yield node


def main(paths):
    files = []
    for p in map(pathlib.Path, paths):
        files += [p] if p.name == 'extract.actionsdata' else list(p.rglob('Metadata.appintents/extract.actionsdata'))
    if not files:
        print('intent-words: no Metadata.appintents found under', ' '.join(paths), file=sys.stderr)
        return 2
    bad = 0
    for f in files:
        for text in sorted(set(texts(json.loads(f.read_text())))):
            # The placeholders voice fills in (${applicationName}) aren't words.
            if WORDS.search(re.sub(r'\$\{[^}]*\}', '', text)):
                print(f'{f}: "{text}"')
                bad += 1
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:] or ['.']))

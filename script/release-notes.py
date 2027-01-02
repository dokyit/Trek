#!/usr/bin/env python3
"""Draft a release's notes from the "Release notes" sections of the pull requests it brings.

    script/release-notes.py <stable|beta|nightly> [--out FILE] [--force] [--since TAG] [--head REF]
                            [--repo OWNER/NAME] [--no-fetch] [--settled]

The notes are what Trek shows under "What's new" and atop the GitHub release: for the people who
use Trek, never the commit log (docs/RELEASING.md, "Release notes"). Every pull request says what a
user sees or gets in its "## Release notes" section (.github/PULL_REQUEST_TEMPLATE.md):

    ## Release notes

    - New: Trek Plus on iPhone: subscribe from the app, or redeem an offer code in Settings.
    - Fixed: Long threads with Anthropic's API no longer stop with an error.

or "None" when users see no change. This collects those lines from the pull requests merged since
the channel's last release (first-parent merges "Merge pull request #N", and squashes "… (#N)"),
groups them under "## New", "## Improved" and "## Fixed", and writes the draft. What it can't sort
is marked for whoever reads the draft over, in a way script/lib/notes.sh's check refuses until it is
settled: lines that name no section go under "## Unsorted", and pull requests with no section (with
what their CodeRabbit summary says users get, as a suggestion to check against the change), and
commits that came from no pull request, are listed in a comment. ./bin/agent-cli release notes runs
this; the release is then dispatched with the file (-F notes=@FILE).

A nightly has no one to read its draft over, so release.yml drafts it with --settled: only the lines
pull requests sorted under New, Improved or Fixed themselves, nothing marked to settle. When that
leaves nothing, or the lines don't pass the check, the nightly gets its plain line
(script/lib/notes.sh's TREK_NIGHTLY_NOTE), never the commit log.

Which lines came from which pull request goes to stderr, never into the notes.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SECTIONS = ["New", "Improved", "Fixed"]
KINDS = {"new": "New", "added": "New", "add": "New", "improved": "Improved", "improvement": "Improved",
         "changed": "Improved", "fixed": "Fixed", "fix": "Fixed"}
NONE = {"none", "n/a", "na", "nothing", "no", "-", "no user-facing change", "no user-facing changes",
        "no change for users", "nothing users see", "nothing a user sees"}

MERGE = re.compile(r"^Merge pull request #(\d+)\b")
SQUASH = re.compile(r"\(#(\d+)\)\s*$")
HEADING = re.compile(r"^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$")
PREFIX = re.compile(r"^(?:\*\*|__)?\s*(new|added|add|improved|improvement|changed|fixed|fix)\s*(?:\*\*|__)?\s*[:\-–—]\s*(?:\*\*|__)?\s*(.+)$",
                    re.IGNORECASE)

# How a line written without a dash starts a note of its own. Only these words, as they're written:
# "fixed: …" in the middle of a wrapped line goes on with the one above.
STARTS = re.compile(r"^(?:\*\*|__)?(?:New|Improved|Fixed)(?:\*\*|__)?:")


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def since_tag(channel, tags):
    """The release a draft starts after, as script/lib/notes.sh picks it: tags newest first (by
    when they were made). Stable skips prereleases; nightly starts from its own tag."""
    versions = [t for t in tags if re.match(r"^v[0-9]", t)]
    if channel == "stable":
        versions = [t for t in versions if "-" not in t]
    elif channel == "nightly" and "nightly" in tags:
        return "nightly"
    return versions[0] if versions else None


def entries(log):
    """(pull requests, loose commits) of first-parent log lines "<sha>\\x1f<parents>\\x1f<subject>",
    newest first: pull requests by number, in the order they landed (oldest first); commits that
    came from no pull request as (sha, subject). Release commits are neither."""
    prs, loose = [], []
    for line in log.splitlines():
        if not line.strip():
            continue
        sha, parents, subject = line.split("\x1f", 2)
        m = MERGE.match(subject) or SQUASH.search(subject)
        if m:
            n = int(m.group(1))
            if n not in prs:
                prs.append(n)
        elif len(parents.split()) < 2 and not subject.startswith("Release v"):
            loose.append((sha, subject))
    return list(reversed(prs)), list(reversed(loose))


def section(body):
    """The lines of a pull request body's "Release notes" section, its comments taken out; None
    when it has no such section."""
    body = re.sub(r"<!--.*?-->", "", body or "", flags=re.DOTALL)
    lines, found, level = [], False, 0
    for line in body.splitlines():
        h = HEADING.match(line)
        if h and not found and re.fullmatch(r"release notes?(?: for users)?:?", h.group(2).strip(), re.IGNORECASE):
            found, level = True, len(h.group(1))
            continue
        if found and h and len(h.group(1)) <= level:
            break
        if found:
            lines.append(line)
    return lines if found else None


# CodeRabbit's summary, which most pull requests carry: its user-facing groups, as suggestions for a
# pull request that has no "Release notes" section. Its other groups (Documentation, Tests, Chores,
# Refactor, CI) are internal by definition.
RABBIT = {"new features": "New", "new feature": "New", "features": "New", "improvements": "Improved",
          "improvement": "Improved", "enhancements": "Improved", "enhancement": "Improved", "bug fixes": "Fixed",
          "bug fix": "Fixed", "fixes": "Fixed"}


def suggestions(body):
    """(kind, text) of the user-facing groups in a body's "Summary by CodeRabbit"; [] without one."""
    m = re.search(r"#+\s*Summary by CodeRabbit\s*\n(.*?)(?:<!--\s*end of auto-generated comment|\Z)", body or "", re.DOTALL)
    out, kind = [], None
    for line in (m.group(1) if m else "").splitlines():
        group = re.match(r"^[*-]\s+\*\*(.+?)\*\*\s*$", line)
        if group:
            kind = RABBIT.get(group.group(1).strip().rstrip(":").lower())
            continue
        item = re.match(r"^\s+[*-]\s+(.+)$", line)
        if item and kind:
            out.append((kind, item.group(1).strip()))
    return out


def notes(lines):
    """(kind, text) pairs of a section's lines, kind one of SECTIONS or "Unsorted"; [] for "None".
    A "### New" style sub-heading sorts the lines under it. A bullet starts a note, and so does a
    line that starts with "New:", "Improved:" or "Fixed:"; any other goes on with the one above."""
    out, under = [], None
    for raw in lines:
        line = raw.strip()
        if not line:
            continue
        h = HEADING.match(raw)
        if h:
            under = KINDS.get(h.group(2).strip().rstrip(":").lower())
            continue
        bullet = re.match(r"^(?:[-*+]|\d+[.)])\s+(.*)$", line)
        text = (bullet.group(1) if bullet else line).strip()
        if text.strip(".").lower() in NONE:
            continue
        if not bullet and out and not STARTS.match(text):
            kind, before = out[-1]
            out[-1] = (kind, f"{before} {text}")
            continue
        m = PREFIX.match(text)
        if m:
            kind, text = KINDS[m.group(1).lower()], m.group(2).strip()
        else:
            kind = under or "Unsorted"
        text = text.strip()
        if text:
            out.append((kind, text[0].upper() + text[1:]))
    return out


def note_stem(text):
    """Compare wording before any contributor credits, regardless of their order."""
    return re.split(r"\bthanks to @[\w-]+", text, maxsplit=1, flags=re.I)[0].strip().casefold()


def credit_checks(pr):
    """Check the lines that will ship, not the batch description or the original PR's thanks."""
    for n in pr.get("unresolved", []):
        yield f"Could not read #{n} in #{pr['number']}. Check the batch for contributor credit."
    published = [text for _, text in notes(section(pr.get("body")) or [])]
    for source in [pr, *pr.get("included", [])]:
        author = source.get("author") or {}
        login = author.get("login")
        if not login or author.get("is_bot") or login.lower() == "dokyit":
            continue
        lines = section(source.get("body"))
        if lines is None and source is not pr:
            yield f"#{source['number']} by @{login} has no section. Check the batch for a note to credit."
            continue
        thanks = re.compile(rf"\bthanks to @{re.escape(login)}(?![\w-])", re.I)
        for _, line in notes(lines or []):
            stem = note_stem(line)
            matching = [t for t in published if note_stem(t) == stem]
            # Batches may combine or rewrite several fixes. Ask for a human check rather
            # than letting a credit on an unrelated line by the same person count.
            if not matching or not all(thanks.search(t) for t in matching):
                action = "check rewritten note for" if not matching else "add"
                yield f"#{source['number']} {source['title']} ({action} “Thanks to @{login}.”)"
                break


def draft(prs, loose, settled=False):
    """The draft's Markdown. prs: dicts of number, title, body; loose: (sha, subject). settled: only
    the lines the pull requests sorted themselves, with nothing marked to settle (a nightly's)."""
    groups = {k: [] for k in SECTIONS + ["Unsorted"]}
    seen, missing, sources = set(), [], []
    for pr in prs:
        lines = section(pr.get("body"))
        if lines is None:
            missing.append(pr)
            continue
        for kind, text in notes(lines):
            if text.lower() in seen:
                continue
            seen.add(text.lower())
            groups[kind].append(text)
            sources.append((kind, text, pr["number"]))
    parts = []
    for kind in SECTIONS:
        if groups[kind]:
            parts.append(f"## {kind}\n\n" + "\n".join(f"- {t}" for t in groups[kind]))
    if settled:
        return ("\n\n".join(parts) + "\n") if parts else "", sources, missing
    credits = [check for pr in prs for check in credit_checks(pr)]
    if credits:
        parts.append("<!-- Check contributor credit, including rewritten batch notes, then delete this comment.\n"
                     + "\n".join("  " + c.replace("-->", "->") for c in credits) + "\n-->")
    if groups["Unsorted"]:
        parts.append("## Unsorted\n\n<!-- These lines name no section: move each under New, Improved or Fixed, then delete\n"
                     "     this heading and this comment. -->\n" + "\n".join(f"- {t}" for t in groups["Unsorted"]))
    if missing:
        parts.append("<!-- These pull requests have no \"Release notes\" section. Read each, and write what someone\n"
                     "     using Trek sees or gets under New, Improved or Fixed, or nothing when they see no change.\n"
                     "     Then delete this comment.\n"
                     + "\n".join(f"  #{p['number']} {p.get('title', '')}" + "".join(
                         f"\n      CodeRabbit suggests {k}: {t}".replace("-->", "->") for k, t in suggestions(p.get("body")))
                         for p in missing) + "\n-->")
    if loose:
        parts.append("<!-- These commits came from no pull request. Write lines for what users see of them, or\n"
                     "     nothing. Then delete this comment.\n"
                     + "\n".join(f"  {sha[:8]} {subject}" for sha, subject in loose) + "\n-->")
    return ("\n\n".join(parts) + "\n") if parts else "", sources, missing


def fetch_prs(numbers, repo):
    prs = []
    for n in numbers:
        cmd = ["gh", "pr", "view", str(n), "--json", "number,title,body,author"]
        if repo:
            cmd += ["--repo", repo]
        out = subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, text=True).stdout
        prs.append(json.loads(out))
    return prs


def include_batch_sources(prs, log, repo):
    """Walk only the history each merge added. Keep the batch's own wording in the draft."""
    by_number = {p["number"]: p for p in prs}
    seen = set(by_number)
    for line in log.splitlines():
        sha, parents, subject = line.split("\x1f", 2)
        match = MERGE.match(subject)
        if not match or len(parents.split()) < 2:
            continue
        included, _ = entries(git("log", "--format=%H%x1f%P%x1f%s", f"{parents.split()[0]}..{sha}"))
        batch = by_number[int(match.group(1))]
        for n in included:
            if n in seen:
                continue
            seen.add(n)
            try:
                batch.setdefault("included", []).extend(fetch_prs([n], repo))
            except subprocess.CalledProcessError:
                # A commit ending in "(#N)" may refer to another repository.
                batch.setdefault("unresolved", []).append(n)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("channel", choices=["stable", "beta", "nightly"])
    ap.add_argument("--out", help="write the draft here (default: stdout); refused if it exists, unless --force")
    ap.add_argument("--force", action="store_true", help="draft again over an existing --out")
    ap.add_argument("--since", help="the release to start after (default: the channel's last, as release.sh picks it)")
    ap.add_argument("--head", default="origin/main", help="what the release will be built from (default origin/main)")
    ap.add_argument("--repo", help="OWNER/NAME for gh (default: this checkout's)")
    ap.add_argument("--no-fetch", action="store_true", help="don't fetch origin's main and tags first")
    ap.add_argument("--settled", action="store_true",
                    help="only the lines pull requests sorted themselves, nothing to settle (a nightly's notes)")
    a = ap.parse_args(argv)
    if a.out and Path(a.out).exists() and not a.force:
        print(f"{a.out} is there already: read it over and edit it, or --force to draft it again", file=sys.stderr)
        return 1
    try:
        if not a.no_fetch:
            git("fetch", "-q", "--force", "--tags", "origin", "main")
        since = a.since or since_tag(a.channel, git("tag", "--list", "--sort=-creatordate").split())
        rng = f"{since}..{a.head}" if since else a.head
        log = git("log", "--first-parent", "--format=%H%x1f%P%x1f%s", rng)
        numbers, loose = entries(log)
        prs = fetch_prs(numbers, a.repo)
        if not a.settled:
            include_batch_sources(prs, log, a.repo)
        text, sources, missing = draft(prs, loose, settled=a.settled)
    except subprocess.CalledProcessError as e:
        print(f"{' '.join(e.cmd)}: {(e.stderr or '').strip() or f'exit {e.returncode}'}", file=sys.stderr)
        return 1
    if a.out:
        Path(a.out).parent.mkdir(parents=True, exist_ok=True)
        Path(a.out).write_text(text)
    else:
        sys.stdout.write(text)
    print(f"{len(prs)} pull requests since {since or 'the start'} ({rng}):", file=sys.stderr)
    for kind, line, n in sources:
        print(f"  #{n:<5} {kind:<9} {line}", file=sys.stderr)
    for p in missing:
        print(f"  #{p['number']:<5} no \"Release notes\" section: {p.get('title', '')}", file=sys.stderr)
    for sha, subject in loose:
        print(f"  {sha[:8]} no pull request: {subject}", file=sys.stderr)
    if not a.settled:
        print('Write "## In short" at the top: up to five short lines for the update card (docs/RELEASING.md).',
              file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())

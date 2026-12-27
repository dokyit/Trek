#!/usr/bin/env python3
"""Tests for script/release-notes.py, which drafts a release's notes from its pull requests'
"Release notes" sections. The draft goes through script/lib/notes.sh's check here too: a clean
one passes it, and one with anything left to settle doesn't.

    python3 script/tests/release-notes-draft.py
"""
import importlib.machinery
import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent.parent
loader = importlib.machinery.SourceFileLoader("release_notes", str(ROOT / "script" / "release-notes.py"))
spec = importlib.util.spec_from_loader("release_notes", loader)
rn = importlib.util.module_from_spec(spec)
loader.exec_module(rn)


def check(text):
    """(passed, what it said) of script/lib/notes.sh's check on text."""
    with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
        f.write(text)
    p = subprocess.run(["sh", "-c", '. "$0"; trek_check_notes "$1"', str(ROOT / "script" / "lib" / "notes.sh"), f.name],
                       capture_output=True, text=True)
    Path(f.name).unlink()
    return p.returncode == 0, p.stderr


def pr(n, body, title="A change"):
    return {"number": n, "title": title, "body": body}


class Section(unittest.TestCase):
    def test_the_section_to_the_next_heading(self):
        body = "## What this changes\n\nStuff.\n\n## Release notes\n\n- New: Bots reply.\n\n## Why\n\n- not this\n"
        self.assertEqual([l for l in rn.section(body) if l.strip()], ["- New: Bots reply."])

    def test_comments_are_taken_out(self):
        body = "## Release notes\n\n<!-- What a user sees.\n- New: an example -->\n- Fixed: a crash on launch.\n"
        self.assertEqual(rn.notes(rn.section(body)), [("Fixed", "A crash on launch.")])

    def test_no_section_is_none(self):
        self.assertIsNone(rn.section("## What this changes\n\n- New: looks like notes\n"))
        self.assertIsNone(rn.section(None))

    def test_other_heading_spellings(self):
        for heading in ["## Release notes", "### Release Notes", "## Release note", "## Release notes:"]:
            self.assertEqual(rn.notes(rn.section(f"{heading}\n- Fixed: it.\n")), [("Fixed", "It.")], heading)

    def test_sub_headings_inside_the_section_stay_in_it(self):
        body = "## Release notes\n\n### New\n- Bots reply.\n\n### Fixed\n- A crash.\n\n## Why\n- no\n"
        self.assertEqual(rn.notes(rn.section(body)), [("New", "Bots reply."), ("Fixed", "A crash.")])


class Notes(unittest.TestCase):
    def test_prefixes_sort_lines(self):
        got = rn.notes(["- New: one", "- improved: two", "* **Fixed:** three", "- Fix - four", "- Added: five"])
        self.assertEqual(got, [("New", "One"), ("Improved", "Two"), ("Fixed", "Three"), ("Fixed", "Four"), ("New", "Five")])

    def test_none_says_nothing(self):
        for none in ["None", "- None.", "- N/A", "No user-facing change", "- nothing users see"]:
            self.assertEqual(rn.notes([none]), [], none)

    def test_a_line_without_a_section_is_unsorted(self):
        self.assertEqual(rn.notes(["- Passkeys keep the session's yes."]), [("Unsorted", "Passkeys keep the session's yes.")])

    def test_a_plain_line_goes_on_with_the_bullet_above(self):
        self.assertEqual(rn.notes(["- New: Bots reply", "  in the thread you started."]),
                         [("New", "Bots reply in the thread you started.")])

    def test_lines_without_a_dash_are_notes_of_their_own(self):
        # As six pull requests wrote them (script/tests/fixtures/notes/undashed-<number>.md).
        for number, kinds in {
            487: ["New", "New", "Fixed"], 495: ["New", "New"], 496: ["New", "Improved", "Improved", "Fixed"],
            498: ["Fixed"] * 3, 499: ["New", "New", "Improved", "Fixed"], 504: ["New"],
        }.items():
            body = (ROOT / "script" / "tests" / "fixtures" / "notes" / f"undashed-{number}.md").read_text()
            got = rn.notes(rn.section(body))
            self.assertEqual([kind for kind, _ in got], kinds, number)
            for _, text in got:
                self.assertNotRegex(text, r"(New|Improved|Fixed): ", number)

    def test_a_wrapped_line_still_goes_on_without_dashes(self):
        got = rn.notes(["New: Bots reply", "in the thread you started.", "**Fixed:** A crash", "- Improved: One", "fixed: not a note"])
        self.assertEqual(got, [("New", "Bots reply in the thread you started."), ("Fixed", "A crash"),
                               ("Improved", "One fixed: not a note")])


class Entries(unittest.TestCase):
    def test_merges_squashes_and_loose_commits(self):
        log = "\n".join([
            "c3\x1fp1 p2\x1fMerge pull request #238 from dokyit/trek/notes-skip-wip",
            "c2\x1fp0\x1fRecord the browser's file gate in the parity ledger",
            "c1\x1fpa\x1fRelease v0.4.80",
            "c0\x1fpb\x1fBots: reply (#230)",
            "cx\x1fpc pd\x1fMerge pull request #230 from x/y",   # the same one twice: once
        ])
        prs, loose = rn.entries(log)
        self.assertEqual(prs, [230, 238])   # in the order they landed
        self.assertEqual(loose, [("c2", "Record the browser's file gate in the parity ledger")])

    def test_since(self):
        tags = ["nightly", "v0.4.81-beta.1", "beta", "v0.4.80", "v0.4.80-beta.1"]
        self.assertEqual(rn.since_tag("beta", tags), "v0.4.81-beta.1")
        self.assertEqual(rn.since_tag("stable", tags), "v0.4.80")
        self.assertEqual(rn.since_tag("nightly", tags), "nightly")
        self.assertEqual(rn.since_tag("nightly", ["v0.1.0"]), "v0.1.0")
        self.assertIsNone(rn.since_tag("beta", []))


class Draft(unittest.TestCase):
    def test_credit_is_per_line_and_only_for_outside_notes(self):
        outside = dict(pr(12, "## Release notes\n- Fixed: Copy works. Thanks to @a-b.\n"
                              "- Fixed: Paste works. Thanks to @a-b-two."), author={"login": "a-b"})
        text, _, _ = rn.draft([outside], [])
        self.assertIn("#12 A change", text)
        self.assertFalse(check(text)[0])
        self.assertNotIn("<!--", rn.draft([outside], [], settled=True)[0])
        for author in [{"login": "dokyit"}, {"login": "helper", "is_bot": True}]:
            self.assertTrue(check(rn.draft([dict(outside, author=author)], [])[0])[0])
        outside["body"] = "## Release notes\nNone"
        self.assertEqual(rn.draft([outside], [])[0], "")

    def test_batch_credits_the_published_line_not_the_description_or_another_fix(self):
        batch = pr(30, "Thanks to @guest.\n## Release notes\n- Fixed: Copy works. Thanks to @guest.\n"
                       "- Fixed: Paste works.")
        inner = dict(pr(20, "## Release notes\n- Fixed: Paste works. Thanks to @guest."), author={"login": "guest"})
        log = "c3\x1fc1 c2\x1fMerge pull request #30 from owner/batch"
        with patch.object(rn, "git", return_value=log + "\nc2\x1fp q\x1fMerge pull request #20 from guest/paste"), \
             patch.object(rn, "fetch_prs", return_value=[inner]) as fetch:
            rn.include_batch_sources([batch], log, None)
            fetch.assert_called_once_with([20], None)
        text = rn.draft([batch], [])[0]
        self.assertIn("#20 A change", text)
        self.assertFalse(check(text)[0])
        batch["body"] += " Thanks to @other. Thanks to @guest."
        text = rn.draft([batch], [])[0]
        self.assertTrue(check(text)[0])
        self.assertEqual(text.count("Paste works."), 1)
        batch["body"] = "## Release notes\n- Fixed: Pasting text works again."
        self.assertIn("check rewritten note for", rn.draft([batch], [])[0])

    def test_unresolved_batch_reference_keeps_notes_and_requires_review(self):
        batch = pr(30, "## Release notes\n- Fixed: Paste works.")
        log = "c3\x1fc1 c2\x1fMerge pull request #30 from owner/batch"
        with patch.object(rn, "git", return_value="c2\x1fp\x1fUpstream fix (#999999)"), \
             patch.object(rn, "fetch_prs", side_effect=subprocess.CalledProcessError(1, ["gh"])):
            rn.include_batch_sources([batch], log, None)
        text = rn.draft([batch], [])[0]
        self.assertIn("- Paste works.", text)
        self.assertIn("Could not read #999999 in #30", text)
        self.assertFalse(check(text)[0])

    def test_a_clean_draft_passes_the_check(self):
        text, sources, missing = rn.draft([
            pr(1, "## Release notes\n\n- Fixed: Long threads no longer stop with an error.\n"),
            pr(2, "## Release notes\n\n- New: Bots reply in Telegram.\n- Improved: Study icons match the Mac.\n"),
            pr(3, "## Release notes\n\nNone\n"),
            pr(4, "## Release notes\n\n- New: Bots reply in telegram.\n"),   # the same line again: once
        ], [])
        self.assertEqual(text, "## New\n\n- Bots reply in Telegram.\n\n## Improved\n\n- Study icons match the Mac.\n\n"
                               "## Fixed\n\n- Long threads no longer stop with an error.\n")
        self.assertEqual(missing, [])
        self.assertEqual([n for _, _, n in sources], [1, 2, 2])
        self.assertEqual(check(text), (True, ""))

    def test_no_pull_request_numbers_in_the_notes(self):
        text, _, _ = rn.draft([pr(77, "## Release notes\n- Fixed: a crash.\n")], [])
        self.assertNotIn("77", text)

    def test_what_is_left_to_settle_fails_the_check(self):
        text, _, missing = rn.draft([
            pr(5, "## Release notes\n- Passkeys keep the session's yes.\n"),
            pr(6, "## What this changes\nInternal.\n", title="Tidy the schedule test"),
        ], [("abcdef1234", "Record the gate in the parity ledger")])
        self.assertIn("## Unsorted", text)
        self.assertIn("#6 Tidy the schedule test", text)
        self.assertIn("abcdef12 Record the gate in the parity ledger", text)
        self.assertEqual([p["number"] for p in missing], [6])
        ok, said = check(text)
        self.assertFalse(ok)
        self.assertIn('"## Unsorted": the sections are', said)
        self.assertIn("a comment left from the draft", said)

    def test_coderabbit_suggests_for_a_pull_request_without_a_section(self):
        body = ("Why.\n\n<!-- This is an auto-generated comment: release notes by coderabbit.ai -->\n"
                "## Summary by CodeRabbit\n\n* **New Features**\n  * Bots can answer back.\n"
                "* **Documentation**\n  * Updated the feature map.\n* **Bug Fixes**\n  * A crash on tap.\n"
                "<!-- end of auto-generated comment: release notes by coderabbit.ai -->\n")
        self.assertEqual(rn.suggestions(body), [("New", "Bots can answer back."), ("Fixed", "A crash on tap.")])
        text, _, missing = rn.draft([pr(8, body, title="Bots: replies")], [])
        self.assertIn("#8 Bots: replies\n      CodeRabbit suggests New: Bots can answer back.", text)
        self.assertNotIn("feature map", text)
        self.assertEqual(len(missing), 1)
        self.assertFalse(check(text)[0])   # a suggestion is still something to settle
        self.assertEqual(rn.suggestions("no summary"), [])

    def test_settled_draft_passes(self):
        text, _, _ = rn.draft([pr(5, "## Release notes\n- Passkeys keep the session's yes.\n")], [])
        settled = text.replace("## Unsorted", "## Improved")
        settled = settled[:settled.index("<!--")] + settled[settled.index("-->") + 4:]
        self.assertEqual(check(settled), (True, ""))

    def test_a_nightlys_draft_keeps_only_what_pull_requests_sorted_themselves(self):
        prs = [
            pr(5, "## Release notes\n- Passkeys keep the session's yes.\n"),
            pr(6, "## What this changes\nInternal.\n", title="Tidy the schedule test"),
            pr(7, "## Release notes\n- Fixed: Settings › Updates offers a beta cut after your nightly.\n"),
        ]
        loose = [("abcdef1234", "Release notes: leave out WIP save-point commits")]
        text, _, missing = rn.draft(prs, loose, settled=True)
        self.assertEqual(text, "## Fixed\n\n- Settings › Updates offers a beta cut after your nightly.\n")
        self.assertEqual([p["number"] for p in missing], [6])
        self.assertEqual(check(text), (True, ""))
        # Nothing sorted: an empty draft, and the nightly gets its plain line.
        self.assertEqual(rn.draft(prs[:2], loose, settled=True)[0], "")

    def test_nothing_at_all_is_an_empty_draft(self):
        text, _, _ = rn.draft([pr(9, "## Release notes\nNone.\n")], [])
        self.assertEqual(text, "")
        self.assertFalse(check(text)[0])


class Cli(unittest.TestCase):
    def test_an_existing_draft_is_not_overwritten(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "0.4.82-beta.1.md"
            out.write_text("## Fixed\n- edited by hand\n")
            self.assertEqual(rn.main(["beta", "--out", str(out), "--no-fetch"]), 1)
            self.assertEqual(out.read_text(), "## Fixed\n- edited by hand\n")


if __name__ == "__main__":
    unittest.main()

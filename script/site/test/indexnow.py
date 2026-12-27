"""Tests for script/site/indexnow.py's wait. indexnow.test.mjs runs them with the site's other tests.

    python3 script/site/test/indexnow.py
"""
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import indexnow


class Wait(unittest.TestCase):
    def wait(self, pages, seconds):
        """Wait for `pages` (address: live, late or slow); what is left, the looks and the time."""
        looks = []

        def is_live(url, timeout):
            looks.append(url)
            if pages[url] == "slow":
                time.sleep(timeout)   # never answers, so it takes all the time it is given
            return pages[url] == "live"

        start = time.monotonic()
        with mock.patch.object(indexnow, "is_live", is_live), mock.patch.object(indexnow, "LAST_LOOK", 0.1):
            left = indexnow.wait_until_live(list(pages), seconds)
        return left, looks, time.monotonic() - start

    def test_a_slow_page_leaves_the_others_their_look(self):
        left, _, _ = self.wait({"slow": "slow", "live": "live"}, 0.5)
        self.assertEqual(left, ["slow"])

    def test_more_slow_pages_than_looks_at_once(self):
        slow = {f"slow{i}": "slow" for i in range(indexnow.AT_ONCE * 2)}
        left, _, took = self.wait({**slow, "live": "live"}, 0.5)
        self.assertEqual(left, list(slow))
        self.assertLess(took, 5, "the wait must still end soon after its time is up")

    def test_a_page_not_live_yet_gets_a_look_when_the_time_is_up(self):
        left, looks, _ = self.wait({"late": "late", "live": "live"}, 0.3)
        self.assertEqual(left, ["late"])
        self.assertEqual(looks.count("live"), 1, "a live page is not looked at again")
        self.assertEqual(looks.count("late"), 2)

    def test_it_ends_at_once_when_every_page_is_live(self):
        left, _, took = self.wait({"a": "live", "b": "live"}, 60)
        self.assertEqual(left, [])
        self.assertLess(took, 5)


if __name__ == "__main__":
    unittest.main(verbosity=2)

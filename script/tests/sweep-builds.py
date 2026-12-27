#!/usr/bin/env python3
"""Tests for the build output's disk budget (script/sweep-builds.sh, script/lib/sweep-builds.py), on
made-up target folders: python3 script/tests/sweep-builds.py"""
import importlib.util
import json
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SWEEP = ROOT / "script" / "lib" / "sweep-builds.py"
SCRIPT = ROOT / "script" / "sweep-builds.sh"
MIB = 1024 ** 2
DAY = 24.0


@unittest.skipIf(os.name == "nt", "the shared folder is a Mac's or Linux's")
class Sweep(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name).resolve()
        self.repo, self.shared, self.tree = root / "repo", root / "shared", root / "tree"
        crate = self.repo / "crates" / "one"
        crate.mkdir(parents=True)
        (crate / "Cargo.toml").write_text('[package]\nname = "trek-one"\n')
        git = ["git", "-C", str(self.repo), "-c", "user.name=t", "-c", "user.email=t@example.invalid"]
        for args in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "one"], ["worktree", "add", "-q", str(self.tree)]):
            subprocess.run(git + args, check=True, capture_output=True)

    def unit(self, target, name, number, hours, profile="debug", record=True):
        """A compiled crate of 1 MiB last used `hours` ago; its files."""
        base, mark = target / profile, f"{number:016x}"
        made = []
        if record:
            made.append(base / ".fingerprint" / f"{name}-{mark}" / "invoked.timestamp")
        lib = name.replace("-", "_")
        made += [base / "deps" / f"lib{lib}-{mark}.rlib", base / "deps" / f"{lib}-{mark}.d"]
        (base / ".fingerprint").mkdir(parents=True, exist_ok=True)
        for path in made:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(os.urandom(MIB) if path.suffix == ".rlib" else b"x")
            when = time.time() - hours * 3600
            os.utime(path, (when - 1, when))  # as written and not read since
        return made

    def program(self, target, name, number, hours, test=False, copy=None):
        """A 1 MiB program of `name` last used `hours` ago; `copy` leaves the plain one Cargo leaves."""
        base, mark = target / "debug", f"{number:016x}"
        record = base / ".fingerprint" / f"{name}-{mark}" / ("test-lib-x" if test else "bin-x")
        made = [record, base / "deps" / f"{name.replace('-', '_')}-{mark}"]
        for path in made:
            path.parent.mkdir(parents=True, exist_ok=True)
        record.write_bytes(b"x")
        made[1].write_bytes(os.urandom(MIB))
        made[1].chmod(0o755)
        when = time.time() - hours * 3600
        for path in made:
            os.utime(path, (when - 1, when))  # as written and not read since
        if copy:
            made.append(base / name)
            os.link(made[1], made[2]) if copy == "link" else shutil.copy2(made[1], made[2])
            for path in made[1:]:  # copying read it
                os.utime(path, (when - 1, when))
        return made

    def sweep(self, *args, cap=1024, prune_below=0, fails=False):
        out = subprocess.run([sys.executable, str(SWEEP), "--repo", str(self.repo), "--shared", str(self.shared), "--json", "--no-notify",
                              "--cap", str(cap / 1024), "--prune-below", str(prune_below), *args], capture_output=True, text=True)
        if fails:
            return out.returncode
        self.assertEqual(out.returncode, 0, out.stderr)
        return json.loads(out.stdout)

    def gone(self, paths):
        self.assertEqual([p for p in paths if p.exists()], [])

    def kept(self, paths):
        self.assertEqual([p for p in paths if not p.exists()], [])

    def test_a_dry_run_deletes_nothing(self):
        old = self.unit(self.shared, "serde", 1, 30 * DAY)
        self.assertEqual(self.sweep(prune_below=1e9)["going"], 1)
        self.kept(old)

    def test_aged_units_go_only_when_the_disk_is_short(self):
        old, new = self.unit(self.shared, "serde", 1, 8 * DAY), self.unit(self.shared, "serde", 2, 6 * DAY)
        self.sweep("--apply")
        self.kept(old)
        self.sweep("--apply", prune_below=1e9)
        self.gone(old)
        self.kept(new)

    def test_a_leftover_without_a_record_goes_by_its_own_age(self):
        old = self.unit(self.shared, "serde", 1, 8 * DAY, record=False)
        new = self.unit(self.shared, "serde", 2, 1, record=False)
        self.sweep("--apply", prune_below=1e9)
        self.gone(old)
        self.kept(new)

    def test_the_cap_takes_our_crates_first_and_the_oldest_of_them(self):
        dep = self.unit(self.shared, "serde", 1, 5 * DAY)
        older, newer = self.unit(self.shared, "trek-one", 2, 3 * DAY), self.unit(self.shared, "trek-one", 3, 2 * DAY)
        self.sweep("--apply", cap=2.5)
        self.gone(older)
        self.kept(dep + newer)

    def test_the_cap_covers_both_folders_and_never_takes_what_is_in_use(self):
        used = self.unit(self.shared, "trek-one", 1, 1)
        own = self.unit(self.repo / "target.nosync", "serde", 2, 2 * DAY)
        (self.repo / "target").symlink_to("target.nosync")  # as the main checkout has it: counted once
        result = self.sweep("--apply", cap=0.1)
        self.assertEqual(len(result["targets"]), 2)
        self.gone(own)
        self.kept(used)

    def test_worktrees_symbols_and_releases_stay(self):
        kept = self.unit(self.tree / "target", "serde", 1, 90 * DAY)
        kept += self.unit(self.shared, "serde", 2, 90 * DAY, profile="release")
        kept += self.unit(self.shared, "serde", 3, 90 * DAY, profile="bundle")
        kept += self.unit(self.shared, "serde", 4, 90 * DAY, profile="odd")
        (self.shared / "odd" / "examples" / "film.dSYM").mkdir(parents=True)
        elsewhere = self.unit(Path(self.tmp.name) / "elsewhere", "serde", 5, 90 * DAY)
        (self.shared / "link").symlink_to(Path(self.tmp.name) / "elsewhere")
        self.assertEqual(self.sweep("--apply", cap=0.1, prune_below=1e9)["going"], 0)
        self.kept(kept + elsewhere)

    def test_a_shared_folder_that_is_another_worktrees_is_only_counted(self):
        kept = self.unit(self.tree / "target", "serde", 1, 90 * DAY) + self.unit(self.tree / "out", "serde", 2, 90 * DAY)
        alias = Path(self.tmp.name) / "alias"
        alias.symlink_to(self.tree / "target")
        for shared in (self.tree / "target", alias, self.tree / "out", self.tree, self.tree.parent):
            self.shared = shared
            with self.subTest(shared=shared.name):
                result = self.sweep("--apply", cap=0.1, prune_below=1e9)
                self.assertEqual(result["going"], 0)
                self.assertGreaterEqual(result["left_bytes"], MIB)  # counted all the same
                self.kept(kept)

    def test_nothing_goes_when_the_worktrees_cannot_be_listed(self):
        old = self.unit(self.shared, "serde", 1, 90 * DAY)
        shutil.rmtree(self.repo / ".git")
        out = subprocess.run([sys.executable, str(SWEEP), "--repo", str(self.repo), "--shared", str(self.shared), "--apply",
                              "--no-notify", "--cap", "0"], capture_output=True, text=True)
        self.assertEqual(out.returncode, 1)
        self.kept(old)

    def test_a_program_goes_with_the_copy_beside_it(self):
        for number, copy in enumerate(("link", "copy"), 1):
            with self.subTest(copy=copy):
                made = self.program(self.shared, f"trek-{copy}", number, 9, copy=copy)
                result = self.sweep("--apply", cap=0.5)
                self.gone(made)
                self.assertLess(result["left_bytes"], MIB / 2)

    def test_a_file_that_keeps_another_name_frees_nothing_so_more_goes(self):
        linked = self.program(self.shared, "trek-one", 1, 3 * DAY)
        other = self.shared / "elsewhere"
        os.link(linked[1], other)
        next_one = self.unit(self.shared, "trek-one", 2, 2 * DAY)
        result = self.sweep("--apply", cap=1.5)
        self.gone(linked + next_one)
        self.kept([other])
        on_disk = sum(p.lstat().st_blocks * 512 for p in self.shared.rglob("*") if p.is_file())
        self.assertEqual(result["left_bytes"], on_disk)  # what is there, not what was planned

    def test_test_programs_may_go_after_an_hour_and_the_rest_after_six(self):
        test_old, test_new = self.program(self.shared, "trek-one", 1, 2, test=True), self.program(self.shared, "trek-one", 2, 0.5, test=True)
        app, app_old = self.program(self.shared, "trek-one", 3, 5), self.program(self.shared, "trek-one", 4, 7)
        checked = self.unit(self.shared, "trek-one", 5, 2)  # `cargo check` of a test: a record, no program
        (self.shared / "debug" / ".fingerprint" / f"trek-one-{5:016x}" / "test-lib-x").write_bytes(b"x")
        os.utime(self.shared / "debug" / ".fingerprint" / f"trek-one-{5:016x}" / "test-lib-x", (time.time() - 7201, time.time() - 7200))
        self.sweep("--apply")
        self.kept(test_old + app_old)  # under the cap
        self.sweep("--apply", cap=0.1)
        self.gone(test_old + app_old)
        self.kept(test_new + app + checked)

    def test_every_later_read_of_a_record_is_a_use(self):
        # The disk shows only the first read of a file after it was written, so read it for real.
        made = self.unit(self.shared, "serde", 1, 9 * DAY)
        record = made[0]
        record.read_bytes()
        if record.stat().st_atime <= record.stat().st_mtime:
            self.skipTest("this disk notes no reads")
        written, day = record.stat().st_mtime_ns, 86400 * 10**9
        os.utime(record, ns=(written + day, written))  # read once, eight days ago
        record.read_bytes()
        self.sweep("--apply", cap=0.1)
        self.kept(made)  # it can't be told when it was read last
        notes = self.shared / ".trek-used.json"
        for read, stays in ((True, True), (False, False)):
            notes.write_text(json.dumps({k: 0 for k in json.loads(notes.read_text())}))  # long ago
            if read:
                record.read_bytes()
            self.sweep("--apply", cap=0.1)
            self.assertEqual(record.exists(), stays)
        self.gone(made)

    def test_a_use_seen_by_an_earlier_run_is_remembered(self):
        made = self.unit(self.shared, "serde", 1, 9 * DAY)
        os.utime(made[0], (time.time(), made[0].stat().st_mtime))
        for _ in range(3):
            self.sweep("--apply", cap=0.1)
        self.kept(made)
        self.assertEqual(self.sweep("--app", cap=0.1, fails=True), 2)  # only the whole word deletes

    def test_a_worktree_is_known_by_any_spelling_and_behind_a_link(self):
        kept = self.unit(self.tree / "target", "serde", 1, 90 * DAY)
        for spelled in (self.tree.parent / "TREE" / "target", Path("/System/Volumes/Data") / str(self.tree)[1:] / "target"):
            if spelled.exists():  # on a Mac
                self.shared = spelled
                self.assertEqual(self.sweep("--apply", cap=0.1, prune_below=1e9)["going"], 0)
        self.shared = Path(self.tmp.name) / "mine"
        (self.shared / "debug" / ".fingerprint").mkdir(parents=True)
        (self.shared / "debug" / "deps").symlink_to(self.tree / "target" / "debug" / "deps")
        self.sweep("--apply", cap=0.1, prune_below=1e9)
        self.kept(kept)

    def test_running_a_program_is_a_use(self):
        made = self.program(self.shared, "trek-one", 1, 9, test=True)
        os.utime(made[1], (time.time(), made[1].stat().st_mtime))
        self.sweep("--apply", cap=0.1)
        self.kept(made)

    def test_a_file_gone_since_the_folder_was_listed_is_passed_over(self):
        """The hourly look takes no lock: a build beside it removes its passing files as it reads."""
        spec = importlib.util.spec_from_file_location("sweep_builds", SWEEP)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        made = self.unit(self.shared, "trek-one", 1, 1)
        base = self.shared / "debug"
        passing = [base / "deps" / f"trek_one-{1:016x}.trek_one.1d09-cgu.0.rcgu.o", base / "trek-one.tmp"]
        for path in passing:
            path.write_bytes(b"x")
        listed = module.entries

        def then_gone(folder):
            found = listed(folder)
            for path in passing:
                if path.parent == Path(folder):
                    path.unlink(missing_ok=True)
            return found

        module.entries = then_gone
        units = module.units(base)
        self.gone(passing)
        self.assertEqual([unit["name"] for unit in units], ["trek-one"])
        self.kept(made)

    def test_a_folder_cargo_builds_in_is_left_alone(self):
        import fcntl
        old = self.unit(self.shared, "serde", 1, 9 * DAY)
        (self.shared / "debug" / ".cargo-lock").touch()
        with open(self.shared / "debug" / ".cargo-build-lock", "w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            out = subprocess.run([sys.executable, str(SWEEP), "--repo", str(self.repo), "--shared", str(self.shared), "--apply",
                                  "--no-notify", "--cap", "0"], capture_output=True, text=True)
        self.assertIn("Cargo is building there", out.stderr)
        self.kept(old)
        self.sweep("--apply", cap=0.1)
        self.gone(old)

    def scheduled(self, *args, **env):
        env = {"HOME": self.tmp.name, "PATH": os.environ["PATH"], "TREK_SHARED_TARGET": str(self.shared),
               "TREK_CARGO_LOCK": str(Path(self.tmp.name) / "lock"), **env}
        if sys.platform != "darwin":  # where only CARGO_TARGET_DIR moves the folder, and the sweep drops that
            args = ("--shared", str(self.shared), *args)
        return subprocess.run(["sh", str(SCRIPT), "--apply", "--scheduled", "--no-notify", "--repo", str(self.repo), *args],
                              capture_output=True, text=True, env=env, timeout=60)

    def test_the_hourly_run_does_nothing_under_the_cap(self):
        old = self.unit(self.shared, "serde", 1, 90 * DAY)
        out = self.scheduled("--prune-below", "1000000000")
        self.assertEqual((out.returncode, "nothing to do" in out.stdout), (0, True), out.stdout + out.stderr)
        self.kept(old)
        self.assertFalse((Path(self.tmp.name) / "lock").exists())  # nor takes the lock

    @unittest.skipUnless(shutil.which("lockf") or shutil.which("flock"), "no lock to take")
    def test_the_hourly_run_waits_for_a_build_then_leaves_it(self):
        import fcntl
        old = self.unit(self.shared, "serde", 1, 90 * DAY)
        with open(Path(self.tmp.name) / "lock", "w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            out = self.scheduled("--cap", "0.0001", TREK_SWEEP_LOCK_WAIT="1")
        self.assertEqual((out.returncode, "a build held the lock" in out.stdout), (0, True), out.stdout + out.stderr)
        self.kept(old)
        out = self.scheduled("--cap", "0.0001", TREK_SWEEP_LOCK_WAIT="1")
        self.assertEqual(out.returncode, 0, out.stdout + out.stderr)
        self.gone(old)

    def test_the_agent_keeps_the_lock_and_the_folder_it_was_installed_with(self):
        def agent(**extra):
            env = {"HOME": self.tmp.name, "PATH": os.environ["PATH"], **extra}
            out = subprocess.run(["sh", str(SCRIPT), "--print-agent"], capture_output=True, env=env, cwd=self.tmp.name)
            self.assertEqual(out.returncode, 0, out.stderr)
            return plistlib.loads(out.stdout)
        plain = agent()
        self.assertEqual(list(plain["EnvironmentVariables"]), ["PATH"])
        self.assertEqual(plain["StartCalendarInterval"], {"Minute": 15})
        self.assertIn("--scheduled", plain["ProgramArguments"])
        kept = agent(TREK_CARGO_LOCK="/tmp/mine.lock", TREK_SHARED_TARGET="mine & more")["EnvironmentVariables"]
        self.assertEqual(kept["TREK_CARGO_LOCK"], "/tmp/mine.lock")
        self.assertEqual(Path(kept["TREK_SHARED_TARGET"]).resolve(), Path(self.tmp.name).resolve() / "mine & more")

    def test_the_nested_shots_folder_is_swept_too(self):
        old = self.unit(self.shared / "shots", "gpui", 1, 9 * DAY)
        self.sweep("--apply", prune_below=1e9)
        self.gone(old)


if __name__ == "__main__":
    unittest.main()

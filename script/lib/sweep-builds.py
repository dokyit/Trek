#!/usr/bin/env python3
"""What script/sweep-builds.sh runs, under the machine's build lock: keeps Cargo's output in a budget.

Looks at two build folders: the one checkouts share, and the main checkout's own. What is in another
worktree is counted and never touched, whichever name it is reached by. Without --apply it only says
what would go.

A unit is one compiled crate variant: its `.fingerprint` folder, the files in deps/, build/ and
examples/ that carry the same hash, and the copy without a hash Cargo leaves of a finished program
(a hard link, or a clone on a Mac). Whole units go, record first, so Cargo never takes a missing file
for a built one: it builds the unit again when something needs it.

  1. Under --prune-below GiB free: units, and leftovers without a record, unused for --aged-days.
  2. Over --cap GiB for all targets together: units least recently used first, this workspace's own
     before the dependencies (which take longest to build). Test programs unused for --keep-tests-hours
     may go, everything else after --keep-hours.
  3. Under --notify-below GiB free: a notification.

Cargo reads a unit's record whenever it checks it, which is a use. The disk notes only the first read
after a file was written, though (macOS as Linux's relatime), so a record that was read may have been
read again at any time since: it counts as used now, and a run then sets its read time back below its
write time, for the next read to show. What it saw is kept in `.trek-used.json` in the build folder.
Running a program always shows.

A file with several names frees nothing until the last name goes, and is counted that way. After
deleting, everything is measured again, and more goes until the total is under the cap or nothing
that is left may go. (A Mac's clones share their blocks but can't be told from full copies, so the
total can read a little high.)

--scheduled is for the hourly run: it does nothing at all while the total is under the cap, and
notifies at most once a day.

Never followed: symbolic links. Never entered: a profile folder that holds a .dSYM or that Cargo is
building in, and `release` and `bundle` ones, since what shipped can only be read with those symbols.
"""
import argparse
import contextlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

try:
    import fcntl
except ImportError:  # Windows, which has no folder to sweep
    fcntl = None

GIB = 1024 ** 3
UNIT = re.compile(r"^(.+)-([0-9a-f]{16})$")
IN_FILE = re.compile(r"-([0-9a-f]{16})(?=[.]|$)")
KEPT_PROFILES = {"release", "bundle"}
USED = ".trek-used.json"


def real_dir(path):
    return path.is_dir() and not path.is_symlink()


def entries(path):
    try:
        return list(os.scandir(path))
    except OSError:
        return []


def files(path):
    """Every file at or under `path`, as lstat results; links are themselves, not what they name."""
    try:
        st = os.lstat(path)
    except OSError:
        return
    if not os.path.isdir(path) or os.path.islink(path):
        yield st
        return
    for entry in entries(path):
        yield from files(entry.path)


def size(path, seen=None):
    """Bytes on disk, a file with several names counted once per `seen`."""
    seen = set() if seen is None else seen
    total = 0
    for st in files(path):
        if (st.st_dev, st.st_ino) not in seen:
            seen.add((st.st_dev, st.st_ino))
            total += st.st_blocks * 512
    return total


def last_used(path):
    """When the record at `path` was last used: now, unless the next read would have shown."""
    return max((time.time() if st.st_atime_ns >= st.st_mtime_ns else st.st_mtime for st in files(path)), default=0)


def show_next_read(path):
    """Sets the read time of every file under `path` that was read back to before its write time."""
    for folder, _, names in os.walk(path):
        for name in names:
            file = os.path.join(folder, name)
            with contextlib.suppress(OSError):
                st = os.lstat(file)
                if st.st_atime_ns >= st.st_mtime_ns:
                    os.utime(file, ns=(st.st_mtime_ns - 10**9, st.st_mtime_ns), follow_symlinks=False)


def noted(target):
    """{record folder, from `target`: when a run last saw it used}."""
    try:
        seen = json.loads((target / USED).read_text())
        return {k: float(v) for k, v in seen.items()}
    except (OSError, ValueError, TypeError, AttributeError):
        return {}


def within(path, roots):
    """Whether `path` is one of `roots` or in one: the same folder, however its path is written (a
    link, other capitals, a Mac's /System/Volumes/Data)."""
    path = path.resolve()
    known = {(st.st_dev, st.st_ino) for st in (root.stat() for root in roots if root.exists())}
    return any((st.st_dev, st.st_ino) in known for st in (p.stat() for p in (path, *path.parents) if p.exists()))


def profiles(target, others=(), depth=4):
    """The folders under `target` Cargo builds a profile into, but for those to keep."""
    if not real_dir(target) or depth == 0 or within(target, others):
        return
    if (target / ".fingerprint").is_dir():
        parts = (".fingerprint", "deps", "build", "examples")
        if any((target / part).is_symlink() for part in parts):
            return  # what is behind a link is somebody else's
        if target.name not in KEPT_PROFILES and not has_symbols(target):
            yield target
        return
    for entry in entries(target):
        if entry.is_dir(follow_symlinks=False) and entry.name not in KEPT_PROFILES:
            yield from profiles(Path(entry.path), others, depth - 1)


@contextlib.contextmanager
def not_building(profile):
    """Cargo's own locks on a profile folder, for a build that didn't take the machine's; yields
    whether they were free."""
    held = []
    try:
        for entry in entries(profile):
            if re.fullmatch(r"[.]cargo(-\w+)?-lock", entry.name):
                held.append(open(entry.path, "rb"))
                fcntl.flock(held[-1], fcntl.LOCK_EX | fcntl.LOCK_NB)
        free = True
    except OSError:
        free = False
    try:
        yield free
    finally:
        for lock in held:
            lock.close()


def has_symbols(profile):
    folders = [profile, profile / "deps", profile / "examples"]
    return any(entry.name.endswith(".dSYM") for folder in folders for entry in entries(folder))


def copies(profile):
    """The files Cargo left without a hash beside the hashed ones: {name: (path, stat)}."""
    found = {}
    for folder in (profile, profile / "examples"):
        for entry in entries(folder):
            if entry.is_file(follow_symlinks=False) and not entry.name.startswith(".") and not IN_FILE.search(entry.name):
                with contextlib.suppress(FileNotFoundError):  # a build took it since the folder was listed
                    found.setdefault(entry.name.replace("-", "_"), []).append((entry.path, entry.stat(follow_symlinks=False)))
    return found


def units(profile):
    """[{name, used, test, paths}] of one profile folder; the record is the first of `paths`."""
    found = {}
    for entry in entries(profile / ".fingerprint"):
        match = UNIT.match(entry.name)
        if match:
            test = any(e.name.startswith("test-") for e in entries(entry.path))
            found[match[2]] = {"name": match[1], "used": last_used(entry.path), "test": test, "program": False,
                               "record": True, "paths": [entry.path]}
    plain = copies(profile)
    for folder in ("deps", "build", "examples"):
        for entry in entries(profile / folder):
            match = IN_FILE.search(entry.name)
            if not match:
                continue
            unit = found.get(match[1])
            if unit is None:
                name = entry.name[: match.start()].removeprefix("lib")
                unit = found[match[1]] = {"name": name, "used": 0, "test": False, "program": False, "record": False, "paths": []}
            unit["paths"].append(entry.path)
            if not unit["record"]:
                unit["used"] = max([unit["used"], *(max(st.st_mtime, st.st_atime) for st in files(entry.path))])  # no record: its own age
            if folder == "build" or not entry.is_file(follow_symlinks=False):
                continue
            try:
                st = entry.stat(follow_symlinks=False)
            except FileNotFoundError:  # a build took it since the folder was listed
                continue
            if match.end() == len(entry.name) and st.st_mode & 0o111:  # a program: running it is a use too
                unit["program"] = True
                unit["used"] = max(unit["used"], st.st_mtime, st.st_atime)
            for path, copy in plain.get(IN_FILE.sub("", entry.name).replace("-", "_"), []):
                same = (copy.st_dev, copy.st_ino) == (st.st_dev, st.st_ino)
                if same or (copy.st_size, copy.st_mtime_ns) == (st.st_size, st.st_mtime_ns):
                    unit["paths"].append(path)
                    unit["used"] = max(unit["used"], copy.st_mtime, copy.st_atime)
    for unit in found.values():
        unit["test"] = unit["test"] and unit["program"]
    return list(found.values())


class Links:
    """What deleting frees: a file's blocks go with the last of its names."""

    def __init__(self):
        self.left = {}

    def take(self, unit):
        freed = 0
        for path in unit["paths"]:
            for st in files(path):
                key = (st.st_dev, st.st_ino)
                self.left[key] = self.left.get(key, st.st_nlink) - 1
                if self.left[key] == 0:
                    freed += st.st_blocks * 512
        return freed


def remove(unit):
    for path in unit["paths"]:
        if os.path.isdir(path) and not os.path.islink(path):
            shutil.rmtree(path)
        else:
            Path(path).unlink(missing_ok=True)


def worktrees(repo):
    out = subprocess.run(["git", "-C", str(repo), "worktree", "list", "--porcelain"], capture_output=True, text=True)
    return [Path(line[9:]) for line in out.stdout.splitlines() if line.startswith("worktree ")]


def own_crates(repo):
    """The names this workspace's crates have in a target folder."""
    names = set()
    for manifest in repo.glob("crates/*/Cargo.toml"):
        match = re.search(r'^name\s*=\s*"([^"]+)"', manifest.read_text(), re.M)
        if match:
            names.add(match[1])
    return names


def plan(all_units, *, free, total, now, opts):
    """What goes, and why: [(unit, "aged" | "cap")]; and the bytes left then."""
    going, links, left = [], Links(), total

    def take(unit, why):
        nonlocal left
        unit["bytes"] = links.take(unit)
        left -= unit["bytes"]
        going.append((unit, why))

    if free < opts.prune_below * GIB:
        for unit in all_units:
            if now - unit["used"] > opts.aged_days * 86400:
                take(unit, "aged")
    gone = {id(u) for u, _ in going}

    def may_go(unit):
        hours = min(opts.keep_tests_hours, opts.keep_hours) if unit["test"] else opts.keep_hours
        return id(unit) not in gone and now - unit["used"] > hours * 3600

    for unit in sorted(filter(may_go, all_units), key=lambda u: (not u["own"], u["used"])):
        if left <= opts.cap * GIB:
            break
        take(unit, "cap")
    return going, left


def notify(text):
    if sys.platform == "darwin":
        subprocess.run(["osascript", "-e", "on run argv", "-e", 'display notification (item 1 of argv) with title "Trek builds"',
                        "-e", "end run", text], capture_output=True, timeout=20)


def notified_today(stamp):
    """Whether `stamp` says a notification went out in the last day; if not, says so from now on."""
    try:
        if time.time() - stamp.stat().st_mtime < 86400:
            return True
    except OSError:
        pass
    stamp.touch()
    return False


def folders(trees, shared):
    """The build folders to sweep, and those only to count."""
    others = [tree.resolve() for tree in trees[1:]]
    swept, counted = [], []

    def known(path):
        return any(path.samefile(other) for other in swept + counted)

    shared = shared.resolve()
    for path in [shared, trees[0] / "target.nosync", trees[0] / "target"]:
        if real_dir(path) and not known(path):
            (counted if within(path, others) else swept).append(path)
    for tree in trees[1:]:
        for path in (tree / "target", tree / "target.nosync"):
            if real_dir(path) and not known(path):
                counted.append(path)
    return swept, counted, others


def measure(swept, counted):
    seen = set()
    return {str(path): size(path, seen) for path in swept + counted}


def sweepable(swept, others, own, note):
    """Every unit that could go, with when it was last used; `note` keeps that for the next run."""
    found = []
    for target in swept:
        before, seen = noted(target), {}
        for profile in profiles(target, others):
            for unit in units(profile):
                unit.update(own=unit["name"] in own or unit["name"].replace("_", "-") in own, profile=profile)
                if unit["record"]:
                    key = os.path.relpath(unit["paths"][0], target)
                    unit["used"] = seen[key] = max(unit["used"], before.get(key, 0))
                found.append(unit)
        if note:  # first the note, then the read times it stands for
            new = target / f"{USED}.new"
            new.write_text(json.dumps(seen))
            os.replace(new, target / USED)
            for key in seen:
                show_next_read(target / key)
    return found


def delete(going, failed):
    """Deletes the units of `going`; returns those that went."""
    went = []
    for profile in dict.fromkeys(unit["profile"] for unit, _ in going):
        with not_building(profile) as free:
            for unit, why in going:
                if unit["profile"] != profile:
                    continue
                if not free:
                    failed[unit["paths"][0]] = f"{profile}: Cargo is building there"
                    continue
                try:
                    remove(unit)
                    went.append((unit, why))
                except OSError as error:
                    failed[unit["paths"][0]] = str(error)
    return went


def main(argv=None):
    # No short forms: sweep-builds.sh takes the lock when it reads --apply.
    p = argparse.ArgumentParser(prog="script/sweep-builds.sh", description="Keeps build output in a disk budget.", allow_abbrev=False)
    p.add_argument("--apply", action="store_true", help="delete; without it, only say what would go")
    p.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    p.add_argument("--shared", type=Path, required=True, help="the build folder checkouts share")
    p.add_argument("--cap", type=float, default=45, help="GiB for all targets together (45)")
    p.add_argument("--notify-below", type=float, default=180, help="GiB free (180)")
    p.add_argument("--prune-below", type=float, default=150, help="GiB free (150)")
    p.add_argument("--aged-days", type=float, default=7)
    p.add_argument("--keep-hours", type=float, default=6, help="the cap never takes what was used since (6)")
    p.add_argument("--keep-tests-hours", type=float, default=1, help="the same for test programs (1)")
    p.add_argument("--scheduled", action="store_true", help="do nothing under the cap; notify once a day at most")
    p.add_argument("--check", action="store_true", help="exit 0 over the cap and 3 under it, deleting nothing")
    p.add_argument("--no-notify", action="store_true")
    p.add_argument("--json", action="store_true")
    opts = p.parse_args(argv)

    trees = worktrees(opts.repo)
    if not trees:  # then nothing says which folders are another worktree's
        print(f"sweep-builds: git can't list the worktrees of {opts.repo}; nothing was looked at", file=sys.stderr)
        return 1
    swept, counted, others = folders(trees, opts.shared)
    disk = swept[0] if swept else trees[0]
    sizes = measure(swept, counted)
    total = sum(sizes.values())
    free = shutil.disk_usage(disk).free

    def tell(after, left):
        words = []
        if after < opts.notify_below * GIB:
            words.append(f"{after / GIB:.0f} GiB free, under {opts.notify_below:g}.")
        if left > opts.cap * GIB:
            words.append(f"Build output is {left / GIB:.0f} GiB, over {opts.cap:g}: the rest is in use or a worktree's.")
        if words and not opts.no_notify and not (opts.scheduled and notified_today(Path(__file__).with_name("notified"))):
            notify(" ".join(words))

    own = own_crates(trees[0])
    if opts.check:
        sweepable(swept, others, own, note=True)  # every hour, so that what is used shows as used
    if (opts.check or opts.scheduled) and total <= opts.cap * GIB:
        print(f"{free / GIB:.1f} GiB free; build output {total / GIB:.1f} GiB, under {opts.cap:g}: nothing to do")
        tell(free, total)
        return 3 if opts.check else 0
    if opts.check:
        print(f"{free / GIB:.1f} GiB free; build output {total / GIB:.1f} GiB, over {opts.cap:g}")
        return 0

    gone, failed, after, left_sizes = [], {}, free, sizes
    found = None
    while True:
        all_units = [u for u in sweepable(swept, others, own, note=opts.apply) if u["paths"][0] not in failed]
        found = len(all_units) if found is None else found
        going, left = plan(all_units, free=after, total=sum(left_sizes.values()), now=time.time(), opts=opts)
        if not opts.apply:
            gone = going
            break
        went = delete(going, failed)
        gone += went
        left_sizes = measure(swept, counted)
        left, after = sum(left_sizes.values()), shutil.disk_usage(disk).free
        if not went or left <= opts.cap * GIB:
            break

    by = {}
    for unit, why in gone:
        what = "test programs" if unit["test"] else "Trek's crates" if unit["own"] else "dependencies"
        row = by.setdefault((str(unit["profile"]), why, what), [0, 0])
        row[0] += 1
        row[1] += unit["bytes"]
    result = {"applied": opts.apply, "free_gib": round(free / GIB, 1), "free_after_gib": round(after / GIB, 1),
              "total_gib": round(total / GIB, 1), "cap_gib": opts.cap, "left_gib": round(left / GIB, 1), "left_bytes": left,
              "targets": {k: round(v / GIB, 1) for k, v in sizes.items()},
              "units": found, "going": len(gone), "going_gib": round((total - left) / GIB, 1),
              "rows": [{"where": w, "why": y, "what": k, "units": n, "gib": round(b / GIB, 1)} for (w, y, k), (n, b) in sorted(by.items())],
              "failed": sorted(set(failed.values()))}
    if opts.json:
        print(json.dumps(result, indent=1))
    else:
        print(f"{result['free_gib']} GiB free; build output {result['total_gib']} GiB of {opts.cap:g}")
        for where, gib in result["targets"].items():
            note = "" if Path(where) in swept else "  (a worktree's: counted, never touched)"
            print(f"  {gib:6.1f} GiB  {where}{note}")
        verb = "removed" if opts.apply else "would remove"
        for row in result["rows"]:
            print(f"  {verb} {row['units']} of {row['what']}, {row['gib']} GiB ({row['why']}) in {row['where']}")
        if opts.apply:
            print(f"removed {result['going_gib']} GiB; measured again: {result['left_gib']} GiB of build output, {result['free_after_gib']} GiB free")
        else:
            print(f"would remove {result['going_gib']} GiB; {result['left_gib']} GiB of build output would be left")
        if left > opts.cap * GIB:
            print("still over the cap: nothing else may go yet (used too recently, kept, or a worktree's)")
        for error in result["failed"][:5]:
            print(f"  couldn't remove: {error}", file=sys.stderr)
        if not opts.apply and gone:
            print("nothing was deleted; --apply does it")
    if opts.apply:
        tell(after, left)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

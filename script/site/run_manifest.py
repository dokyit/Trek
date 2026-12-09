"""Run a capture manifest (media/<platform>/<name>.cmds) against the isolated test app that
`trek-dev start` launched, as script/capture.ps1 does on Windows: comments and blank lines dropped,
`@REPO@` replaced, the whole manifest written as one batch, then wait for the app's `done`.

run_manifest.py SHOT_DIR MANIFEST REPO [TIMEOUT_SECONDS]
"""
import os
import sys
import time
from pathlib import Path

shot_dir, manifest, repo = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
timeout = float(sys.argv[4]) if len(sys.argv) > 4 else 900
lines = [
    line.replace("@REPO@", repo)
    for line in manifest.read_text().splitlines()
    if line.strip() and not line.lstrip().startswith("#")
]
done = shot_dir / "done"
if done.exists():
    done.unlink()
tmp = shot_dir / "cmd.tmp"
tmp.write_text("\n".join(lines) + "\n")
os.replace(tmp, shot_dir / "cmd")
t0 = time.time()
while not done.exists():
    if time.time() - t0 > timeout:
        sys.exit(f"timed out after {timeout:.0f}s running {manifest}")
    time.sleep(0.25)
out = done.read_text().strip()
if out != "ok":
    sys.exit(f"{manifest} failed:\n{out}")
missing = [
    line.split()[1]
    for line in lines
    if line.split()[0] == "shot" and not (shot_dir / f"{line.split()[1]}.png").exists()
]
if missing:
    sys.exit(f"no frame for: {', '.join(missing)}")
print(f"{manifest}: ok ({time.time() - t0:.0f}s)")

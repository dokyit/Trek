#!/usr/bin/env python3
"""Streaming CPU of two Trek builds, back to back in pairs, so machine load skews both alike.

Each run is `./bin/agent-cli perf stream` (the docs/PERFORMANCE.md method: a two-minute mock answer
at about 70 tokens a second, CPU over the stream, frame times) on a release build with `shots`.
Pairs alternate their order (A B, B A, A B ...) and every run waits for a 1-minute load under
MAX_LOAD (default 5); the load before and after is recorded with each run.

Usage: python3 -I stream_pairs.py <out.json> <tools_dir> <label_a>=<bin_a> <label_b>=<bin_b>   (env PAIRS, default 4)
"""
import json, os, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def load():
    return float(subprocess.run(["sysctl", "-n", "vm.loadavg"], capture_output=True, text=True).stdout.split()[1])


def main():
    out_path, tools = sys.argv[1], sys.argv[2]
    builds = [a.split("=", 1) for a in sys.argv[3:5]]
    pairs = int(os.environ.get("PAIRS", "4"))
    max_load = float(os.environ.get("MAX_LOAD", "5"))
    res = json.load(open(out_path)) if os.path.exists(out_path) else {"what": __doc__.strip().splitlines()[0], "runs": []}
    for p in range(pairs):
        order = builds if p % 2 == 0 else builds[::-1]
        for label, binary in order:
            waited = 0
            while load() >= max_load and waited < 2700:
                time.sleep(30)
                waited += 30
            l0 = load()
            with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as f:
                tmp = f.name
            rc = subprocess.run([str(ROOT / "bin/agent-cli"), "perf", "stream", "--bin", binary, "--tools", tools, "--out", tmp, "--json"],
                                cwd=ROOT, capture_output=True, text=True, timeout=900).returncode
            try:
                st = json.load(open(tmp)).get("stream", {})
            except (OSError, ValueError):
                st = {"error": f"rc {rc}"}
            os.unlink(tmp)
            run = {"pair": p + 1, "build": label, "load_before": round(l0, 2), "load_after": round(load(), 2), "waited_s": waited, **st}
            res["runs"].append(run)
            json.dump(res, open(out_path, "w"), indent=1)
            print(json.dumps(run), flush=True)
    for label, _ in builds:
        cpu = sorted(r["cpu_percent"] for r in res["runs"] if r["build"] == label and "cpu_percent" in r)
        res.setdefault("summary", {})[label] = {"runs": len(cpu), "cpu_percent_median": cpu[(len(cpu) - 1) // 2] if cpu else None,
                                                "cpu_percent_all": cpu}
    json.dump(res, open(out_path, "w"), indent=1)
    print(json.dumps(res["summary"]))


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""What VoiceOver can read in an isolated Trek: axprobe (scripts/axprobe.swift) on the working
window (a new thread, the screen the first run measured as "empty thread"), then on Settings ›
General, then on a thread with a finished answer. Isolated profile, mock agent, Trek's test display.
Usage: python3 -I ax_trek.py <trek_bin> <axprobe> <out.json> [label]
"""
import importlib.machinery, importlib.util, json, os, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
loader = importlib.machinery.SourceFileLoader("agentcli", str(ROOT / "bin" / "agent-cli"))
spec = importlib.util.spec_from_loader("agentcli", loader)
ac = importlib.util.module_from_spec(spec)
loader.exec_module(ac)


def probe(axprobe, pid):
    out = subprocess.run([axprobe, str(pid)], capture_output=True, text=True, timeout=240, env={**os.environ, "AX_WAIT": "4"}).stdout.strip()
    try:
        return json.loads(out)
    except ValueError:
        return {"error": out[:300]}


def main():
    trek, axprobe, out_path = sys.argv[1:4]
    label = sys.argv[4] if len(sys.argv) > 4 else "trek"
    work = Path(tempfile.mkdtemp(prefix="trek-ax-"))
    res = json.load(open(out_path)) if os.path.exists(out_path) else {
        "what": "axprobe (scripts/axprobe.swift): the macOS accessibility tree VoiceOver reads, after setting AXManualAccessibility; walked twice"}
    r = {}
    with ac.PerfTrek(trek, work, "ax", force_active=True, test_display=True) as t:
        t.wait_line("startup", timeout=120)
        t.batch(["new", "wait 1500"], timeout=60)
        probe(axprobe, t.proc.pid)  # the first read turns the tree on
        time.sleep(2)
        r["empty_thread"] = probe(axprobe, t.proc.pid)
        t.batch(["route settings:general", "wait 1500"], timeout=60)
        r["settings_general"] = probe(axprobe, t.proc.pid)
        t.batch(["route draft", "send Walk me through how the app starts", "wait idle 30000", "wait 1000"], timeout=90)
        r["thread_with_answer"] = probe(axprobe, t.proc.pid)
    res[label] = r
    json.dump(res, open(out_path, "w"), indent=1)
    print(json.dumps({k: {x: v.get(x) for x in ("nodes", "controls", "named_controls", "static_texts")} for k, v in r.items()}, indent=1))


if __name__ == "__main__":
    main()

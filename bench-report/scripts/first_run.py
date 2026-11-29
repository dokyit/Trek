#!/usr/bin/env python3
"""First run, counted: an isolated Trek with a fresh profile (onboarding due, nothing granted) and,
with REAL=1, the agents installed on this Mac (Claude Code on the owner's plan), driven from the
first screen to a first answer the way a new user would take the shortest path.

Records every screen (a `shot`), every click, what had to be typed, the elements on screen at each
step (so a permission card or prompt would show), the agent the composer opened on, and the time
from launch to the answer's first token. The isolated app runs on Trek's invisible test display.
Usage: python3 -I first_run.py <trek_bin> <out.json> <shots_dir>
"""
import importlib.machinery, importlib.util, json, os, re, shutil, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
loader = importlib.machinery.SourceFileLoader("agentcli", str(ROOT / "bin" / "agent-cli"))
spec = importlib.util.spec_from_loader("agentcli", loader)
ac = importlib.util.module_from_spec(spec)
loader.exec_module(ac)

# A first launch: no [onboarding] table, no default agent; imports, notifications and updates off.
FIRST_SETTINGS = """[import]
claude_code = false
codex = false
opencode = false

[notifications]
mode = "off"
dock_badge = false
menu_bar_icon = false

[updates]
auto_check = false
auto_download = false
"""

PERMISSION_WORDS = re.compile(r"permission|accessibility|screen recording|full disk|microphone|allow", re.I)


def main():
    trek, out_path, shots = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    shots.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="trek-first-run-"))
    proj = work / "first-project"
    proj.mkdir()
    subprocess.run(["git", "init", "-q"], cwd=proj)
    t = ac.PerfTrek(trek, work, "first", force_active=True, test_display=True)
    (t.data / "settings.toml").write_text(FIRST_SETTINGS)
    real = os.environ.get("REAL") == "1"
    if real:
        t.env.pop("TREK_MOCK_AGENT", None)
        t.env["TREK_REAL_AGENTS"] = "1"
    res = {"real_agents": real, "steps": [], "clicks": 0, "typed": [], "keys": []}

    def elements():
        t.batch(["elements"], timeout=60)
        return (t.shot / "elements.txt").read_text(errors="replace")

    def step(name, note):
        t.batch([f"shot fr-{len(res['steps']) + 1}-{name}"], timeout=60)
        el = elements()
        res["steps"].append({"screen": name, "note": note, "permission_words_on_screen": sorted(set(m.lower() for m in PERMISSION_WORDS.findall(el)))})
        (shots / f"fr-{len(res['steps'])}-{name}.elements.txt").write_text(el)
        return el

    with t:
        launched = time.time()
        # Onboarding is drawn before the main window, so `perf: startup` doesn't come first: the
        # harness answering a command is the sign the app is up.
        t.batch(["wait 3000"], timeout=120)  # the intro animation's length (2.6 s)
        el = step("first-screen", "what a new user sees first")
        # `elements.txt` lines: `<id> <Role> "<label>" @ x,y wxh`; the button labelled Get started.
        start = next((m.group(1) for m in re.finditer(r'^(\S+) \w+ "([^"]*)"', el, re.M) if re.search(r"get started", m.group(2), re.I)), None)
        res["get_started_id"] = start
        if not start:
            res["error"] = "no Get started element on the first screen"
        else:
            t.batch([f"click {start}", "wait 1500"], timeout=60)
            res["clicks"] += 1
            el = step("after-get-started", "one click on Get started")
            t.batch(["type Reply with just the word hi.", "key enter"], timeout=60)
            res["typed"].append("Reply with just the word hi.")
            res["keys"].append("Return")
            try:
                ft = t.wait_line("first_token", timeout=180)
                res["launch_to_first_token_s"] = round(time.time() - launched, 1)
                res["first_token_ms_after_return"] = round(float(ft.get("ms", 0)))
            except Exception as e:
                res["first_token"] = f"none: {str(e)[:160]}"
            try:
                t.batch(["wait idle 180000"], timeout=200)
            except Exception as e:
                res["idle_wait"] = str(e)[:160]
            step("first-answer", "the first answer")
        log = "\n".join(p.read_text(errors="replace") for p in (t.data / "logs").glob("trek-*.log"))
        res["log_permission_lines"] = [l[-200:] for l in log.splitlines() if re.search(r"permission|tcc|AXIsProcessTrusted|CGRequest", l, re.I)][:20]
        res["agent_lines"] = [l[-200:] for l in log.splitlines() if re.search(r"best agent|default agent|claude-code", l, re.I)][:10]
        settings = (t.data / "settings.toml").read_text(errors="replace")
        res["settings_after"] = settings[:1500]
    for p in (t.shot).glob("fr-*.png"):
        shutil.copy2(p, shots / p.name)
    json.dump(res, open(out_path, "w"), indent=1)
    print(json.dumps({k: v for k, v in res.items() if k not in ("settings_after",)}, indent=1))
    shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Builds bench-report/index.html from bench-report/results/*.json and research/field/*.csv.
Run from anywhere: python3 bench-report/scripts/build_report.py"""
import csv, json, os, re
from pathlib import Path
from report_lib import CSS, esc, fmt, hbar, table

HERE = Path(__file__).resolve().parent
REP = HERE.parent
RES = REP / "results"


def scrub_results():
    """Local paths (the account name, the session's scratch folder) never reach the published results."""
    for f in list(RES.glob("*.json")) + list((REP / "research").rglob("*.json")):
        t = f.read_text(errors="replace")
        t2 = re.sub(r'[^"\s\\]*claude-501/[^"\s\\]*?/scratchpad/', "<scratch>/", t)
        t2 = re.sub(r"-Users-[A-Za-z0-9]+-[A-Za-z0-9-]*", "<path>", t2)
        t2 = re.sub(r"/Users/[^/\s\"]+/", "~/", t2)
        t2 = re.sub(r"/var/folders/[^\"\s]*", "<tmp>", t2)
        if t2 != t:
            f.write_text(t2)


scrub_results()


def load(name, default=None):
    p = RES / name
    return json.load(open(p)) if p.exists() else default


apps = load("apps.json", {})
perf = load("trek-perf.json", {})
stress = load("trek-stress.json", {})
tokens = load("tokens-hi.json", {})
ax_trek = load("trek-accessibility.json", {})
ax_pass = load("ax-pass.json", {})
real = load("trek-real-use.json", {})
design_a = load("design-blind-a.json", {})
design_b = load("design-blind-b.json", {})
tb = load("terminal-bench.json", {})
real10 = load("trek-real10.json", {})
boards = load("leaderboards.json", [])
subs = load("subscriptions.json", {})
# Codex, Devin and Gemini CLI first failed to launch (flags their versions reject, workspace trust); they
# were run again the same night with fixed flags, and those runs replace the failed ones.
for _app, _r in (load("subscriptions-rerun.json", {}) or {}).items():
    if isinstance(_r, dict) and "runs" in _r:
        subs[_app] = {**_r, "rerun": True}
tbl = load("tb-local.json", {})
tbo = load("tb-openrouter.json", {})
# The 29 Nov rerun against Trek 0.4.72. The 27 Nov files above stay as the "0.4.71" side: they were
# measured on main 242fdff8, between 0.4.69 and 0.4.71 (0.4.70 and 0.4.71 changed CI, a Browser
# crash and a machines fix, none of the measured paths); launch, idle and streaming CPU were also
# measured on a real 0.4.71 build today (trek-perf-0471.json, stream-pairs.json).
perf72 = load("trek-perf-0472.json", {})
perf71 = load("trek-perf-0471.json", {})
stress72 = load("trek-stress-0472.json", {})
real10_72 = load("trek-real10-0472.json", {})
ax72 = load("trek-accessibility-0472.json", {})
first72 = load("first-run-0472.json", {})
tokens72 = load("tokens-hi-0472.json", {})
tbo72 = load("tb-openrouter-0472.json", {})
design_a72 = load("design-blind-a-0472.json", {})
design_b72 = load("design-blind-b-0472.json", {})
pairs = load("stream-pairs.json", {})
apps_old = load("apps-2026-11-27.json", {})
# The head-to-head compares only tasks every harness and the untouched baseline finished with a
# verdict in the 29 Nov run (a spend-guard stop or an unrepaired setup failure leaves a task out),
# and 27 Nov's numbers are taken over the same tasks.
_H6 = {"nop", "trek-direct", "opencode", "droid", "claude-code", "codex"}
if tbo72.get("runs"):
    _done = {}
    for _r in tbo72["runs"]:
        if _r.get("tests"):
            _done.setdefault(_r["task"], set()).add(_r["harness"])
    TB_TASKS = [t for t in dict.fromkeys(r["task"] for r in tbo72["runs"]) if _done.get(t, set()) >= _H6]
    TB_LEFT_OUT = [t for t in dict.fromkeys(r["task"] for r in tbo72["runs"]) if t not in TB_TASKS]
    tbo72 = {**tbo72, "runs": [r for r in tbo72["runs"] if r["task"] in TB_TASKS]}
    tbo = {**tbo, "runs": [r for r in tbo.get("runs", []) if r["task"] in TB_TASKS]}
else:
    TB_TASKS, TB_LEFT_OUT = [], []
perf_before, stress_before, real10_before, tokens_before, tbo_before = perf, stress, real10, tokens, tbo
design_a_before, design_b_before = design_a, design_b
perf = perf72 or perf
stress = stress72 or stress
real10 = real10_72 or real10
tokens = tokens72 if tokens72.get("runs") else tokens
tbo = tbo72 if tbo72.get("runs") else tbo
design_a = design_a72 or design_a
design_b = design_b72 or design_b
ademark = list(csv.DictReader(open(REP / "research/field/ademark.csv")))
features = list(csv.DictReader(open(REP / "research/field/features.csv")))
from report_text import make_text, SHOTS  # noqa: E402


def med(app, key):
    return (apps.get(app, {}).get("median") or {}).get(key)


# ---------------------------------------------------------------- performance charts
APP_ORDER = [a for a in apps if not apps[a].get("skipped") and apps[a].get("median") and "baseline" not in a]
trek_idle = perf.get("idle", {}).get("100_threads", {})
trek_launch = perf.get("launch", {})


def g0(d, *ks):
    for k in ks:
        if not isinstance(d, dict):
            return None
        d = d.get(k)
    return d


def perf_rows(key, trek_value, trek_note, v71=None):
    rows = [("Trek 0.4.72", trek_value, trek_note)] + ([("Trek 0.4.71 (today)", v71, "same method, minutes apart")] if v71 is not None else [])
    for a in APP_ORDER:
        v = med(a, key)
        if v is not None:
            rows.append((a, v, ""))
    return rows


baseline_launch = [med(a, "launch_ms") for a in apps if "baseline" in a and med(a, "launch_ms")]
ls_floor = min(baseline_launch) if baseline_launch else None

chart_mem = hbar(perf_rows("footprint_mb", trek_idle.get("footprint_mb"), "100 threads, empty profile", g0(perf71, "idle", "100_threads", "footprint_mb"))
                 + ([("Trek (owner's, real use)", real.get("trek_main_footprint_mb"), "4.7 h, 782 threads, 37 tabs")] if real else []),
                 "Memory at idle, all of the app's processes (footprint, MB; lower is better)", " MB",
                 note="Competitors: the owner's own profile as installed, 25 s after launch, summed over every process the app is "
                      "responsible for (renderers, GPU, helpers, any agent server it starts at launch), median of 3. Trek: an isolated "
                      "profile with 100 seeded threads, no agent running (docs/PERFORMANCE.md method). The owner's real Trek after 4 h 41 m "
                      f"with 782 threads: {real.get('trek_main_footprint_mb', '–')} MB.")
chart_launch = hbar(perf_rows("launch_ms", trek_launch.get("warm_100_threads_ms"), "spawn to first frame", g0(perf71, "launch", "warm_100_threads_ms")),
                    "Launch to first window (ms; lower is better)", " ms",
                    note="Competitors: `open -g` to the first on-screen window, median of 3 warm launches. Trek: process spawn to its first "
                         "painted frame (no Launch Services). " + (f"The `open -g` path itself costs at least {fmt(ls_floor)} ms "
                         "(Calculator/TextEdit, same method), so add about that to Trek's bar for a like-for-like reading." if ls_floor else ""))
chart_cpu = hbar(perf_rows("idle_cpu_pct", trek_idle.get("cpu_percent"), "window behind others"),
                 "CPU while idle (% of one core; lower is better)", "%", digits=2,
                 note="Competitors: 30 s, 25 s after launch, window launched in the background (may be partly visible). Trek: 60 s, window "
                      "behind others (macOS stops drawing it), so Trek's figure is a best case; on screen it measured 0.13–0.20% in docs/PERFORMANCE.md.")
chart_proc = hbar(perf_rows("processes", 1, "+ about 6 per live agent session"), "Processes at idle (lower is better)", "",
                  note="Trek runs one process until a thread starts; a Claude Code session then adds the CLI (≈150–255 MB) and Trek's MCP helpers (≈2 MB each). Since 0.4.72 they end once the thread has been idle for 90 s.")

# ADEMark published (their machine), for context
def ade_val(row, col):
    v = row.get(col, "")
    try:
        return float(v)
    except ValueError:
        return None


ade_rows_mem = [(r["app"], ade_val(r, "A5/total memory at rest total (MB)"), "") for r in ademark]
ade_rows_hi = [(r["app"], ade_val(r, "B1/total hello tokens (hi) (tokens)"), "") for r in ademark]
trek_hi = None
if tokens.get("runs"):
    tr = [r["input_total"] for r in tokens["runs"] if r["run"].startswith("trek")]
    br = [r["input_total"] for r in tokens["runs"] if r["run"].startswith("bare-")]
    trek_hi, bare_hi = sorted(tr)[0], sorted(br)[0]
    # Place Trek on ADEMark's scale by its measured difference from the bare CLI (both measured here).
    ade_bare = next((ade_val(r, "B1/total hello tokens (hi) (tokens)") for r in ademark if r["app"] == "Bare CLI"), None)
    if ade_bare:
        ade_rows_hi.append(("Trek (est.)", ade_bare + (trek_hi - bare_hi), "bare CLI + Trek's measured Δ"))
chart_hi = hbar(ade_rows_hi, "Tokens sent for “hi” (ADEMark's numbers; Trek placed by its measured difference)", "",
                note="ADEMark measured 15 apps on a Mac mini M4 (12 Nov 2026). Trek is not in ADEMark; here its 'hi' was measured with Claude Code "
                     f"2.1.x on this Mac with Trek's exact flags: {fmt(trek_hi)} tokens vs {fmt(bare_hi) if trek_hi else '–'} for the bare CLI with the same "
                     "user config, then placed on ADEMark's scale as the bare CLI's ADEMark value plus that difference.")

# ---------------------------------------------------------------- stress
thr = stress.get("threads", {})
swarm = stress.get("swarm", {})
tabs = stress.get("browser", {})


def g(d, *ks):
    for k in ks:
        if not isinstance(d, dict):
            return None
        d = d.get(k)
    return d


def was(old, new, unit="", digits=0):
    """`old → new` for a 0.4.71 → 0.4.72 column; just `new` when there is no old number."""
    if old is None or new is None:
        return fmt(new, unit, digits) if new is not None else "–"
    return f"{fmt(old, unit, digits)} → <b>{fmt(new, unit, digits)}</b>"


thr_b, swarm_b, tabs_b = stress_before.get("threads", {}), stress_before.get("swarm", {}), stress_before.get("browser", {})
thread_rows = []
for n, r in sorted(((k, v) for k, v in thr.items() if k.isdigit()), key=lambda kv: int(kv[0])):
    b = thr_b.get(n, {})
    thread_rows.append([f"{int(n):,}", was(b.get("launch_ms"), r.get("launch_ms"), " ms"), was(b.get("footprint_mb"), r.get("footprint_mb"), " MB"), fmt(r.get("drawn_footprint_mb"), " MB"),
                        fmt(r.get("idle_cpu_pct"), "%", 2), f'{g(r, "sidebar_scroll", "frame_p50") or "–"} / {g(r, "sidebar_scroll", "frame_p95") or "–"} ms',
                        f'{g(r, "open_thread", "painted") or "–"} ms', f'{g(r, "typing", "latency_p50") or "–"} / {g(r, "typing", "latency_p95") or "–"} ms',
                        fmt(r.get("load"), "", 1)])
swarm_rows = []
for k, r in swarm.items():
    if not isinstance(r, dict) or "agents" not in r:
        continue
    kind, n = k.rsplit("-", 1)
    b = swarm_b.get(k, {})
    swarm_rows.append([("Streaming answers" if kind == "stream" else "Sub-agents (delegate)") + f" × {n}", fmt(r.get("footprint_before_mb"), " MB"),
                       was(b.get("footprint_peak_mb"), r.get("footprint_peak_mb"), " MB"), was(b.get("cpu_pct_of_one_core"), r.get("cpu_pct_of_one_core"), "%", 1),
                       (f'{g(r, "frames", "frame_p50")} / {g(r, "frames", "frame_p95")} ms' if g(r, "frames", "frames") not in (None, "0") else "nothing to draw"), f'{g(r, "typing_during", "latency_p95") or "–"} ms',
                       f'{g(r, "open_thread_during", "painted") or "–"} ms', "yes" if r.get("all_turns_ended") is True else esc(str(r.get("all_turns_ended")))[:60],
                       esc(g(r, "sessions_line", "alive") or "–"), fmt(r.get("load"), "", 1)])
tab_rows = []
for n, r in sorted(((k, v) for k, v in tabs.items() if k.isdigit()), key=lambda kv: int(kv[0])):
    b, a = tabs_b.get(n, {}), r.get("after_idle") or {}
    tab_rows.append([n, fmt(r.get("new_tab_ms_p50"), " ms"), fmt(r.get("new_tab_ms_last10_p50"), " ms"),
                     was(b.get("total_footprint_mb"), r.get("total_footprint_mb"), " MB") + f' <span class="sub">({r.get("webkit_processes", "–")} WebKit)</span>',
                     (fmt(a.get("total_footprint_mb"), " MB") + f' <span class="sub">({a.get("webkit_processes", "–")} WebKit, {a.get("suspended", "–")} suspended)</span>') if a else "–",
                     f'{g(r, "typing", "latency_p95") or "–"} / {g(a, "typing", "latency_p95") or "–"} ms', fmt(a.get("wake_ms"), " ms") if a else "–",
                     esc(str(r.get("tabs_kept")))[:40], fmt(r.get("load"), "", 1)])

chart_thr = hbar([(f"Trek, {int(n):,} threads", r.get("footprint_mb"), f"scroll p95 {g(r, 'sidebar_scroll', 'frame_p95')} ms") for n, r in thr.items() if n.isdigit()],
                 "Trek's memory at idle by threads in the sidebar (footprint, MB)", " MB",
                 note=f"0.4.72. The 10,000-thread launch was {fmt(g(thr, '10000', 'launch_ms'), ' ms')} (0.4.71: {fmt(g(thr_b, '10000', 'launch_ms'), ' ms')}).")
_tab_bars = []
for n, r in sorted(((k, v) for k, v in tabs.items() if k.isdigit()), key=lambda kv: int(kv[0])):
    _tab_bars.append((f"{int(n)} tabs, 0.4.71 (27 Nov)", g(tabs_b, n, "total_footprint_mb"), f"{g(tabs_b, n, 'webkit_processes')} WebKit processes"))
    _tab_bars.append((f"{int(n)} tabs, 0.4.72 as opened", r.get("total_footprint_mb"), f"{r.get('webkit_processes')} WebKit processes"))
    if r.get("after_idle"):
        _tab_bars.append((f"{int(n)} tabs, 0.4.72 after 10 min idle", g(r, "after_idle", "total_footprint_mb"), f"{g(r, 'after_idle', 'webkit_processes')} WebKit processes"))
chart_tabs = hbar(_tab_bars, "Trek plus its WebKit processes by open Browser tabs (MB)", " MB",
                  note="0.4.72 suspends a background tab nobody has had in front for 10 minutes: its page and web process go, a picture stays until it is shown again.")

# ---------------------------------------------------------------- agent quality (three free sources)
def quality_html():
    out = []
    # 1. published boards
    rows = []
    for b in boards:
        src = f'<a href="{esc(b.get("url", ""))}">{esc(b.get("source_name") or b.get("benchmark"))}</a>, {esc(b.get("date", ""))}'
        rows.append({"cls": "trek" if str(b.get("app", "")).startswith("Trek") else "", "cells": [
            esc(b.get("app", "")), esc(f'{b.get("benchmark", "")} {b.get("version") or ""}'.strip()), esc(b.get("model", "") or "–"),
            f'<b>{esc(b.get("score", ""))}</b>{esc(b.get("unit", "") or "")}', src, esc(b.get("status", "")), esc((b.get("note") or "")[:140])]})
    full = json.load(open(REP / "research/field/leaderboards-verified.json")) if (REP / "research/field/leaderboards-verified.json").exists() else []
    full_rows = [[esc(x.get("app")), esc(f'{x.get("benchmark")} {x.get("version") or ""}'), esc(x.get("model") or "–"), esc(f'{x.get("score")} {x.get("unit") or ""}'),
                  f'<a href="{esc(x.get("url"))}">link</a>, {esc(x.get("date"))}', esc(x.get("status"))] for x in full]
    out.append("<h3>1. Published leaderboards (the headline numbers)</h3>" + T["quality_boards_intro"]
               + table(["App / harness", "Benchmark", "Model", "Score", "Source and date", "Checked", "Note"], rows)
               + f"<details><summary>All {len(full)} verified rows, with every board's link and date</summary>"
               + table(["App", "Benchmark", "Model", "Score", "Source", "Checked"], full_rows) + "</details>")
    # 2. each app on its own plan
    rows = []
    for app, r in (subs.items() if isinstance(subs, dict) else []):
        if not isinstance(r, dict) or "runs" not in r:
            continue
        runs = r["runs"]
        n = len(runs)
        solved = sum(1 for x in runs if x.get("passed"))
        tp = sum(x.get("tests_passed", 0) for x in runs)
        tt = sum(x.get("tests_total", 0) for x in runs)
        secs = sorted(x.get("secs", 0) for x in runs)
        # From each app's own config where it says (the parsed output named Claude Code's background model).
        models = [{"Claude Code": "Opus (the plan default in ~/.claude/settings.json)", "Trek (Claude Code inside Trek)": "Opus 5.5 (Trek's Claude Code default)",
                   "Codex": "GPT-6 Astra, medium effort (~/.codex/config.toml)"}.get(app, "plan default, not reported")]
        rows.append({"cls": "trek" if app.startswith("Trek") else "", "cells": [
            esc(app), f"<b>{solved} / {n}</b>", f"{tp} / {tt}", f"{secs[len(secs)//2] if secs else '–'} s", esc(", ".join(models)[:80] or "plan default"),
            esc(r.get("stopped", "") or "–"), "this Mac, 27–28 Nov" + (" (rerun after a launch-flag fix)" if r.get("rerun") else "")]})
    out.append("<h3>2. Each app on its own plan (not the same model)</h3>" + T["quality_subs_intro"]
               + table(["App", "Exercises solved", "Unit tests passed", "Median time", "Model reported", "Stopped early", "Source"], rows, "data nums"))
    # 3. same model, five harnesses (OpenRouter)
    runs3 = tbo.get("runs", []) if isinstance(tbo, dict) else []
    def tests(x):
        t = x.get("tests") or ""
        return tuple(int(v) for v in t.split("/")) if "/" in t else None
    base = {x["task"]: tests(x) for x in runs3 if x["harness"] == "nop" and tests(x)}
    HN = {"trek-direct": "Trek (Direct harness)", "droid": "Factory Droid (BYOK)", "opencode": "OpenCode", "codex": "Codex", "claude-code": "Claude Code (via LiteLLM)"}
    order_h = ["trek-direct", "droid", "opencode", "codex", "claude-code"]
    trek_cost = {}
    jobs_or = Path.home() / ("Developer/trek-bench-study/jobs-or-2026-11-29" if tbo is tbo72 else "Developer/trek-bench-study/jobs-or-2026-11-27")
    for f in jobs_or.glob("trek-direct__*/*/agent/trek-result.json"):
        try:
            trek_cost[f.parts[-4].split("__", 1)[1]] = json.load(open(f)).get("cost_usd") or 0
        except (OSError, ValueError):
            pass
    agg, per = {}, {}
    for x in runs3:
        if x["harness"] == "nop" or x["task"] not in base:
            continue
        a2 = agg.setdefault(x["harness"], dict(n=0, verdicts=0, passed=0, gained=0, lost=0, improved=0, capped=0, secs=[], tin=0, tout=0, after=0, total=0, frac=[]))
        a2["n"] += 1
        t = tests(x)
        per.setdefault(x["task"], {})[x["harness"]] = t
        if t:
            a2["verdicts"] += 1
            d0 = t[0] - base[x["task"]][0]
            a2["gained"] += max(d0, 0); a2["lost"] += max(-d0, 0); a2["improved"] += d0 > 0
            a2["after"] += t[0]; a2["total"] += t[1]
            a2["frac"].append(t[0] / t[1] - base[x["task"]][0] / base[x["task"]][1])
            a2["passed"] += (x.get("reward") or 0) >= 1 or t[0] == t[1]
        a2["capped"] += "timed out" in (x.get("exception") or "")
        a2["secs"].append(x.get("agent_secs") or 0)
        a2["tin"] += x.get("tokens_in") or 0; a2["tout"] += x.get("tokens_out") or 0
    def gained(res):
        rr = res.get("runs", []) if isinstance(res, dict) else []
        b0 = {x["task"]: tests(x) for x in rr if x["harness"] == "nop" and tests(x)}
        out = {}
        for x in rr:
            if x["harness"] != "nop" and x["task"] in b0 and tests(x):
                out[x["harness"]] = out.get(x["harness"], 0) + tests(x)[0] - b0[x["task"]][0]
        return out
    before_g = gained(tbo_before) if tbo is not tbo_before else {}

    def frac_gain(res):
        rr = res.get("runs", []) if isinstance(res, dict) else []
        b0 = {x["task"]: tests(x) for x in rr if x["harness"] == "nop" and tests(x)}
        out = {}
        for x in rr:
            if x["harness"] != "nop" and x["task"] in b0 and tests(x):
                out.setdefault(x["harness"], []).append(tests(x)[0] / tests(x)[1] - b0[x["task"]][0] / b0[x["task"]][1])
        return {h: sum(v) / len(v) for h, v in out.items()}
    before_f = frac_gain(tbo_before) if tbo is not tbo_before else {}
    rows = []
    spent_total = (tbo.get("spend_end") or {}).get("spent_usd", tbo.get("spent_usd")) if isinstance(tbo, dict) else None
    trek_billed = sum(trek_cost.values())
    est = {h: agg[h]["tin"] * 0.09 / 1e6 + agg[h]["tout"] * 0.18 / 1e6 for h in agg if h != "trek-direct"}
    for h in sorted(agg, key=lambda k: -(agg[k]["gained"] - agg[k]["lost"])):
        a2 = agg[h]
        secs = sorted(a2["secs"]); med = secs[len(secs) // 2] if secs else 0
        if h == "trek-direct":
            cost = f"${trek_billed:.2f} (billed, per run)"
        elif isinstance(spent_total, (int, float)) and sum(est.values()):
            cost = f"≈${(spent_total - trek_billed) * est[h] / sum(est.values()):.2f} (share of the bill)"
        else:
            cost = "–"
        rows.append({"cls": "trek" if h.startswith("trek") else "", "cells": [esc(HN[h]), f"{a2['verdicts']} / {a2['n']}", f"<b>+{a2['gained']}</b> / −{a2['lost']}",
                     (f"{before_g[h]:+d} → <b>{a2['gained'] - a2['lost']:+d}</b>" if h in before_g else "–"),
                     (f"{(before_f.get(h) or 0) * 100:+.1f} → <b>{sum(a2['frac']) / len(a2['frac']) * 100:+.1f}</b> pts" if a2["frac"] and h in before_f else (f"<b>{sum(a2['frac']) / len(a2['frac']) * 100:+.1f}</b> pts" if a2["frac"] else "–")),
                     f"{a2['improved']}", f"{a2['passed']}", f"{a2['after']} / {a2['total']}", f"{a2['tin'] / 1e6:.1f}M / {a2['tout'] / 1e3:.0f}k", cost,
                     f"{med // 60}m {med % 60:02d}s", str(a2["capped"])]})
    bt = sum(v[0] for v in base.values()); btt = sum(v[1] for v in base.values())
    spent = (tbo.get("spend_end") or {}).get("spent_usd", tbo.get("spent_usd")) if isinstance(tbo, dict) else None
    chart = hbar([(HN[h], agg[h]["gained"] - agg[h]["lost"], f"{agg[h]['improved']} tasks improved") for h in agg],
                 "Verifier tests gained over the untouched tasks, same model (higher is better)", "", lower_is_better=False,
                 note="Sum over the 15 tasks of (tests passing after the run − tests passing on the untouched task). DeepSeek V4 Flash via OpenRouter, one trial, 25-minute cap.")
    ptrows = []
    for task in [t for t in dict.fromkeys(x["task"] for x in runs3) if t in base]:
        b0 = base[task]
        cells = [esc(task), f"{b0[0]}/{b0[1]}"]
        best = max(((per.get(task, {}).get(h) or (0, 0))[0] for h in order_h), default=0)
        for h in order_h:
            t = per.get(task, {}).get(h)
            if t is None:
                cells.append("no verdict")
            else:
                mark = "<b>" if t[0] == best and t[0] > b0[0] else ""
                cells.append(f"{mark}{t[0]}/{t[1]}{'</b>' if mark else ''}")
        ptrows.append(cells)
    out.append("<h3>3. One model, five harnesses (the same-model head-to-head)</h3>" + T["quality_local_intro"] + chart
               + table(["Harness (DeepSeek V4 Flash via OpenRouter, this Mac)", "Runs with a verdict", "Tests gained / lost", "Net tests: 27 Nov → 29 Nov", "Per-task score: 27 Nov → 29 Nov", "Tasks improved", "Tasks fully passed",
                        "Tests passing after", "Tokens in / out", "Cost", "Median time", "Hit the 25-min cap"], rows, "data nums")
               + f"<p class='sub'>The 15 untouched tasks (Harbor's nop agent, no model) already pass {bt} of {btt} verifier tests; a harness that changes nothing scores exactly that. "
               + (f"Billed on OpenRouter for the whole head-to-head: <b>${spent:.2f}</b>. " if isinstance(spent, (int, float)) else "")
               + "Only Trek's adapter records each run's billed cost. The others' are the rest of the bill split by their reported tokens at DeepSeek V4 Flash's list price "
               + "($0.09 / $0.18 per million): an allocation, not a measurement, since cache discounts differ by harness.</p>"
               + "<details><summary>Tests passing per task, per harness (bold: the best on that task, when it beat the untouched state)</summary>"
               + table(["Task", "Untouched", *[HN[h] for h in order_h]], ptrows, "data nums") + "</details>"
               + T["quality_or_scoring"] + T["quality_local_after"])
    return "\n".join(out)


# ---------------------------------------------------------------- accessibility
ax_rows = []
for a in APP_ORDER + [x for x in ax_pass if x not in APP_ORDER]:
    first = (apps.get(a, {}).get("runs") or [{}])[0].get("accessibility") or {}
    second = ax_pass.get(a) or {}
    best = second if (second.get("controls") or 0) >= (first.get("controls") or 0) else first
    if not best:
        continue
    c, nc = best.get("controls"), best.get("named_controls")
    ax_rows.append((a, c, nc, best.get("static_texts"), best.get("nodes")))
t = g(ax72, "0.4.71", "empty_thread") or ax_trek.get("trek_main_isolated_empty_thread", {})
ax_rows.append(("Trek 0.4.71", t.get("controls"), t.get("named_controls"), t.get("static_texts"), t.get("nodes")))
t = g(ax72, "0.4.72", "empty_thread") or {}
if t:
    ax_rows.append(("Trek 0.4.72", t.get("controls"), t.get("named_controls"), t.get("static_texts"), t.get("nodes")))
ax_trek_rows = []
for scr, lab in (("empty_thread", "A new thread (working window)"), ("settings_general", "Settings › General"), ("thread_with_answer", "A thread with an answer")):
    o, n = g(ax72, "0.4.71", scr) or {}, g(ax72, "0.4.72", scr) or {}
    if n:
        ax_trek_rows.append([lab, was(o.get("nodes"), n.get("nodes")), was(o.get("controls"), n.get("controls")),
                             was(o.get("named_controls"), n.get("named_controls")), was(o.get("static_texts"), n.get("static_texts"))])
ax_trek_table = table(["Trek screen", "Nodes, 0.4.71 → 0.4.72", "Controls", "Controls with a name", "Readable text"], ax_trek_rows, "data nums") if ax_trek_rows else ""
FIRST_RUN = {"Claude", "Conductor", "Capy", "Warp", "super.engineering", "Paseo"}
ax_table = table(["App", "Screen probed", "Accessibility nodes", "Controls", "Controls with a name", "Text a screen reader can read"],
                 [{"cls": "trek" if r[0].startswith("Trek") else "", "cells": [esc(r[0]), "sign-in / first run" if r[0] in FIRST_RUN else "working window", fmt(r[4]), fmt(r[1]), fmt(r[2]), fmt(r[3])]}
                  for r in sorted(ax_rows, key=lambda r: -(r[4] or 0))])

# ---------------------------------------------------------------- feature grid
FEAT_COLS = [("platforms", "Platforms"), ("free_tier", "Free"), ("open_source", "Open source"), ("runs_third_party_agents", "Other vendors' agents"),
             ("own_or_api_or_local_models", "API / local models"), ("parallel_agents", "Parallel"), ("worktrees", "Worktrees"),
             ("agent_drives_browser", "Agent drives browser"), ("computer_use", "Computer use"), ("mobile_companion", "Phone"),
             ("sub_agents_orchestration", "Sub-agents"), ("stack", "Stack")]
feat_rows = []
for r in features[:20]:
    cells = [esc(r["product"])] + [esc((r.get(k) or "")[:60]) for k, _ in FEAT_COLS]
    feat_rows.append({"cls": "trek" if r["product"] == "Trek" else "", "cells": cells})
feat_table = table(["Product"] + [h for _, h in FEAT_COLS], feat_rows)

# ---------------------------------------------------------------- terminal-bench
tb_html = ""

# ---------------------------------------------------------------- screenshots
shots_html = ""
for item in SHOTS:
    shots_html += f'<figure><img src="{esc(item["src"])}" alt="{esc(item["alt"])}" loading="lazy"><figcaption>{item["caption"]}</figcaption></figure>\n'

def design_tbl(cur, prev, heads):
    rows = []
    for L in cur.get("ranking", []):
        sc = cur["scores"][L]
        name = cur["key"][L]
        before = (prev.get("scores") or {}).get(L)
        rank_before = (prev.get("ranking") or []).index(L) + 1 if L in (prev.get("ranking") or []) else None
        rows.append({"cls": "trek" if name.startswith("Trek") else "", "cells": [L, esc(name)] + [str(x) for x in sc[:-1]]
                     + [f"<b>{sc[-1]}</b>", (f"{before[-1]} ({rank_before}{'st' if rank_before == 1 else 'nd' if rank_before == 2 else 'rd' if rank_before == 3 else 'th'})" if before else "–")]})
    return table(["Image", "Product (revealed after judging)", *heads, "Overall", "27 Nov judge (rank)"], rows)


design_table = design_tbl(design_a, design_a_before if design_a is not design_a_before else {}, ["Hierarchy", "Type", "Colour", "Density", "Craft", "Calm", "Distinct"]) if design_a else ""
design_b_table = design_tbl(design_b, design_b_before if design_b is not design_b_before else {}, ["Next step", "Beginner", "Type", "Colour", "Craft", "Distinct"]) if design_b else ""
_j1 = g(design_b, "judges", "judge_1_offscreen_render")
if _j1:
    design_b_table += table(["Second judge (Trek's frame as its offscreen render)", "Ranking", "Trek (E) overall"],
                            [["Judge 1", " › ".join(_j1["ranking"]), f"{_j1['scores']['E'][-1]} ({_j1['ranking'].index('E') + 1}nd of 8)"]])


# ---------------------------------------------------------------- what changed, 0.4.71 → 0.4.72
def pct(o, n, lower_better=True):
    if o in (None, 0) or n is None:
        return ""
    ch = (n - o) / o * 100
    good = (ch < 0) == lower_better
    if abs(ch) < 5:
        return '<span class="g par">within 5%</span>'
    # Green (the `ahead` class) when 0.4.72 is better, red when worse.
    return f'<span class="g {"ahead" if good else "behind"}">{ch:+.0f}%</span>'


def tb_net(res, h="trek-direct"):
    rr = res.get("runs", []) if isinstance(res, dict) else []
    t = lambda x: tuple(map(int, x["tests"].split("/"))) if x.get("tests") and "/" in x["tests"] else None
    b0 = {x["task"]: t(x) for x in rr if x["harness"] == "nop" and t(x)}
    v = [t(x)[0] - b0[x["task"]][0] for x in rr if x["harness"] == h and x["task"] in b0 and t(x)]
    return sum(v) if v else None


def hi_min(res, prefix):
    v = [r["input_total"] for r in (res or {}).get("runs", []) if r.get("run", "").startswith(prefix) and r.get("input_total")]
    return min(v) if v else None


def ax_named(d):
    return f"{d.get('named_controls')} / {d.get('controls')} controls named, {d.get('static_texts')} texts" if d else None


_pk_b, _pk_n = real10_before.get("ten_open_four_streaming_peak") or {}, real10_72.get("ten_open_four_streaming_peak") or {}
_rest = next((v for k, v in real10_72.items() if k.startswith("after_rest_")), {}) or {}
_pairs_s = pairs.get("summary") or {}
_pruns = [r for r in pairs.get("runs", []) if r.get("cpu_percent") is not None]
_pmean = {lab: (sum(r["cpu_percent"] for r in _pruns if r["build"] == lab) / max(1, sum(1 for r in _pruns if r["build"] == lab))) for lab in ("0.4.71", "0.4.72")} if _pruns else {}
_pdiff = [round(next(r["cpu_percent"] for r in _pruns if r["pair"] == p and r["build"] == "0.4.72") - next(r["cpu_percent"] for r in _pruns if r["pair"] == p and r["build"] == "0.4.71"), 1)
          for p in sorted({r["pair"] for r in _pruns}) if {"0.4.71", "0.4.72"} <= {r["build"] for r in _pruns if r["pair"] == p}]
_pframes = {lab: sorted(r.get("frames_in_3s") for r in _pruns if r["build"] == lab) for lab in ("0.4.71", "0.4.72")}
_ax_o = g(ax72, "0.4.71", "empty_thread") or ax_trek.get("trek_main_isolated_empty_thread") or {}
_ax_n = g(ax72, "0.4.72", "empty_thread") or {}
_t200b, _t200n = g(tabs_b, "200") or {}, g(tabs, "200") or {}
_s50b, _s50n = g(swarm_b, "stream-50") or {}, g(swarm, "stream-50") or {}
_a_rank = lambda d, L: (d.get("ranking") or []).index(L) + 1 if L in (d.get("ranking") or []) else None
CHANGES = [
    ("Idle footprint, 100 threads", fmt(g(perf_before, "idle", "100_threads", "footprint_mb"), " MB") + f" (27 Nov); {fmt(g(perf71, 'idle', '100_threads', 'footprint_mb'), ' MB')} today",
     fmt(g(perf72, "idle", "100_threads", "footprint_mb"), " MB"), pct(g(perf71, "idle", "100_threads", "footprint_mb"), g(perf72, "idle", "100_threads", "footprint_mb")), f"The same within noise: the 0.4.71 build read {fmt(g(perf71, 'idle', '10_threads', 'footprint_mb'), ' MB')} with 10 threads and {fmt(g(perf71, 'idle', '100_threads', 'footprint_mb'), ' MB')} with 100"),
    ("Warm launch to first frame, 100 threads", fmt(g(perf_before, "launch", "warm_100_threads_ms"), " ms") + f" (27 Nov); {fmt(g(perf71, 'launch', 'warm_100_threads_ms'), ' ms')} today",
     fmt(g(perf72, "launch", "warm_100_threads_ms"), " ms"), pct(g(perf71, "launch", "warm_100_threads_ms"), g(perf72, "launch", "warm_100_threads_ms")), "Both builds today, minutes apart: 0.4.72 is about 10 ms slower to its first frame"),
    ("Idle CPU", fmt(g(perf71, "idle", "100_threads", "cpu_percent"), "%", 2), fmt(g(perf72, "idle", "100_threads", "cpu_percent"), "%", 2), "", ""),
    ("Streaming a 2-minute answer, CPU (mean of 4 back-to-back pairs)", fmt(_pmean.get("0.4.71"), "%", 1) + f" (27 Nov, one run: {fmt(g(perf_before, 'stream', 'cpu_percent'), '%', 1)})",
     fmt(_pmean.get("0.4.72"), "%", 1), pct(_pmean.get("0.4.71"), _pmean.get("0.4.72")),
     f"PR 119's frame pacing: {(_pframes.get('0.4.72') or ['–'])[0]} frames in 3 s against {(_pframes.get('0.4.71') or ['–'])[0]}; per pair {', '.join(f'{x:+.1f}' for x in _pdiff)} points"),
    ("10,000 threads: launch / footprint", f"{fmt(g(thr_b, '10000', 'launch_ms'), ' ms')} / {fmt(g(thr_b, '10000', 'footprint_mb'), ' MB')}", f"{fmt(g(thr, '10000', 'launch_ms'), ' ms')} / {fmt(g(thr, '10000', 'footprint_mb'), ' MB')}",
     pct(g(thr_b, "10000", "launch_ms"), g(thr, "10000", "launch_ms")), f"Launch measured at load {fmt(g(thr, '10000', 'load'), '', 1)} against {fmt(g(thr_b, '10000', 'load'), '', 1)}; footprint −{fmt((g(thr_b, '10000', 'footprint_mb') or 0) - (g(thr, '10000', 'footprint_mb') or 0), ' MB')}"),
    ("200 Browser tabs, as opened", f"{fmt(_t200b.get('total_footprint_mb'), ' MB')} in {_t200b.get('webkit_processes', '–')} WebKit processes", f"{fmt(_t200n.get('total_footprint_mb'), ' MB')} in {_t200n.get('webkit_processes', '–')}",
     pct(_t200b.get("total_footprint_mb"), _t200n.get("total_footprint_mb")), ""),
    ("200 Browser tabs, after 10 minutes idle", f"{fmt(_t200b.get('total_footprint_mb'), ' MB')} (nothing suspended)", (f"{fmt(g(_t200n, 'after_idle', 'total_footprint_mb'), ' MB')} in {g(_t200n, 'after_idle', 'webkit_processes')} WebKit processes" if _t200n.get("after_idle") else "–"),
     pct(_t200b.get("total_footprint_mb"), g(_t200n, "after_idle", "total_footprint_mb")), "PR 111's tab suspend"),
    ("50 mock agents streaming: peak footprint", fmt(_s50b.get("footprint_peak_mb"), " MB"), fmt(_s50n.get("footprint_peak_mb"), " MB"), pct(_s50b.get("footprint_peak_mb"), _s50n.get("footprint_peak_mb")), ""),
    ("Real Claude Code, 10 threads, 4 streaming: peak", f"{fmt(_pk_b.get('total_mb'), ' MB')} ({g(_pk_b, 'by_process', 'claude', 'count') or '–'} CLIs)", f"{fmt(_pk_n.get('total_mb'), ' MB')} ({g(_pk_n, 'by_process', 'claude', 'count') or 0} CLIs)",
     pct(_pk_b.get("total_mb"), _pk_n.get("total_mb")), ""),
    ("Same, 15 s after every turn ended", f"{fmt(g(real10_before, 'after', 'total_mb'), ' MB')} ({g(real10_before, 'after', 'by_process', 'claude', 'count') or 0} CLIs)", f"{fmt(g(real10_72, 'after', 'total_mb'), ' MB')} ({g(real10_72, 'after', 'by_process', 'claude', 'count') or 0} CLIs)",
     pct(g(real10_before, "after", "total_mb"), g(real10_72, "after", "total_mb")), ""),
    ("Same, at rest 2 minutes after", "not measured (all 10 CLIs stayed alive)", f"{fmt(_rest.get('total_mb'), ' MB')} ({g(_rest, 'by_process', 'claude', 'count') or 0} CLIs)" if _rest else "–",
     pct(g(real10_before, "after", "total_mb"), _rest.get("total_mb")), "PR 109's 90-second idle stop"),
    ("VoiceOver, a new thread", ax_named(_ax_o) or "–", ax_named(_ax_n) or "–", "", "PR 108's accessibility tree"),
    ("First run to a first answer", "an intro and 8 setup screens, 7 macOS permission prompts on the way",
     (f"{first72.get('clicks')} click (Get started), then type and Return; {sum(1 for x in first72.get('steps', []) if x.get('permission_words_on_screen'))} permission prompts" if first72.get("steps") else "–"), "", "PR 117's one-click start"),
    ("Blind design, makers' screenshots (set A)", (f"{_a_rank(design_a_before, 'H')}nd of 8, {design_a_before['scores']['H'][-1]}" if design_a_before.get("scores") else "–"),
     (f"{_a_rank(design_a72, 'H')}nd of 8, {design_a72['scores']['H'][-1]}" if design_a72.get("scores") else "–"), "", "PR 119's polish"),
    ("Blind design, first screen (set B)", (f"{_a_rank(design_b_before, 'E')}st of 8, {design_b_before['scores']['E'][-1]}" if design_b_before.get("scores") else "–"),
     (f"1st and 2nd of 8 (two judges), {design_b72['scores']['E'][-1]}" if design_b72.get("scores") else "–"), "", ""),
    ("Same-model Terminal-Bench, Trek's Direct harness (net tests; rank of 5)", f"+{fmt(tb_net(tbo_before), '')}, 1st", (f"+{fmt(tb_net(tbo72), '')}, 1st" if tbo72.get("runs") else "–"), "",
     "PR 118's empty-reply recovery. About 90 of the gain is one gated task (wal-recovery-ordering); without it +163 → +159. Per-task score +39.4 → +43.9 points"),
    ("Tokens for “hi” with Trek's flags", fmt(hi_min(tokens_before, "trek"), ""), fmt(hi_min(tokens72, "trek"), "") if tokens72.get("runs") else "–", pct(hi_min(tokens_before, "trek"), hi_min(tokens72, "trek")), ""),
]
changes_table = table(["Measure", "0.4.71", "0.4.72", "Change", "What changed it"], [list(r) for r in CHANGES])


def section(id_, title, body):
    return f'<section id="{id_}"><h2>{title}</h2>\n{body}\n</section>'


T = make_text(dict(tbo=tbo, subs=subs, real10=real10, apps=apps, perf=perf, stress=stress, tokens=tokens, real=real, tb=tb, ax_pass=ax_pass, design_a=design_a, design_b=design_b, ls_floor=ls_floor, trek_hi=trek_hi,
                   perf71=perf71, perf_before=perf_before, stress_before=stress_before, real10_before=real10_before, tokens_before=tokens_before, tbo_before=tbo_before,
                   design_a_before=design_a_before, design_b_before=design_b_before, first=first72, ax72=ax72, ax_trek=ax_trek, apps_old=apps_old,
                   pair_mean=_pmean, pair_diff=_pdiff, pair_frames=_pframes, tb_net_before=tb_net(tbo_before), tb_net_now=tb_net(tbo72) if tbo72.get("runs") else None,
                   hi_before=hi_min(tokens_before, "trek"), bare_hi=hi_min(tokens, "bare-")))
from report_verdict import finish  # noqa: E402
T = finish(T, dict(tbo=tbo, ax_pass=ax_pass, ft_raw=real10.get('first_token_ms')))
html_out = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Trek vs the field</title>
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600&family=Newsreader:opsz,wght@6..72,400;6..72,600&display=swap">
<style>{CSS}</style></head><body><main>
<header class="top">
<div class="eyebrow">Competitive benchmark · {esc(T['date'])} · Trek {esc(T['trek_version'])} against {esc(T['n_competitors'])} apps</div>
<h1>{T['title']}</h1>
<p class="lede">{T['lede']}</p>
<nav class="toc">{''.join(f'<a href="#{a}">{esc(b)}</a>' for a, b in T['toc'])}</nav>
</header>
<div class="verdict"><p>{T['verdict']}</p></div>
<div class="tiles">{''.join(f'<div class="tile {c}"><div class="v">{v}</div><div class="k">{k}</div></div>' for v, k, c in T['tiles'])}</div>
{section('changes', 'What changed from 0.4.71 to 0.4.72', T['changes_intro'] + changes_table + T['changes_after'])}
{section('scorecard', 'Scorecard', T['scorecard_intro'] + table(T['scorecard_headers'], [{'cls': 'trek' if r[0].startswith('<b>Trek') else '', 'cells': r} for r in T['scorecard_rows']], 'data score') + T['scorecard_after'])}
{section('why', 'Why you should, and shouldn’t, use Trek', '<div class="pros"><section><h3>Why you should</h3><ol>' + ''.join(f'<li>{x}</li>' for x in T['why']) + '</ol></section><section><h3>Why you shouldn’t</h3><ol>' + ''.join(f'<li>{x}</li>' for x in T['why_not']) + '</ol></section></div>')}
{section('performance', 'Performance', T['perf_intro'] + '<div class="grid2">' + chart_mem + chart_launch + '</div><div class="grid2">' + chart_cpu + chart_proc + '</div>' + T['perf_after'] + T['claims_html'])}
{section('scale', 'Scale: thousands of threads, hundreds of tabs', T['scale_intro'] + '<h3>Threads in the sidebar</h3>' + table(['Threads', 'Launch, 0.4.71 → 0.4.72', 'Footprint idle, 0.4.71 → 0.4.72', 'Footprint drawn', 'Idle CPU', 'Sidebar scroll frame p50/p95', 'Open the oldest thread', 'Typing latency p50/p95', 'Load'], thread_rows, 'data nums') + '<div class="grid2">' + chart_thr + chart_tabs + '</div>' + '<h3>Browser tabs</h3>' + table(['Tabs', 'New tab p50', 'Last 10 tabs p50', 'Trek + WebKit as opened, 0.4.71 → 0.4.72', 'After 10 minutes idle (0.4.72)', 'Typing p95 opened / after idle', 'Wake a suspended tab', 'Tabs kept', 'Load'], tab_rows, 'data nums') + T['scale_after'])}
{section('swarm', 'Swarming: many agents at once', T['swarm_intro'] + table(['Swarm', 'Footprint before', 'Footprint peak, 0.4.71 → 0.4.72', 'Trek CPU, 0.4.71 → 0.4.72', 'Frame p50/p95', 'Typing p95', 'Open a thread', 'All finished', 'Sessions alive', 'Machine load'], swarm_rows, 'data nums') + T['swarm_after'])}
{section('quality', 'Agent quality: three free sources', quality_html())}
{section('tokens', 'Tokens and harness quality', T['tokens_intro'] + chart_hi + T['tb_html'] + T['tokens_after'])}
{section('features', 'Features', T['features_intro'] + feat_table + T['features_after'])}
{section('ux', 'Beginner UX and accessibility', T['ux_intro'] + ax_table + ax_trek_table + T['ux_after'])}
{section('design', 'Design: a blind comparison', T['design_intro'] + '<div class="shots">' + ''.join(f'<figure><img src="blind/{"a-0472" if design_a is design_a72 and L == "H" else "a"}/{L}.png" alt="Unlabelled image {L}" loading="lazy"><figcaption>Image {L}</figcaption></figure>' for L in sorted(design_a.get('key', {}))) + '</div>' + design_table + T['design_mid'] + '<div class="shots">' + ''.join(f'<figure><img src="blind/{"b-0472" if design_b is design_b72 and L == "E" else "b"}/{L}.png" alt="Unlabelled first screen {L}" loading="lazy"><figcaption>Image {L}</figcaption></figure>' for L in sorted(design_b.get('key', {}))) + '</div>' + design_b_table + T['design_b_after'] + '<div class="shots">' + shots_html + '</div>' + T['design_after'])}
{section('posts', 'The posts you sent', T['posts_intro'] + table(['#', 'Post', 'What it shows', 'Claim', 'How Trek compares'], T['posts_rows']))}
{section('method', 'Method and limits', T['method'])}
<footer>{T['footer']}</footer>
</main></body></html>"""
html_out = re.sub(r"`([^`<]+)`", r"<code>\1</code>", html_out)
(REP / "index.html").write_text(html_out)
print("wrote", REP / "index.html", len(html_out) // 1024, "KB")

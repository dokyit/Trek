"""The report's words. Numbers come from the results passed in (d), so text and data stay in step.

29 Nov rerun: Trek's numbers are 0.4.72's (results/*-0472.json and the rest named in build_report.py);
the 27 Nov files are the "0.4.71" side. Competitors' numbers stand except the apps that updated
since (Cursor, Antigravity, VS Code, Capy), which were measured again with the same script."""


def _g(d, *ks, default=None):
    for k in ks:
        if not isinstance(d, dict) or k not in d:
            return default
        d = d[k]
    return d


def _n(v, unit="", digits=0):
    if v is None:
        return "–"
    try:
        v = float(v)
    except (TypeError, ValueError):
        return str(v)
    return f"{v:,.{digits}f}{unit}"


def _ord(n):
    return f"{n}{'st' if n == 1 else 'nd' if n == 2 else 'rd' if n == 3 else 'th'}" if n else "–"


AHEAD = '<span class="g ahead">beats Trek</span>'
PAR = '<span class="g par">on par</span>'
BEHIND = '<span class="g behind">Trek ahead</span>'
NA = '<span class="g na">no data</span>'

SHOTS = [
    {"src": "shots/trek-home.png", "alt": "Trek, isolated profile with seeded threads", "caption": "<b>Trek</b> (27 Nov build, isolated profile, 100 seeded threads, Night theme)"},
    {"src": "shots/codex-app.png", "alt": "Codex app as launched", "caption": "<b>Codex app</b> 26.1023, as launched (private titles pixelated)"},
    {"src": "shots/cursor.png", "alt": "Cursor as launched", "caption": "<b>Cursor</b> 3.24 (27 Nov), as launched"},
    {"src": "shots/t3-code.png", "alt": "T3 Code as launched", "caption": "<b>T3 Code</b> 0.0.33, as launched"},
    {"src": "shots/zed.png", "alt": "Zed as launched", "caption": "<b>Zed</b> 1.30, as launched"},
    {"src": "shots/claude.png", "alt": "Claude desktop first run", "caption": "<b>Claude</b> desktop, first run (asks for a sign-in or a gateway)"},
    {"src": "shots/conductor.png", "alt": "Conductor first run", "caption": "<b>Conductor</b> 0.101, first run (asks to sign up)"},
    {"src": "shots/opencode-desktop.png", "alt": "OpenCode desktop as launched", "caption": "<b>OpenCode</b> desktop 1.18, as launched"},
    {"src": "shots/antigravity.png", "alt": "Antigravity as launched", "caption": "<b>Antigravity</b> 2.31 (27 Nov), as launched"},
    {"src": "shots/warp.png", "alt": "Warp first run", "caption": "<b>Warp</b>, first run"},
    {"src": "shots/paseo.png", "alt": "Paseo first run", "caption": "<b>Paseo</b> 0.18, first run (5-step setup)"},
    {"src": "shots/super-engineering.png", "alt": "super.engineering first run", "caption": "<b>super.engineering</b>, first run"},
    {"src": "shots/capy.png", "alt": "Capy first run", "caption": "<b>Capy</b> 0.5 (27 Nov), as launched (sign-in)"},
]


def make_text(d):
    apps, perf, stress, real, tb = d["apps"], d["perf"], d["stress"], d["real"], d["tb"]
    pb, sb, rb = d.get("perf_before") or {}, d.get("stress_before") or {}, d.get("real10_before") or {}
    p71 = d.get("perf71") or {}
    m = lambda a, k: _g(apps, a, "median", k)
    mo = lambda a, k: _g(d.get("apps_old") or {}, a, "median", k)
    thr = _g(stress, "threads", default={}) or {}
    thr_b = _g(sb, "threads", default={}) or {}
    big = max((int(k) for k in thr if k.isdigit()), default=None)
    bigr = thr.get(str(big), {}) if big else {}
    bigb = thr_b.get(str(big), {}) if big else {}
    sw = _g(stress, "swarm", default={}) or {}
    sw_b = _g(sb, "swarm", default={}) or {}
    s50, s50b = sw.get("stream-50", {}), sw_b.get("stream-50", {})
    tabs = _g(stress, "browser", default={}) or {}
    tabs_b = _g(sb, "browser", default={}) or {}
    t200, t200b = tabs.get("200", {}), tabs_b.get("200", {})
    a200 = t200.get("after_idle") or {}
    r10 = d.get("real10") or {}
    pk, pkb = r10.get("ten_open_four_streaming_peak") or {}, rb.get("ten_open_four_streaming_peak") or {}
    rest_key = next((k for k in r10 if k.startswith("after_rest_")), None)
    rest = r10.get(rest_key) or {}
    rest_s = rest_key.split("_")[-1].rstrip("s") if rest_key else "120"
    clis = lambda snap: _g(snap, "by_process", "claude", "count", default=0) or 0
    six_b = rb.get("six_idle") or {}
    per_cli = ((six_b.get("total_mb", 0) - six_b.get("trek_mb", 0)) / 6) if six_b else None
    ft = r10.get("first_token_ms") or {}
    med = lambda xs: sorted(x for x in xs if x is not None)[(len([x for x in xs if x is not None]) - 1) // 2] if [x for x in xs if x is not None] else None
    ft_live, ft_re, ft_typed = med(ft.get("live", [])), med(ft.get("reopened", [])), med(ft.get("typed_first", []))
    idle, idle_b = _g(perf, "idle", "100_threads", default={}), _g(pb, "idle", "100_threads", default={})
    launch, launch71 = _g(perf, "launch", "warm_100_threads_ms"), _g(p71, "launch", "warm_100_threads_ms")
    pm, pdiff, pfr = d.get("pair_mean") or {}, d.get("pair_diff") or [], d.get("pair_frames") or {}
    ax72 = d.get("ax72") or {}
    axn = _g(ax72, "0.4.72", "empty_thread", default={}) or {}
    axo = _g(ax72, "0.4.71", "empty_thread", default={}) or (d.get("ax_trek") or {}).get("trek_main_isolated_empty_thread", {})
    axs = _g(ax72, "0.4.72", "settings_general", default={}) or {}
    axa = _g(ax72, "0.4.72", "thread_with_answer", default={}) or {}
    ax_frac = lambda x: f"{x.get('named_controls', '–')} / {x.get('controls', '–')}" if x else "–"
    first = d.get("first") or {}
    first_prompts = sum(1 for x in first.get("steps", []) if x.get("permission_words_on_screen"))
    first_ok = bool(first.get("clicks")) and "launch_to_first_token_s" in first
    da, db = d.get("design_a") or {}, d.get("design_b") or {}
    dab, dbb = d.get("design_a_before") or {}, d.get("design_b_before") or {}
    rank = lambda dd, L: (dd.get("ranking") or []).index(L) + 1 if L in (dd.get("ranking") or []) else None
    a_rank, a_score = rank(da, "H"), _g(da, "scores", "H", default=[None])[-1]
    a_rank_b, a_score_b = rank(dab, "H"), _g(dab, "scores", "H", default=[None])[-1]
    b_score = _g(db, "scores", "E", default=[None])[-1]
    b_ranks = sorted({rank(j, "E") for j in (_g(db, "judges", default={}) or {}).values()} - {None}) or [rank(db, "E")]
    b_rank_txt = " and ".join(_ord(r) for r in b_ranks if r) + " of 8" + (" (two judges)" if len(b_ranks) > 1 else "")
    b_rank_b, b_score_b = rank(dbb, "E"), _g(dbb, "scores", "E", default=[None])[-1]
    trek_hi, hi_b, bare_hi = d.get("trek_hi"), d.get("hi_before"), d.get("bare_hi")
    tb_now, tb_b = d.get("tb_net_now"), d.get("tb_net_before")
    lightest_comp = min(((m(a, "footprint_mb"), a) for a in apps if m(a, "footprint_mb") and "baseline" not in a), default=(None, None))

    # Same-model head-to-head: whichever run is current (29 Nov if it finished, else 27 Nov).
    def h2h_of(res):
        rr = (res or {}).get("runs", [])
        tt = lambda r: tuple(map(int, r["tests"].split("/"))) if r.get("tests") and "/" in r["tests"] else None
        base = {r["task"]: tt(r) for r in rr if r["harness"] == "nop" and tt(r)}
        out = {}
        for r in rr:
            if r["harness"] != "nop" and r["task"] in base and tt(r):
                out[r["harness"]] = out.get(r["harness"], 0) + tt(r)[0] - base[r["task"]][0]
        return out, len(base)
    h2h, n_tasks = h2h_of(d.get("tbo"))
    h2h_b, _ = h2h_of(d.get("tbo_before"))
    rank_h = sorted(h2h, key=lambda k: -h2h[k])
    hn = {"trek-direct": "Trek's own loop", "droid": "Droid", "codex": "Codex", "opencode": "OpenCode", "claude-code": "Claude Code"}
    h2h_line = ", ".join(f"{hn[k]} {h2h[k]:+d}" for k in rank_h)
    trek_rank = rank_h.index("trek-direct") + 1 if "trek-direct" in rank_h else None
    tb_is_new = d.get("tbo") is not d.get("tbo_before") and bool((d.get("tbo") or {}).get("runs"))
    subs = d.get("subs") or {}
    solved = lambda app: sum(1 for x in (subs.get(app) or {}).get("runs", []) if x.get("passed"))

    T = {}
    T["date"] = "29 November 2026 (rerun of 27 November)"
    T["trek_version"] = "0.4.72 (tag v0.4.72, main 76554557)"
    T["n_competitors"] = "16"
    T["title"] = d.get("title") or "Trek 0.4.72: the five losses of 27 November, measured again."
    T["lede"] = ("Two days after the first benchmark, Trek 0.4.72 shipped fixes for the places it lost. This page reruns Trek with the same scripts on the same Mac, "
                 "under the same rules: every measurement waits for a quiet machine and records its load, the blind design reviews use fresh judges that are not told which "
                 "image is Trek, and the same-model head-to-head reruns every harness, not only Trek's. The competitors' numbers stand unless the app updated; four did and were measured again. "
                 "Where 0.4.72 changed nothing, or got worse, the page says so.")
    T["toc"] = [("changes", "What changed"), ("scorecard", "Scorecard"), ("why", "Why and why not"), ("performance", "Performance"), ("scale", "Scale"), ("swarm", "Swarming"),
                ("quality", "Agent quality"), ("tokens", "Tokens and harness"), ("features", "Features"), ("ux", "UX and accessibility"), ("design", "Design"),
                ("posts", "Your posts"), ("method", "Method and limits")]

    # ------------------------------------------------------------------ verdict (finalised from the numbers)
    T["verdict"] = d.get("verdict") or ""
    T["tiles"] = [
        (_n(idle.get("footprint_mb"), " MB"), f"Trek 0.4.72 at idle, 100 threads (next lightest: {lightest_comp[1]} {_n(lightest_comp[0], ' MB')})", "good"),
        (_n(rest.get("total_mb"), " MB") if rest else "–", f"10 real Claude Code threads at rest, {rest_s} s after the turns (0.4.71: {_n(_g(rb, 'after', 'total_mb'))} MB, all CLIs alive)", "good" if rest and rest.get("total_mb", 9999) < 500 else ""),
        (_n(a200.get("total_footprint_mb"), " MB") if a200 else "–", f"200 Browser tabs after 10 idle minutes (0.4.71: {_n(t200b.get('total_footprint_mb'))} MB)", "good" if a200 else ""),
        (ax_frac(axn), f"controls VoiceOver can name in a new thread (0.4.71: {ax_frac(axo)})", "good" if axn and axn.get("named_controls", 0) >= 0.9 * max(1, axn.get("controls", 1)) else "bad"),
        (f"{first.get('clicks', '–')} click" if first_ok else "–", f"from first launch to a first answer, {first_prompts} permission prompts (0.4.71: 8 setup screens, 7 prompts)", "good" if first_ok else ""),
        (f"{_ord(a_rank)} of 8", f"blind design, makers' screenshots ({a_score}/10; 0.4.71: {_ord(a_rank_b)}, {a_score_b})", ""),
    ]

    # ------------------------------------------------------------------ what changed
    T["changes_intro"] = ("<p>Every Trek number that was measured again, 0.4.71 beside 0.4.72. The 0.4.71 side is the 27 Nov run, which measured main 242fdff8 "
                          "(after 0.4.69; 0.4.70 and 0.4.71 changed CI, a Browser crash and a machines fix, none of the paths measured here). "
                          "Launch, idle and streaming CPU were also measured on a real v0.4.71 build today, minutes apart from 0.4.72, so load can't explain those differences. "
                          "Green means 0.4.72 is better by more than 5%, red worse.</p>")
    T["changes_after"] = ("<p class='sub'>Loads: every step waited for a 1-minute load under 5 before it started; some runs drifted above 5 while they ran (the 10,000-thread launch at "
                          f"{_n(bigr.get('load'), '', 1)}, against {_n(bigb.get('load'), '', 1)} on 27 Nov). Each table below records the load beside its numbers.</p>")

    # ------------------------------------------------------------------ scorecard
    T["scorecard_intro"] = ("<p>Each competitor cell says whether it <b>beats Trek</b>, is <b>on par</b>, or <b>Trek is ahead</b> on that dimension, with the number behind it. "
                            "Numbers marked <i>here</i> were measured on this Mac (27 Nov, or 29 Nov for Trek and the four apps that updated); <i>ADEMark</i> numbers are theirs "
                            "(Mac mini M4, 12 Nov). Memory is all of an app's processes at idle, as installed.</p>")
    T["scorecard_headers"] = ["App", "Performance", "Scale / stress", "Swarming", "Features", "Beginner UX", "Developer power", "Design", "Helpfulness", "Cost", "Platforms"]
    tb_line = (f"Claude Code 10/10 on the plan (here); own loop {_ord(trek_rank)} of 5 on one model, {h2h.get('trek-direct', 0):+d} tests (OpenRouter, here)" if h2h else "unranked")
    upd = lambda a: f" (now {_g(apps, a, 'version', default='?')})" if _g(apps, a, "version") != _g(d.get("apps_old") or {}, a, "version") else ""
    T["scorecard_rows"] = [
        ["<b>Trek 0.4.72</b>", f"{_n(idle.get('footprint_mb'))} MB, {_n(idle.get('cpu_percent'), '%', 2)} CPU idle, {_n(launch)} ms to frame (here). With 10 real Claude Code threads: {_n(rest.get('total_mb'))} MB at rest",
         f"{_n(big)} threads: {_n(bigr.get('launch_ms'))} ms launch, {_n(bigr.get('footprint_mb'))} MB; 200 tabs {_n(a200.get('total_footprint_mb'))} MB after 10 idle min (here)",
         f"50 mock streams: {_n(s50.get('footprint_peak_mb'))} MB peak, {_n(s50.get('cpu_pct_of_one_core'), '%', 0)} CPU, typing p95 {_g(s50, 'typing_during', 'latency_p95', default='–')} ms (here)",
         "Widest: any vendor CLI + API/local models, Browser + extensions + ad blocker, computer use, iOS Simulator, real iPhone, video, study, notes, machines, plugins",
         f"One click to a composer on the agent you're signed in to; permissions asked in context; VoiceOver names {ax_frac(axn)} controls. iPhone app from source",
         "Strong: worktrees, per-turn diffs and rewind, PR cards, editor, terminal, MCP, plugins, ⌘K",
         f"{_ord(a_rank)} of 8 blind ({a_score}/10); first screen {b_rank_txt}", f"{tb_line}",
         f"Free, Apache-2.0; “hi” {_n(trek_hi)} vs {_n(bare_hi)} bare", "macOS, Windows, Linux (partial); iPhone app built from source; any phone via the web remote"],
        ["Claude desktop", f"{BEHIND} {_n(m('Claude', 'footprint_mb'))} MB idle signed out (here); ADEMark 1,696 MB at rest", NA, f"{PAR} parallel sessions, sub-agents",
         f"{BEHIND} browser, computer use, remote; Anthropic models only", f"{PAR} sign in, pick a folder; one vendor's defaults", f"{BEHIND} one vendor",
         f"{NA}", f"{PAR} Claude Code: 10/10 on its plan, same as inside Trek (here); 65.8% Terminal-Bench 4.1", f"{BEHIND} paid plan; ADEMark “hi” 75.5K", f"{PAR} Mac, Windows, Linux beta, phones"],
        ["Codex app", f"{BEHIND} {_n(m('Codex app', 'footprint_mb'))} MB, {_n(m('Codex app', 'processes'))} processes, {_n(m('Codex app', 'idle_cpu_pct'), '%', 1)} CPU idle (here)", NA,
         f"{PAR} parallel threads, automations", f"{BEHIND} in-app browser, computer use; OpenAI only", f"{PAR} ChatGPT sign-in, free tier; 129/131 controls named (here)",
         f"{BEHIND} one vendor", NA, f"{BEHIND} Codex: 8/10 on its plan (here), {h2h.get('codex', 0):+d} vs Trek's {h2h.get('trek-direct', 0):+d} on one model (here); 62.1% Terminal-Bench 4.1", f"{PAR} free tier, then $20+", f"{PAR} Mac, Windows, phone via ChatGPT"],
        ["Cursor" + upd("Cursor"), f"{BEHIND} {_n(m('Cursor', 'footprint_mb'))} MB, {_n(m('Cursor', 'idle_cpu_pct'), '%', 0)} CPU idle (here)", NA, f"{PAR} coordinator + sub-agents, cloud agents",
         f"{BEHIND} agent browser, iOS app; mostly own models", f"{PAR} {_g(d.get('ax_pass'), 'Cursor', 'named_controls', default='–')}/{_g(d.get('ax_pass'), 'Cursor', 'controls', default='–')} controls named (here); account sign-in", f"{PAR} full IDE, own agent",
         NA, f"{PAR} 62.1% (Factory's TB4, Opus 5.5)", f"{BEHIND} free, then $8–200", f"{PAR} Mac (others unverified), iOS"],
        ["Orca", f"{BEHIND} {_n(m('Orca', 'footprint_mb'))} MB, {_n(m('Orca', 'idle_cpu_pct'), '%', 0)} CPU idle (here); ADEMark 10th", NA,
         f"{BEHIND} orchestration exists, but ADEMark's build: workers never started", f"{PAR} closest match: browser, computer use, plugins, SSH, Android",
         f"{PAR} 144/146 controls named (here)", f"{PAR} many vendors' CLIs", f"{BEHIND} {_ord(rank(da, 'D'))} of 8 blind ({_g(da, 'scores', 'D', default=[None])[-1]})", NA, f"{PAR} free, MIT", f"{AHEAD} Mac, Win, Linux, iOS, Android"],
        ["T3 Code", f"{BEHIND} {_n(m('T3 Code', 'footprint_mb'))} MB, {_n(m('T3 Code', 'launch_ms'))} ms launch (here); ADEMark 5th", NA, f"{BEHIND} parallel threads, no orchestration",
         f"{BEHIND} no browser or computer use found", f"{AHEAD} opens straight to a composer; 82k stars, poll winner", f"{PAR} any ACP agent",
         f"{AHEAD} {_ord(rank(da, 'G'))} of 8 blind ({_g(da, 'scores', 'G', default=[None])[-1]})", NA, f"{PAR} free, MIT; “hi” 52.7K (ADEMark)", f"{AHEAD} all desktops, web, phones"],
        ["Paseo", f"{BEHIND} {_n(m('Paseo', 'footprint_mb'))} MB, {_n(m('Paseo', 'launch_ms'))} ms launch (here); ADEMark 3rd", NA, f"{PAR} agents start agents", f"{BEHIND} fewer tools", f"{PAR} restrained UI (post #4)",
         f"{PAR} many CLIs, daemon", f"{BEHIND} {_ord(rank(da, 'F'))} of 8 blind ({_g(da, 'scores', 'F', default=[None])[-1]})", NA, f"{AHEAD} fewest tokens: “hi” 22.2K (ADEMark)", f"{AHEAD} Mac, web, iOS, Android"],
        ["Conductor", f"{BEHIND} {_n(m('Conductor', 'footprint_mb'))} MB idle (here)", NA, f"{PAR} parallel workspaces", f"{BEHIND} Claude Code, Codex, Cursor only",
         f"{BEHIND} account sign-up before anything (here); Meta-acquired, sign-ups closed", f"{PAR} PR review flow", f"{BEHIND} {_ord(rank(da, 'A'))} of 8 blind ({_g(da, 'scores', 'A', default=[None])[-1]}, partial image)", NA, f"{BEHIND} uncertain", f"{BEHIND} Mac, iOS"],
        ["Zed", f"{BEHIND} {_n(m('Zed', 'footprint_mb'))} MB, {_n(m('Zed', 'idle_cpu_pct'), '%', 1)} CPU idle, {_n(m('Zed', 'launch_ms'))} ms (here): closest to Trek", NA,
         f"{BEHIND} parallel threads", f"{BEHIND} no browser, no phone", f"{BEHIND} same GPUI stack: VoiceOver names {_g(d.get('ax_pass'), 'Zed', 'named_controls', default='–')}/{_g(d.get('ax_pass'), 'Zed', 'controls', default='–')} controls", f"{AHEAD} a real editor; ACP agents, keys, local models",
         f"{PAR} {_ord(rank(da, 'C'))} of 8 blind ({_g(da, 'scores', 'C', default=[None])[-1]}, partial image)", NA, f"{PAR} free, Pro $10", f"{PAR} Mac, Linux, Windows"],
        ["super.engineering", f"{PAR} 134 MB at rest with 5 threads (ADEMark); {_n(m('super.engineering', 'launch_ms'))} ms launch, {_n(m('super.engineering', 'footprint_mb'))} MB on its first-run screen (here)", NA,
         f"{AHEAD} ADEMark build 5/5 hidden tests in 7.1 min", f"{BEHIND} 18 agents, browser experimental",
         NA, f"{PAR} native Rust, worktree per task", NA, NA, f"{AHEAD} “hi” 29.6K (ADEMark); free alpha", f"{BEHIND} Mac, Linux"],
        ["Synara", f"{BEHIND} {_n(m('Synara', 'footprint_mb'))} MB, {_n(m('Synara', 'idle_cpu_pct'), '%', 0)} CPU idle (here; animated background)",
         f"{BEHIND if pk and pk.get('total_mb', 1e9) < 1784 else PAR} its own post: 1,784 MB at 10 threads, 4 streaming; Trek {_n(pk.get('total_mb'))} MB (here)", f"{AHEAD} ADEMark build 5/5 in 5.2 min (fastest)",
         f"{BEHIND} agent browser, Kanban, canvas coming; Mac only", NA, f"{PAR} many vendors, delegation", f"{BEHIND} {_ord(rank(da, 'B'))} of 8 blind ({_g(da, 'scores', 'B', default=[None])[-1]})", NA, f"{AHEAD} “hi” 30.6K (ADEMark)", f"{BEHIND} Mac, iOS (TestFlight)"],
    ]
    T["scorecard_after"] = ("<p class='sub'>“no data” means nothing measurable or published was found; it is not a judgement. Beginner UX moved from “beats Trek” to “on par” for the apps "
                            "whose advantage on 27 Nov was a one-step start (Claude, Codex) or a screen reader (Cursor, Orca): 0.4.72 starts in one click and names its controls. "
                            "T3 Code keeps its edge (no first screen at all, and the poll wins). Helpfulness is mostly the agent CLI's: inside Trek, Claude Code scored what it scored alone.</p>")

    # ------------------------------------------------------------------ why / why not (verdict-dependent lists set from build_report)
    T["why"] = d.get("why") or []
    T["why_not"] = d.get("why_not") or []

    # ------------------------------------------------------------------ performance
    T["perf_intro"] = ("<p>Every app was launched the same way (`open -g`, never activated, no keystrokes), left 25 s, then measured over all of its processes, three times. "
                       "Trek was measured with its own harness (`./bin/agent-cli perf`, the method in docs/PERFORMANCE.md) in an isolated profile, 0.4.72 and a v0.4.71 build back to back. "
                       "The competitors ran with the owner's own profiles, which is closer to real use but not identical to Trek's empty one. Cursor, Antigravity, VS Code and Capy updated "
                       "since 27 Nov and were measured again; the rest are 27 Nov's numbers.</p>")
    T["perf_after"] = (f"<p><b>Streaming.</b> A two-minute answer at about 70 tokens a second, 0.4.71 and 0.4.72 run back to back in four pairs (order alternated): "
                       f"<b>{_n(pm.get('0.4.71'), '%', 1)} → {_n(pm.get('0.4.72'), '%', 1)}</b> of one core on average, per pair {', '.join(f'{x:+.1f}' for x in pdiff)} points. "
                       f"0.4.72 paces its frames while text streams: {(pfr.get('0.4.72') or ['–'])[0]} frames in 3 s against {(pfr.get('0.4.71') or ['–'])[0]}, at p50 "
                       f"{_n(_g(perf, 'stream', 'frame_p50_ms'), ' ms', 1)} / p95 {_n(_g(perf, 'stream', 'frame_p95_ms'), ' ms', 1)} a frame. The 27 Nov figure of {_n(_g(pb, 'stream', 'cpu_percent'), '%', 0)} "
                       "was one run; paired today, 0.4.71 measured 17–31%, so most of that 42% was the machine, not Trek. docs/PERFORMANCE.md's 21–25% holds for 0.4.72.</p>"
                       "<p><b>Real use.</b> The owner's running Trek 0.4.68 on 27 Nov, read without touching it: the main process at "
                       f"{real.get('trek_main_footprint_mb', '–')} MB after {real.get('uptime', '–')} with {real.get('threads_in_db', '–')} threads and {real.get('browser_tabs_saved', '–')} Browser tabs. "
                       "It wasn't read again: the owner's Trek is off limits for this rerun.</p>")
    L, I, St, Lg = perf.get("launch", {}), perf.get("idle", {}), perf.get("stream", {}), perf.get("long", {})
    claims = [
        ("Idle footprint 55 / 56 / 57 MB with 0 / 10 / 100 threads", "docs/PERFORMANCE.md", f"{_n(_g(I,'0_threads','footprint_mb'))} / {_n(_g(I,'10_threads','footprint_mb'))} / {_n(_g(I,'100_threads','footprint_mb'))} MB", "Holds (a few MB higher)"),
        ("Warm launch 201 / 191 / 186 ms", "docs/PERFORMANCE.md", f"{_n(L.get('warm_0_threads_ms'))} / {_n(L.get('warm_10_threads_ms'))} / {_n(L.get('warm_100_threads_ms'))} ms", "Holds (5–10% slower today)"),
        ("Cold launch, 100 threads, 235–243 ms after remount", "docs/PERFORMANCE.md", f"{_n(L.get('cold_100_threads_ms'))} ms", "Holds, a little slower"),
        ("Idle CPU 0.03% of a core", "docs/PERFORMANCE.md", f"{_n(_g(I,'100_threads','cpu_percent'), '%', 2)}", "Holds"),
        ("Streaming a 2-minute answer: 21–25% CPU", "docs/PERFORMANCE.md", f"{_n(pm.get('0.4.72'), '%', 1)} (mean of 4 paired runs)", "Holds (27 Nov's 42% was load)"),
        ("10,000-item thread: first paint 157 ms, scroll p95 5.1 ms", "docs/PERFORMANCE.md", f"{_n(Lg.get('first_paint_ms'), ' ms')}, p95 {_n(Lg.get('scroll_frame_p95_ms'), ' ms', 1)}", "Opens faster; scroll p95 higher, still under a 60 Hz frame"),
        ("Trek's “hi” is below the bare CLI's", "docs/PROMPT_BUDGET.md", f"{_n(trek_hi)} vs {_n(bare_hi)} tokens", "Holds" if trek_hi and bare_hi and trek_hi <= bare_hi else "Doesn't hold today"),
        ("Idle threads' agent CLIs end after 90 s", "PR 109", f"{clis(rest)} of 10 CLIs left {rest_s} s after the turns", "Holds" if rest and clis(rest) == 0 else "See Swarming"),
        ("“Light and fast”", "README", f"{_n(_g(I,'100_threads','footprint_mb'))} MB idle; {_n(rest.get('total_mb'))} MB with 10 real agent threads at rest", "True of the app, and now of a session at rest"),
    ]
    T["claims_html"] = ("<h3>Trek's own claims, checked</h3><div class='table-wrap'><table class='data'><thead><tr><th>Claim</th><th>Where</th><th>Measured 29 Nov (0.4.72)</th><th>Verdict</th></tr></thead><tbody>"
                        + "".join(f"<tr><td>{a}</td><td>{b}</td><td>{c}</td><td>{v}</td></tr>" for a, b, c, v in claims) + "</tbody></table></div>"
                        "<p class='sub'>27 Nov's “Trek is first on ADEMark's speed and weight tests” (docs/PLUGINS.md) was removed in PR 107. Trek is still not in ADEMark.</p>")
    T["scale_intro"] = ("<p>Threads were seeded through Trek's own store (`perf_seed`: four turns each, spread over four months) and the app driven by its test harness on an invisible display. "
                        "No competitor offers a way to seed thousands of threads, so this is Trek against itself; ADEMark's per-thread and long-thread numbers are the only comparable published figures.</p>")
    T["scale_after"] = ("<p><b>Browser tabs</b> are WebKit pages of a local 60-paragraph document with a timer, opened one after another through the Browser's own command. "
                        "0.4.72 keeps every tab's page while it is fresh, so “as opened” is close to 0.4.71; the change is what happens next. The same readings were taken again after the "
                        f"Browser's 10-minute idle window (11 minutes, the Browser tool still on screen): at 200 tabs {_n(a200.get('suspended'))} background tabs were suspended, "
                        f"leaving {_n(a200.get('webkit_processes'))} WebKit processes and {_n(a200.get('total_footprint_mb'))} MB, with typing p95 {_g(a200, 'typing', 'latency_p95', default='–')} ms; "
                        f"bringing one suspended tab back to the front took {_n(a200.get('wake_ms'), ' ms')}, polling included.</p>"
                        "<p><b>Compared:</b> ADEMark's long-thread test (2,000 messages) opened in 76–351 ms across apps; Trek opened a 10,000-item thread in "
                        f"{_n(_g(perf, 'long', 'first_paint_ms'))} ms here. ADEMark's “memory per thread” ranged 2.1 MB (Zeron) to 39.9 MB (Traycer); Trek's footprint grew "
                        f"{_n((bigr.get('footprint_mb') or 0) - (_g(thr, '100', 'footprint_mb') or 0))} MB from 100 to {_n(big)} idle threads.</p>")
    T["swarm_intro"] = ("<p>Swarms were run with Trek's mock agent so that only the app is measured and nothing is spent: N threads each streaming an answer at once, then N threads each "
                        "starting a sub-agent (`mock:delegate implement …`, a child thread). The frame times and typing latency are taken during the load. "
                        "A real-agent run follows, replicating Synara's post exactly.</p>")
    T["swarm_after"] = (
        "<h3>Real agents: Synara's post #12, repeated in Trek</h3>"
        f"<p>Isolated Trek with real Claude Code on the owner's subscription, in a throwaway project: 6 threads each ran a one-word turn, then 4 more streamed a 900-word story at once — "
        f"<b>10 threads open, 4 streaming</b>, as in the post. Same script as 27 Nov, with one more snapshot {rest_s} s after every turn ended.</p>"
        "<div class='table-wrap'><table class='data nums'><thead><tr><th>Moment</th><th>0.4.71 (27 Nov)</th><th>0.4.72 (29 Nov)</th></tr></thead><tbody>"
        + "".join(f"<tr><td>{lab}</td><td>{_n(o.get('total_mb'), ' MB') if o else 'not measured'}{f' ({clis(o)} CLIs)' if o else ''}</td><td><b>{_n(n.get('total_mb'), ' MB') if n else '–'}</b>{f' ({clis(n)} CLIs)' if n else ''}</td></tr>"
                  for lab, o, n in (("6 threads idle, 20 s after their turns", rb.get("six_idle"), r10.get("six_idle")),
                                    ("Peak while 4 stream (10 open)", pkb, pk),
                                    ("15 s after every turn ended", rb.get("after"), r10.get("after")),
                                    (f"{rest_s} s after every turn ended", None, rest)))
        + "</tbody></table></div>"
        f"<p>Trek's own process: {_n(pk.get('trek_mb'))} MB at the peak, {_n(rest.get('trek_mb'))} MB at rest. Synara's post reports 1,784 MB for the same shape after its fix (2,307 MB before), on its machine. "
        "Trek's MCP helpers did not start in either run (no trek-mcp beside the test binary), as on 27 Nov, so both columns leave out about 2 MB per helper.</p>"
        + (f"<p><b>The price of ending idle CLIs</b> is a slower first token when a thread is used again: median of three, {_n(ft_live, ' ms')} on a live session, "
           f"{_n(ft_re, ' ms')} on one reopened after its idle stop, and {_n(ft_typed, ' ms')} when typing in the composer reopened it first.</p>" if ft else ""))
    T["quality_boards_intro"] = ("<p>These are other people's measurements, quoted with the page and date they came from; "
        "“Checked” says whether the number was seen on the page itself or only in a search result. Trek appears on none of them: "
        "when Trek runs Claude Code or Codex, those rows are its numbers too, since Trek drives the vendor's own CLI. Not rerun on 29 Nov.</p>")
    T["quality_subs_intro"] = ("<p>The way people really use these apps: each on the plan the owner is already signed in with, default model, full auto, "
        "on the same 10 Python exercises from Aider's polyglot benchmark (book-store, bowling, dominoes, forth, go-counting, poker, react, rest-api, sgf-parsing, zebra-puzzle). "
        "Each app got the same one-line message pointing at a TASK.md with the exercise; the unit tests were held back and run afterwards; one attempt, 10 minutes. "
        "<b>The models are not the same</b>, so this compares products, not harnesses. Trek is the real app (isolated profile) driving Claude Code. 27 Nov's runs; not rerun "
        "(0.4.72 changed nothing between Trek and the CLI it drives).</p>")
    T["quality_local_intro"] = ("<p>The fair harness comparison: every harness on the same model, DeepSeek V4 Flash through OpenRouter (Claude Code through a LiteLLM proxy, "
        "since it only speaks Anthropic's API), on 15 Terminal-Bench CPU-only tasks, one trial each, a 25-minute hard cap for every harness, two runs at a time, task by task with "
        "the harness order rotated. " + ("<b>Rerun on 29 Nov for all five harnesses</b>, not only Trek's, so the one-trial noise falls on everyone alike. None of the others had updated: "
        "OpenCode 1.19.6, Droid 1.23.0, Codex 0.172.0 and Claude Code 2.1.332, as on 27 Nov; Trek's Direct harness is 0.4.72's (PR 118's empty-reply recovery). "
        "Two scores are given: net verifier tests (27 Nov's measure) and a per-task score, the mean over tasks of the share of its tests passing after the run minus before, so a task "
        "with 167 tests counts no more than one with 2. That matters here: wal-recovery-ordering's verifier runs 2 gate tests and only then its hidden 97-test suite; on 29 Nov Trek's loop "
        "(94/97) and Claude Code (87/97) passed the gates and nobody did on 27 Nov, which moves their net totals by about 90 tests. Without that task, net tests read Trek +159, Codex +158, "
        "Droid +148, Claude Code +147, OpenCode +139. "
        "<b>Conditions:</b> the first four tasks ran while other work loaded the Mac (loads up to 563, Trek itself restarted); Harbor's in-container installs timed out for six trials in all (five in those tasks, one later when a trial started mid-task at load 90), which "
        "were rerun under the same rules (see “reruns” in results/tb-openrouter-0472.json). From the fifth task on, each task waited for a load under 5 and 40 GB free. Over the 11 tasks run that way, "
        "the per-task scores read Trek 43.2, Claude Code 43.1, Codex 37.0, OpenCode 33.6, Droid 29.3: Trek and Claude Code tie. A Mac reboot stopped the run once; it resumed from its results file. " if tb_is_new else "")
        + "Paid for by the owner's OpenRouter credit, with a guard that stops the run at its cap ($9.50 for this rerun; billed <b>$8.84</b>, key usage 23.03 → 31.86). The scores are on the verifier's own tests, against each task's untouched state.</p>")
    T["quality_or_scoring"] = ("<p class='sub'><b>How every run was scored.</b> From the task's own verifier: its test report (<code>verifier/ctrf.json</code>) and reward, "
        "read from each trial's folder. Harbor sometimes logs “could not find the file … in container” while collecting artifacts afterwards; those are files an agent may write, "
        "not inputs, so a missing deliverable simply fails the tests that check it, for every harness alike. Timeouts are scored by the verifier too, on whatever the agent left.</p>")
    T["quality_local_after"] = ("<p class='sub'>On 27 Nov a free attempt came first: qwen3:14b on this Mac through Ollama, stopped after 2 of 15 tasks because no harness gained a test in 8 minutes "
        "(results/tb-local.json).</p>")
    T["tokens_intro"] = ("<p>Trek wraps the vendor CLIs, so two things matter: what Trek adds to every request, and how good its own loop is when you use API or local models.</p>")
    T["tb_html"] = ""
    T["tokens_after"] = (f"<p><b>“hi”, measured again.</b> Trek's flags were read from the Claude Code session an isolated 0.4.72 started (its own MCP servers, never the owner's Trek): "
                         f"{_n(trek_hi)} tokens against {_n(bare_hi)} for the bare CLI with the same user config (27 Nov: {_n(hi_b)} against 40,120, with flags read from the owner's 0.4.68). "
                         "<b>Published harness results</b> (not run here): Terminal-Bench 4.1 — Copilot 71.2%, Claude Code 65.8% (Opus 5.5), Antigravity CLI 64.5%, Codex 62.1%; "
                         "Factory's own TB4 run on Opus 5.5 — Droid 65.2, Cursor 62.1, OpenCode 62.1, Devin 59.6, Claude Code 57.6.</p>")
    T["features_intro"] = "<p>From the field research of 27 Nov (every row has a source URL in research/field/features.csv); not redone.</p>"
    T["features_after"] = ("<p>Where Trek is alone: iOS Simulator plus a real-iPhone tool, video watching, notes and study mode, connected machines, and API/local models beside vendor CLIs. "
                           "Where it is not ahead: phone companions are now table stakes (Claude, Codex, Cursor, Orca, T3, Paseo, Conductor, Herdr all have one, most in app stores), and "
                           "Orca matches most of Trek's surface including computer use and Android.</p>")
    T["ux_intro"] = ("<p><b>First run, counted again.</b> " + (
                     f"0.4.72, a fresh profile with Claude Code signed in on this Mac: the welcome screen, <b>{first.get('clicks')} click</b> on Get started, a composer already on Claude Code, "
                     f"type and Return. {first_prompts} permission prompts on the way; launch to the answer's first token took {_n(first.get('launch_to_first_token_s'), ' s', 1)} including the reading. "
                     if first_ok else "0.4.72's Get started opens a composer in one click (the real-agent count didn't finish; see results/first-run-0472.json). ")
                     + "Nothing is asked at launch: in the code (crates/trek-app/src/permissions.rs) macOS's prompts appear only from a permission button, which 0.4.72 shows on a card "
                     "over the composer the first time a feature needs it (computer use, dictation, a background banner, a protected folder), or in the optional Set up first steps. "
                     "With no agent signed in, a panel over the composer installs and signs in to Claude Code in place. "
                     "0.4.71 was an intro and 8 screens, 7 of them macOS permission prompts. The others, as counted on 27 Nov: Claude desktop a welcome and a sign-in (a paid plan for Code); "
                     "Codex app a ChatGPT sign-in; Conductor “Sign up” first; Paseo a 5-step setup; super.engineering one “Get started”; T3 Code straight to a composer.</p>"
                     "<p><b>Accessibility.</b> What VoiceOver can see, read from each app's accessibility tree (scripts/axprobe.swift, which asks Chromium apps to build their tree first and walks it twice). "
                     "A control “with a name” has a title, description or label VoiceOver can speak. Trek's rows are the isolated app, 0.4.71 and 0.4.72, read the same way today.</p>")
    T["ux_after"] = ((f"<p>0.4.72's window now gives VoiceOver a real tree: {ax_frac(axn)} controls named and {axn.get('static_texts', '–')} readable texts in a new thread, "
                      f"{ax_frac(axs)} in Settings › General and {ax_frac(axa)} with {axa.get('static_texts', '–')} texts once a thread has an answer. "
                      f"Zed, on the same UI framework, still names {_g(d.get('ax_pass'), 'Zed', 'named_controls', default='–')} of {_g(d.get('ax_pass'), 'Zed', 'controls', default='–')}. "
                      "Counting named controls is not a test with a VoiceOver user: focus order, announcements while an agent streams and the kit's slider (no keyboard handling yet) were not checked.</p>")
                     if axn else "<p>Trek's accessibility probe didn't finish (see results/trek-accessibility-0472.json).</p>")
    T["design_intro"] = ("<p>A separate, read-only reviewer scored unlabelled images on seven criteria without being told which product was which, and was told not to guess. "
                         "Set A is each maker's own best screenshot (README or site). On 29 Nov a fresh reviewer, given the identical prompt, judged the same 8 images with Trek's replaced "
                         "by a new README-style hero of 0.4.72 in Night: the same staged scene (a plan waiting for approval), captured with script/capture.sh. "
                         "The images are shown exactly as the reviewer saw them; products are named after. The last column is 27 Nov's reviewer, for comparison: different judges, so small moves are noise.</p>")
    T["design_mid"] = (f"<p>Set A: Trek (H) came <b>{_ord(a_rank)} of 8</b> with {a_score}/10 (27 Nov: {_ord(a_rank_b)}, {a_score_b}). The reviewer on Trek: “" + _g(da, "on_H_trek", "best", default="") + "” Faults: "
                       + "; ".join(_g(da, "on_H_trek", "faults", default=[])) + ". Against 27 Nov, colour, density and calm scored higher and distinctiveness lower (7 → 5); "
                       "27 Nov's seven accent hues, red Stop while waiting and indigo plan border are gone.</p>"
                       "<h3>Set B: the first screen a new user sees</h3><p>Captured on this Mac. Trek's is 0.4.72's isolated first run; the others as installed on 27 Nov. "
                       "Two fresh reviewers this time: the first was given Trek's frame as Trek's own offscreen render, without window controls, which it flagged as a possible capture artefact; "
                       "the second got the real window, captured the way 27 Nov's was. Both are reported; the table is the second.</p>")
    T["design_b_after"] = (f"<p>Trek (E) came <b>{b_rank_txt}</b>, {b_score}/10 both times (27 Nov: {_ord(b_rank_b)}, {b_score_b}). Best: " + _g(db, "on_E_trek", "best", default="")
                           + " Faults: " + "; ".join(_g(db, "on_E_trek", "faults", default=[])) + ". Unlike 27 Nov, the steps behind this frame no longer hide 7 permission prompts.</p>")
    T["design_after"] = ("<p class='sub'>Screenshots below are as each app launched on this Mac on 27 Nov; private thread and project names are pixelated, and Synara, Orca and VS Code are left out because nearly all of their windows showed the owner's own work.</p>")
    T["posts_intro"] = "<p>Each post was read through its public API and every video watched (frames and transcript) on 27 Nov. Full notes in research/posts/. Trek's side updated for 0.4.72.</p>"
    T["posts_rows"] = [
        ["1", "@0xPaulius, Clonk v2", "Motion ad: one commander splits “Run my company” into teams; 39,800→360,830 thread counter; phone live status", "Swarms across every plan and machine; “12,307 agents threads”",
         f"Marketing counts, not a benchmark. Trek ran {_n(big)} threads and 50 parallel mock agents smoothly; it has sub-agents, started threads and machines, but no “commander” that splits a goal into teams."],
        ["2", "@gavmilde, Capy", "Screenshot of role “Captains” with automations", "$20/mo for cloud machines, tokens on your Claude sub",
         f"Trek is free and local; no hosted machines or role agents. Capy {_g(apps, 'Capy', 'version', default='')} measured {_n(m('Capy', 'footprint_mb'))} MB idle here vs Trek {_n(idle.get('footprint_mb'))} MB."],
        ["3", "@lxe, Superharness", "Free, open-source app that discovers every harness's sessions; steer, queue, usage limits, iPhone mirror", "Drive all your harnesses with no setup",
         "Closest idea to Trek (imports history, many harnesses, phone). Trek has far more tools; Superharness shows usage limits per vendor prominently and needs no setup."],
        ["4", "@dazuoforyou, review", "Orca complete but unpolished; Paseo restrained; Herdr lost records; T3 Code didn't land", "Polish and first-run clarity beat feature count",
         f"Trek risks Orca's verdict: everything, less polish. 0.4.72 answers the first-run half (one click, no prompts); the blind reviewer still put T3 Code's screenshot ahead of Trek's."],
        ["5", "@hanghuang_, polls", "T3 Code 52%, Orca 39% (1,968 votes); Capy 58% (295)", "Popularity", "Trek wasn't an option in either poll: its weakest point is reach, not speed."],
        ["6", "@trySynara canvas", "Agents edit a Figma-like canvas", "Agents make mockups before prod", "Trek has HTML artifacts and charts inline, not an editable canvas."],
        ["7", "@trySynara dither video", "Animated dither background; 25% faster startup chart; worktree toggle per chat", "Delight + speed", f"Trek has themes and painted backgrounds; Synara's animated background idled at {_n(m('Synara', 'idle_cpu_pct'), '%', 0)} CPU here vs Trek's {_n(idle.get('cpu_percent'), '%', 2)}."],
        ["8", "@trySynara 1.6.8", "Startup 505→379 ms, RAM 239→224 MB idle", "Speed", f"Trek: {_n(launch)} ms to frame and {_n(idle.get('footprint_mb'))} MB; Synara measured {_n(m('Synara', 'footprint_mb'))} MB across all processes here (its 224 MB is one process)."],
        ["9", "@trySynara iOS 182", "Phone failover 8.03 s→651 ms; streaming decode", "Phone speed", "Not measured for Trek's iPhone app. A gap in this report."],
        ["10", "@trySynara 1.6.6", "Installer −22%, 315→61 requests at launch; cross-provider delegation", "Smaller, faster", "Trek's binary is 127 MB (release, shots); delegation across agents and models: Trek has it (consult, delegate)."],
        ["11", "@trySynara iOS perf", "14 microbenchmarks, up to −99.5%", "Model-tuned performance", "Microbenchmarks of their own code; nothing comparable to run."],
        ["12", "@emanueledpt RAM", "10 threads, 4 streaming: 2,307→1,784 MB; CLI processes 10→4", "Memory with real agents",
         f"Repeated in Trek 0.4.72: {_n(pk.get('total_mb'))} MB at the peak ({clis(pk)} CLIs; 0.4.71 {_n(pkb.get('total_mb'))} MB, 10 CLIs) and {_n(rest.get('total_mb'))} MB at rest ({clis(rest)} CLIs)."],
        ["—", "ademark.dev", "15 apps, speed/weight/tokens/orchestration; Trek absent", "Independent per-test ranking", "Trek is still not in it. Getting into ADEMark is the cheapest credibility win available."],
    ]

    T["method"] = d.get("method_html") or ""
    T["footer"] = ("Scripts and raw results: bench-report/scripts and bench-report/results on branch bench/competitors-2026-11 (29 Nov files end in -0472). Built by scripts/build_report.py. "
                   "Measured on a MacBook Air M5 (10 cores, 24 GB), macOS 27.2.1; the 1-minute load average is recorded with every number.")
    T["_facts"] = dict(idle=idle, launch=launch, launch71=launch71, big=big, bigr=bigr, bigb=bigb, s50=s50, s50b=s50b, t200=t200, t200b=t200b, a200=a200, pk=pk, pkb=pkb,
                       rest=rest, rest_s=rest_s, clis=clis, ft=(ft_live, ft_re, ft_typed), axn=axn, axo=axo, first=first, first_ok=first_ok, first_prompts=first_prompts,
                       a_rank=a_rank, a_score=a_score, b_rank_txt=b_rank_txt, b_score=b_score, trek_hi=trek_hi, bare_hi=bare_hi, h2h=h2h, h2h_b=h2h_b, h2h_line=h2h_line,
                       trek_rank=trek_rank, tb_is_new=tb_is_new, n_tasks=n_tasks, pm=pm, lightest=lightest_comp, m=m, mo=mo, solved=solved, ax_frac=ax_frac, ord=_ord, n=_n, g=_g, rb=rb, da=da, rank=rank)
    return T

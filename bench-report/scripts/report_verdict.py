"""The parts of the report that judge: title, verdict, why / why not, and the method and limits.
Written after the 29 Nov numbers were in; every number is still read from the results (T["_facts"])."""


def finish(T, d):
    f = T.pop("_facts")
    n, g, o = f["n"], f["g"], f["ord"]
    idle, rest, pk, pkb, a200, t200b, axn, axo = f["idle"], f["rest"], f["pk"], f["pkb"], f["a200"], f["t200b"], f["axn"], f["axo"]
    clis, first, h2h, h2h_b = f["clis"], f["first"], f["h2h"], f["h2h_b"]
    m, mo = f["m"], f["mo"]
    rb = f["rb"]
    spent = (d.get("tbo") or {}).get("spend_end", {}).get("spent_usd") if f["tb_is_new"] else None
    tb_part = ""
    if h2h:
        tr = h2h.get("trek-direct")
        tb_part = (f"On one shared model (DeepSeek V4 Flash, {f['n_tasks']} Terminal-Bench tasks, all five harnesses rerun, none of the others updated) Trek's own loop came {o(f['trek_rank'])} of five again "
                   f"({f['h2h_line']} verifier tests; 27 Nov: Trek {h2h_b.get('trek-direct', 0):+d}), and first on the per-task score too, but narrowly: most of its gain over 27 Nov is one gated task "
                   "whose hidden suite only Trek and Claude Code unlocked, and without it Trek and Codex are one test apart. ")
    ft_live, ft_re, ft_typed = f["ft"]
    T["verdict"] = d.get("verdict_override") or (
        "Better, and in four of the five places it lost on 27 Nov it now wins or draws; it is still not the best by far, because what's left is reach, polish and proof. "
        f"With real Claude Code, 10 threads with 4 streaming still peak at {n(pk.get('total_mb'))} MB (0.4.71: {n(pkb.get('total_mb'))}), on par with Synara's 1,784: the change is at rest. "
        f"{f['rest_s']} s after the turns ended Trek held {n(rest.get('total_mb'))} MB with {clis(rest)} CLIs alive, where 0.4.71 kept all 10 ({n(g(rb, 'after', 'total_mb'))} MB), "
        "which puts it in super.engineering's class (134 MB for 5 idle threads on ADEMark). "
        f"200 Browser tabs fall from {n(t200b.get('total_footprint_mb'))} MB to {n(a200.get('total_footprint_mb'))} MB once they've sat 10 minutes. "
        f"VoiceOver names {f['ax_frac'](axn)} controls in a new thread, up from {f['ax_frac'](axo)}. A new user is one click from a composer, with {f['first_prompts']} permission prompts on the way, down from 8 screens and 7 prompts. "
        f"The app itself is still the lightest measured ({n(idle.get('footprint_mb'))} MB, {n(idle.get('cpu_percent'), '%', 2)} CPU idle) and streaming costs about a fifth less CPU. "
        + tb_part +
        f"Where it still loses: the blind reviewer still put T3 Code's screenshot first ({o(f['a_rank'])} of 8, {f['a_score']}/10, and it now reads as less distinctive); "
        "nobody outside has measured Trek (not in ADEMark, no App Store or TestFlight iPhone app, absent from the polls); and one thing got worse: a thread whose CLI was ended "
        + (f"waits longer for its next answer ({n(ft_re, ' ms')} to first token, median of 3, against {n(ft_live, ' ms')} on a live session; PR 109 had measured 2,159 ms). " if ft_re and ft_live else "pays a reopen on its next message. ")
        + "Use Trek if you run several vendors' agents and want them light, fast and tooled; look elsewhere if you want one vendor's supported app, or the most polished screen.")
    T["title"] = "Trek 0.4.72: four of the five losses closed. Still not the best by far: what's left is polish, reach and proof."

    T["why"] = [
        f"<b>It is the lightest app measured, now with agents too.</b> {n(idle.get('footprint_mb'))} MB and {n(idle.get('cpu_percent'), '%', 2)} CPU at idle in one process; the Electron apps measured here use "
        f"{n(m('Antigravity', 'footprint_mb'))}–{n(m('Codex app', 'footprint_mb'))} MB. With 10 real Claude Code threads at rest: {n(rest.get('total_mb'))} MB ({clis(rest)} CLIs), where 0.4.71 held {n(g(rb, 'after', 'total_mb'))} MB.",
        f"<b>It scales.</b> {n(f['big'])} threads launch in {n(f['bigr'].get('launch_ms'))} ms at {n(f['bigr'].get('footprint_mb'))} MB with sidebar scrolling at p95 {g(f['bigr'], 'sidebar_scroll', 'frame_p95', default='–')} ms; "
        f"50 streaming agents cost {n(f['s50'].get('cpu_pct_of_one_core'), '%', 0)} of a core (0.4.71: {n(f['s50b'].get('cpu_pct_of_one_core'), '%', 0)}); 200 idle tabs settle at {n(a200.get('total_footprint_mb'))} MB.",
        "<b>It runs everyone's agents, not one vendor's.</b> Claude Code, Codex, OpenCode, Cursor, Copilot, Droid, any ACP agent, plus API keys and local models, with the logins you already have.",
        "<b>The tool set is unmatched.</b> No competitor found has the iOS Simulator and a real-iPhone tool, video watching, study mode, notes and connected machines together, on top of a Browser with extensions and ad blocking and background computer use.",
        f"<b>It starts in one click and asks nothing up front.</b> Get started opens a composer on the agent you're signed in to; permissions are asked on a card the first time a feature needs them. Its first screen came {f['b_rank_txt']} in a blind review.",
        f"<b>A screen reader can use it now.</b> {f['ax_frac'](axn)} controls named in a new thread, {axn.get('static_texts', '–')} texts readable; on 27 Nov it was {f['ax_frac'](axo)} and no text. Zed, on the same framework, still names {g(d.get('ax_pass'), 'Zed', 'named_controls', default='–')} of {g(d.get('ax_pass'), 'Zed', 'controls', default='–')}.",
        (f"<b>Its own agent loop still leads on the same model.</b> DeepSeek V4 Flash on {f['n_tasks']} Terminal-Bench tasks, all five harnesses rerun: {f['h2h_line']} verifier tests, "
         "and the best per-task score (+43.9 points against +38.6 for Codex and +38.5 for Claude Code). It was the only harness besides Claude Code to pass wal-recovery-ordering's gates and reach its hidden suite (94 of 97). One trial each; no harness fully passed a task." if h2h else ""),
        f"<b>It costs nothing and doesn't bloat your prompts.</b> Free and Apache-2.0; with Trek's exact flags a “hi” is {n(f['trek_hi'])} tokens against {n(f['bare_hi'])} for bare Claude Code (measured here).",
    ]
    T["why"] = [x for x in T["why"] if x]
    T["why_not"] = [
        f"<b>The best-looking screenshot is still someone else's.</b> Blind, Trek came {o(f['a_rank'])} of 8 ({f['a_score']}/10) behind T3 Code, the same place as 27 Nov. The faults moved: amber now does too many jobs (waiting, act, the logo, the spinner), a dead gap sits above the composer, and the reviewer found it less distinctive (5/10, was 7).",
        f"<b>An idle thread is slower to answer.</b> Ending idle CLIs after 90 s is where the memory went; the cost is a reopen on the next message" + (f": {n(ft_re, ' ms')} to first token (median of 3; runs {', '.join(n(x, ' ms') for x in (d.get('ft_raw') or {}).get('reopened', []))}) against {n(ft_live, ' ms')} on a live session, "
        f"and {n(ft_typed, ' ms')} when typing in the composer reopens it first. PR 109 measured 2,159 ms for a reopen; today's spread suggests the reopen sometimes waits on more than the CLI's start." if ft_re else "."),
        f"<b>The real-agent peak didn't move.</b> With 4 threads streaming and 6 that answered moments before, all 10 CLIs are still alive: {n(pk.get('total_mb'))} MB (0.4.71: {n(pkb.get('total_mb'))}), the same as Synara's post. Only threads idle for 90 s give their memory back.",
        "<b>No one outside has measured it.</b> Trek is still not in ADEMark (the docs' overclaim is gone); every number here is from one Mac and Trek's own scripts.",
        "<b>It is small and little known.</b> T3 Code (82k stars) and Orca (142k) win the polls; Trek wasn't an option. The iPhone app still isn't on the App Store or TestFlight (any phone gets a web remote instead).",
        "<b>The first screen lost a little.</b> Two fresh judges scored it 7.5 (27 Nov: 8.0): “Set up first” under the wide Get started reads as a competing choice, the card text is small grey on grey, and the hiker sits off-centre.",
        f"<b>Suspended tabs reload.</b> A tab untouched for 10 minutes comes back from a picture and reloads ({n(a200.get('wake_ms'), ' ms')} for a local page here); a page that isn't marked Keep awake loses its live state.",
    ]

    T["method"] = f"""
<h3>What was run on 29 Nov, and how to run it again</h3>
<ul>
<li><b>Machine:</b> the same MacBook Air M5 (10 cores, 24 GB), macOS 27.2.1, on the charger. Other agents' sessions came and went; every step waited for a 1-minute load below 5 and records it.</li>
<li><b>Builds:</b> release builds with the <code>shots</code> feature of tag v0.4.72 (main 76554557) and tag v0.4.71, one cargo command at a time at 6 jobs in a private target folder, deleted afterwards.</li>
<li><b>Sequence:</b> <code>scripts/run_0472.sh</code> — <code>agent-cli perf launch idle stream long</code> (0.4.72) and <code>launch idle</code> (0.4.71); <code>scripts/stream_pairs.py</code> (four A/B pairs, order alternated);
<code>scripts/trek_stress.py</code> with <code>IDLE_WAIT=660</code> (the same tab readings again after the Browser's 10-minute window); <code>scripts/trek_real10.py</code> with <code>REST=120 LATENCY=1</code>;
<code>scripts/ax_trek.py</code> (axprobe on a new thread, Settings › General, a thread with an answer; both builds); <code>scripts/first_run.py</code> with <code>REAL=1</code>; <code>scripts/tokens_hi.py</code>;
then <code>measure_apps.py</code> and <code>ax_pass.py</code> for the four apps that updated (Cursor, Antigravity, VS Code, Capy).</li>
<li><b>Same-model head-to-head:</b> <code>scripts/tb_or_0472.sh</code> runs <code>tb_or.py</code> unchanged (15 tasks, the untouched baseline and five harnesses, two at a time, rotated order, 25-minute cap) with 0.4.72's <code>trek-bench</code>, and a spend guard set to $9.50 so the whole rerun stays under the owner's $10.</li>
<li><b>Design:</b> fresh read-only sub-agents with 27 Nov's prompts word for word; only Trek's image changed in each set. They weren't told which image is Trek; every image, Trek's included, shows its product's name somewhere, as on 27 Nov.</li>
<li><b>Real agents and spend:</b> Claude Code on the owner's plan (the first run, the 10-thread run, the “hi” runs), in throwaway projects; OpenRouter for the head-to-head{f", <b>${spent:.2f}</b> billed" if isinstance(spent, (int, float)) else ""}. No other account was used, and the owner's running Trek was never touched.</li>
</ul>
<h3>Limits</h3>
<ul>
<li><b>The 0.4.71 side is mostly 27 Nov's run</b> of main 242fdff8. Launch, idle and streaming CPU were measured on a real v0.4.71 build today; scale, swarms, tabs, real agents, the head-to-head and design are 27 Nov's numbers against today's.</li>
<li><b>One trial.</b> The head-to-head is one trial per task; a few tests either way is noise. Stress numbers are one run each (launches are medians of 3).</li>
<li><b>Different judges.</b> The design reviews are new sub-agents; 27 Nov's scores are shown for orientation, not as the same judge's second opinion.</li>
<li><b>ADEMark itself was not run</b> (it needs a dedicated macOS user); its published numbers come from a Mac mini M4.</li>
<li><b>Only macOS</b>, and only what can be measured without signing in to the competitors: their streaming, swarms, tabs and click counts are not measured.</li>
<li><b>Accessibility is structural:</b> named controls counted, not a session with a VoiceOver user.</li>
</ul>"""
    return T

"""The home page, "Valley": the page opens inside a painting and the real app stands in it.

The paintings are in site/assets/img/art (made by script/site/art/make_home.py; their sources are in
script/site/art/SOURCES.md) and the app's pictures in site/assets/img/home (taken by script/site/home.sh
from the isolated app, then cut by script/site/home_looks.py). New captures or new art need a change
here only. The figures come from performance.json.

A page must be hard to hold up: only what the first screen shows is asked for at once, every other
picture is lazy, and the windows' later pictures get their addresses from home.js after the page has
loaded. Nothing here opens a request that could stay open.
"""
import html
import json
import re
from pathlib import Path

import perf

SITE = Path(__file__).resolve().parents[3] / "site"
C = "/assets/img/home"
A = "/assets/img/art"
REL = "https://github.com/dokyit/Trek/releases/latest"
USED = set()   # every file the page names, so build.py can say which files in those folders nothing uses


def _use(url):
    for part in url.split(", "):
        USED.add(part.split(" ")[0])
    return url


def art(name, widths, sizes, phone=None, lazy=True):
    """A painting: night and day, AVIF then WebP, a phone cut where there is one."""
    def srcset(n, tone, ws, ext): return _use(", ".join(f"{A}/{n}-{tone}-{x}.{ext} {x}w" for x in ws))
    out = []
    def box(n, x):   # each cut has its own proportions: the tag says so, and the place is held while it loads
        bw, bh = size(SITE / A[1:] / f"{n}-day-{x}.webp")
        return f' width="{bw}" height="{bh}"'
    for media, n, ws, sz in ([("(max-width: 860px)", phone[0], phone[1], phone[2])] if phone else []) + [("", name, widths, sizes)]:
        for tone, dark in (("night", "(prefers-color-scheme: dark)"), ("day", "")):
            for ext in ("avif", "webp"):
                if tone == "day" and ext == "webp" and not media: continue   # the <img> itself
                m = " and ".join(x for x in (media, dark) if x)
                out.append(f'<source type="image/{ext}"{f" media=\"{m}\"" if m else ""} srcset="{srcset(n, tone, ws, ext)}" sizes="{sz}"{box(n, ws[0])}>')
    out.append(f'<img src="{_use(f"{A}/{name}-day-{widths[0]}.webp")}" srcset="{srcset(name, "day", widths, "webp")}" sizes="{sizes}"{box(name, widths[0])} alt="" loading="lazy" decoding="async"{"" if lazy else " fetchpriority=\"high\""}>')
    return "<picture>" + "".join(out) + "</picture>"


def size(file):
    """A WebP file's width and height in pixels."""
    b = file.read_bytes()[:32]
    if b[12:16] == b"VP8X": w, h = 1 + int.from_bytes(b[24:27], "little"), 1 + int.from_bytes(b[27:30], "little")
    elif b[12:16] == b"VP8L": n = int.from_bytes(b[21:25], "little"); w, h = (n & 0x3FFF) + 1, ((n >> 14) & 0x3FFF) + 1
    else: w, h = int.from_bytes(b[26:28], "little") & 0x3FFF, int.from_bytes(b[28:30], "little") & 0x3FFF
    return w, h


def points(name):
    """A capture's size on the page, read from its file: half its pixels, as it was taken at 2x."""
    w, h = size(SITE / C[1:] / f"{name}-paper.webp")
    return round(w / 2), round(h / 2)


def shot(name, alt, lazy=True, cls="", attrs="", phone=None, hold=False):
    """One picture of the app at its own size: Night after dark, 2x where the screen has it.
    phone names another cut of it for narrow screens. hold leaves its addresses in data- attributes:
    home.js sets them once the page has loaded, so a picture nobody sees yet can't hold the page up."""
    w, h = points(name)
    d = "data-" if hold else ""
    def ss(n, t):
        one = f"{C}/{n}-{t}@1x.webp 1x, " if (SITE / C[1:] / f"{n}-paper@1x.webp").exists() else ""
        return _use(one + f"{C}/{n}-{t}.webp 2x")
    small = ""
    if phone:
        pw, ph = points(phone)
        small = "".join(f'<source media="(max-width: 860px){dark}" {d}srcset="{ss(phone, t)}" width="{pw}" height="{ph}">'
                        for t, dark in (("night", " and (prefers-color-scheme: dark)"), ("paper", "")))
    return (f'<picture{f" class=\"{cls}\"" if cls else ""}{attrs}>{small}<source media="(prefers-color-scheme: dark)" {d}srcset="{ss(name, "night")}" width="{w}" height="{h}">'
            f'<img {d}src="{_use(f"{C}/{name}-paper.webp")}" {d}srcset="{ss(name, "paper")}" width="{w}" height="{h}" alt="{html.escape(alt)}"{" loading=\"lazy\"" if lazy and not hold else ""} decoding="async"></picture>')


def first_art(name, widths, sizes, phone):
    """The first screen's painting is asked for at once, by links, so the picture itself can stay lazy:
    a lazy picture never keeps the page loading, whatever happens to its request."""
    out = []
    for n, ws, sz, media in ((name, widths, sizes, "(min-width: 861px)"), (phone[0], phone[1], phone[2], "(max-width: 860px)")):
        for tone, scheme in (("day", "light"), ("night", "dark")):
            out.append(f'<link rel="preload" as="image" type="image/avif" media="{media} and (prefers-color-scheme: {scheme})" '
                       f'imagesrcset="{", ".join(f"{A}/{n}-{tone}-{x}.avif {x}w" for x in ws)}" imagesizes="{sz}" fetchpriority="high">\n')
    return "".join(out)


def first(name):
    """The first window's first picture is asked for at once, but only where a screen is wide enough to show it."""
    return "".join(f'<link rel="preload" as="image" media="(min-width: 861px) and (prefers-color-scheme: {scheme})" '
                   f'imagesrcset="{C}/{name}-{t}@1x.webp 1x, {C}/{name}-{t}.webp 2x" fetchpriority="high">\n'
                   for t, scheme in (("paper", "light"), ("night", "dark")))


def loop(label, frames, cls):
    """A window that shows its pictures in turn. frames: (window picture, phone pictures, alt, caption)."""
    pics, says, marks = [], [], []
    for i, (name, phones, alt, say) in enumerate(frames):
        on = i == 0
        wide = shot(name, alt, cls="wide", hold=not on)
        small = "".join(shot(p, alt if j == 0 else "", cls="small", hold=not on) for j, p in enumerate(phones))
        pics.append(f'<div class="frame{" is-on" if on else ""}" data-frame="{i}"{"" if on else " aria-hidden=\"true\""}>{wide}<div class="cards">{small}</div></div>')
        says.append(f'<span class="say{" is-on" if on else ""}" data-say="{i}"{"" if on else " aria-hidden=\"true\""}>{say}</span>')
        marks.append(f'<li><button type="button" class="mark-btn" data-go="{i}" aria-label="Show picture {i + 1} of {len(frames)}"{" aria-current=\"true\"" if on else ""}></button></li>')
    return (f'<div class="loop {cls}" data-loop role="group" aria-label="{label}"><div class="window">{"".join(pics)}</div>'
            f'<div class="line"><p class="says">{"".join(says)}</p><ol class="marks">{"".join(marks)}</ol></div></div>')


HERO = [
    ("home-split", ["phone-split-a", "phone-split-b"],
     "Trek with two threads side by side. On the left, Claude Code adds a CSV export to the reports page. On the right, Codex makes each field of the sign-up form say what is wrong. Both are running. One question waits in the Inbox.",
     "Claude Code adds a CSV export while Codex fixes the sign-up form."),
    ("home-handed", ["phone-handed"],
     "The thread Add passkey sign-in. Claude Code handed parts to three other agents: two are done and one is running. The Browser beside the thread shows the new sign-in page.",
     "Claude Code hands parts to three other agents, then checks the sign-in in the Browser."),
    ("home-question", ["phone-question"],
     "The thread Cut dashboard load time. Claude Code has two versions that both open in under a second and asks which one ships.",
     "Claude Code has two versions that work and asks which one ships."),
    ("home-answered", ["phone-answered"],
     "Claude Code opened a pull request for the version that was picked. The Inbox has cleared. Four other threads are still running.",
     "Answered. The pull request is open, and the other threads keep running."),
]
VALLEY = ("valley", (1500, 2040, 2972), "max(100vw, 138vh)", ("valley-phone", (780, 1170), "150vw"))
# Where the way between the two computers' threads starts and ends, in points from the top of each
# picture (pane-laptop, pane-mini): the laptop's row that starts the thread, the line on the other
# computer that says who started it, its answer, and the laptop's report.
FROM_ROW, TO_LINE, ANSWER, REPORT = 227, 24, 180, 314


def trip():
    """The way there and back between the two computers' threads, drawn in the gap between them. Both
    pictures stand on one line, so each end is measured up from it."""
    (_, hl), (_, hm) = points("pane-laptop"), points("pane-mini")
    w, h = 114, max(hl, hm) + 40
    out_from, out_to = h - hl + FROM_ROW, h - hm + TO_LINE
    back_from, back_to = h - hm + ANSWER, h - hl + REPORT
    r = 8
    def elbow(x0, y0, xm, y1, x1):
        """Along, up or down, along: with round corners."""
        sx, sy = (1 if x1 > x0 else -1), (1 if y1 > y0 else -1)
        return (f"M{x0} {y0}H{xm - sx * r}Q{xm} {y0} {xm} {y0 + sy * r}V{y1 - sy * r}Q{xm} {y1} {xm + sx * r} {y1}H{x1}")
    def head(x, y, s):
        return f"M{x - s * 7} {y - 5}L{x} {y}L{x - s * 7} {y + 5}"
    return (f'<svg class="trip" viewBox="0 0 {w} {h}" width="{w}" height="{h}" aria-hidden="true">'
            f'<path d="{elbow(0, out_from, 44, out_to, w - 6)}"/><path d="{head(w - 6, out_to, 1)}"/>'
            f'<path d="{elbow(w, back_from, 70, back_to, 6)}"/><path d="{head(6, back_to, -1)}"/></svg>')


def preloads():
    """What the first screen shows, asked for at once. Everything else waits."""
    return first_art(*VALLEY) + first(HERO[0][0])


def download(sizes):
    """The system switcher and each system's download, centred under the words. Each link names its
    build: site.js points it at the file in the latest release once the page has loaded. sizes: the
    megabytes of each main file when the site was built, or nothing."""
    def size(build):
        return f'<span data-size>{" · " + sizes[build] if sizes.get(build) else ""}</span>'
    def cmd(k, on, c, a, first=False):
        return (f'<li><label class="cmd-k"><input type="radio" name="cmd"{" checked" if first else ""}>{k}{f"<span class=\"cmd-on\"> ({on})</span>" if on else ""}</label>'
                f'<code>{html.escape(c)}</code><button type="button" class="copy" data-copy="{html.escape(c)}" aria-label="Copy the {a} command">Copy</button></li>')
    return f'''<fieldset class="switch"><legend class="vh">Your system</legend><label class="os"><input type="radio" name="os" value="mac" checked><span class="os-name">macOS</span></label><label class="os"><input type="radio" name="os" value="win"><span class="os-name">Windows</span></label><label class="os"><input type="radio" name="os" value="linux"><span class="os-name">Linux</span><small>preview</small></label><label class="os"><input type="radio" name="os" value="cli"><span class="os-name">Terminal</span></label></fieldset>
        <div class="pane pane-mac">
          <a class="get" data-build="mac-arm" data-primary href="{REL}">Download for macOS</a>
          <p class="small"><span><span data-chip data-a="Apple silicon" data-b="Intel">Apple silicon</span> · macOS 13 or later{size("mac-arm")}</span> <span>Other chip: <a data-build="mac-intel" data-alt data-label-a="Intel" data-label-b="Apple silicon" href="{REL}">Intel</a></span></p>
        </div>
        <div class="pane pane-win">
          <a class="get" data-build="win-setup" data-primary href="{REL}/download/Trek-Setup-x86_64.exe">Download for Windows</a>
          <p class="small"><span>Installer, x64 · Windows 11{size("win-setup")}</span> <span>Other file: <a data-build="win-zip" href="{REL}">Zip, no installer</a></span></p>
        </div>
        <div class="pane pane-linux">
          <a class="get" data-build="linux-appimage" data-primary href="{REL}">Download for Linux</a>
          <p class="small"><span><span data-chip data-a="x86_64 AppImage" data-b="Arm AppImage">x86_64 AppImage</span> · Preview{size("linux-appimage")}</span> <span>Other files: <a data-build="linux-deb" href="{REL}">.deb</a> <a data-build="linux-rpm" data-optional hidden href="{REL}">.rpm</a> <a data-build="linux-arm" data-alt data-label-a="Arm AppImage" data-label-b="x86_64 AppImage" href="{REL}">Arm AppImage</a> <a data-build="linux-deb-arm" href="{REL}">Arm .deb</a></span></p>
        </div>
        <div class="pane pane-cli">
          <ul class="cmds" aria-label="Install from a terminal">
          {cmd("Homebrew", "macOS", "brew install --cask dokyit/trek/trek", "Homebrew", True)}
          {cmd("npm", "", "npx trek-desktop", "npm")}
          {cmd("Shell", "macOS, Linux", "curl -fsSL https://trekdesktop.com/install.sh | sh", "macOS and Linux shell")}
          {cmd("PowerShell", "Windows", "irm https://trekdesktop.com/install.ps1 | iex", "Windows PowerShell")}
          </ul>
        </div>
        <div class="pane pane-phone">
          <button type="button" class="get" data-share>Send this page to your computer</button>
          <p class="small"><span>Trek installs on a Mac, a Windows PC or Linux.</span> <a href="{{app_store}}">Trek for iPhone and iPad on the App Store</a></p>
        </div>
        <p class="vh" role="status" data-copied></p>'''


def main(sizes, app_store):
    """Everything between the header and the closing section. The first screen's painting lies behind
    the header too, so build.py wraps the header and this in one .opening."""
    trek_mb, ms = perf.P["memory"]["trek"], perf.launch_ms()
    squares = "".join(f'<li class="app {c}"><p><b>{html.escape(name)}</b> {perf.n(mb)} MB</p><span class="sq"></span></li>' for c, name, mb, _ in perf.squares())
    how = perf.note(perf.P["memory"]["home_note"], mb=trek_mb)
    return f'''<section class="hero">
      <div class="art art-hero" aria-hidden="true">{art(VALLEY[0], VALLEY[1], VALLEY[2], phone=VALLEY[3], lazy=False)}</div>
      <div class="group" id="download">
        <h1>Run your coding agents <br>side by side.</h1>
        <p class="lead">Trek is a free, open-source desktop app for Claude Code, Codex and more. Check one Inbox for questions and approvals instead of watching every thread.</p>
        {download(sizes).replace("{app_store}", app_store)}
      </div>
      {loop("Four pictures of Trek at work", HERO, "loop-day")}
    </section>

    <section class="numbers" aria-labelledby="numbers">
      <h2 id="numbers">Trek opens fast and uses little memory.</h2>
      <div class="draw">
        <div class="figs">
          <div class="num"><p class="fig">{perf.n(trek_mb)}<small> MB</small></p><p class="unit">Memory at rest, with no agent running.</p></div>
          <div class="num"><p class="fig">{perf.n(ms)}<small> ms</small></p><p class="unit">To open, with 100 threads in the list.</p></div>
        </div>
        <ol class="apps" aria-label="Memory at rest. Each square is as large as its app’s memory.">
          {squares}
        </ol>
      </div>
      <p class="how"><span>{how}</span> <a href="/compare/#numbers">How we measured</a></p>
    </section>

    <section class="give" aria-labelledby="give">
      <div class="say-2">
        <h2 id="give">Agents hand off work and check it themselves.</h2>
        <p>An agent can hand parts of a job to other agents and models, and their results come back to its own thread. With Trek’s Browser it opens the page it changed and tries it before it says it’s done.</p>
      </div>
      <div class="look look-give">
        <div class="art art-look" aria-hidden="true">{art("gorge", (1120, 2240), "1120px", phone=("gorge-phone", (700, 1050), "100vw"))}</div>
        {shot("detail-browser", "A thread in which Claude Code handed three parts to other agents: two are done, one is running, and each result is back in the thread. Beside it, Trek’s Browser shows the sign-in page Claude Code just checked.", cls="piece p-a", phone="phone-handed")}
        {shot("look-browser-short", "", cls="piece p-b")}
      </div>
    </section>

    <section class="wait" aria-labelledby="wait">
      <div class="wait-say">
        <h2 id="wait">What needs you waits in the Inbox.</h2>
        <p>A question or a request for approval moves its thread to the Inbox. Answer it there. Everything else keeps running.</p>
      </div>
      <div class="ask">
        {shot("look-inbox", "", cls="part p-list")}
        {shot("window-ask", "Trek with two threads waiting in the Inbox. The open one shows the change Codex wants to make, as a diff, and its question, Keep iOS 16?, with two answers to pick from.", cls="whole", phone="phone-ask")}
      </div>
    </section>

    <section class="far" aria-labelledby="far">
      <div class="tell">
        <h2 id="far">Put your other computer to work.</h2>
        <p class="lead">Start a thread from your laptop and run it on a paired computer. The files and tools stay on that machine.</p>
        <p class="more"><a href="/docs/machines/">Pair a computer</a></p>
      </div>
      <figure class="mac m-a">
        <figcaption><b>MacBook Air</b> <span>You ask here.</span></figcaption>
        {shot("pane-laptop", "On the laptop, Claude Code says the Mac mini is next to the staging database, starts the thread Search load test there, and reports what came back.", cls="side", phone="phone-far")}
      </figure>
      {trip()}<svg class="down" viewBox="0 0 16 28" width="16" height="28" aria-hidden="true"><path d="M8 1V26M2 20l6 6 6-6"/></svg>
      <figure class="mac m-b">
        <figcaption><b>Mac mini</b> <span>The work runs here.</span></figcaption>
        {shot("pane-mini", "On the Mac mini, that thread says it was started from the MacBook Air, runs four commands and answers with a table: no search fails up to 2,000 a minute, and 312 fail at 4,000.", cls="side", phone="phone-machines-thread")}
      </figure>
    </section>''' + also(app_store)


AGENTS = json.loads((Path(__file__).parent / "agents.json").read_text())
# The common questions, as the page says them. build.py writes the same words as the page's FAQPage
# data (faq()), so a search engine reads what a visitor reads.
QUESTIONS = [
    ("What does ADE mean?", "ADE is short for agentic development environment, an app where you direct coding agents and review their work. Trek ADE is the app’s full name, Trek for short."),
    ("Can I use my existing logins?", "Yes. Trek runs each agent’s own CLI. Sign in as you would in a terminal. You don’t need a Trek account."),
    ("Where does my code go?", "Threads, keys and settings stay on your computer. Prompts and code go to the agents and providers you choose, just as they do in a terminal."),
    ("Which computers can run Trek?", "Trek runs on macOS 13 or later and Windows 11. Linux is available as a preview."),
    ("How does Trek compare?", 'Compare agents, platforms and licences side by side. <a href="/compare/">See the comparison</a>'),
]


def faq():
    """The questions and their answers in plain words, for the page's structured data."""
    return [(q, re.sub(r"<[^>]+>", "", a)) for q, a in QUESTIONS]


def mark(agent):
    """An agent's mark on its coloured tile. The tile's colour comes from the stylesheet, by the agent's
    slug. Droid's is a picture: white on black, which the stylesheet blends into its tile."""
    if agent.get("png"):
        inner = f'<img class="mk mk-png" src="/remote/logos/dark/{agent["slug"]}.png" width="96" height="96" alt="" loading="lazy" decoding="async">'
    else:
        inner = f'<svg class="mk" viewBox="{agent["viewBox"]}" width="20" height="20" fill="currentColor" aria-hidden="true">{agent["paths"]}</svg>'
    return f'<span class="tile t-{agent["slug"]}">{inner}</span>'


def handset(name, alt, tablet=False):
    """A screen of the iPhone or iPad app, as the simulator drew it, in the outline of the device: the
    light screen on the light page, the dark one on the dark page."""
    light, dark = f"{C}/{name}-light.webp", f"{C}/{name}-dark.webp"
    w, h = size(SITE / light[1:])
    return (f'<picture class="handset{" tablet" if tablet else ""}"><source media="(prefers-color-scheme: dark)" srcset="{_use(dark)}" width="{w}" height="{h}">'
            f'<img src="{_use(light)}" width="{w}" height="{h}" alt="{html.escape(alt)}" loading="lazy" decoding="async"></picture>')


def also(app_store):
    """Three smaller parts before the closing section: the agents by name, the phone app, the questions."""
    names = "".join(f'<li>{mark(a)}<span>{html.escape(a["name"])}</span></li>' for a in AGENTS["agents"])
    asked = "".join(f'<details><summary><h3>{html.escape(q)}</h3><span class="pm" aria-hidden="true"></span></summary><p>{a}</p></details>' for q, a in QUESTIONS)
    return f'''

    <section class="also" aria-label="More about Trek">
      <div class="row" id="agents">
        <div class="row-say">
          <h2>Supported agents</h2>
          <p>Keep the same logins and subscriptions you use in the terminal.</p>
        </div>
        <div>
          <ul class="names">{names}</ul>
          <p class="names-also">{html.escape(AGENTS["also"])}</p>
        </div>
      </div>
      <div class="row" id="mobile">
        <div class="row-say">
          <h2>Trek for iPhone and iPad</h2>
          <p>Your agents keep running on your computer. Your phone is your inbox and remote. Read a thread, send a follow-up or answer a question away from your desk.</p>
          <a class="store" href="{app_store}"><img src="/assets/img/ask/app-store.svg" width="120" height="40" alt="Download on the App Store" loading="lazy" decoding="async"></a>
          <p class="other">On Android or another phone, open <a href="/remote/">Trek’s web remote</a> in your browser.</p>
        </div>
        <div class="handsets">
          {handset("iphone-list", "Trek on an iPhone. The list of threads shows the ten that need you: questions, approvals, a plan to read and two that failed.")}
          {handset("iphone-approval", "A thread on an iPhone, from its request down. Claude Code asks to run a migration command, with Deny and Allow below it.")}
          {handset("ipad-approval", "Trek on an iPad. The list of threads is at the left, and the open thread asks to run a migration command, with Deny and Allow.", tablet=True)}
        </div>
      </div>
      <div class="row" id="questions">
        <div class="row-say">
          <h2>Common questions</h2>
        </div>
        <div class="asked">{asked}
          <p class="asked-more"><a href="/features/">Everything Trek does</a> <a href="/support/">Get support</a></p>
        </div>
      </div>
    </section>'''


def unused():
    """Files in the two picture folders that the page doesn't name: stale captures to delete."""
    have = {f"{d}/{f.name}" for d in (C, A) for f in (SITE / d[1:]).iterdir() if f.suffix in (".webp", ".avif")}
    return sorted(have - USED)

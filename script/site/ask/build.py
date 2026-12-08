#!/usr/bin/env python3
"""Builds trekdesktop.com's home page and its compare pages from one set of words.

    python3 script/site/ask/build.py        writes site/index.html and site/compare/<slug>/index.html
    python3 script/site/stamp.py site       then stamps the asset links (always, after a build)

The page is a Trek thread. The visitor's question is the prompt and the headline is the answer.
The download is the one thing in the Inbox that waits on the visitor ("Waiting on you") and turns
to "You said yes" once they download or copy a command. The sidebar lists the questions the page
answers, each answered below with a real capture of the app. The questions and answers on the page
are also its FAQPage markup, so what search engines read is what visitors read.

The compare pages are written in content/*.md (front matter, then headings, paragraphs, lists and
one table) and checked against each product's own pages; their sources are listed on the page.
Nothing here runs on the live site: the output is plain HTML that needs no build step to serve.
"""
import html
import json
import math
import re
import urllib.request
from pathlib import Path

import viz

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
SITE = ROOT / "site"
IMG = SITE / "assets" / "img" / "ask"
DATA = json.loads((HERE / "data.json").read_text())
SPRITE = DATA["sprite"]
LATEST = "https://github.com/dokyit/Trek/releases/latest"
ORIGIN = "https://trekdesktop.com"

TITLE = "Trek: run Claude Code, Codex and more side by side"
DESC = ("Trek is a free, open-source desktop app for Mac, Windows and Linux that runs Claude Code, Codex "
        "and your other coding agents side by side, with one inbox.")
OG_DESC = "A free, open-source desktop app that runs Claude Code, Codex and your other coding agents side by side, in one window with one inbox."
OG_ALT = "Can I run Claude Code and Codex side by side? Yes. In one window, with one inbox. Beside it, Trek on a Mac with Claude Code and Codex threads."


# ---- who Trek is, on every page ----
# Every page carries the same Organization and SoftwareApplication, so search engines and AI
# assistants tie each page to this Trek (the app at trekdesktop.com, source at dokyit/Trek) and to
# no other product of the same name. The version is the latest GitHub release's, read when the
# site is built; offline, the version already in the built home page is kept.
ORG_ID = ORIGIN + "/#org"
APP_ID = ORIGIN + "/#app"
REPO = "https://github.com/dokyit/Trek"


def release_version():
    try:
        req = urllib.request.Request("https://api.github.com/repos/dokyit/Trek/releases/latest",
                                     headers={"Accept": "application/vnd.github+json", "User-Agent": "trekdesktop-site-build"})
        with urllib.request.urlopen(req, timeout=10) as r:
            return json.load(r)["tag_name"].lstrip("v")
    except Exception:
        m = re.search(r'"softwareVersion": "([^"]+)"', (SITE / "index.html").read_text()) if (SITE / "index.html").exists() else None
        return m.group(1) if m else None


VERSION = release_version()


def org_ld():
    return {"@context": "https://schema.org", "@type": "Organization", "@id": ORG_ID, "name": "Trek",
            "alternateName": ["Trek Desktop", "trekdesktop.com"], "url": ORIGIN + "/",
            "logo": {"@type": "ImageObject", "url": ORIGIN + "/assets/img/icon-512.png", "width": 512, "height": 512},
            "description": "Makers of Trek, a free, open-source desktop app that runs coding agents side by side.",
            "sameAs": [REPO, "https://x.com/trekdesktop"]}


def app_ld():
    d = {"@context": "https://schema.org", "@type": "SoftwareApplication", "@id": APP_ID, "name": "Trek",
         "alternateName": ["Trek Desktop", "Trek for coding agents"],
         "description": ("A free, open-source desktop app that runs coding agents side by side, from one inbox. It runs Claude Code, "
                         "Codex, OpenCode, Droid, Cursor, GitHub Copilot and other ACP agents, and API and local models. Each thread "
                         "can run in its own git worktree."),
         "disambiguatingDescription": "The open-source desktop app for coding agents at trekdesktop.com, with its source at github.com/dokyit/Trek.",
         "applicationCategory": "DeveloperApplication",
         "operatingSystem": "macOS, Windows, Linux",
         "softwareRequirements": "macOS 13 or later (Apple silicon or Intel), Windows 11 (x64), or Linux (preview: Ubuntu 22.04, Debian 12, Fedora 36 or later)",
         "url": ORIGIN + "/", "image": ORIGIN + "/assets/img/icon-512.png", "screenshot": ORIGIN + "/assets/img/og.jpg",
         "downloadUrl": LATEST, "installUrl": ORIGIN + "/#install", "releaseNotes": REPO + "/releases",
         "license": {"@type": "CreativeWork", "name": "Apache-2.0", "url": "https://www.apache.org/licenses/LICENSE-2.0"},
         "isAccessibleForFree": True, "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
         "author": {"@type": "Person", "name": "Toby Dokyi", "url": "https://github.com/dokyit"},
         "publisher": {"@id": ORG_ID}, "sameAs": [REPO, "https://www.npmjs.com/package/trek-desktop"]}
    if VERSION:
        d["softwareVersion"] = VERSION
    return d

# The feature rows, as the earlier home page grouped them (data.json). Desktop leads: the phone
# group is left out, and so is the iPhone line in Tools.
ROWS = []
for r in DATA["rows"]:
    if r["name"] == "Away from your desk":
        continue
    items = r["items"].replace('<em class="tag">', '<span class="tag">').replace("</em>", "</span>")
    items = items.replace("<li>Your real iPhone, for you and your agents</li>", "")
    ROWS.append((r["name"], len(re.findall("<li>", items)), items))

MARK = ('<svg class="mark" viewBox="13 13 70 70" aria-hidden="true"><use href="/assets/img/mark.svg#post"/>'
        '<use href="/assets/img/mark.svg#board-a"/><use href="/assets/img/mark.svg#board-b"/></svg>')
DOWN = '<svg viewBox="0 0 24 24" aria-hidden="true"><g class="arr"><path d="M12 4v11"/><path d="m7 10 5 5 5-5"/></g><path class="tray" d="M5 20h14"/></svg>'
ARROW = '<svg class="go" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14"/><path d="m13 6 6 6-6 6"/></svg>'
COPY = ('<svg viewBox="0 0 24 24" aria-hidden="true"><rect class="c1" x="8.5" y="8.5" width="11" height="11" rx="2.5"/>'
        '<path class="c1" d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/><path class="c2" d="m6 12.5 4 4 8-9"/></svg>')
SHARE = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 15V4"/><path d="m7 9 5-5 5 5"/><path d="M5 14v4a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-4"/></svg>'
INBOX = '<svg viewBox="0 0 24 24" aria-hidden="true"><path class="stroke" d="M4 13h4l1.5 3h5L16 13h4M4 13l2.5-7h11L20 13v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z"/></svg>'

AGENTS = "Claude Code, Codex, OpenCode, Cursor, GitHub Copilot, Droid, Kimi, Qwen Code, Grok, Devin, Antigravity CLI, Goose, Amp, Pi".split(", ")
MODELS = "Anthropic, OpenAI, Gemini, OpenRouter, DeepSeek, xAI, Mistral, Groq, Ollama, LM Studio, llama.cpp or MLX (Mac)".split(", ")
# slug, link name, the product as a question names it, one line: from each compare page's front
# matter (content/compare-<slug>.md: link, who, line, order).
def front(text):
    fm = {}
    if text.startswith("---"):
        for line in text.split("---", 2)[1].strip().splitlines():
            k, v = line.split(":", 1)
            fm[k.strip()] = v.strip().strip('"')
    return fm


COMPARE = [(f.stem.removeprefix("compare-"), fm["link"], fm["who"], fm["line"]) for f, fm in sorted(
    ((f, front(f.read_text())) for f in (HERE / "content").glob("compare-*.md")), key=lambda x: int(x[1].get("order", 99)))]
FACTS = [
    ("Your agents, your providers", "Prompts and code go to the agents and providers you choose, through their own tools or your API keys, as they do in a terminal. Trek never copies or sends their logins."),
    ("Usage data only with a yes", "Trek asks once. Say no and it sends nothing but feedback you choose to send."),
    ("Never in usage data", "Prompts, code, file names, paths, transcripts, keys and account emails."),
]


# ---- pictures ----
def has(name):
    return (IMG / f"{name}.webp").exists()


def pic(name, w, h, alt, cls="", lazy=True, sizes=None, phone=None):
    """A capture at its real size: 2x pixels drawn at half their count. Paper by day, Night when
    the system is dark. A capture with no half-size file is offered at 2x only."""
    def srcset(theme):
        src = f"/assets/img/ask/{name}-{theme}"
        return f"{src}@1x.webp {w}w, {src}.webp {w * 2}w" if has(f"{name}-{theme}@1x") else f"{src}.webp {w * 2}w"
    # On a phone a crop is drawn at a fixed height (phone), scrolled sideways: say its real width.
    sz = sizes or ((f"(max-width: 720px) {math.ceil(w * phone / h)}px, " if phone else "") + f"(max-width: {w + 80}px) 100vw, {w}px")
    load = ' loading="lazy" decoding="async"' if lazy else ' fetchpriority="high"'
    return (f'<picture><source media="(prefers-color-scheme: dark)" srcset="{srcset("night")}" sizes="{sz}" width="{w}" height="{h}">'
            f'<img class="{cls}" src="/assets/img/ask/{name}-paper.webp" srcset="{srcset("paper")}" sizes="{sz}" width="{w}" height="{h}" alt="{html.escape(alt)}"{load}></picture>')


# The explorable window: one real capture per state, and the places in it that answer a click.
# Coordinates are in the window's own 1360 by 850 points. Set "a" has a thread waiting for a yes;
# set "b" is the same scene after Allow.
SIDE_A = [("migrate", 8, 231, 257, 48, "Migrate the schema, waiting for approval"),
          ("working", 8, 351, 257, 27, "Map the HTTP routes, at work"),
          ("split", 8, 411, 257, 27, "Review the verbose flag"),
          ("changes", 8, 439, 257, 27, "Add a verbose flag"),
          ("tour", 8, 467, 257, 27, "Tour the startup code")]
SAY = {
    "split": "Two threads side by side. Claude Code on the left, Codex on the right.",
    "migrate": "Migrate the schema waits for a yes. Press Allow.",
    "changes": "One turn's edits, file by file. Undo sits under the answer.",
    "working": "Codex has two sub-agents mapping the routes. It keeps going while you look elsewhere.",
    "tour": "A finished thread. Read it when you want.",
    "b-migrate": "Allowed. The thread goes on, and the Inbox is clear.",
}
ALT = {
    "split": "Trek on a Mac, with Claude Code and Codex threads side by side. Claude Code has added a verbose flag, Codex is reviewing the change, and the Inbox shows a thread waiting for approval on top.",
    "migrate": "Trek with the thread Migrate the schema open. Claude Code wants to run ./scripts/migrate.sh --apply, with Deny, Allow for session, Always allow and Allow.",
    "changes": "A turn in Trek. Claude Code edited src/cli.rs and src/main.rs and ran cargo test, each edit with its line counts.",
    "working": "Trek with the thread Map the HTTP routes open. Codex is waiting on two sub-agents.",
    "tour": "Trek with the finished thread Tour the startup code open.",
}


def tw_states():
    """What the window can show, from the captures that exist."""
    states = {}
    side_b = json.loads((HERE / "spots-b.json").read_text())
    allow = [1150, 318, 87, 23]
    for sid in ("split", "migrate", "changes", "working", "tour"):
        if has(f"w-a-{sid}-paper"):
            states[sid] = {"img": f"w-a-{sid}", "say": SAY[sid], "alt": ALT[sid], "spots": []}
    for sid in list(states):
        states[sid]["spots"] = [{"to": to, "x": x, "y": y, "w": w, "h": h, "label": f"Open {label}"} for to, x, y, w, h, label in SIDE_A if to in states and to != sid]
    states["migrate"]["spots"].append({"to": "b-migrate", "x": allow[0], "y": allow[1], "w": allow[2], "h": allow[3], "label": "Allow", "key": "allow"})
    for sid in ("migrate", "split", "changes", "working", "tour"):
        if has(f"w-b-{sid}-paper"):
            states[f"b-{sid}"] = {"img": f"w-b-{sid}", "say": SAY["b-migrate"] if sid == "migrate" else SAY[sid], "alt": ALT[sid], "spots": [], "after": True}
    for sid in [s for s in states if s.startswith("b-")]:
        states[sid]["spots"] = [{"to": f"b-{to}", "x": x, "y": y, "w": w, "h": h, "label": f"Open {label}"} for to, x, y, w, h, label in side_b if f"b-{to}" in states and f"b-{to}" != sid]
    return states


def tw(first="split", lazy=True):
    states = tw_states()
    s = states[first]
    img = pic(s["img"], 1360, 850, s["alt"], cls="tw-img is-on", lazy=lazy, sizes="(max-width: 720px) 1360px, (max-width: 1100px) 94vw, 1360px").replace("<img ", f'<img data-state="{first}" ')
    return f"""<figure class="tw" data-tw data-first="{first}">
    <div class="tw-frame">
      {img}
      <div class="tw-spots" data-tw-spots></div>
      <span class="tw-ring" aria-hidden="true"></span>
    </div>
    <figcaption class="tw-cap"><span class="tw-say"><span data-tw-say aria-live="polite">Trek on a Mac, with demo threads.</span> <span class="tw-hint" data-tw-hint>Click a thread in its sidebar.</span></span><span class="tw-tools"><button type="button" class="tw-tool" data-tw-theme aria-pressed="false"><span class="tw-sw" aria-hidden="true"></span><span data-tw-theme-say>Night</span></button><button type="button" class="tw-tool" data-tw-reset hidden>Start again</button></span></figcaption>
    <script type="application/json" data-tw-states>{json.dumps(states)}</script>
  </figure>"""


# ---- the download card ----
OS = [("mac", "os-apple", "macOS"), ("win", "os-windows", "Windows"), ("linux", "os-linux", "Linux"), ("cli", "os-cli", "Terminal")]
CMDS = [("Homebrew (macOS)", "brew install --cask dokyit/trek/trek", "Homebrew"), ("npm", "npx trek-desktop", "npm"),
        ("Shell (macOS, Linux)", "curl -fsSL https://trekdesktop.com/install.sh | sh", "macOS and Linux shell"),
        ("PowerShell (Windows)", "irm https://trekdesktop.com/install.ps1 | iex", "Windows PowerShell")]


def panes():
    def main(build, label):
        href = LATEST + "/download/Trek-Setup-x86_64.exe" if build == "win-setup" else LATEST
        return f'<a class="btn-get" data-build="{build}" data-primary href="{href}">{DOWN}<span>{label}</span></a>'
    cmds = "".join(f'<li><span class="k">{k}</span><code>{html.escape(c)}</code><button type="button" class="copy" data-copy="{html.escape(c)}" aria-label="Copy the {a} command">{COPY}</button></li>' for k, c, a in CMDS)
    return f"""<div class="get-panes">
      <div class="get-pane" data-os="mac">
        <div class="get-main">{main("mac-arm", "Download for macOS")}
          <p class="get-meta"><span><span class="get-chip" data-chip data-a="Apple silicon" data-b="Intel">Apple silicon</span> · macOS 13 or later <span data-size></span></span><span>Other chip: <a class="text-link" data-build="mac-intel" data-alt data-label-a="Intel" data-label-b="Apple silicon" href="{LATEST}"><span data-alt-label>Intel</span></a></span></p></div>
        <p class="get-note">The first time you open it, go to System Settings, Privacy &amp; Security and click Open Anyway.</p>
      </div>
      <div class="get-pane" data-os="win">
        <div class="get-main">{main("win-setup", "Download for Windows")}
          <p class="get-meta"><span><span class="get-chip">Installer, x64</span> · Windows 11 <span data-size></span></span><span>Other file: <a class="text-link" data-build="win-zip" href="{LATEST}">Zip, no installer</a></span></p></div>
        <p class="get-note">The first time, SmartScreen asks. Click More info, then Run anyway.</p>
      </div>
      <div class="get-pane" data-os="linux">
        <div class="get-main">{main("linux-appimage", "Download for Linux")}
          <p class="get-meta"><span><span class="get-chip" data-chip data-a="x86_64 AppImage" data-b="Arm AppImage">x86_64 AppImage</span> · Preview <span data-size></span></span><span class="get-files">Other files: <a class="text-link" data-build="linux-deb" href="{LATEST}">.deb</a><a class="text-link" data-optional hidden data-build="linux-rpm" href="{LATEST}">.rpm</a><a class="text-link" data-build="linux-arm" data-alt data-label-a="Arm AppImage" data-label-b="x86_64 AppImage" href="{LATEST}"><span data-alt-label>Arm AppImage</span></a><a class="text-link" data-build="linux-deb-arm" href="{LATEST}">Arm .deb</a></span></p></div>
        <p class="get-note">Runs on Ubuntu 22.04, Debian 12, Fedora 36 or later. Make the AppImage executable, then run it.</p>
      </div>
      <div class="get-pane" data-os="cli">
        <ul class="get-cmds" aria-label="Install from a terminal">{cmds}</ul>
      </div>
    </div>"""


def card(n, cid=None):
    """The download, as the Inbox item that waits on you. n names its radio group."""
    keys = "".join(
        f'<label class="os-k"><input type="radio" name="os-{n}" value="{v}"{" checked" if v == "mac" else ""}><svg class="os" aria-hidden="true"><use href="#{icon}"/></svg><span>{name}</span></label>'
        for v, icon, name in OS)
    idattr = f' id="{cid}"' if cid else ""
    return f"""<div class="ask-card"{idattr}>
    <p class="ask-card-h"><i class="p-dot" aria-hidden="true"></i><b>Download Trek</b><span data-wait>Waiting on you</span></p>
    <div class="get" data-get>
    <fieldset class="get-os"><legend class="vh">Your system</legend>{keys}</fieldset>
    {panes()}
    <p class="get-rel"><a class="text-link" href="https://github.com/dokyit/Trek/releases">Every release, on GitHub</a></p>
    <p class="get-phone">Trek is a desktop app. Open this page on your computer to get it.</p>
    <button type="button" class="btn-get get-share" data-share hidden>{SHARE}<span>Send this page to your computer</span></button>
    <p class="vh" aria-live="polite" data-copied></p>
    </div>
  </div>"""


# ---- the questions on the home page ----
# Each: anchor, the visitor's question, the answer's first line, the answer's words (plain text,
# also the FAQ markup), and the section's own layout. A question whose answer is a picture or a
# list ("Show me.", the full list, the compare links) is left out of the FAQ markup.
WT_BODY = ("On a new thread in a Git project, pick New worktree before you send. Trek makes the checkout on a trek/ branch "
            "off the branch you're on. The thread runs there with whichever agent you "
           "picked, so Claude Code in one thread and Codex in another don't edit each other's files. From the thread you can "
           "commit, push, open a pull request or merge the branch back.")
QA = [
    ("top", "Can I run Claude Code and Codex side by side?", "Yes. In one window, with one inbox.",
     "Trek is a free, open-source desktop app for Mac, Windows and Linux (a preview). Each thread has its own agent and model, and two threads can sit side by side."),
    ("look", "Show me.", None, None),
    ("features", "How does the Inbox work?", "One inbox. What needs you is on top.",
     "Every thread from every agent sits in one sidebar. A thread that waits on an approval, a question or a plan goes to the top, with the reason in words."),
    ("undo", "Can I undo what an agent did?", "Review every turn. Undo any of them.",
     "Each turn shows the files it changed. Comment on a line and send it to the agent. Undo a turn and, in a git repository, its files go back too. Edit it, retry it or fork it."),
    ("agents", "Which agents does it run?", "The agents you already use.",
     "Trek drives each vendor's own CLI, so your subscriptions work as they do in the terminal. Trek never copies or sends those credentials. Ask one agent to check another's plan."),
    ("worktrees", "Can each agent work in its own git worktree?", "Yes. Give each thread its own.", WT_BODY),
    ("more", "What else is in the window?", "A terminal, a Browser and an editor.",
     "A real terminal next to every thread. A Browser your agents can drive, with element picking and devtools. An editor beside the agent, where you keep or undo its hunks."),
    ("every", "What is the full list?", None, None),
    ("private", "Where does my code go?", "On your computer, and to the agents you choose.",
     "Threads, keys and settings are kept on your computer. Prompts and code go to the agents and providers you choose, through their own tools or your API keys, as they do in a terminal. Trek never copies or sends their logins."),
    ("compare", "How is it different from what I use now?", None, None),
]
Q = {k: (q, say, body) for k, q, say, body in QA}


def ask(key, tag="p"):
    """The visitor's question, as a prompt bubble. The answer under it is the section's heading,
    so the page's headings are its largest type (the bubble is a heading only where no answer
    follows it)."""
    return f'<{tag} class="q" id="{key}-q">{Q[key][0]}</{tag}>'


def say(key):
    return f'<h2 class="say" id="{key}-h" data-rise>{Q[key][1]}</h2>'


def body(key):
    return f'<p class="body" data-rise>{Q[key][2]}</p>'


def hero():
    return f"""<section class="hero" id="top" aria-labelledby="top-h">
  <p class="q q-first" id="top-q">{Q["top"][0]}</p>
  <h1 class="answer" id="top-h"><span class="w">Yes.</span> <span class="w">In one window,</span> <span class="w">with one inbox.</span></h1>
  <p class="lede">Trek is a free, open-source desktop app for Mac, Windows and Linux (a preview). Each thread has its own agent and model.</p>
  {card("h", "download")}
  <div class="op-comp" aria-hidden="true"><p class="op-line"><span class="op-text"></span><span class="op-ph" data-t="Ask or build"></span></p><span class="op-send"><svg viewBox="0 0 24 24"><path d="M12 19V5M6 11l6-6 6 6"/></svg></span></div>
  <p class="op-work" aria-hidden="true" data-t="Breaking trail…"></p>
</section>"""


def sections():
    rows = "".join(f'<details class="row"{" open" if i < 1 else ""}><summary><h3>{n}</h3><span class="n">{c}</span><span class="pm" aria-hidden="true"></span></summary><ul class="run">{items}</ul></details>' for i, (n, c, items) in enumerate(ROWS))
    agents = "".join(f"<li>{a}</li>" for a in AGENTS) + "<li>any agent that speaks ACP</li>"
    models = "".join(f"<li>{a}</li>" for a in MODELS)
    facts = "".join(f"<div data-rise><dt>{k}</dt><dd>{v}</dd></div>" for k, v in FACTS)
    vs = "".join(f'<li><a href="/compare/{slug}/"><span class="vs-name">{name}</span><span class="vs-line">{line}</span>{ARROW}</a></li>' for slug, name, _, line in COMPARE)
    return f"""
<section class="sec look" id="look" aria-labelledby="look-q">
  {ask("look", "h2")}
  {tw("split")}
</section>

<section class="sec spot" id="features" aria-labelledby="features-h">
  {ask("features")}
  <div class="spot-text">{say("features")}{body("features")}</div>
  <figure class="crop crop-wide" data-rise>{pic("approval", 1260, 212, "Trek's Inbox with Migrate the schema on top, waiting to run ./scripts/migrate.sh, beside Claude Code's approval card with Deny, Allow for session, Always allow and Allow.", phone=190)}</figure>
</section>

<section class="sec spot" id="undo" aria-labelledby="undo-h">
  {ask("undo")}
  <div class="spot-text">{say("undo")}{body("undo")}</div>
  <figure class="crop crop-mid" data-rise>{pic("review", 930, 405, ALT["changes"], phone=300)}</figure>
</section>

<section class="sec agents" id="agents" aria-labelledby="agents-h">
  {ask("agents")}
  <div class="agents-text">{say("agents")}{body("agents")}</div>
  <div class="agents-lists">
    <div data-rise><h3>Agents</h3><ul class="names" data-names>{agents}</ul></div>
    <div data-rise><h3>API keys and local models</h3><ul class="names" data-names>{models}</ul></div>
  </div>
  <div class="sub" data-rise>
    <figure class="crop crop-sub">{pic("subagents", 894, 302, "A Codex thread in Trek. It has sent two sub-agents ahead, Map the HTTP routes and Audit error handling, and both show as running in the thread.", phone=250)}</figure>
    <div class="sub-cap"><h3>Sub-agents, in their thread</h3><p>Here Codex has sent two ahead. Each has its own row and its own clock.</p></div>
  </div>
</section>

<section class="sec wt" id="worktrees" aria-labelledby="worktrees-h">
  {ask("worktrees")}
  <div class="wt-text">{say("worktrees")}{body("worktrees")}
    <p class="wt-more" data-rise><a class="text-link" href="/guides/parallel-coding-agents-git-worktrees/">Worktrees step by step, with the git commands</a></p></div>
  <div class="wt-pics" data-rise>
    <figure class="crop crop-menu">{pic("worktree", 253, 134, "Trek's menu for where a new thread runs: Local, the project folder, or New worktree, a branch of its own.")}<figcaption>Where a new thread runs.</figcaption></figure>
    <figure class="crop crop-pr">{pic("pr", 611, 246, "A pull request card in a Trek thread: Refresh sessions in the auth middleware, number 128, its branch feat/session-refresh drawn beside main, ready to merge with no conflicts and three checks passed, with a Merge button.", phone=200)}<figcaption>The branch's pull request, live in its thread.</figcaption></figure>
  </div>
</section>

<section class="sec spot spot-side" id="more" aria-labelledby="more-h">
  {ask("more")}
  <div class="spot-text">{say("more")}{body("more")}</div>
  <figure class="crop crop-term" data-rise>{pic("terminal", 611, 240, "The terminal under a Trek thread after cargo test: 14 passed, 0 failed.", phone=200)}</figure>
</section>

<section class="sec every" id="every" aria-labelledby="every-h">
  {ask("every")}
  <header class="every-head">
    <h2 class="say" id="every-h" data-rise>Everything Trek does.</h2>
    <p class="body" data-rise>Grouped the way the app is. A tag marks what is Mac only, not on Linux, partial, or a preview.</p>
  </header>
  <div class="rows">{rows}</div>
</section>

<section class="sec private" id="private" aria-labelledby="private-h">
  {ask("private")}
  {say("private")}
  <dl class="facts">{facts}</dl>
  <p class="private-more"><a class="text-link" href="/privacy/">Everything Trek and this site send</a></p>
</section>

<section class="sec vs" id="compare" aria-labelledby="compare-h">
  {ask("compare")}
  <h2 class="say" id="compare-h" data-rise>Trek beside the app you use now.</h2>
  <ul class="vs-list">{vs}</ul>
  <p class="doc-hub"><a class="text-link" href="/compare/">All of them in one table</a> · <a class="text-link" href="/guides/">Guides</a> · <a class="text-link" href="/features/">Features</a></p>
</section>
"""


def side(items, back=False, need="#download"):
    """The sidebar: the Inbox with the one thing that waits, then the page's questions."""
    qs = "".join(f'<li><a href="{h}" data-spy="{h[1:]}">{html.escape(q)}</a></li>' for h, q in items)
    return f"""<aside class="side-col"><div class="side" data-side>
  <a class="lockup" href="/" aria-label="Trek, home">{MARK}<span>trek</span></a>
  <nav class="side-nav" aria-label="On this page">
    <p class="side-h">{INBOX}Inbox <span data-inbox-n>1</span></p>
    <a class="side-need" href="{need}"><i class="p-dot" aria-hidden="true"></i><span>Download Trek</span><small data-wait>Waiting on you</small></a>
    <p class="side-h side-h2">{"On this page" if back else "Questions"}</p>
    <ol class="side-qs" data-qs><li class="side-thumb" aria-hidden="true"></li>{qs}</ol>
    {'<a class="side-back" href="/">All questions</a>' if back else ""}
  </nav>
  <nav class="side-links" aria-label="Site"><a href="/#features">Features</a><a href="/#compare">Compare</a><a href="https://github.com/dokyit/Trek">GitHub</a></nav>
  <a class="side-gh text-link" href="https://github.com/dokyit/Trek">GitHub</a>
</div></aside>"""


def closing(who="© 2026 Trek. Apache-2.0."):
    """The closing line, the download beside it, and the footer, across the whole width: no empty
    column beside it."""
    return f"""<section class="close" id="install" aria-labelledby="install-h">
  <div class="close-in">
    <div class="close-say">
      <h2 class="close-h" id="install-h"><span class="w">Every agent.</span> <span class="w">One trail.</span></h2>
      <p class="close-lede">Free and open source, for macOS, Windows and Linux (a preview). No Trek account.</p>
    </div>
    {card("c")}
  </div>
  <footer class="foot"><div class="foot-in">
    <a class="lockup" href="/" aria-label="Trek, home">{MARK}<span>trek</span></a>
    <nav aria-label="Footer">
      <a class="text-link" href="https://github.com/dokyit/Trek">GitHub</a>
      <a class="text-link" href="https://github.com/dokyit/Trek/releases">Releases</a>
      <a class="text-link" href="/features/">Features</a>
      <a class="text-link" href="/compare/">Compare</a>
      <a class="text-link" href="/guides/">Guides</a>
      <a class="text-link" href="/blog/">Blog</a>
      <a class="text-link" href="/privacy/">Privacy</a>
      <a class="text-link" href="/terms/">Terms</a>
      <a class="text-link" href="/support/">Support</a>
      <!--email_off--><a class="text-link" href="mailto:support@trekdesktop.com">support@trekdesktop.com</a><!--/email_off-->
    </nav>
    <span class="who">{who}</span>
  </div></footer>
</section>"""


def head(title, desc, canon, og_desc, ld, og_type="website", extra="", index=True):
    lds = "\n".join(f'<script type="application/ld+json">\n{json.dumps(x, indent=2, ensure_ascii=False)}\n</script>' for x in [org_ld(), app_ld(), *ld])
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)}</title>
<meta name="description" content="{html.escape(desc)}">
{f'<link rel="canonical" href="{ORIGIN}{canon}">' if index else '<meta name="robots" content="noindex">'}
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#F4F6FA" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#0E1522" media="(prefers-color-scheme: dark)">

<meta property="og:type" content="{og_type}">
<meta property="og:site_name" content="Trek">
<meta property="og:url" content="{ORIGIN}{canon}">
<meta property="og:title" content="{html.escape(title)}">
<meta property="og:description" content="{html.escape(og_desc)}">
<meta property="og:image" content="{ORIGIN}/assets/img/og.jpg">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="{html.escape(OG_ALT)}">
{extra}<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{html.escape(title)}">
<meta name="twitter:description" content="{html.escape(og_desc)}">
<meta name="twitter:image" content="{ORIGIN}/assets/img/og.jpg">
<meta name="twitter:image:alt" content="{html.escape(OG_ALT)}">

<link rel="icon" href="/favicon.ico" sizes="48x48">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
<link rel="manifest" href="/site.webmanifest">
<link rel="preload" href="/assets/fonts/Spectral-Bold.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/assets/fonts/BricolageGrotesque.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/ask/ask.css">
<script src="/assets/ask/pre.js"></script>
<script src="/assets/ask/ask.js" defer></script>
{lds}
</head>
"""


def page(top, side_html, main_html, who="© 2026 Trek. Apache-2.0."):
    return (top + '<body class="d-ask">\n<a class="skip" href="#main">Skip to the page</a>\n' + SPRITE
            + '\n<div class="page-ask">\n' + side_html + '\n<div class="thread">\n<main id="main">\n' + main_html
            + "\n</main>\n</div>\n</div>\n" + closing(who) + "\n</body>\n</html>\n")


def faq_ld(pairs):
    return {"@context": "https://schema.org", "@type": "FAQPage",
            "mainEntity": [{"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}} for q, a in pairs]}


def home():
    # The FAQ markup says only what the page shows: the first answer's words are the hero's lede,
    # and "Where does my code go?" is answered by its facts.
    lede = html.unescape(re.sub(r"<[^>]+>", "", re.search(r'<p class="lede">(.*?)</p>', hero(), re.S).group(1)))
    shown = {"top": lede, "private": " ".join(d for _, d in FACTS[:2])}
    pairs = [(q, f"{s} {shown.get(k, b)}") for k, q, s, b in QA if s]
    ld = [
        {"@context": "https://schema.org", "@type": "WebSite", "@id": ORIGIN + "/#website", "name": "Trek",
         "alternateName": ["Trek for coding agents", "Trek Desktop"], "url": f"{ORIGIN}/", "publisher": {"@id": ORG_ID}},
        {"@context": "https://schema.org", "@type": "SoftwareSourceCode", "name": "Trek", "codeRepository": REPO,
         "programmingLanguage": "Rust", "license": "https://www.apache.org/licenses/LICENSE-2.0", "targetProduct": {"@id": APP_ID}},
        faq_ld(pairs),
    ]
    items = [(f"#{k}", q) for k, q, _, _ in QA]
    return page(head(TITLE, DESC, "/", OG_DESC, ld), side(items), hero() + sections())


# ---- the compare pages, from content/*.md ----
def inline(s):
    s = html.escape(s.replace("{{version}}", VERSION or "0.4"), quote=False)
    s = re.sub(r"`([^`]+)`", r"<code>\1</code>", s)
    s = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r'<a class="text-link" href="\2">\1</a>', s)
    # A source line, "Label: https://…", links its label, so a phone never breaks a long address.
    s = re.sub(r"^([^:<]{1,60}): (https://[^\s<]+)", r'<a class="text-link" href="\2">\1</a>', s)
    s = re.sub(r"(?<![\"=>])(https://[^\s<]+)", r'<a class="text-link" href="\1">\1</a>', s)
    return s


def md(text):
    """Front matter, the intro, then sections of headings, paragraphs, lists and tables."""
    fm, rest = front(text), text
    if text.startswith("---"):
        rest = text.split("---", 2)[2]
    intro, secs, faq = [], [], []
    cur = intro
    lines, i = rest.strip().splitlines(), 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
        elif line.startswith("# "):
            fm["h1"] = line[2:].strip(); i += 1
        elif line.startswith("## "):
            title = line[3:].strip()
            secs.append({"id": re.sub("[^a-z0-9]+", "-", title.lower()).strip("-"), "title": title, "html": []})
            cur = secs[-1]["html"]; i += 1
        elif line.startswith("### "):
            q = line[4:].strip(); i += 1
            if secs and secs[-1]["title"] == "FAQ":
                while i < len(lines) and not lines[i].strip():
                    i += 1
                a = lines[i].strip(); i += 1
                # The markup carries what a reader sees: link text without its address, code without backticks.
                faq.append(tuple(re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", x).replace("`", "") for x in (q, a)))
                cur.append(f'<details class="qa"><summary><h3>{inline(q)}</h3><span class="pm" aria-hidden="true"></span></summary><p>{inline(a)}</p></details>')
            else:
                cur.append(f"<h3>{inline(q)}</h3>")
        elif line.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append([c.strip() for c in lines[i].strip().strip("|").split("|")]); i += 1
            th = "".join(f'<th scope="col">{inline(c)}</th>' for c in rows[0])
            trs = "".join("<tr>" + f'<th scope="row">{inline(r[0])}</th>' + "".join(f'<td data-h="{html.escape(h)}">{inline(c)}</td>' for h, c in zip(rows[0][1:], r[1:])) + "</tr>" for r in rows[2:])
            cur.append(f'<div class="table"><table><thead><tr>{th}</tr></thead><tbody>{trs}</tbody></table></div>')
        elif line.startswith("- "):
            items = []
            while i < len(lines) and lines[i].startswith("- "):
                items.append(f"<li>{inline(lines[i][2:])}</li>"); i += 1
            cur.append("<ul>" + "".join(items) + "</ul>")
        else:
            cur.append(f"<p>{inline(line)}</p>"); i += 1
    return fm, "".join(intro), secs, faq


def doc(path, slug, name, who):
    fm, intro, secs, faq = md(path.read_text())
    checked = fm["checked"]
    ld = [crumbs3("Compare", "/compare/", fm["h1"], fm["slug"]),
          {"@context": "https://schema.org", "@type": "Article", "headline": fm["h1"], "description": fm["description"],
           "datePublished": fm.get("date", checked), "dateModified": checked, "url": ORIGIN + fm["slug"],
           "mainEntityOfPage": {"@type": "WebPage", "@id": ORIGIN + fm["slug"]}, "image": ORIGIN + "/assets/img/og.jpg",
           "inLanguage": "en", "author": AUTHOR, "publisher": {"@id": ORG_ID},
           "about": [{"@id": APP_ID}] + [{"@type": "SoftwareApplication", "name": n.strip(), "url": u.strip()}
                                        for n, u in (x.split(" = ") for x in fm["about"].split(" | "))]}]
    if faq:
        ld.append(faq_ld(faq))
    by = {s["id"]: s for s in secs}

    def sec(s, cls=""):
        return f'<section class="doc-sec {cls}" id="{s["id"]}" aria-labelledby="{s["id"]}-h"><h2 id="{s["id"]}-h" data-rise>{inline(s["title"])}</h2>{"".join(s["html"])}</section>'
    # Above the window: the matrix of marks (the full table with its sources folded under it), the
    # charts there are numbers for, and a card each saying when to pick which. Below it: the words.
    top, out, done = [], [], set()
    picks = [x for x in secs if x["id"].endswith("-does-better") or x["id"].startswith("pick-")]
    p = viz.product(slug)
    names = [n for n, _ in viz.compare_cols(slug)]
    if "at-a-glance" in by:
        g = by["at-a-glance"]
        top.append(f'<section class="doc-sec doc-glance" id="{g["id"]}" aria-labelledby="{g["id"]}-h"><h2 id="{g["id"]}-h" data-rise>At a glance</h2>'
                   f'{viz.matrix(viz.compare_cols(slug), "What " + " and ".join(names) + " do, row by row")}{viz.legend()}'
                   f'<details class="facts-all"><summary><h3>Every fact in words, with its source</h3><span class="pm" aria-hidden="true"></span></summary>{"".join(g["html"])}</details></section>')
        done.add(g["id"])
    figs = viz.numbers(slug)
    if figs:
        top.append(f'<section class="doc-sec doc-numbers" id="in-numbers" aria-labelledby="in-numbers-h"><h2 id="in-numbers-h" data-rise>In numbers</h2><div class="viz-row">{figs}</div></section>')
    if len(picks) == 2:
        other, mine = picks if "trek" not in picks[0]["id"] else picks[::-1]
        top.append('<div class="doc-pair doc-picks">'
                   + viz.pick_card(other["id"], p["pick_name"], p["pick_other"], "".join(other["html"]))
                   + viz.pick_card(mine["id"], "Trek", p["pick_trek"], "".join(mine["html"]), trek=True) + "</div>")
        done |= {other["id"], mine["id"]}
    for s in secs:
        if s["id"] in done:
            continue
        if s["id"] == "where-they-are-alike" and "where-they-differ" in by:
            out.append(f'<div class="doc-pair">{sec(s)}{sec(by["where-they-differ"])}</div>'); done |= {s["id"], "where-they-differ"}
        else:
            out.append(sec(s, "doc-" + s["id"]))
            done.add(s["id"])
    also = "".join(f'<li><a href="/compare/{o[0]}/"><span class="vs-name">{o[1]}</span><span class="vs-line">{o[3]}</span>{ARROW}</a></li>' for o in COMPARE if o[0] != slug)
    question = f"How is Trek different from {who}?"
    main_html = f"""<article class="doc" id="top" aria-labelledby="doc-h">
  <p class="q q-first">{html.escape(question)}</p>
  <header class="doc-head">
    <h1 id="doc-h">{html.escape(fm["h1"])}</h1>
    <div class="doc-intro">{intro}<time class="read-date" datetime="{checked}">Checked against each product’s own pages on {long_date(checked)}, with Trek {fm.get("checked_version") or VERSION or "0.4"}</time></div>
  </header>
  <div class="doc-body">{"".join(top)}</div>
  <div class="doc-window">{tw("split")}</div>
  <div class="doc-body">{"".join(out)}</div>
  <nav class="doc-also vs" aria-labelledby="also-h"><h2 id="also-h" data-rise>More comparisons</h2><ul class="vs-list">{also}</ul>
    <p class="doc-hub"><a class="text-link" href="/compare/">All comparisons in one table</a> · <a class="text-link" href="/guides/best-apps-to-run-coding-agents/">The best apps to run several coding agents at once</a></p></nav>
</article>"""
    order = ["at-a-glance"] + (["in-numbers"] if figs else []) + [x["id"] for x in picks]
    titles = {s["id"]: s["title"] for s in secs} | {"in-numbers": "In numbers"}
    titles |= {x["id"]: ("Pick Trek if…" if "trek" in x["id"] else f"Pick {p['pick_name']} if…") for x in picks}
    parts = [("#top", question)] + [(f"#{i}", titles[i]) for i in order if i in titles] + [
        (f"#{s['id']}", s["title"]) for s in secs if s["id"] not in order]
    return page(head(fm["title"], fm["description"], fm["slug"], fm["description"], ld, "article",
                     f'<meta property="article:modified_time" content="{checked}">\n'),
                side(parts, back=True, need="#install"), main_html)


# ---- the reading pages: the blog, privacy, terms and the missing page ----
# The same thread as the home page: the visitor's question as a bubble, the page's title as the
# answer, its words in one reading column, its sections in the sidebar, and the closing band.
PERSON = "© 2026 Toby Dokyi. Apache-2.0."
BLOG = HERE.parent / "blog" / "posts"
MONTHS = "January February March April May June July August September October November December".split()
AUTHOR = {"@type": "Person", "name": "Toby Dokyi", "url": "https://github.com/dokyit"}
PUBLISHER = {"@type": "Organization", "name": "Trek", "url": ORIGIN + "/",
             "logo": {"@type": "ImageObject", "url": ORIGIN + "/assets/img/icon-512.png"}}


def long_date(d):
    y, m, day = d.split("-")
    return f"{int(day)} {MONTHS[int(m) - 1]} {y}"


def sections_of(body_html):
    return [(f"#{i}", html.unescape(re.sub(r"<[^>]+>", "", t))) for i, t in re.findall(r'<h2 id="([^"]+)"[^>]*>(.*?)</h2>', body_html)]


def crumbs(name, path):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Trek", "item": f"{ORIGIN}/"},
        {"@type": "ListItem", "position": 2, "name": name, "item": ORIGIN + path}]}


def crumbs3(hub, hub_path, name, path):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Trek", "item": f"{ORIGIN}/"},
        {"@type": "ListItem", "position": 2, "name": hub, "item": ORIGIN + hub_path},
        {"@type": "ListItem", "position": 3, "name": name, "item": ORIGIN + path}]}


def read(*, path, title, desc, og_desc, ld, question, h1, lede, prose="", after="", date=None,
         og_type="article", extra="", index=True, who="© 2026 Trek. Apache-2.0.", parts=None):
    when = f'<time class="read-date" datetime="{date}">{long_date(date)}</time>' if date else ""
    main_html = f"""<article class="doc read" id="top" aria-labelledby="doc-h">
  <p class="q q-first">{html.escape(question)}</p>
  <header class="doc-head">
    <h1 id="doc-h">{h1}</h1>
    <div class="doc-intro"><p>{lede}</p>{when}</div>
  </header>
  {f'<div class="prose">{prose}</div>' if prose else ""}
  {after}
</article>"""
    items = [("#top", question)] + (parts if parts is not None else sections_of(prose))
    return page(head(title, desc, path, og_desc, ld, og_type, extra, index), side(items, back=True, need="#install"), main_html, who)


def posts():
    out = []
    for f in sorted(BLOG.glob("*.html")):
        top, body_html = f.read_text().split("\n", 1)
        m = json.loads(top)
        m["body"] = body_html.strip()
        out.append(m)
    return sorted(out, key=lambda p: (p["date"], p.get("order", 0)), reverse=True)


def post_href(p):
    return p.get("moved") or f"/blog/{p['slug']}/"


def post_list(items):
    return "".join(f'<li><a href="{post_href(p)}"><span class="vs-name">{html.escape(p["title"])}</span>'
                   f'<span class="vs-line">{html.escape(p["description"])}</span>{ARROW}</a></li>' for p in items)


def blog_pages():
    """Each post at /blog/<slug>/, with BlogPosting JSON-LD, and the list at /blog/."""
    all_posts, pages = posts(), {}
    for p in all_posts:
        if p.get("moved"):
            continue
        path = f"/blog/{p['slug']}/"
        ld = [crumbs3("Blog", "/blog/", p["title"], path),
              {"@context": "https://schema.org", "@type": "BlogPosting", "headline": p["title"],
               "description": p["description"], "datePublished": p["date"], "dateModified": p.get("modified", p["date"]),
               "url": ORIGIN + path, "mainEntityOfPage": {"@type": "WebPage", "@id": ORIGIN + path},
               "image": ORIGIN + "/assets/img/og.jpg", "inLanguage": "en", "keywords": p["keywords"],
               "author": AUTHOR, "publisher": PUBLISHER,
               "isPartOf": {"@type": "Blog", "name": "Trek blog", "url": ORIGIN + "/blog/"}}]
        extra = (f'<meta property="article:published_time" content="{p["date"]}">\n'
                 f'<meta property="article:modified_time" content="{p.get("modified", p["date"])}">\n')
        others = [o for o in all_posts if o is not p]
        after = (f'<nav class="doc-also vs" aria-labelledby="more-h"><h2 id="more-h" data-rise>More posts</h2>'
                 f'<ul class="vs-list">{post_list(others)}</ul></nav>') if others else ""
        pages[f"blog/{p['slug']}/index.html"] = read(
            path=path, title=p["title"] + " · Trek", desc=p["description"], og_desc=p["description"], ld=ld,
            question=p.get("question", p["title"]), h1=html.escape(p["title"]), lede=p["lede"], prose=p["body"],
            after=after, date=p["date"], extra=extra)
    ld = [crumbs("Blog", "/blog/"), {"@context": "https://schema.org", "@type": "Blog", "name": "Trek blog", "url": ORIGIN + "/blog/",
           "description": "Short posts about running coding agents like Claude Code and Codex.", "publisher": PUBLISHER,
           "blogPost": [{"@type": "BlogPosting", "headline": p["title"], "url": f"{ORIGIN}/blog/{p['slug']}/",
                         "datePublished": p["date"], "author": AUTHOR} for p in all_posts if not p.get("moved")]}]
    listing = f'<nav class="vs read-list" aria-label="Posts"><ul class="vs-list">{post_list(all_posts)}</ul></nav>'
    desc = "Short posts about running coding agents like Claude Code and Codex. You don’t need Trek for any of them."
    pages["blog/index.html"] = read(
        path="/blog/", title="Blog · Trek", desc=desc, og_desc=desc, ld=ld, og_type="website",
        question="Do you write about running agents?", h1="Blog",
        lede="Short posts about running coding agents. You don’t need Trek for any of them.", after=listing,
        parts=[(post_href(p), p["title"]) for p in all_posts])
    return pages


def legal(slug):
    top, body_html = (HERE / "content" / f"{slug}.html").read_text().split("\n", 1)
    m = json.loads(top)
    return read(path=m["slug"], title=m["title"], desc=m["description"], og_desc=m["og_description"],
                ld=[crumbs(m["h1"], m["slug"])], question=m["question"], h1=m["h1"], lede=m["lede"],
                prose=body_html.strip(), who=PERSON)


def lost():
    places = [("/", "Can I run Claude Code and Codex side by side?", "The home page: what Trek is, with real captures."),
              ("/#compare", "How is it different from what I use now?", "Trek beside the app you use now."),
              ("/guides/", "Guides", "How to run several coding agents at once, by hand and with Trek."),
              ("/blog/", "Blog", "Short posts about running coding agents.")]
    links = "".join(f'<li><a href="{h}"><span class="vs-name">{html.escape(n)}</span><span class="vs-line">{html.escape(l)}</span>{ARROW}</a></li>' for h, n, l in places)
    return read(path="/404.html", title="Page not found: Trek", desc="This page isn’t here.", og_desc="This page isn’t here.",
                ld=[], question="Where did this page go?", h1="This page isn’t here.",
                lede="The address may have changed, or it was never one of Trek’s.", og_type="website", index=False,
                after=f'<nav class="vs read-list" aria-label="Where to go"><ul class="vs-list">{links}</ul></nav>', parts=[])


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


if __name__ == "__main__":
    write(SITE / "index.html", home())
    for slug, name, who, _ in COMPARE:
        write(SITE / "compare" / slug / "index.html", doc(HERE / "content" / f"compare-{slug}.md", slug, name, who))
    for rel, text in blog_pages().items():
        write(SITE / rel, text)
    for slug in ("privacy", "terms", "support"):
        write(SITE / slug / "index.html", legal(slug))
    write(SITE / "404.html", lost())
    import pages  # guides, features, the hubs, sitemap.xml, llms.txt and llms-full.txt
    pages.main()
    print("index.html", (SITE / "index.html").stat().st_size // 1024, "KB; window states:", ", ".join(tw_states()))

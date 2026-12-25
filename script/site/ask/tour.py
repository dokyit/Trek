"""Interactive views of real captures from the isolated Trek app."""
import json
import re
from pathlib import Path

GLYPHS = Path(__file__).resolve().parents[3] / "ios/Trek/Assets.xcassets/Glyphs"
NAMES = ["Claude Code", "Codex", "OpenCode", "Grok Build", "GitHub Copilot",
         "Kimi", "Qwen Code", "Droid", "Devin", "Goose", "Amp", "Pi"]
FAQ = [
    ("What does ADE mean?", "ADE is short for agentic development environment, an app where you direct coding agents and review their work. Trek ADE is the app’s full name, Trek for short."),
    ("Can I use my existing logins?", "Yes. Trek runs each agent’s own CLI. Sign in as you would in a terminal. You don’t need a Trek account."),
    ("Where does my code go?", "Threads, keys and settings stay on your computer. Prompts and code go to the agents and providers you choose, just as they do in a terminal."),
    ("Which computers can run Trek?", "Trek runs on macOS 13 or later and Windows 11. Linux is available as a preview."),
]


def mark(name):
    slug = name.lower().replace(" ", "-")
    if name == "Droid":
        return '<img class="agent-mark droid" src="/remote/logos/dark/droid.png" width="96" height="96" loading="lazy" alt="">'
    glyph = "grok" if name == "Grok Build" else slug
    svg = (GLYPHS / f"glyph-{glyph}.imageset/{glyph}.svg").read_text().strip()
    return svg.replace('<svg ', f'<svg class="agent-mark {slug}" aria-hidden="true" fill="currentColor" ', 1)


# The first screen's sequence: one capture a step, with the phone's crop of it and what it shows.
# The boxes are the capture's own controls, in points from its top left: x, y, width, height.
FIRST = [
    ("job-work", "side-job-work", 272, "Trek with four projects in the sidebar. The open thread is Codex’s finished fix for a checkout timeout. Three other threads are running. Nothing is waiting."),
    ("job-waiting", "side-job-waiting", 272, "The same window. Cut the dashboard’s load time has moved into the Inbox at the top of the sidebar and waits for an answer."),
    ("job-question", "phone-job-question", 359, "The thread Cut the dashboard’s load time. Claude Code has two versions that both work and asks which one ships: Charts last or Last numbers first."),
    ("job-answered", "phone-job-answered", 359, "Claude Code opened a pull request for Last numbers first. The Inbox has cleared. The passkey and SwiftUI threads are still running."),
]
SAY = [
    ("At work", "Codex fixed checkout. Three threads are still running."),
    ("In your Inbox", "Four projects. One question in your Inbox."),
    ("Your call", "Claude Code asks what the dashboard should show first."),
    ("Caught up", "Question answered. Two threads still running. You’re caught up."),
]
SPOTS = [
    (1, "Open Cut the dashboard’s load time from the Inbox", (7, 199, 258, 83), (7, 164, 258, 83, 272)),
    (2, "Answer", (1174, 486, 58, 22), (264, 432, 59, 22, 359)),
]


def first():
    """The window on the first screen. It opens on the thread that waits, so that is what shows
    without script or with reduced motion; with script it starts a step earlier and arrives there."""
    pictures = []
    for i, (wide, narrow, nw, alt) in enumerate(FIRST):
        def both(name, theme):
            src = f"/assets/img/ask/{name}-{theme}"
            return f"{src}@1x.webp 1x, {src}.webp 2x"
        load = 'fetchpriority="high"' if i < 2 else 'loading="lazy"'
        pictures.append(f'''<picture data-step="{i}" aria-hidden="{str(i != 1).lower()}">
          <source width="{nw}" height="487" media="(max-width: 860px) and (prefers-color-scheme: dark)" srcset="/assets/img/ask/{narrow}-night.webp">
          <source width="{nw}" height="487" media="(max-width: 860px)" srcset="/assets/img/ask/{narrow}-paper.webp">
          <source width="1360" height="850" media="(prefers-color-scheme: dark)" srcset="{both(wide, "night")}">
          <img src="/assets/img/ask/{wide}-paper.webp" srcset="{both(wide, "paper")}" width="1360" height="850" alt="{alt}" {load}></picture>''')
    spots = "".join(
        f'<button type="button" class="needs" data-at="{at}" data-box="{",".join(map(str, box))},1360" data-box-phone="{",".join(map(str, phone))}" aria-label="{label}" tabindex="-1" hidden></button>'
        for at, label, box, phone in SPOTS)
    here = ' aria-current="step"'
    dots = "".join(f'<li><button type="button" data-go="{i}" aria-label="Step {i + 1} of {len(SAY)}, {name.lower()}"{here if i == 1 else ""}></button></li>'
                   for i, (name, _) in enumerate(SAY))
    says = " ".join(f'<span data-say="{i}"{"" if i == 1 else " hidden"}>{text}</span>' for i, (_, text) in enumerate(SAY))
    return f'''<section class="first" id="first" aria-label="How a question reaches your Inbox" data-step="1">
      <div class="first-rail">
        <ol class="first-steps" aria-label="Steps">{dots}</ol>
        <p class="first-say">{says}</p>
        <span class="vh" role="status"></span>
      </div>
      <div class="first-stage"><div class="viewport"><div class="screen">{"".join(pictures)}{spots}</div></div></div>
    </section>'''


def window(lazy=False):
    rows = json.loads(Path(__file__).with_name("spots-b.json").read_text())
    titles = dict(split="Split view", changes="Edits", tour="Code", working="Agents", migrate="Inbox")
    keys = "".join(f'<button type="button" data-view="{name}" aria-pressed="{str(name == "split").lower()}">{label}</button>'
                   for name, label in titles.items())
    pictures = []
    for name, x, y, w, h, label in rows + [["applied", 0, 0, 0, 0, "Schema migration complete"]]:
        prefix = "a" if name == "migrate" else "b"
        src = f"/assets/img/ask/w-{prefix}-{'migrate' if name == 'applied' else name}"
        load = 'fetchpriority="high"' if name == "split" and not lazy else 'loading="lazy"'
        pictures.append(f'''<picture data-shot="{name}" data-row="{x},{y},{w},{h}" aria-hidden="{str(name != 'split').lower()}">
          <source width="359" height="487" media="(max-width: 640px) and (prefers-color-scheme: dark)" data-phone-night srcset="/assets/img/ask/phone-{name}-night.webp">
          <source width="359" height="487" media="(max-width: 640px)" srcset="/assets/img/ask/phone-{name}-paper.webp">
          <source width="1360" height="850" media="(prefers-color-scheme: dark)" data-night srcset="{src}-night@1x.webp 1x, {src}-night.webp 2x">
          <img src="{src}-paper.webp" srcset="{src}-paper@1x.webp 1x, {src}-paper.webp 2x" width="1360" height="850" alt="Trek · {label}" {load}></picture>''')
    return f'''<section class="explorer" id="look" aria-label="Trek desktop" data-current="split">
      <div class="views" role="group" aria-label="Threads">{keys}
        <button type="button" class="theme" aria-label="Night theme" aria-pressed="false"><svg viewBox="0 0 20 20" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="10" cy="10" r="8"/><path d="M10 2a8 8 0 0 1 0 16Z" fill="currentColor"/></svg></button></div>
      <div class="viewport"><div class="screen">{"".join(pictures)}</div></div>
    </section>'''


# Each button overlays the corresponding control in the native 2x captures.
DETAILS = {
    "delegation": [
        ("consult", 428, 194, "Claude Code with Codex selected to check the invoice query", "Ask Codex", (372, 118, 30, 30)),
        ("advice", 359, 310, "Codex suggests summing refunds by invoice before the join so an invoice is counted only once.", "Replay", None),
    ],
    "worktrees": [
        ("local", 524, 224, "Check invoice totals in the project folder", "New worktree", (228, 99, 234, 29)),
        ("branch", 524, 224, "Check invoice totals in a new worktree off main", "Local", (228, 70, 249, 29)),
    ],
    "browser": [
        ("browse", 429, 370, "Billing API reference in Trek’s browser", "Pick an element", (330, 40, 36, 36)),
        ("pick", 429, 370, "Element picker active in the browser", "Cancel picking", (330, 40, 36, 36)),
        ("response", 429, 370, "Billing API returned 200 OK and an empty invoice list", "Reset", (15, 261, 70, 37)),
    ],
    "inbox": [
        ("request", 404, 260, "Claude Code asks to run the migration", "Allow", (294, 208, 88, 26)),
        ("completed", 404, 260, "Migration applied", "Replay", None),
    ],
    "computer-use": [
        ("off", 360, 251, "Computer use tools off", "Turn on computer use", (305, 97, 48, 36)),
        ("on", 360, 251, "Computer use tools on", "Turn off computer use", (305, 97, 48, 36)),
    ],
}


def panel(kind):
    shots = []
    for i, (key, w, h, alt, action, box) in enumerate(DETAILS[kind]):
        src = f"/assets/img/ask/detail-{key}"
        target = f'data-rect="{",".join(map(str, box))}"' if box else 'class="replay"'
        extra = ""
        if key == "browse":
            extra = '<button type="button" class="send-request" data-rect="15,261,122,37" data-next="2" aria-label="Send request"></button>'
        shots.append(f'''<div class="detail" data-detail="{key}"{" hidden" if i else ""}>
          <picture><source media="(prefers-color-scheme: dark)" srcset="{src}-night.webp" width="{w}" height="{h}">
          <img src="{src}-paper.webp" width="{w}" height="{h}" alt="{alt}" loading="eager"></picture>
          <button type="button" {target} aria-label="{action}">{"↻ Replay" if not box else ""}</button>{extra}</div>''')
    return f'''<div class="stage scene-{kind}" data-state="0">
      <picture class="context" aria-hidden="true">
        <source media="(prefers-color-scheme: dark)" srcset="/assets/img/ask/w-b-working-night.webp" width="1360" height="850">
        <img src="/assets/img/ask/w-b-working-paper.webp" width="1360" height="850" alt="" loading="eager">
      </picture>{"".join(shots)}<span class="vh" role="status"></span></div>'''


def reached(version, since):
    """True when `version` (the release people can download) is `since` or newer. A beta never counts."""
    def key(v):
        if not re.fullmatch(r"\d+(\.\d+)*", v or ""):
            return None
        return ([int(n) for n in v.split(".")] + [0, 0, 0])[:3]
    have, need = key(version), key(since)
    return have is not None and need is not None and have >= need


def stage(version):
    """Illustrated examples. The machine capability is gated on the stable desktop release."""
    extra = (" An agent can also start a thread there once that computer allows it."
             if reached(version, "0.4.84") else "")
    examples = Path(__file__).with_name("examples.html").read_text()
    return (examples.replace("<!--claude-->", mark("Claude Code"))
            .replace("<!--codex-->", mark("Codex"))
            .replace("<!--opencode-->", mark("OpenCode"))
            .replace("<!--goose-->", mark("Goose"))
            .replace("<!--remote-->", extra))


APP_STORE = "https://apps.apple.com/us/app/trek-coding-agent-inbox/id6844135022"
SPONSORS_URL = "https://github.com/sponsors/dokyit"


def sponsorship():
    return f'''<section class="sponsorship" aria-labelledby="sponsor-title">
      <h2 id="sponsor-title">Support Trek</h2>
      <p>Sponsoring Trek helps pay for the time and costs of building it. The desktop app stays free and open source either way.</p>
      <a href="{SPONSORS_URL}">Sponsor Trek on GitHub →</a>
    </section>'''


def companion():
    def screen(name, alt):
        return f'''<picture>
          <source width="576" height="1210" media="(prefers-color-scheme: dark)" srcset="/assets/img/ask/iphone-{name}-dark.png">
          <img width="576" height="1210" loading="lazy" src="/assets/img/ask/iphone-{name}-light.png" alt="{alt}">
        </picture>'''

    return f'''<section class="companion" id="mobile" aria-labelledby="mobile-title">
      <div>
        <h2 id="mobile-title">Trek for iPhone and iPad</h2>
        <p>Your agents keep running on your computer. Your phone is your inbox and remote. Read a thread, send a follow-up or answer a question away from your desk.</p>
        <a class="store-badge" href="{APP_STORE}"><img src="/assets/img/ask/app-store.svg" width="120" height="40" alt="Download on the App Store"></a>
        <p id="pricing">Pair one computer for free. See <a href="/support/#trek-plus">what Trek Plus adds</a>.</p>
        <p>On Android or another phone, open <a href="/remote/">Trek’s web remote</a> in your browser.</p>
      </div>
      <div class="handsets" data-rise>
        {screen("threads", "Trek’s iPhone inbox with Migrate the schema under Needs you")}
        {screen("approval", "The Migrate the schema thread on iPhone, with a request from Claude Code")}
      </div>
    </section>'''


def workspace():
    views = [
        ('study', 404, 188, 'Study', 'Bring a paper or your notes. Ask an agent to teach you one idea at a time, then quiz you on it.', 'Study session types and learning goals'),
        ('basecamp', 472, 120, 'Basecamp', 'See what finished, what failed and where the tokens went. Open a total to see the threads behind it. API cost uses API rates, separate from your subscription.', 'Basecamp totals and activity by agent'),
        ('connections', 649, 310, 'Connections', 'Connect GitHub, Google Workspace, Microsoft 365 and more. The tools you enable are available to every agent in new sessions.', 'Apps and integrations in Connections settings'),
    ]
    return '<section class="workspace" aria-label="More desktop features">' + ''.join(
        f'''<details name="workspace" {"open" if i == 0 else ""}>
          <summary>{title}</summary><p>{copy}</p>
          <a href="/assets/img/ask/w-{key}-paper.webp" data-full-night="/assets/img/ask/w-{key}-night.webp" aria-label="Enlarge {title} screenshot">
            <picture>
              <source width="{width}" height="{height}" media="(prefers-color-scheme: dark)" srcset="/assets/img/ask/detail-{key}-night.webp">
              <img src="/assets/img/ask/detail-{key}-paper.webp" loading="lazy" width="{width}" height="{height}" alt="{alt}"></picture><span>Enlarge {title} screenshot ↗</span>
          </a></details>''' for i, (key, width, height, title, copy, alt) in enumerate(views)) + '</section>'


# The first screen's words. The closing band keeps "Every agent. One trail."
LEDE = ('Trek is a free, open-source desktop app for Claude Code, Codex and more. '
        'Check <a href="#inbox">one Inbox</a> for questions and approvals instead of watching every thread.')


def home(rows, installer, sponsors_enabled, version=""):
    catalog = "".join(f'<h3>{row["name"]}</h3><ul>{row["items"]}</ul>' for row in rows if row["name"] != "Away from your desk")
    logos = ''.join(f'<li><span class="agent-tile">{mark(n)}</span>{n}</li>' for n in NAMES)
    trio = ''.join(f'<span class="agent-tile">{mark(n)}</span>' for n in ("Claude Code", "Codex", "Grok Build"))
    faq = ''.join(f'<details><summary>{q}</summary><p>{a}</p></details>' for q,a in FAQ)
    return f'''<div class="summit">
    <section class="intro" id="top">
      <h1 aria-label="Run your coding agents side by side.">Run your coding agents <span class="together"><a class="agent-trio" href="#agents" aria-label="See supported agents">{trio}</a>side by side.</span></h1>
      <p>{LEDE}</p>
      {installer}
    </section>{first()}</div>
    <div class="route">
      <section id="agents" class="roster" data-rise><h2>Supported agents</h2><p>Keep the same logins and subscriptions you use in the terminal.</p>
        <ul data-names>{logos}</ul><p>Also supports Antigravity CLI and other agents that speak ACP.</p>
      </section>
      <div id="features">{stage(version)}</div>
      {companion()}
      {workspace()}
      <section class="questions" id="private"><h2>Using Trek</h2><div>{faq}<details id="compare"><summary>How does Trek compare?</summary><p>Compare agents, platforms and licences side by side. <a href="/compare/">See the comparison →</a></p></details><details id="every"><summary>What else can Trek do?</summary>{catalog}<a href="/features/">Explore features →</a></details><a href="/support/">Get support →</a></div></section>
{sponsorship() if sponsors_enabled else ""}
    </div>'''


FEATURES = {
    "browser": ("Browse beside your agent", "Pick an element and send it to the chat. Your agent can click, type and check the result while you watch."),
    "inbox": ("One inbox for every agent", "Open a question, review a plan or grant a permission. Threads waiting for you rise above your projects."),
    "worktrees": ("A Git worktree for each thread", "Start a thread in its own checkout. Each agent can edit files on a separate branch without disturbing your other work."),
    "computer-use": ("Share a Mac window with an agent", "Let your agent click and type in one window in the background while you keep working in another."),
    "delegation": ("Get a second opinion", "Ask Codex to review Claude Code’s plan before it edits a file. Choose which models to consult and how they work together."),
}

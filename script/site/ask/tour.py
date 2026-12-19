"""Interactive views of real captures from the isolated Trek app."""
import json
from pathlib import Path

GLYPHS = Path(__file__).resolve().parents[3] / "ios/Trek/Assets.xcassets/Glyphs"
NAMES = ["Claude Code", "Codex", "OpenCode", "Cursor", "GitHub Copilot",
         "Kimi", "Qwen Code", "Grok", "Devin", "Goose", "Amp", "Pi"]
# Trek Plus in US dollars. The support page says the same, and companion.test.mjs holds them together.
PLUS = {"year": "29.99", "month": "4.99", "once": "79.99"}
FAQ = [
    ("What does ADE mean?", "ADE is short for agentic development environment, an app where you direct coding agents and review their work. Trek ADE is the app’s full name, Trek for short."),
    ("What does Trek cost?", "The desktop app is free and open source under Apache 2.0. On iPhone and iPad, Trek is free with one paired computer. "
     f"Trek Plus is optional there. In the US it costs ${PLUS['year']} a year or ${PLUS['month']} a month, each with a free week, or ${PLUS['once']} once. "
     "Your agents’ subscriptions and API usage are separate."),
    ("Can I use my existing logins?", "Yes. Trek runs each agent’s own CLI. Sign in as you would in a terminal. You don’t need a Trek account."),
    ("Where does my code go?", "Threads, keys and settings stay on your computer. Prompts and code go to the agents and providers you choose, just as they do in a terminal."),
    ("Which computers can run Trek?", "Trek runs on macOS 13 or later and Windows 11. Linux is available as a preview."),
    ("Can I follow work from my phone?", "Use Trek for iPhone and iPad, or the web remote on Android. Your agents keep running on your computer."),
]


def mark(name):
    slug = name.lower().replace(" ", "-")
    svg = (GLYPHS / f"glyph-{slug}.imageset/{slug}.svg").read_text().strip()
    return svg.replace('<svg ', f'<svg class="agent-mark {slug}" aria-hidden="true" fill="currentColor" ', 1)


def window():
    rows = json.loads(Path(__file__).with_name("spots-b.json").read_text())
    titles = dict(split="Split view", changes="Edits", tour="Code", working="Agents", migrate="Inbox")
    keys = "".join(f'<button type="button" data-view="{name}" aria-pressed="{str(name == "split").lower()}">{label}</button>'
                   for name, label in titles.items())
    pictures = []
    for name, x, y, w, h, label in rows + [["applied", 0, 0, 0, 0, "Schema migration complete"]]:
        prefix = "a" if name == "migrate" else "b"
        src = f"/assets/img/ask/w-{prefix}-{'migrate' if name == 'applied' else name}"
        load = 'fetchpriority="high"' if name == "split" else 'loading="lazy"'
        pictures.append(f'''<picture data-shot="{name}" data-row="{x},{y},{w},{h}" aria-hidden="{str(name != 'split').lower()}">
          <source width="359" height="487" media="(max-width: 640px) and (prefers-color-scheme: dark)" data-phone-night srcset="/assets/img/ask/phone-{name}-night.webp">
          <source width="359" height="487" media="(max-width: 640px)" srcset="/assets/img/ask/phone-{name}-paper.webp">
          <source width="1360" height="850" media="(prefers-color-scheme: dark)" data-night srcset="{src}-night.webp">
          <img src="{src}-paper.webp" width="1360" height="850" alt="Trek · {label}" {load}></picture>''')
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


STEPS = [
    ("delegation", "Ask another agent", "Have a second agent check the plan before you edit a file. Its advice lands in the same thread.", "Explore delegation"),
    ("worktrees", "Keep changes separate", "Start a thread in its own Git worktree. Two agents can edit the same project without overwriting each other’s work.", "Explore worktrees"),
    ("browser", "Point to the problem", "Open a page beside the chat. Pick an element and send it to your agent to check.", "Explore the browser"),
    ("inbox", "One inbox for every project", "When a thread needs an answer, it moves to the top. Reply there while the rest keep working.", "Explore the inbox"),
]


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
        <p>Free with one paired computer. See <a href="#pricing">what Trek Plus adds</a>.</p>
        <p>On Android or another phone, open <a href="/remote/">Trek’s web remote</a> in your browser.</p>
      </div>
      <div class="handsets">
        {screen("threads", "Trek’s iPhone inbox with Migrate the schema under Needs you")}
        {screen("approval", "The Migrate the schema thread on iPhone, with a request from Claude Code")}
      </div>
    </section>'''


def pricing():
    return f'''<section class="pricing" id="pricing" aria-labelledby="pricing-title">
      <div>
        <h2 id="pricing-title">Pricing</h2>
        <p>Desktop is free. Trek Plus adds more than one computer and starting threads from your phone.</p>
      </div>
      <div>
        <dl>
          <div><dt>Trek for Mac, Windows and Linux</dt><dd class="what">Every feature, with the agent plans you already have</dd><dd class="cost">Free</dd></div>
          <div><dt>Trek for iPhone and iPad</dt><dd class="what">One paired computer. Read, reply and approve</dd><dd class="cost">Free</dd></div>
          <div><dt>Trek Plus</dt><dd class="what">Also voice, themes and every thread in the Live Activity</dd><dd class="cost"><b>${PLUS["year"]}</b> a year <span>or ${PLUS["month"]} a month</span> <span>or ${PLUS["once"]} once</span></dd></div>
        </dl>
        <p class="fine">Yearly and monthly start with a free week. You buy <a href="/support/#trek-plus">Trek Plus</a> in the iPhone or iPad app, at your App Store’s price. Your agents’ own plans are separate.</p>
      </div>
    </section>'''


def workspace():
    views = [
        ('study', 404, 188, 'Study', 'Bring a paper or your notes. Ask an agent to teach you one idea at a time, then quiz you on it.', 'Study session types and learning goals'),
        ('basecamp', 472, 120, 'Basecamp', 'See what finished, what failed and where the tokens went. Open a total to see the threads behind it. API cost uses API rates, separate from your subscription.', 'Basecamp totals and activity by agent'),
        ('machines', 272, 184, 'Connected machines', 'Pair another computer running Trek. Start a thread there and follow it here, alongside your local work. Windows as the remote computer is untested in 0.4.81.', 'A paired computer and its threads in the sidebar'),
        ('connections', 472, 310, 'Connections', 'Connect GitHub, Google Workspace, Microsoft 365 and more. The tools you enable are available to every agent in new sessions.', 'Apps and integrations in Connections settings'),
    ]
    return '<section class="workspace" aria-label="More desktop features">' + ''.join(
        f'''<details name="workspace" {"open" if i == 0 else ""}>
          <summary>{title}</summary><p>{copy}</p>
          <a href="/assets/img/ask/w-{key}-paper.webp" data-full-night="/assets/img/ask/w-{key}-night.webp" aria-label="Enlarge {title} screenshot">
            <picture>
              <source width="{width}" height="{height}" media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="/assets/img/ask/detail-{key}-night.webp">
              <source width="{width}" height="{height}" media="(max-width: 640px)" srcset="/assets/img/ask/detail-{key}-paper.webp">
              <source width="1360" height="850" media="(prefers-color-scheme: dark)" srcset="/assets/img/ask/w-{key}-night@1x.webp 1x, /assets/img/ask/w-{key}-night.webp 2x">
            <img src="/assets/img/ask/w-{key}-paper@1x.webp" srcset="/assets/img/ask/w-{key}-paper.webp 2x" loading="lazy" width="1360" height="850" alt="{alt}"></picture><span>Enlarge {title} screenshot ↗</span>
          </a></details>''' for i, (key, width, height, title, copy, alt) in enumerate(views)) + '</section>'


def home(capture, rows, installer, sponsors_enabled):
    catalog = "".join(f'<h3>{row["name"]}</h3><ul>{row["items"]}</ul>' for row in rows if row["name"] != "Away from your desk")
    logos = ''.join(f'<li>{mark(n)}{n}</li>' for n in NAMES)
    steps = ''.join(f'''<section class="chapter" id="{slug}"><div><span class="number">0{i}</span>
        <h2>{title}</h2><p>{desc}</p><a href="/features/{slug}/">{link} →</a></div>{panel(slug)}</section>'''
        for i,(slug,title,desc,link) in enumerate(STEPS,1))
    faq = ''.join(f'<details><summary>{q}</summary><p>{a}</p></details>' for q,a in FAQ)
    return f'''<div class="summit">
    <section class="intro" id="top">
      <h1>Every agent. <span>One trail.</span></h1>
      <p>Trek ADE runs Claude Code, Codex and more side by side in one free desktop app. One inbox, with the logins you already use.</p>
      {installer}
      <a class="mobile-download" href="{APP_STORE}">iPhone and iPad on the App Store ↗</a>
    </section>{capture}</div>
    <div class="route">
      <section id="agents" class="roster"><h2>Bring your agents</h2><p>Keep the same logins and subscriptions you use in the terminal.</p>
        <ul>{logos}</ul><p>Also supports Droid, Antigravity CLI and other agents that speak ACP.</p>
      </section>
      <div id="features"><div id="more">{steps}</div></div>
      {companion()}
      {workspace()}
      {pricing()}
      <section class="questions" id="private"><h2>Common questions</h2><div>{faq}<details id="compare"><summary>How does Trek compare?</summary><p>Compare agents, platforms and pricing side by side. <a href="/compare/">See the comparison →</a></p></details><details id="every"><summary>What else can Trek do?</summary>{catalog}</details><a href="/support/">Get support →</a></div></section>
{sponsorship() if sponsors_enabled else ""}
    </div>'''


FEATURES = {
    "browser": ("Browse beside your agent", "Pick an element and send it to the chat. Your agent can click, type and check the result while you watch."),
    "inbox": ("One inbox for every agent", "Open a question, review a plan or grant a permission. Threads waiting for you rise above your projects."),
    "worktrees": ("A Git worktree for each thread", "Start a thread in its own checkout. Each agent can edit files on a separate branch without disturbing your other work."),
    "computer-use": ("Share a Mac window with an agent", "Let your agent click and type in one window in the background while you keep working in another."),
    "delegation": ("Get a second opinion", "Ask Codex to review Claude Code’s plan before it edits a file. Choose which models to consult and how they work together."),
}

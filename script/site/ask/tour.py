"""Interactive views of real captures from the isolated Trek app: the part of the app each feature
page shows."""

import home as valley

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
          <img src="{src}-paper.webp" width="{w}" height="{h}" alt="{alt}" loading="lazy" decoding="async"></picture>
          <button type="button" {target} aria-label="{action}">{"↻ Replay" if not box else ""}</button>{extra}</div>''')
    return f'''<div class="stage scene-{kind}" data-state="0">
      <div class="art art-look" aria-hidden="true">{valley.art("gorge", (1120, 2240), "(max-width: 860px) 100vw, 620px", phone=("gorge-phone", (700, 1050), "100vw"))}</div>{"".join(shots)}<span class="vh" role="status"></span></div>'''


APP_STORE = "https://apps.apple.com/us/app/trek-coding-agent-inbox/id6844135022"
SPONSORS_URL = "https://github.com/sponsors/dokyit"

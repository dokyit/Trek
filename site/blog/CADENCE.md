# The blog, one post a week

trekdesktop.com/blog has short posts that each answer one thing developers search for. Each post
works without Trek first, then says plainly where Trek helps.

## How a post gets made

1. Pick the next topic from the list below. Search its keyword first and read the top results.
   Write only if the post can answer the question better or more plainly than they do. Check
   `/guides/`, `/features/` and `/compare/` too: a topic one of them already answers is a change
   to that page, not a new post.
2. Gather the facts before writing.
   - About Trek, only what README.md and the docs say, or what you measure yourself. Say how and
     when you measured it.
   - About other tools, only what their own docs say. Name them factually, never as worse.
   - Check the exact labels in Trek (`crates/trek-app/src/settings_view/`) and the feature notes
     (`./bin/agent-cli feature <name> --full`).
3. Write the post as `script/site/blog/posts/<slug>.html`. The first line is JSON (slug, date,
   title, description, lede, keywords, order). The rest is the body, h2 sections and paragraphs.
   Copy an existing post for the shape.
4. Keep to the copy rules.
   - Few words, short plain sentences.
   - No balanced "X, and Y" lines.
   - No colons or semicolons in the title, headings, lede or description.
   - No bold lead-ins, no hype, no italics.
   - No other products' names in design files.
5. Build and stamp.
   ```sh
   python3 script/site/blog/make.py site
   python3 script/site/stamp.py site
   python3 script/site/check_links.py site
   ```
6. `script/site/ask/build.py` lists the post in `site/sitemap.xml`, `site/llms.txt` and
   `site/llms-full.txt` by itself. Link it from the guides or feature pages it belongs with
   (`related` in their JSON), and once it is live send it to Bing with `python3 script/site/indexnow.py <url>`.
7. Look at it in Paper and Night, at desktop and phone width (`script/site/shoot.sh`,
   `script/site/shoot_phone.sh`).
8. Gate it. An independent read-only critic judges it against the rules above and against
   "reads like AI". Fix until it passes.
9. Open a pull request (site only, so CI only), merge it with `./bin/agent-cli merge <n>`, then
   check the live page on trekdesktop.com. Compare the stamped files' hashes with the repository and
   look for scripts Cloudflare may have injected.

## Next 12 topics

| # | Working title | Keywords people type |
| --- | --- | --- |
| 1 | How much memory a coding agent app uses | coding agent memory usage, Claude Code RAM, agent app memory |
| 2 | Use local models with a coding agent | local LLM coding agent, Ollama coding agent, LM Studio coding |
| 3 | ~~A desktop app for Claude Code~~ (now the guides for Windows and Linux, and /compare/claude-code/) | Claude Code desktop app, Claude Code GUI |
| 4 | Answer Claude Code from an Android phone | Claude Code Android, control Claude Code from phone |
| 5 | Import your Claude Code history | Claude Code chat history, resume Claude Code session, where Claude Code stores conversations |
| 6 | Let an agent test your iOS app in the Simulator | AI agent iOS Simulator, Claude Code iOS app testing, Xcode AI agent |
| 7 | Undo what a coding agent changed | undo Claude Code changes, Claude Code rewind, revert agent edits |
| 8 | Have Codex review Claude Code's plan | Codex review Claude plan, second opinion AI code review, multi-agent code review |
| 9 | ~~Give a coding agent a browser~~ (now /guides/agent-checks-its-change-in-a-browser/) | AI agent browser, Claude Code browser automation, Playwright MCP alternative |
| 10 | Review an agent's changes before you commit | review AI code changes, Claude Code diff, git diff per turn |
| 11 | Run a coding agent on another machine | Claude Code remote machine, run Claude Code on server, SSH coding agent |
| 12 | Keep API keys out of a coding agent's reach | coding agent API key security, Claude Code secrets, keychain API keys |

Topic 1 can draw on the competitor benchmark of 27 November 2026 (branch
`bench/competitors-2026-11`, `bench-report/index.html`). State the method and date with every
number, and include what it found against Trek, such as memory once real agents run.

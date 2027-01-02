# Trek Feature Map

Start the isolated app before using a CLI route. Each page below describes the user path, CLI path, owning code, and visible success criteria.

## Work

- [Threads and composer](threads-and-composer.md) — start, steer, stop, and continue agent work with models, effort, plan mode, mentions, commands, skills, and attachments.
- [Two threads side by side](split-view.md) — open a thread beside the one on screen, each pane a whole thread with its own composer, model and scroll position.
- [Thread history and inbox](thread-history-and-inbox.md) — search, pin, snooze, rename, settle, retry, rewind, fork, detach, and reopen work.
- [Projects and worktrees](projects-and-worktrees.md) — organize folders, set project defaults and actions, and isolate work in Git worktrees.
- [Basecamp and Notes](basecamp-and-notes.md) — review recent work and keep persistent Markdown notes, with pictures.
- [Designs](designs.md) — a board of screens walked with the arrow keys, drawn by an agent, from the Browser, or as pictures.
- [Study](study.md) — learn anything with an agent as a tutor: eight kinds of session (Learn, Practice, Quiz, Solve, Research, Read, Book, Lesson), cards graded against committed keys, concept maps drawn as pictures, spaced-repetition Review, notebook, books, plan and calendar, progress, several learners. What came from LearnHarness and DeepTutor: [study-references.md](study-references.md).
- [Bots](bots.md) — add bots from Telegram, Manus, OpenAI, xAI, Grok Bot routines, Meta's Muse (its page, and Muse using Trek) and any OpenAI-compatible endpoint, or make Trek's own; message, configure, pause, run and schedule them, with what a platform can't do shown as unavailable.
- [Consulting, delegation, started threads and handoffs](consulting-and-delegation.md) — ask other agents to advise, discuss, or implement as child threads; let an agent start threads of the user's own or hand its work to a fresh thread; Google's agents on a personal plan are kept to threads the user drives.
- [Inline visualizations](inline-visualizations.md) — render safe, themed charts, heatmaps, treemaps, and UI treatment previews inside an agent answer.
- [Math rendering](math-rendering.md) — typeset the TeX math in answers, inline and display, while money, shell and code dollars stay as written.
- [Interactive artifacts](interactive-artifacts.md) — run an agent's self-contained HTML (3D models, simulations, tabbed reports) live in a sandboxed, themed web view inside its answer.
- [Video watcher and player](video.md) — agents watch a video file or link with `watch_video` (frames and a transcript); videos linked in answers, attached to messages or watched play inline, with the frames the agent saw under the player.

## Tools

- [Git and turn changes](git-and-turn-changes.md) — inspect working-tree or per-turn diffs, comment on lines and send the comments to the agent, review by keyboard, commit, push, and create pull requests.
- [File Explorer and Terminal](explorer-and-terminal.md) — inspect project files and use a real shell under the chat (⌃`) or beside the thread.
- [Editor and deep links](editor.md) — open and edit project files in-app, and reach them from `trek://` links and editor extensions; Editor mode, a code editor of its own whose AI side bar keeps editor chats apart from Agents threads.
- [Browser](browser.md) — browse, inspect elements, take page screenshots, and open devtools; agents' browser use (`trek-browser`, `mock:browser`); passkeys, and saved passwords (Settings › Passwords & Keys, `passwords_check.py`).
- [iOS Simulator](ios-simulator.md) — boot devices, mirror the screen, install apps, tap, type, and capture.
- [iPhone tool](iphone-tool.md) — the user's real iPhone over USB: its screen (with its real clock, pushed as a stream by Trek Driver), taps over USB through Trek Driver, Bluetooth or iPhone Mirroring, the screen's elements with refs for agents, apps and files; `control phone <state>` for made-up situations.
- [Side Chat](side-chat.md) — use a second conversation without leaving the main thread.

## Configuration and continuity

- [Onboarding and setup](onboarding.md) — the first-run intro whose Get started opens a thread in one click; the setup checklist (Settings › Get Set Up and its card, gone once it's done); installing and signing in to an agent without a terminal; permissions asked in context; the setup steps (appearance, agents, API keys, local models, approvals, phone).
- [Agents, models, and permissions](agents-models-and-permissions.md) — configure CLI agents, API/local models, effort, hand-holding, and approval policy.
- [Skills, MCP, and computer use](skills-mcp-and-computer-use.md) — discover skills and configure agent tools; Settings › Connections (Paper, Figma, App Store Connect, Link and its purchase card, MCP servers of your own), Settings › Passwords & Keys (password managers and their secret cards), Paper's connect sheet, its card in a thread and its selection in the composer; background computer use and its picture-in-picture window.
- [Plugins](plugins.md) — install, turn on and check plugins: looks, slots, replacements, pages and panels, commands, logic.
- [Appearance, notifications, and snapshots](appearance-notifications-and-snapshots.md) — theme Trek, choose alerts, and attach app screenshots.
- [Phone companion](phone-companion.md) — pair an iPhone, follow threads, answer agents remotely, and see which pull requests need you.
- [Machines](machines.md) — pair another computer running Trek, start threads on it from the composer's machine chip with the files and pictures attached here, clone a project there, and follow its threads here; wake it when it's asleep; the isolated app pairs with itself as machine B.
- [Imports and updates](imports-and-updates.md) — browse/resume supported local history and install signed Trek releases.
- [Screen readers](screen-readers.md) — VoiceOver, Narrator and Orca read the window: every control named, all visible text, sidebar rows with their state, messages as groups, the composer as a text field, focus moves and turns announced; the tree is built only once assistive technology asks.
- [Privacy and feedback](privacy-and-feedback.md) — the usage-data card asked once, Settings → Privacy (what's shared, the install id, what was last sent), and Send feedback… (PostHog, Copy report, a GitHub issue).

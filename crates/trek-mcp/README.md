# trek-mcp

A [Model Context Protocol](https://modelcontextprotocol.io) server that Trek hands to its coding agents
(Claude Code, Codex) so they can see and drive the Mac, or an iOS Simulator.

It speaks JSON-RPC 2.0 over stdio, one message per line (protocol versions `2025-06-18`, `2025-03-26`,
`2024-11-05`; the client's version is echoed back if supported). stdout carries only protocol messages;
logs go to stderr.

```
trek-mcp computer     # macOS computer use
trek-mcp simulator    # iOS Simulator (xcrun simctl + AXe)
trek-mcp browser      # browser use in Trek's own Browser tool (run by Trek, macOS and Windows)
```

## Tool families

### `computer`

| Tool | Arguments | What it does |
|---|---|---|
| `screenshot` | `region?: {x,y,width,height}` | PNG of the main display (longest side ≤ 1568 px) plus a text block with the logical screen size and scale. `region` returns a higher-detail zoom. |
| `elements` | `filter?, interactive_only?, menu_bar?, max?, window_id?` | The window's accessibility tree (macOS: Accessibility; Windows: UI Automation) as an outline, one element a line (role, name, value, state, `[frame=x,y,width,height]` in screenshot pixels), with a `[ref=e12]` on each one that can be acted on. `menu_bar` adds the app's menus and their items (Windows: a classic app's Win32 menu, read without opening it). `window_id` (background mode) picks the window. |
| `press` | `ref` or (background mode) `menu`; `action?: press\|show_menu\|increment\|decrement\|confirm\|cancel` | The element's own accessibility action (Windows: its pattern, Invoke, Toggle, SelectionItem, ExpandCollapse or RangeValue; a Win32 menu item, its command). No pointer or key event, no focus change. Refused if the element changed since it was read. |
| `click` | `x, y` or `ref`; `button?: left\|right, count?: 1\|2\|3` | Click at screenshot coordinates, or at the centre of the element a ref names. |
| `move_mouse` | `x, y` | Move the pointer. |
| `drag` | `from: {x,y}, to: {x,y}` | Left-button drag. |
| `scroll` | `x, y, dx?, dy?` | Scroll by lines at a point (positive `dy` = down). |
| `type_text` | `text, ref?` | Type Unicode text (newline → Return, tab → Tab). With `ref`, the field is given the focus first and the reply says what it then holds (Windows: a field that won't take the focus gets the text after what it holds, through its Value pattern, with no key sent). |
| `key` | `combo` | `"return"`, `"escape"`, `"cmd+shift+t"`, `"alt+left"`, `"f5"`, … |
| `open_app` | `name` | `open -a <name>`. In background mode: the app's window behind the user's, and the reply reads its elements. |
| `list_windows` | – | On-screen windows (owner, title, pid, bounds in points and screenshot pixels). |
| `wait` | `ms ≤ 10000`, or `text` / `element`, `gone?`, `timeout_ms? ≤ 60000` | Sleep; or wait until text or an element shows (or goes) and return the fresh outline. |

**Fewer round trips (background mode).** A turn's time is mostly the model's: each call it has to
make costs it two or three seconds, the tool itself a few tenths. So a reply carries what the next
call would have asked for. `open_app` answers with the window's outline (a window just opened gets up
to 1.2 s to fill in: until two readings 100 ms apart agree). A `press`, `click`, `key` or `type_text`
answers with what it changed in the outline since a reply last gave it whole: the lines that are new
or read differently (`+`) and those that went (`-`), the whole outline when that's most of it, or
that nothing changed. On the Mac the app is listened to (`AXObserver`), so that reply is written once
the app has said something changed and then been quiet for 40 ms, not after a set time; an app that
says nothing gets 0.9 s, and the reply then says to take the step neither as done nor as failed.
`wait` listens the same way, and nothing is listened to between calls. The app acted in is looked at
every 6 ms for 250 ms after each input, in case it comes in front of the user's window: while the
reply is written, and before the next step sent with it acts, or takes a picture. `drag` and `scroll` answer with what changed too. `press` takes a menu bar item by its path
(`menu: "View > Enter Full Screen"`), found and pressed in one call with no menu opened; a part that
isn't there is answered with what is. `open_app` answers once the app's window has been up and behind
the user's for 250 ms; the rest of the watch that puts an app back when it takes the front (3 s for
a launch) goes on after the reply, between calls, and what it sees then is said with the next reply
("Since your last call: …"). An app that does come forward before the reply is watched to the end
first, as before. `.agents/skills/verify-trek/scripts/computer-bench` measures all of it.

With `TREK_MCP_TIMING` naming a file, every tool call of every family adds a line of JSON to it: the
family and tool, the milliseconds it took, whether it failed, the size of the text and picture it
answered with (never what was asked or answered), and for `computer` its `parts`: the milliseconds
and times spent in reading elements, finding one again, acting, watching, waiting and picturing.

All coordinates are pixels in the latest full-screen screenshot (in background mode, the screenshot of
the window worked in). trek-mcp converts them to screen points with that screenshot's scale, so the
agent never has to think about Retina or downscaling. An element's frame is in the same pixels.

Elements follow the Browser tools' `browser_snapshot`: an element keeps its ref while it stays, and a
ref is acted on only after the element is found again and proven the same (the same object, role and
name, at its place in the tree, about where it was). A Mac app shows other things in the objects it
has (a list's next rows, another question's buttons), so there a ref also stands for what the
element was in when it was read (`outline::Held`): its row (and that row's number, in a list with
rows that don't show), the sheet or dialog it answers, its card of several, or for one of several
alike the part of the window that's its own or what's beside it. That has to say exactly what it
said, numbers and all: when the element is found, and again right before it's acted on, once the app
is listened to and looked out for (`Computer::watched`). When a reading finds an object standing for
something else, it gets a new ref and the old one is refused from then on (`Refs::give`,
`Refs::good`). An element that has moved is followed only where there's no doubt which it is
(`Refs::follow`: the same object, in what says the same, or the only one of its role and name with
the same said around it). One that reads just as another does is looked for in the whole window each
time, and is good only while nothing in it has moved or changed; a scroll ends it. Every refusal says
why and that nothing was done. A step that comes within 0.6 s of the answer to one that failed, or
may have, counts as sent along with it and isn't done either. None of this applies where nothing is
worked in behind (Windows, Linux). The Mac reads a long list as the rows that show; `elements` with
a `filter` also searches the ones that don't, and pressing a row selects it. The outline and its
refs are `src/outline.rs`, shared with the Simulator and the iPhone (`sim_elements`,
`phone_elements`: one format, one set of checks); reading a Mac window's tree is
`src/desktop/ax.rs`, and a Windows window's is `src/desktop/uia.rs` (what UI Automation's properties
read as, and which pattern an action takes: plain data, tested on every platform) with
`src/desktop/uia/com.rs` (the COM, on a thread of its own).

Permissions belong to the process that launched trek-mcp (Trek, or the terminal running the agent):

- **Screen & System Audio Recording** for `screenshot` (and window titles in `list_windows`).
- **Accessibility** for `click`, `move_mouse`, `drag`, `scroll`, `type_text`, `key`, `elements`,
  `press`, and `wait` for text or an element.

When either is missing the tool returns an MCP error (`isError: true`) saying which permission to grant
in System Settings ▸ Privacy & Security.

### `simulator`

| Tool | Arguments | Backend |
|---|---|---|
| `sim_list` | – | `simctl list devices available -j` |
| `sim_boot` / `sim_shutdown` | `udid` | `simctl boot` (+ `bootstatus`) / `simctl shutdown` |
| `sim_screenshot` | `udid?` | `simctl io <udid> screenshot`, resized to device points |
| `sim_open_url` | `url, udid?` | `simctl openurl` |
| `sim_install` | `app_path, udid?` | `simctl install` |
| `sim_launch` | `bundle_id, udid?` | `simctl launch --terminate-running-process` |
| `sim_elements` | `filter?, interactive_only?, max?, udid?` | `axe describe-ui`, as the same outline as `elements`, frames in `sim_screenshot` pixels |
| `sim_tap` | `x, y` or `ref`; `udid?` | `axe tap` (by ref: `describe-ui` first, and the element proven the same) |
| `sim_wait` | `text` / `element`, `gone?`, `timeout_ms?`, or `ms`; `udid?` | `axe describe-ui`, polled; returns the fresh outline |
| `sim_swipe` | `from, to, duration?, udid?` | `axe swipe` |
| `sim_type` | `text, udid?` | `axe type --stdin` |
| `sim_button` | `name: home\|lock\|siri\|side-button, udid?` | `axe button` |

`udid` defaults to the booted simulator. Simulator screenshots are sized in device points (the
device's screen scale comes from its CoreSimulator device-type profile), so screenshot coordinates can
be passed straight to `sim_tap` / `sim_swipe`.

Touch, typing and buttons need [AXe](https://github.com/cameroncooke/AXe). trek-mcp looks for `axe` in
`$TREK_AXE_PATH`, then `PATH`, `/opt/homebrew/bin`, `/usr/local/bin` and `~/.local/bin`. If it is missing
those tools return: *"Touch input needs AXe. Turn on 'Simulator touch input' in Trek ▸ Settings ▸ Tools to
install it."*

### `browser`

Trek's Browser tool, driven for the agent while the user watches. Like `orchestrate`, it only works
in a session Trek started: every call goes to that Trek over its local channel (`TREK_IPC_*`), and
Trek runs it in the main window's Browser. The tools and their arguments are in
`crates/trek-ipc/src/browser.rs` (`browser_open`, `browser_tabs`, `browser_switch`, `browser_close`,
`browser_back`/`forward`/`reload`, `browser_snapshot`, `browser_click`, `browser_type`,
`browser_press`, `browser_select`, `browser_hover`, `browser_scroll`, `browser_wait`,
`browser_screenshot`, `browser_text`, `browser_eval`, and on a Mac and Linux `browser_fill_secret`). A screenshot comes back from Trek as a PNG file,
which trek-mcp reads into an image block and removes. Approvals (passwords, forms sent to another
site, downloads, `browser_eval`) are Trek's, on the thread's approval card, by its access level.

### `phone`

The user's real iPhone, through Trek's iPhone tool (macOS). As with `browser`, every call goes to the
Trek that started the session; the tools and their arguments are in `crates/trek-ipc/src/phone.rs`.
Trek answers `phone_elements` with Trek Driver's list of the screen as it is, and trek-mcp
(`src/phone.rs`) reads it into the same outline as `elements` and `sim_elements`, frames in
`phone_screenshot` pixels:

```text
Elements of the iPhone's screen. frame=x,y,width,height in phone_screenshot pixels (552x1200).
App: Settings (com.apple.Preferences)

- application "Settings" [id=com.apple.Preferences] [frame=0,0,552,1200]:
  - collection view [id=sidebar] [frame=0,0,552,1200]:
    - button "General" [ref=e2] [id=com.apple.settings.general] [frame=22,522,508,71]
    - switch "Airplane Mode" [ref=e3] [unchecked] [frame=22,594,508,71]
```

What the phone adds: the app in front by name and bundle id, and `[id=…]`, an element's
accessibility identifier (`outline::Ids`; `filter` and `phone_wait`'s `text` find it too). A secure
field is `[secure]` and never has a value. `phone_tap` by `ref` reads the screen again and taps the
element's centre only when `Refs::find` proves it the same one; `phone_wait` waits for `text`, or for
the element a `ref` names wherever on the screen it is (`Refs::has`).

## How Trek passes it to agents

Trek ships the `trek-mcp` binary next to the app executable and adds one server per enabled tool family.

### Claude Code

Write an MCP config file and pass it with `--mcp-config` when spawning `claude`:

```json
{
  "mcpServers": {
    "trek-computer": { "command": "/path/to/trek-mcp", "args": ["computer"] },
    "trek-simulator": { "command": "/path/to/trek-mcp", "args": ["simulator"] }
  }
}
```

```
claude --mcp-config /path/to/trek-mcp.json …
```

The tools then appear to the model as `mcp__trek-computer__screenshot`, `mcp__trek-simulator__sim_tap`, and
so on. Add them to `--allowedTools` (e.g. `mcp__trek-computer`) if the session should not prompt for each call.

### Codex

Codex reads MCP servers from the `mcp_servers` table of its config. Trek sets it per thread through the
thread config (the same shape as `~/.codex/config.toml`):

```toml
[mcp_servers.trek-computer]
command = "/path/to/trek-mcp"
args = ["computer"]

[mcp_servers.trek-simulator]
command = "/path/to/trek-mcp"
args = ["simulator"]
```

Over the app-server protocol this is the `config` object on `thread/start`:

```json
{ "mcp_servers": { "trek-computer": { "command": "/path/to/trek-mcp", "args": ["computer"] } } }
```

or, on the command line, `codex -c 'mcp_servers.trek-computer.command="/path/to/trek-mcp"' -c 'mcp_servers.trek-computer.args=["computer"]'`.

## Trying it by hand

```sh
cargo build -p trek-mcp
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_windows","arguments":{}}}' \
  | target/debug/trek-mcp computer
```

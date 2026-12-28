package dev.trek.mobile.demo

// The demo's longer texts, word for word as the iPhone's demo has them (ios/Trek/Demo): the
// visualizations thread, the transcript-parity thread, two answers written as agents write on the
// computer, and a crash report pasted whole.

/** One answer of each visualization type, as the computer's mock agent writes them, by type. */
internal val VIZ_GALLERY: List<String> = listOf(
    // bar
    """Build time is dominated by the app crate; the rest are small.

```trek-viz
{"version":1,"title":"Build time by crate","summary":"Clean release build, seconds per crate.","type":"bar","bars":[{"label":"trek-app","value":142},{"label":"trek-core","value":48},{"label":"trek-agents","value":31},{"label":"gpui-kit","value":96,"tone":"info"},{"label":"vendor/gpui-base","value":22,"tone":"neutral"}],"x_label":"seconds"}
```""",
    // line
    """Latency fell after Tuesday's deploy everywhere but the workers.

```trek-viz
{"version":1,"title":"p95 latency by service","summary":"Daily p95; the workers spike on Thursday.","type":"line","x_labels":["Mon","Tue","Wed","Thu","Fri","Sat","Sun"],"series":[{"label":"API","values":[212,205,168,171,160,158,152]},{"label":"Web","values":[248,240,201,196,190,184,181]},{"label":"Workers","values":[310,302,296,488,371,322,305]}],"area":true,"y_label":"p95","unit":"ms"}
```""",
    // donut
    """Most of the bundle is the editor.

```trek-viz
{"version":1,"title":"Where the bundle's bytes go","summary":"Release binary by component.","type":"donut","parts":[{"label":"Editor & LSP","value":18.4},{"label":"GPUI","value":12.1},{"label":"Tree-sitter grammars","value":9.6},{"label":"Agents","value":4.2},{"label":"Everything else","value":3.1,"tone":"neutral"}],"unit":"MB"}
```""",
    // stats
    """The week in four numbers.

```trek-viz
{"version":1,"title":"This week","summary":"Against last week.","type":"stats","tiles":[{"label":"Threads","value":"184","delta":"+22%","trend":[20,24,22,31,28,30,29],"tone":"positive"},{"label":"Tokens","value":"12.9M","delta":"+8%","trend":[1.6,1.9,1.7,2.1,1.8,2.0,1.8]},{"label":"Spend","value":"$41.20","delta":"-6%","tone":"positive"},{"label":"Failed turns","value":"3","delta":"+2","trend":[0,0,1,0,0,2,0],"tone":"negative"}]}
```""",
    // table
    """Three services need attention; workers most of all.

```trek-viz
{"version":1,"title":"Service health","summary":"Last 24 hours.","type":"table","columns":["Service","Requests","p95 (ms)","Errors","Owner"],"rows":[["API",1284000,152,0.02,"Platform"],["Web",842300,181,0.04,"Frontend"],{"cells":["Workers",96400,488,1.8,"Data"],"tone":"warning"},["Database",3120000,12,0,"Platform"],{"cells":["Search",44100,920,4.1,"Discovery"],"tone":"negative"}]}
```""",
    // heatmap
    """Incidents cluster on Thursday.

```trek-viz
{"version":1,"title":"Incidents by service and weekday","summary":"The worker queue peaks on Thursday.","type":"heatmap","x_labels":["Mon","Tue","Wed","Thu","Fri"],"y_labels":["API","Web","Workers","Database"],"values":[[1,0,1,1,0],[0,1,0,1,1],[1,2,2,7,3],[0,0,1,1,0]]}
```""",
    // treemap
    """Where the code lives.

```trek-viz
{"version":1,"title":"Lines of Rust by module","summary":"trek-app, by top-level module.","type":"treemap","items":[{"label":"workspace","weight":6400},{"label":"thread_view","weight":3900},{"label":"ide","weight":3600},{"label":"root","weight":2100},{"label":"settings_view","weight":1900},{"label":"remote","weight":1500},{"label":"composer","weight":1400},{"label":"panels","weight":1300},{"label":"sidebar","weight":900},{"label":"visualization","weight":1700,"tone":"info"},{"label":"md","weight":600},{"label":"shots","weight":850}]}
```""",
    // timeline
    """The plan fits the quarter with two weeks to spare.

```trek-viz
{"version":1,"title":"Q4 plan","summary":"Phases by team; GA lands in the first week of January.","type":"timeline","ticks":["Oct","Nov","Dec","Jan"],"events":[{"label":"Design review","start":"Oct","end":"Oct","lane":"Design","tone":"info"},{"label":"Prototype","start":"Oct","end":"Nov","lane":"Engineering"},{"label":"Hardening","start":"Dec","end":"Dec","lane":"Engineering","tone":"warning"},{"label":"Beta","start":"Nov","end":"Dec","lane":"Release","tone":"positive"},{"label":"GA","start":"Jan","lane":"Release","tone":"positive"}]}
```""",
    // flow
    """A message takes this path from the composer to the transcript.

```trek-viz
{"version":1,"title":"How a turn flows","summary":"From the composer to the agent and back, with the parts that can stop it.","type":"flow","nodes":[{"id":"composer","label":"Composer","detail":"text, images, mode","group":"App"},{"id":"workspace","label":"Workspace","detail":"routes the turn","group":"App","tone":"accent"},{"id":"session","label":"Agent session","detail":"ACP or direct","group":"Agents"},{"id":"permission","label":"Permission card","detail":"Supervised only","group":"App","tone":"warning"},{"id":"tools","label":"Tools","detail":"edits, commands","group":"Agents"},{"id":"transcript","label":"Transcript","detail":"streamed answer","group":"App","tone":"positive"}],"edges":[{"from":"composer","to":"workspace","label":"send"},{"from":"workspace","to":"session"},{"from":"session","to":"permission","label":"asks"},{"from":"session","to":"tools"},{"from":"permission","to":"tools","label":"allowed"},{"from":"tools","to":"transcript"},{"from":"session","to":"transcript","label":"answer"}]}
```""",
    // layers
    """Trek's stack, top to bottom.

```trek-viz
{"version":1,"title":"Trek's architecture","summary":"Each layer only calls the one beneath it.","type":"layers","layers":[{"label":"Views","detail":"GPUI windows, panels and the transcript","items":["Sidebar","Transcript","IDE","Settings"],"tone":"accent"},{"label":"Workspace","detail":"threads, routing, settings, the remote","items":["Router","Store","Remote"],"tone":"info"},{"label":"Agents","detail":"ACP and direct sessions behind one trait","items":["Claude","Codex","Mock"],"tone":"positive"},{"label":"Core","detail":"storage, transcripts, schemas","items":["SQLite","Paths","trek-viz"],"tone":"neutral"}]}
```""",
    // mockup
    """Two ways to show a release in the browser.

```trek-viz
{"version":1,"title":"Release dashboard","summary":"A browser view with a nav, a search field and the rollout status.","type":"mockup","nodes":[{"kind":"frame","device":"browser","text":"releases.internal","children":[{"kind":"nav","text":"Trek Ops","children":[{"kind":"text","text":"Deploys"},{"kind":"text","text":"Incidents"},{"kind":"avatar","text":"Ada Lovelace"}]},{"kind":"row","children":[{"kind":"card","text":"Rollout","children":[{"kind":"progress","text":"Canary to 100%","value":"64","tone":"info"},{"kind":"badge","text":"Healthy","tone":"positive"}]},{"kind":"card","text":"Search","children":[{"kind":"input","text":"Filter services"},{"kind":"toggle","text":"Only failing","value":"off"}]}]},{"kind":"image","text":"Latency chart","value":"wide"},{"kind":"row","children":[{"kind":"button","text":"Promote"},{"kind":"button","text":"Roll back","tone":"negative"}]}]}]}
```""",
)

/** A block with mistakes in it, as agents write them: it draws, and says what it couldn't. */
internal const val VIZ_MENDED = """Here are the build times, from a block with mistakes in it:

```trek-viz
{"version":1,"title":"Build time by crate","summary":"Clean release build, seconds per crate.","type":"bar","bars":[{"label":"trek-app","value":"142 s"},{"label":"trek-core","value":48},{"label":"trek-agents"}],"color":"ember",}
```

The app crate is still the slow one."""

/** An answer whose chart the demo streams in, a few characters at a time, as an agent writes it. */
internal const val VIZ_STREAMING = """Test time follows build time, except for the agents' integration suite.

```trek-viz
{"version":1,"title":"Test time by crate","summary":"Full test run on CI, seconds per crate.","type":"bar","bars":[{"label":"trek-app","value":214},{"label":"trek-agents","value":168,"tone":"warning"},{"label":"trek-core","value":71},{"label":"trek-remote","value":38},{"label":"gpui-kit","value":26,"tone":"info"}],"x_label":"seconds"}
```

The agents' suite spends most of its time waiting on mock sessions, so that's the one to look at."""

/** The visualizations thread's first answer: one of each type. */
internal val VIZ_ANSWER: String = "Here's one of each, so you can see how they draw.\n\n" + VIZ_GALLERY.joinToString("\n\n")

/** Text split the way a model streams it: short runs, ending at word breaks. */
internal fun streamTokens(text: String): List<String> {
    val out = mutableListOf<String>()
    val run = StringBuilder()
    for (c in text) {
        run.append(c)
        if ((c.isWhitespace() && run.length >= 3) || run.length >= 12) {
            out += run.toString()
            run.clear()
        }
    }
    if (run.isNotEmpty()) out += run.toString()
    return out
}

/** The command `t-background` left running: a dev server, started from its folder. */
internal const val DEV_COMMAND = "cd \"/Users/sam/Developer/Fieldnotes/web\" && npm run dev -- --port 5173"

/** `t-parity`'s first message: sent with consultants. */
internal const val PARITY_CONSULT = """Session lookups hit Postgres on every request. Cache them, and have Sol and Opus look over the design first.

<trek-consult style="advise" then="implement" with="codex/gpt-5.6-sol/high,claude-code/claude-opus-5-5/max">
Before you act on this, consult other models through Trek's `delegate_task` tool:

1. Call `delegate_task` for each consultant below…

If `delegate_task` isn't available to you, say so and stop.
</trek-consult>"""

/** `t-parity`'s last message: it asks for a restatement first. */
internal const val PARITY_RESTATE = """Then make the cache survive a restart.

<trek-restate>
Before you do anything else, restate in your own words and in plain English what you understand I'm asking for, and the problem underneath it. Read what you need to understand it, but don't change any files or start on the work, and don't hand it to anyone else yet. Then stop, and wait for me to confirm or correct you.
</trek-restate>"""

/** Sub-agents reporting back to `t-parity`. */
internal const val PARITY_WAKE = """[Trek] Sub-agent “Review the cache design” (GPT-5.6 Sol, task t-41) finished:

The design holds. Two things: key the cache on the session id **and** its rotation counter, or a rotated token reads a stale row; and bound it (an LRU of 10k entries is plenty for one node).

---

[Trek] Sub-agent “Find every session read” (Opus 5.5, task t-42) finished:

Seven reads, all through `SessionStore::get`, so one wrapper covers them."""

/** A thought in Markdown. */
internal const val PARITY_THOUGHT = """Two reviewers agree on the shape. What's left:

- key on `(session_id, rotation)` so a **rotated** token misses
- an LRU bound, `10_000` entries
- invalidate on logout

The store is behind `SessionStore::get`, so the cache wraps that one call."""

/** Code with its language. */
internal const val PARITY_ANSWER = """The cache wraps `SessionStore::get`, keyed on the session id and its rotation counter, so a rotated token never reads a stale row:

```rust
pub fn get(&self, id: SessionId, rotation: u32) -> Option<Session> {
    if let Some(hit) = self.cache.lock().get(&(id, rotation)) {
        return Some(hit.clone());
    }
    let row = self.db.session(id)?;
    self.cache.lock().put((id, rotation), row.clone());
    Some(row)
}
```

Logging out evicts the entry. Requests that read a session went from 3.1 ms to 0.4 ms at p50."""

/** A picture and a video, named in an answer. */
internal const val PARITY_SHOT = "The settings page after the change, as the app draws it:\n\n![Settings, after](docs/screens/settings-after.png)\n\nAnd the whole flow, recorded:\n\n[flow.mp4](docs/screens/flow.mp4)"

/**
 * The answer of `t-markdown`: the recap under its rule, a loose numbered list that starts above 1
 * with a nested bullet and a code block inside an item, a task list, a quote over several lines, a
 * four-backtick fence holding a three-backtick one, a picture straight after text, a link to
 * another thread.
 */
internal const val MARKDOWN_ANSWER = """---
**Done**
The session cache survives a restart: it's written to `cache/sessions.bin` on shutdown and read back on boot.

**Still to do**
Nothing.

**Found**
#128 is merged, so the old `SESSION_NO_CACHE` flag can go.

## What changed

Steps 1 and 2 were done in [Cache the session lookups](trek://thread/t-parity). The rest:

3. Write the cache on shutdown.

   - only entries read in the last hour
   - at most `10_000` of them
     - oldest dropped first

4. Read it back on boot, before the first request:

   ```rust
   let cache = SessionCache::load(&path).unwrap_or_default();
   ```

5. Drop an entry whose rotation counter moved.

Left for the release:

- [x] Tests for a rotated token
- [x] A cold-start benchmark
- [ ] A note in `CHANGELOG.md`

> A cold cache after a deploy sent every request to Postgres at once.
> p99 spiked for about a minute.
> Now the first requests after a boot are served from the file.

How the docs show the reload command:

````markdown
Reload the cache with:

```sh
trek cache reload
```
````

The settings page after the change:
![Settings, after](docs/screens/settings-after.png)"""

/**
 * An answer whose list items a phone once cut short with "…" (`t-wrap`): bold lead-ins, nested
 * bullets, a table, a picture, a long path.
 */
internal const val WRAP_ANSWER = """---

**Done**
- **Quick entry is merged** (PR #86). It passed the unit tests and the snapshot tests on iPhone, iPad and Apple Watch. Measured on the same walk before and after:

| From opening the app | Before | After |
|---|---|---|
| Screens to a blank note | 5 | 1 |
| Taps to a blank note | 7 | 1 |
| Taps to a saved sighting | 12 | 4 |
| Permission prompts on the way | one screen listing 4 | 0 |

![After: one tap to a blank note](/Users/sam/Library/Application Support/Fieldnotes/worktrees/fieldnotes-ios-quick-entry-in-one-tap/4b7d2c90-15ae-4f3b-9c68-a2e07d51f3c4/build/snapshots/iphone/after-02.png)

- **New note opens a blank page** with the keyboard up, in the notebook you used last. With no notebook made yet, a sheet offers to start one from a template, bring one in from a file, or keep the note loose until later. The full form is still there under More details.
- **Each permission is asked for when a note first needs it,** with a one-line reason. The rest of setup is a checklist in Settings › Get Started.
- **All six fixes from the beta feedback are now merged:**
  - larger text;
  - photos keeping their place in a note;
  - maps saved for offline use;
  - smoother scrolling with the photo memory fix;
  - Fieldnotes' own backup recovering from empty files;
  - quick entry.
- **Release notes for 2.3 are drafted**, in the same style as the last ones:
  `/Users/sam/Library/Application Support/Fieldnotes/worktrees/fieldnotes-ios-quick-entry-in-one-tap/docs/releases/notes-2.3.0.md`

**Still to do**
- **Release 2.3:** the full test run is going on main now. When it passes, I'll start the release build, which takes about 20 minutes, and won't push to main while it runs.
- **Your beta updates itself after that.** A short walk with location turned on would confirm the offline maps, which no one has tried away from a desk yet.

**Found**
- **Restoring a real backup was never run,** because it would have replaced your own notes. If `fieldnotes restore` asks which copy to keep, the app stops and offers "Choose in Files".
- **The "low contrast" fault on the New note button wasn't real.** Measured from the pixels, it was already 7.64:1, and it's 7.51:1 now. The change is its size: as wide as the card row and 44 px tall."""

/**
 * A log pasted whole: a message of a megabyte and more, with the underscores and
 * backticks that make Markdown cut it into thousands of runs.
 */
internal fun longLog(): String =
    "The tide table stops loading after the third harbour. Here is the whole log.\nTide table, one line a request\n\n" +
        (0 until 14_000).joinToString("\n") { i ->
            "${i % 60}   tides  ${"%08x".format(i * 2_654_435_761L % 0xFFFF_FFFFL)} __HARBOUR_${i % 97}__ asked_for_the_next_page_of_the_tide_table_and_waited `src/tides/harbour_list.rs:${i % 400}` _still_waiting_for_an_answer"
        }

/** The end of a demo background task's output; it grows a little each time it's read. */
internal object DemoTexts {
    fun backgroundOutput(task: String, tick: Int): String = when (task) {
        "bg-xcode" -> listOf(
            "Test Suite 'All tests' started at 2026-10-12 14:02:11.204.",
            "Test Suite 'FieldnotesTests.xctest' started at 2026-10-12 14:02:11.205.",
            "Test Suite 'OfflineBannerTests' started at 2026-10-12 14:02:11.205.",
            "Test Case '-[OfflineBannerTests testShowsWhenUnreachable]' passed (0.012 seconds).",
            "Test Case '-[OfflineBannerTests testQueuesSends]' passed (0.031 seconds).",
            "Test Case '-[OfflineBannerTests testFlushesInOrder]' passed (0.019 seconds).",
            "Test Suite 'OfflineBannerTests' passed at 2026-10-12 14:02:11.270.",
        ).joinToString("\n")
        "bg-dev" -> (listOf(
            "> fieldnotes-web@0.9.0 dev",
            "> vite --port 5173",
            "",
            "  VITE v7.1.4  ready in 284 ms",
            "",
            "  ➜  Local:   http://localhost:5173/",
            "  ➜  Proxy:   /api → http://localhost:8080",
            "[vite] page reload src/App.tsx",
        ) + (0 until minOf(tick, 8)).map { n -> if (n % 2 == 0) "GET /api/health 200 in ${3 + n % 3}ms" else "[vite] hmr update /src/routes/Home.tsx" })
            .joinToString("\n")
        else -> (listOf(
            "[Running 'cargo test -p trek-core']",
            "   Compiling trek-core v0.4.0 (~/code/trek/crates/trek-core)",
            "    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.42s",
            "     Running unittests src/lib.rs (target/debug/deps/trek_core-3f9a1c2d)",
            "",
            "running 214 tests",
            "test inbox::snoozed_thread_raises_its_hand_on_approval ... ok",
            "test inbox::snoozed_thread_raises_its_hand_on_failure ... ok",
            "test inbox::snoozed_thread_stays_down_while_working ... ok",
            "test limit::pause_resumes_at_reset ... ok",
        ) + (0 until minOf(tick, 6)).map { "test store::transcript_round_trip_$it ... ok" } +
            listOf("", "test result: ok. 214 passed; 0 failed; 0 ignored; finished in 1.84s", "[Finished running. Exit status: 0]"))
            .joinToString("\n")
    }
}

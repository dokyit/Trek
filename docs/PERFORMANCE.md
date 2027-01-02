# Performance on a Mac

What Trek costs on a Mac, measured, and the command that measures it again. Only what was run here
is reported: nothing below compares Trek with another app. Windows has its own numbers, and a longer
story of what was slow there: [PERF.md](PERF.md).

## Run it again

```sh
./bin/agent-cli perf                                 # everything (builds Trek first): about 25 minutes
./bin/agent-cli perf launch idle                     # some of it: launch idle working stream long checkpoint memory
./bin/agent-cli perf working long --long-items 25000 --long-cards 553 --long-sub-agents 30   # a thread that directs others
./bin/agent-cli perf working --working-size 1710x1073   # in a large window, which the graphics chip's share goes by
./bin/agent-cli perf memory --mem-idle-secs 540      # a session's memory, phase by phase, then left alone
./bin/agent-cli perf memory --mem-cases plain,blocker,long   # or one part at a time: what each adds, and what comes back
./bin/agent-cli perf idle --front                    # idle on screen too: a small window above yours for 20 s
./bin/agent-cli perf --bin <trek> --tools <folder>   # a Trek you built, and the perf_seed and perf_checkpoint examples
./bin/agent-cli perf --out dist/perf/mac.json        # the results as JSON too
```

It builds Trek in release mode with the `shots` feature, which the harness that drives it needs
(`cargo build --release -p trek-app --features shots`), and two examples of `trek-core`. Every run is the
isolated profile: a throwaway data folder, the mock agent only, nothing imported, nothing of yours read or
written, the window behind your others and never given the keyboard (`--front` puts it above them, still
without the keyboard). Thread histories come from `crates/trek-core/examples/perf_seed.rs`, written through
the store's own API.

## The numbers

Taken on 2026-11-05 on a MacBook Air (Mac17,4): Apple M5 with 10 cores (4 performance, 6 efficiency), 24 GB,
macOS 27.2, the built-in 60 Hz display, on its charger. Release build, `arm64`.

**The Mac wasn't idle.** It's the one Trek is developed on, and other builds came and went. Each measurement
started after nothing had compiled for 45 seconds, at a load average of 6 to 38 on 10 cores (the 1-minute figure
`uptime` gives), and a few overlapped a build that started later: the idle runs ended at a load of 167, the last
checkpoint run at 203. Launch times move most with load; memory and the process's own CPU much less.

| What | Result |
|---|---|
| Launch to the first frame, warm: no threads / 10 / 100 | 201 / 191 / 186 ms |
| Launch, cold, 100 threads | 559 ms from a volume mounted for the first time; 235 and 243 ms after remounting it |
| Memory while idle (footprint): no threads / 10 / 100 | 55 / 56 / 57 MB |
| …the same as RSS | 87 / 88 / 91 MB |
| …100 threads, the 1280×820 window drawn as it is in front | 80 MB (60 MB in the same pair of runs undrawn) |
| CPU while idle over 60 s, window behind others: no threads / 10 / 100 | 0.03 / 0.02 / 0.03 % of one core |
| …context switches | 13 / 6 / 6 a second |
| CPU while idle over 15–30 s, window on screen, 10 or 100 threads | 0.13 to 0.20 % of one core, 22 to 24 context switches a second |
| Streaming a two-minute answer, 100 threads: CPU | 16 to 24 % of one core in three runs; 21 to 42 % before the frames were paced (see "Streaming, measured again") |
| …RSS before, at its peak, a while after | 97, 160, 127 MB |
| …each frame's work on the main thread, p50 / p95 | 1.7 to 5.1 / 2.5 to 7.4 ms, 29 frames a second (57 unpaced) |
| Opening a thread of 10,000 items: history loaded / first frame of it | 136 / 157 ms (83 / 107 ms in an earlier run) |
| …RSS before opening it, open, after scrolling it | 139, 171, 183 MB |
| …scrolling it, a frame's work p50 / p95 | 3.3 / 5.1 ms, 300 frames, none missed |
| …a new answer streaming at its end, p50 / p95 | 5.4 / 8.2 ms |
| A turn's Git checkpoint, off the main thread: 500 files / this repo (4,727) / 100,000 files | 80 / 140–360 / 210 ms (520–740 ms the first time in a run) |
| …100,000 files whose times all changed | 2.7 s, 9.6 s the first time (the limit is 10 s) |

How each is taken:

- **Launch**: from spawning the executable to the main window's first frame painted, with the thread list in it
  (the store is read before the window opens). Warm: the median of five launches, after one that's thrown away.
  Launching an app through Launch Services, as a double click does, adds time this doesn't count. From `main`,
  about 40 ms goes to GPUI's platform setup, 70 ms to setting up the component kit and its highlighting, and 50 ms
  to the window and its first frame; Trek's store and workspace take a few milliseconds, 100 threads or none.
- **Cold launch**: Trek and its data on a volume of their own, unmounted and mounted again before each run, so none
  of their pages are in the file cache. It can't drop the system's libraries, nor the cache of the disk image under
  the volume (`purge` needs root), so a launch after a restart will take longer. The first run is also the first time
  macOS sees the file.
- **Memory**: `footprint` and `ps`, 25 seconds after launch. Footprint is what Activity Monitor calls Memory, the GPU's
  included; RSS also counts system libraries shared with every app. A window behind others isn't drawn after its first
  frame; "drawn as it is in front" keeps drawing it (`TREK_FORCE_ACTIVE`), which adds its surfaces and glyphs. An
  answer with code in it grows the glyph cache further.
- **Idle CPU**: the process's CPU time from `ps` over 60 seconds, as a share of one core, and its context switches from
  `top`. The window is behind others, where macOS stops its display link, and the harness looks for commands every
  5 seconds.
- **Idle on screen**: 15 to 30 seconds with a 640×420 window above the others, not active. The harness looks for commands every
  300 ms here, about 18 of those context switches a second.
- **Streaming**: `mock:stream` for two minutes in the thread on screen, a token every 14 ms (about 70 a second, a fast
  model's pace). Frames are drawn as if the window were in front (`TREK_FORCE_ACTIVE`). CPU is over the stream; RSS
  peaks are from a sample every 5 seconds. A frame is timed from render to the end of paint (`crates/trek-perf`). Nearly
  all of this CPU is drawing: with the window hidden, which draws nothing, the same stream costs 0.8 %. It moves with
  the machine's load more than anything here: the same build measured 21 % with nothing else running and 42 % beside
  other builds, its frames taking 1.6 ms or 5 ms (the work landing on efficiency cores, at lower clocks). Compare builds
  in pairs, run one after the other.
- **Long thread**: 10,000 items, as turns of a prompt, a thought, a tool call with 30 lines of output, a markdown answer
  and an end. Scrolling is 100 px a frame for 300 frames, each timed to its paint.
- **Checkpoint**: `crates/trek-core/examples/perf_checkpoint.rs` takes the same snapshot a turn does, five times. "This
  repo" is a clone of Trek's own repository; 100,000 files is one made for it, 800 bytes a file.

## What changed

The same measurements before and after. "Before" is the code before this work with only the measuring hooks added.

| What | Before | After |
|---|---|---|
| First token after a message, this repo (median of 5) | 190 ms (179–231) | 122 ms (119–123) |
| …in a repo of 100,000 files | 602 ms (263–783) | 122 ms (111–127) |
| …the same repo after every file's time changed | 2.8 s (2.1–3.0) | 135 ms (122–141) |
| Idle on screen, 10 or 100 threads: CPU (runs of 15–30 s) | 0.40 to 0.73 % of one core | 0.13 to 0.20 % |
| …context switches | 143 to 157 a second | 22 to 24 a second |

The first token is the mock agent's, which has no model to wait for and answers at once: what's left is how long the
message waited. 100 ms of it is a wait that's meant (below), and the rest is the session and the harness.

**A message waited for its Git checkpoint.** A turn starts with a snapshot of the files so a rewind can put them back
(`crates/trek-core/src/checkpoint.rs`), and the message was held until the snapshot was done, up to the snapshot's limit of
10 seconds. That's the trap that made Zed remove its per-message checkpoints and Conductor make its own non-blocking. Now a
message waits for its checkpoint at most 100 ms (`CHECKPOINT_WAIT` in `crates/trek-app/src/workspace.rs`), and a
checkpoint that needs longer goes on being taken while the agent works. A small repository's is done within the wait (500
files: 80 ms), so the agent starts from exactly the files the checkpoint holds. Restoring files is different: a message
still waits for that in full, since a turn mustn't start before the files are back.

The price: in a repository whose snapshot outlasts the wait, the snapshot may read a file after the agent changed it. That
change then counts as the files before the turn, and a rewind of the turn leaves that file as it is. For that the agent has to
answer and edit a file inside the snapshot's time, which here is a few hundred milliseconds; it's more likely only where a
snapshot takes seconds (every file's time changed, as above, or far more files), up to the 10-second limit, past which a turn
goes without one.

**An idle window on screen woke the CPU 60 times a second.** While a window can be seen, GPUI's display link ticks at the
display's rate whether there's anything to draw or not. Now a window with nothing to draw for 250 ms stops listening to it,
and starts again when GPUI wants a frame (`FRAMES_IDLE_LIMIT` and `frame_waker` in `vendor/gpui-pre-macos/src/window.rs`). The
first frame after a pause is asked for at once, not at the next tick, so input isn't painted any later. After 2 seconds still, one
wheel step was painted in 1.8 to 16 ms (median 3 ms) against 2.5 to 45 ms (median 27) with the link always on, and one key in 1.5
to 3.3 ms against 2.3 to 9.9; none went unpainted. (Those runs were at a load of 200 to 300. With the link ticking, a frame waits
for the next tick.) The CPU numbers in the table are from `ps`, which counts in steps of 10 ms: over 20 seconds, 0.05 % is one
step. A run where the window turned out not to be seen (another Space, a locked screen) shows the "after" numbers whatever the
build, so each "before" run was paired with an "after" one, and only pairs whose "before" ticked count.

**Tried, and not kept**: applying a streamed answer's text 30 times a second instead of 60. Frames went from 57 to 45 a second
(the working bar's own frames fill in), and CPU didn't move outside the spread between runs. What did work later is pacing every
frame the turn brings, not the text alone ("Streaming, measured again", below).

## Streaming, measured again

A benchmark on 2026-11-27 measured streaming at 42 % of a core where the table had said 21 to 25 %. It wasn't a slower
build: the commit those numbers came from (a7ab378f), built and run again on 2026-11-28, measured 18, 32 and 43 %,
and the build of that day 21 to 44 %, at the same 57 frames a second. The spread is the machine's load (above). A
profile of the stream put 93 % of the busy time on the main thread, nearly all of it drawing the window: the
transcript's rows laid out again (60 % of a frame) and painted, with no one part of it standing out.

So the fix is fewer frames, not cheaper ones. Text was applied up to 60 times a second, and the fade-in, the working
bar and the transcript's own ticker each asked for frames between those, so nearly every tick of the display drew.
Now a running turn asks its window to pace the frames it brings to one every 30 ms (`Window::pace_frames`, in
`vendor/gpui-pre/src/window.rs`; `TURN_FRAME_PACE` in `crates/trek-app/src/thread_view.rs`): every second tick of a
60 Hz display. Input in the last half second lifts it, so scrolling or typing while an answer streams is drawn at
once, as before. The text reads the same: it arrives in words, not pixels.

Pairs of runs, one build after the other, `./bin/agent-cli perf stream`:

| Run | Load | Paced: CPU, frames in 3 s | Before: CPU, frames in 3 s |
|---|---|---|---|
| 1 | 25 / 19 | 23.4 %, 86 | 41.3 %, 172 |
| 2 | 26 / 27 | 23.5 %, 86 | 41.8 %, 170 |
| 3 | 21 / 9 | 15.8 %, 86 | 20.7 %, 172 |

## An agent at work in silence

An agent thinks, or waits on a build, for minutes at a time, and all that moves is a hiker, a shimmer, a spinner and
a clock. On 2026-12-14 that cost more than anything else Trek did: a quarter of a core in the longest thread here
(25,583 items, 553 pull request cards, 30 sub-agents), for as long as any agent worked. Three causes, one after
another:

- **Looked up again for every frame.** The composer's chip and the title bar want the thread's latest pull request
  card, and read every card's JSON to find it, twice a frame. A long thread now keeps where Trek's own rows are
  (`Transcript::own_rows`), and they are read from the end, up to the one that's wanted.
- **A clock nobody needed.** The transcript was drawn 16 times a second while a turn ran, for a timeline of the
  agent's thinking that had since been removed. What's on screen now says how often it changes (`RowContext::redraw_every`
  in `thread_view.rs`): a time that counts, a sub-agent's steps. With none of those in sight it isn't drawn at all.
- **The window built again to move a hiker.** GPUI moves something by notifying its view, and that has every view
  around it built, laid out and painted again: 2 to 4 ms, for a few pixels. `Window::paint_live`
  (`vendor/gpui-pre/src/window/live.rs`) keeps what moves steadily with the frame, and paints it again by itself over the
  rest as that was last drawn: about 0.1 ms of the main thread. The hiker, the shimmers, the sub-agents' dots and
  every spinner (the kit's too) are painted so. Out of sight, or in a window nobody sees, they stop.

Pairs of runs on 2026-12-14, one build after the other, at a load of 3 to 5 (`perf working`, then `perf long`, with the
sizes above):

| What | Before | Now |
|---|---|---|
| Silent turn, long thread: CPU, % of one core | 23.4, 24.0, 23.7 | 3.6, 3.5, 3.4 |
| …the main thread's share of the time | 24 % | 1.3 % |
| …times the window was built in 3 s | 71 | 6 |
| Silent turn, short thread: CPU | 6.9, 5.8, 6.0 | 2.2, 2.4, 2.4 |
| Scrolling the long thread, a frame's work p50 / p95 | 8.9 / 10.0, 8.6 / 9.8 ms | 2.2 / 3.3, 2.3 / 3.5 ms |
| An answer streaming at its end, p50 / p95 | 8.9 / 9.7, 8.7 / 9.6 ms | 2.9 / 3.8, 3.0 / 3.9 ms |
| Opening it, to its first frame | 148, 147 ms | 138, 139 ms |
| An answer streaming in a short thread: CPU | 13.5, 12.5 % | 12.2, 12.3 % |

The six that are left are the clocks: the bar's and the sidebar's, once a second each.

**The longest freezes weren't drawing.** Four of ten freeze reports from one Mac, 11 to 16 seconds each, were the window's
thread reading a project's `.git/config` for the project list, from a folder whose files iCloud had taken off the
disk: macOS downloads the file before the read returns. The list now says what it can without reading such a file
(`trek_core::repo_facts`), and the rest is read on a background thread. The 53 projects there, three of them only in
iCloud, take 8 ms, and the three stay where they are.

### The graphics chip

The numbers above are the processor's. The GPU drew the whole window again for each of those small frames, so what a
working agent cost it went by the window's size and by how often the briskest thing on screen moves: the hiker 16 times a
second, the ring in a chip that waits for checks 30, the kit's spinner 60. And each run of vector paths (that ring is one)
has a render pass of its own the size of the window, 4x multisampled, and the window's own pass stored and loaded again
around it.

Now the renderer keeps the picture of what stands still, as a texture of the window's size. A frame that only moves
something is given the pieces of the window it moved in (`ScenePatches`, `vendor/gpui-pre/src/scene/patches.rs`), draws
those, paths and all, in a small texture, and copies the picture and then the pieces to the screen in one pass
(`MetalRenderer::draw_patched`). The picture is drawn again when a view changes, and let go of a second after the last
frame. It's a texture of our own because Metal doesn't say what a layer's drawable holds when it comes round again.
The window is still drawn whole when the pieces come to more than half of it, and when a path filled with a gradient
is only partly in one. Windows and Linux draw the whole window, as before.

Taken on 2026-12-26 on the same MacBook Air, one build after the other, two samples of 3 s each, at a load of 11 to 33 and
with a game drawing beside them (a fifth to a third of the GPU's time):

| Trek's share of the GPU's time | Before | Now |
|---|---|---|
| One thread working, 1280 x 820 | 3.9, 3.8 % | 1.8, 1.7 % |
| One thread working, 1710 x 1073 | 6.6, 6.1 % | 3.5, 2.2 % |
| Five working | 5.3, 5.3 % | 3.9, 2.8 % |
| …and a pull request waiting for checks (30 frames a second) | 12.5, 12.9 % | 5.6, 5.5 % |
| …at 1280 x 820 | 9.3, 10.3 % | 4.5, 3.5 % |
| Nothing working | 0 % | 0 % |

What's left is mostly the copy of the window, which still goes by its size, and the two frames a second the clocks have
drawn whole. The processor's share is the same (3.2 and 3.3 % before, 3.2 and 3.2 % now). The kept picture is memory while
something moves: Trek's footprint was about 20 MB larger at 1280 x 820 and up to 35 MB at 1710 x 1073.

`perf working` says the GPU's share beside the processor's. It's the time the GPU worked for Trek, from the driver's own
count, at whatever clock it ran: compare two builds under the same load and at the same window size (`--working-size`).
It keeps App Nap off the Trek it measures. An app that isn't in front has its timers held back some 90 ms, so what
moves by itself moved 7 times a second there and 16 or 30 in the window someone works in, and the GPU's share was
that much too small.

## Memory over a session

Idle memory says what Trek costs before it's used. This says what a long session leaves behind:
`./bin/agent-cli perf memory` seeds a profile (`perf_seed`'s `SEED_HEAVY`, `SEED_IMAGE_THREADS`
and `SEED_ARTIFACTS`), opens Trek on a display of its own (`TREK_TEST_DISPLAY`, so macOS draws it
and pictures reach the GPU), and after each step notes `footprint` with its largest parts, and
what Trek itself holds (`perf mem`: transcripts, parsed answers, shaped text, pictures):

- eight threads of 200 items each, their answers 24 KB of prose, lists, tables and code
  blocks, every tenth 120 KB (11 MB of transcript in all): opened, then each read from the end
  up 270,000 px and back, a screenful a frame;
- three threads of screenshots, 45 pictures of the sizes screens make them (3000×2000,
  2880×1800, 3024×1964, 1920×1200, 1280×800: 702 MB decoded), two attached to each message and
  one in each answer: opened, then read the same way;
- a thread of four live pages;
- round all eleven three times, as someone going between them does;
- an answer streamed for a minute; then a new thread on screen and nothing else, for 25 seconds
  and for nine minutes more.

Taken on 2026-11-11 on the same MacBook Air, at a load of 21 to 93 (other builds). "Before" is
0.4.48 with only the measuring hooks added. "After" was run three times (the first two before
the hold on a left thread's shaped text and its five-minute end were added, which change nothing
kept while threads are read), and where the runs differ by more than a few MB the range is
given. They differ because `footprint` counts memory the allocator has been handed back and
hasn't yet returned to macOS: what Trek held (the counts) was the same each time.

| What | Before | After |
|---|---|---|
| Launch, 23 threads in the sidebar, the window drawn | 95 MB | 94 MB |
| Eight long threads opened | 145 MB | 145 MB |
| …and read through | 2,073 MB | 184 to 263 MB |
| Three threads of screenshots opened | 2,354 MB | 245 to 326 MB |
| …and read through | 3,630 MB | 317 to 422 MB |
| Round the threads three times | 3,633 MB | 267 to 417 MB |
| A one-minute answer streamed | 3,665 MB | 296 to 446 MB |
| Nothing on screen but a new thread, 25 s on | 3,656 MB | 286 to 436 MB |
| …nine minutes on | 3,625 MB | 186 to 242 MB |
| A thread shown again, of those gone round: until its frame is painted (median / p95) | 12.3 / 35.3 ms | 12.5 / 33.3 ms |
| Scrolling back up a thread of screenshots: a frame's work, p50 / p95 | 1.5 / 2.3 ms | 1.2 to 2.2 / 1.8 to 5.6 ms |

(The thread-shown-again row is from the two builds taking turns on a quiet Mac, 84 switches each,
at a load of 4 to 9: the stress's own figure moves with whatever else the Mac is doing, 5.6 / 14.5
ms before in one run and 35 / 50 ms in another, 7.7 to 17.9 / 17 to 43 ms after. "Before" was
left alone for the nine minutes in that second run, which had reached 3,641 MB where the first
reached 3,656.)
macOS had most of the 3.6 GB compressed or swapped by the end (161 MB of it resident), which is
the cost a user meets: a Mac short of memory because of a chat window.

**Where it was**, largest first:

- **Parsed answers: 1,470 MB.** An answer is drawn from a parsed document (`TextViewState`), and
  a document weighs about 150 bytes for each byte of its source: the text again as it's drawn,
  the blocks, and for code a style for every highlighted token (a 5 KB code block's styles are
  165 KB). The transcript kept the last 400 documents of the thread on screen and of each of
  twelve threads left, whatever they held: 2,137 documents of 9.6 MB of answers here.
- **Pictures: 1,550 MB.** `img(path)` decodes a file at its full size, 24 MB for a 3000×2000
  screenshot however small it's drawn, GPUI keeps the result for the run, and each one drawn has
  a texture as big. 45 pictures: 812 MB of heap and 738 MB of textures.
- **Shaped text: 450 MB.** The component kit keeps each paragraph's text as shaped (its lines,
  glyphs and a run per highlighted token) for the next frame's element of the same text. It kept
  it for as long as the paragraph's document lived, drawn or not: everything ever scrolled past.
- **Transcripts: 27 MB** for the 11 MB of text in the eight long threads, kept for every thread
  opened since launch.
- **Snapshots of live pages** weren't made in this run (a page's view is only made in a window
  that's in front, which a measurement never is). By their size: 5 MB for a card of the default
  height at 2×, 10 MB for the tallest, and the last 24 were kept whatever their size, up to 243 MB.

**What changed.** Each of these is now kept by what it weighs, the least recently used going
first, with a most for any one entry (`crates/trek-app/src/budget.rs`):

- Shaped text is let go of when no frame takes it back within two to three seconds of drawing
  (`RETAINED_IDLE` in `vendor/gpui-base/src/text/inline.rs`, a patch to the kit), and what a
  window drew last, once a minute. A thread left keeps what it was showing for five minutes
  (`hold_layouts`), so going back and forth doesn't shape it again.
- Parsed answers: 48 MiB for the thread on screen, reckoned at 150 bytes a byte of source
  (`MD_BUDGET` in `thread_view.rs`): some seventy parts of long answers with their code, several
  hundred short ones. A thread left keeps the documents it was showing, and all the threads left
  keep 24 MiB between them (`PARKED_BUDGET`), the ones left longest ago giving theirs up first.
- Pictures are decoded into copies the size they're drawn (`crates/trek-app/src/pictures.rs`):
  at most 2.4 MB for one in an answer (960×640), a third of a megabyte for a tile. 64 MiB of
  copies are kept, and those of a thread no longer shown go five to eight minutes after it left
  the screen. The viewer reads the whole picture when it opens, over the small copy, and lets go
  of it as it closes.
- Snapshots of live pages: 64 MiB, the last six of the tallest or thirteen of the usual.
- On the iPhone, the caches of parsed Markdown were counts too (3,000 to 6,000 entries, all
  dropped at once past that), keyed by the whole text, so an answer streaming in left an entry for
  every length it had on the way; and the image cache counted a picture's file size, a tenth to
  a thirtieth of what it takes decoded. They're kept by cost now, a streaming text replaces its
  shorter self, and a picture costs its pixels (`ios/Trek/Model/ByteLRU.swift`). Checked by the
  app's tests in a simulator; no memory was measured on a phone.

**What it costs.** Where something was always there before, it is now sometimes made again:

- Scrolled more than about thirty screens back in a thread of long answers, a row's answer is
  parsed again as it comes into view, as it was the first time (before: past 400 answers).
- A picture last drawn more than 64 MiB of pictures ago, or in a thread left more than five
  minutes ago, is read again when it's next on screen: its box is empty for the tenth of a
  second that takes. Nothing was read again in this run.
- A picture opened in the viewer is its small copy for the moment the whole one takes to read
  (it was already in memory before).
- Text shaped again when it comes back into view costs a few milliseconds of a frame. A thread
  shown again was 3 to 5 ms slower at the median (5.0 ms against 8.4 to 9.8, the builds taking
  turns) until it kept what it was showing for five minutes; with that it's as it was, and a
  thread left for longer pays those milliseconds once.

**Transcripts at rest.** The run above holds 27 MB of transcripts, which didn't pay for unloading
any. Very long threads do: one of 38,000 rows (37 MB of text) adds 67 MB when it's opened, in small
blocks that show as "Malloc Small", and every thread opened, sent to or resumed used to keep its own
until Trek quit. Now one that nothing has needed for ten minutes goes, the one left longest ago
first, while those at rest hold more than 20,000 rows between them
(`crates/trek-app/src/workspace/idle_transcripts.rs`): off screen in every window and tab, with no
session, turn, question, queue, sub-agent, git job, followed card or phone on it, and with every row
saved. Its `LiveThread` stays with `loaded` false, so what reads transcripts treats it as a thread
not opened yet; opened again it's read from the store, at the place it was left and with the same
rows open. Threads under 1,000 rows always stay, so a usual day unloads nothing.

SQLite keeps pages too, up to 64 MB for each of the store's two connections, filled by indexing at
launch, by Basecamp's first read of everything ten seconds later and by reading long threads. It
gives them back after each of those, and with the transcripts. (A Trek built together with the perf
examples has `test-support` on and skips that first read: for a large store's numbers, build
`-p trek-app --bin trek --features shots` alone.)

**The ad blocker's builds.** Trek's own blocker is built when it's turned on, at launch and when its
lists are fetched again. A build parses every filter twice (Trek's engine, and WebKit's rules as
JSON; on Windows the engine alone): hundreds of megabytes for a few seconds. All of it was freed, and `footprint` went up anyway:
the allocator keeps large blocks it's handed back ("Malloc Large (empty)"), and each build found
other gaps. Five builds took a new Trek from 66 MB to 2.5 GB, with 95 MB of it in use. Now a build is
made by a helper process, Trek's own executable started again
(`crates/trek-app/src/panels/browser_adblock/build.rs`), which leaves the engine and the rules in
files that Trek maps; and nothing is made while the lists, the user's filters and the engine are the
same as last time, a restart included. `tests/blocker_memory.rs` counts the bytes; `perf memory
--mem-cases plain,blocker --mem-builds 4` shows it in the app.

On Windows the engine is in Trek's private memory while the blocker is on: 127 MB off, 181 MB on,
127 MB off again (three rounds of the isolated app, 2026-12-27, 489,076 network filters). It answers
each request on the views' thread before it's sent: 0.7 ms at the median, 2.9 ms at the 99th
percentile, on a PC that was building something else; 39 to 80 ms in all over a visit to forbes.com, whose
load went from 2.5 s to 0.5 s. The Browser's state (`blocker.page.request_us`) has a page's own.

## Dictation

Taken on 2026-12-21 on the same Mac at a load average of 6 to 16 ("after" again on 2026-12-22, at 35 to 110), with 115 recordings: 43 openly licensed ones
of people reading and talking, and 72 lines spoken by the system's voices (accents, noise, speed, hesitation,
corrections, file and function names, spoken commands). "Before" is `SFSpeechRecognizer` as Trek used it;
"after" is what `dictate_bench` runs: the helper, `fuse.rs` and `written.rs`. No microphone was opened, so how
long the microphone itself takes to start isn't in here.

| What | Before | After |
|---|---|---|
| Words wrong, people | 14.6 % | 6.7 % |
| Words wrong, spoken lines against what was meant | 19.2 % | 4.7 % |
| Names written as the project does (36) | 12 | 34 |
| Lines exactly as meant (72) | 3 | 47 |
| First words after speech starts, median / 90th percentile | 0.74 / 0.97 s | 0.74 / 0.99 s |
| ✓ to the final text, median / 90th percentile | 0.03 / 0.13 s | 0.09 / 0.21 s |

The first words come no sooner: Apple's recognizers wait about as long for their first guess, old and new. The
helper is started when the pointer reaches the mic (0.3 to 0.9 s) and sound from the first moment is kept for it.

```sh
script/cargo-locked build --release -p trek-dictate --example dictate_bench
<target>/release/examples/dictate_bench <cases.json> <names.txt> <out.jsonl>   # trek-dictate-helper beside it
```

### Whisper, on Windows and Linux

Taken on 2027-01-01 with the Whisper that Trek runs there, its own passes built for the same Mac (a PC's times differ; the words
don't). Beside the 115 recordings: 131 of nobody speaking (rooms, streets, fans, keys, coughs), 121 takes in eight languages, and 308
short, quiet, noisy or tightly cut ones. "Before" took whatever was louder than the room for speech and kept the first guess at the
language after 2 s; "after" is `local/voice.rs` and `Language` in `local/transcript.rs`.

| What | Before | After |
|---|---|---|
| Text made up with nobody speaking (131) | 111 | 8 |
| Takes in the wrong language (121, none in English) | 28 | 3 |
| Words wrong in those takes | 41.0 % | 23.9 % |
| Single short words that came back empty (60) | 4 | 3 |
| Words wrong, people | 13.6 % | 11.5 % (too few to call a difference) |
| Words wrong, spoken lines against what was meant | 6.9 % | 6.9 % |
| Names written as the project does (36) | 26 | 26 |
| First words after speech starts, median / 90th percentile | 1.69 / 2.12 s | 1.77 / 2.56 s |
| ✓ to the final text, median / 90th percentile | 0.73 / 1.09 s | 0.75 / 1.35 s |

First words are from 60 of the 115, live, both versions in turns at a load average of 9 to 42. The wait after ✓ is the live one from before
plus what was added, reckoned on a modelled clock: 20 of 115 takes wait longer, for a guess at the language still being made at ✓ or, where
none was sure, for one more; at most about 0.7 s.

A guess at the language costs about 0.7 s here, a pass of the encoder over its whole window, and most short takes need one. A window of
10 or 15 s is quicker and is sure of the wrong language for some short commands, so the whole one stays. The voice detector costs
about 3 ms for each second of sound.

## Reopening an idle session

To give memory back, Trek ends an agent's process after 90 seconds of quiet and starts it again, on the same session, with
the next message (`crates/trek-app/src/idle_sessions.rs`). The first token of a message to a reopened session takes about
twice as long as one to a session that is still running. This is where that time goes, measured with real Claude Code
(2.1.353, Opus 5.5) on the machine Trek is built on, which was busy with other builds: load averages from 13 to 56 on 10
cores, so absolute times are worse than a quiet machine's.

```sh
cargo run -p trek-agents --example reopen_latency -- 5 --model claude-opus-5-5
cargo run -p trek-agents --example reopen_latency -- 5 --trek-mcp <path to the trek-mcp binary>   # with Trek's tool servers
```

It starts a session, sends a message, sends another while the process lives, ends the process as the idle stop does, and
then sends a message to a new process on the same session (`--resume`), once at once and once after the process has had
8 seconds to start. The time is from sending the message to the first streamed text. The example uses real Claude Code on
the login of whoever runs it: four one-word turns a round.

| First text after a message, median of 5 (range) | ms |
|---|---|
| To the live session | 867 (740–1,023) |
| To a reopened session, sent as soon as it starts | 1,375 (1,282–2,229) |
| To a reopened session started 8 s before | 781 (595–884) |

In the app (isolated build, composer, `TREK_PERF=1`; each "reopened" followed 105 s of quiet) the live session answered in
a median 806 ms (665–1,019, 5 messages) and the reopened one in 1,518 ms (1,278–1,842, 3 messages), a new session in
2,290 ms (1). The reopened time
is the live time plus the time Claude Code takes to start and read the session back, 0.5 to 0.8 s here, and it is spent
before the message is read: the `Started` event of a reopened session came 460 to 1,150 ms after the message, against
under 100 ms for a live one. Once the process is up, a reopened session answers as fast as a live one.

The example, which has none of Trek's own work around the process, shows the same half second (it starts a session with
low effort; the app uses high). So little of the wait is Trek's: what it does before the process starts (the folder, the
tool servers' settings, the transcript log) is not visible in these runs, and six of Trek's tool servers made no
difference beyond the noise (the session was up 230 to 1,120 ms after the message with them, 450 to 900 without, on Haiku
under load). Starting the process when the user begins to type (`Workspace::warm_thread`, from the composer
once two characters are typed, except in a slash command or an edit) takes it out of the wait for anyone who types
for as long as the process takes to start, 0.5 to 1.2 s here, before sending (a test,
`typing_keeps_a_session_and_starts_one_that_went` in `crates/trek-app/tests/lifecycle.rs`, holds that). A message that
arrives with no typing before it (a pasted one, a bot's) still pays it; the first dictated words count as typing. Memory at rest is what the idle stop
is for, so a process is not kept for a thread that has only been looked at.

An earlier benchmark with real Claude Code saw a median 6.6 s to the first token after a reopen against 3.1 s for a live
session. These runs did not reach those times, live or reopened; the ratio, 1.6 here and 1.9 in the app, is close to
their 2.1. The size of the
difference depends on how long the Claude Code process takes to start on the machine, which a busy one stretches.

## Ready before Send

What stands between Return and an answer's first word, measured on 31 Dec 2026 for each kind of agent (an M5 with 24 GB,
busy with other builds), and what's done about it while the message is still being typed:

```sh
python3 script/perf/stand_in.py &      # a hosted provider's stand-in: 70 ms to connect, 20 ms there and back, 300 ms to think
cargo run --release -p trek-agents --example first_word -- http://127.0.0.1:9911/v1 --model stand-in
cargo run --release -p trek-agents --example first_word -- claude --rounds 2      # real turns, on your own plan
```

In the app (`perf firstword`), `shown` is the first frame with the message in it, `turn` the turn's start and `ms` the frame
with the answer's first word; the stand-in prints when each request reached it, by the same clock.

| Return to the first word | Before | Now |
|---|---|---|
| Claude Code, a chat in no project (Haiku 4.5, 2 runs) | 2,425 ms (2,254–2,595) | 1,071 ms (991–1,151) |
| Codex, the same (2 runs) | 4,269 ms (3,610–4,927) | 3,809 ms (3,507–4,110) |
| GitHub Copilot over ACP, the same (1 run) | 7,764 ms | 3,274 ms |
| A hosted provider, first message (stand-in; before 3 runs, now 5) | 433 ms (428–681) | 328 ms (326–331) |
| Ollama, model not in memory (qwen2.5-coder 1.5B, 3 runs) | 3,013 ms (2,921–3,106) | 65 ms (49–611) |
| Apple Intelligence, unused for 100 s (its framework on the Mac, 3 runs) | 1,702 ms (1,630–1,959) | 610 ms (465–676) |

The first three are one session started with the message against one started 3 s before it: what a chat in no project, a
thread on another computer and one typed in on a phone now get. With Apple's model still in memory its `prewarm` gains
nothing that shows: 756 to 2,285 ms without and 1,156 to 1,249 ms with it, in the iPhone simulator.

In the app, with the stand-in (two runs of five, median of each):

| | Message on screen | Request sent |
|---|---|---|
| A new chat | 37 and 46 → 5 and 8 ms | 102 and 126 → 38 and 72 ms |
| The next message in a thread | 6 and 7 → 4 and 6 ms | 69 and 78 → 37 and 64 ms |
| A new thread in a project | 14 and 16 → 5 and 7 ms | 116 and 124 → 108 and 110 ms |
| A new thread in a worktree (10,868 files) | 62 and 66 → 32 and 56 ms | 2,713 and 2,821 → 1,052 and 1,467 ms |

Trek held 130 and 141 MB after them, against 124 and 127, and used 3.9 and 5.0 s of processor time, against 5.8 and 6.8.

- **An agent with a process** (Claude Code, Codex, ACP) is started once two letters are typed, as before for a thread or a
  project's draft; now for a chat in no project too (its folder is made then, and taken away if the message never goes),
  and for a thread on another computer or typed in on a phone (`typing`, docs/MOBILE.md).
- **A hosted provider** has its session (key, project notes, branch) and its connection ready
  (`crates/trek-agents/src/direct/head_start.rs`): a `HEAD` with no key and no words. Endpoints the user added hear
  nothing before Send: reaching one can start a machine they pay for.
- **Ollama** has the model in memory and Trek's system prompt and tools read. It uses the memory the message would, up to
  five minutes sooner than it would have, and is let go of by Ollama as ever.
- **A new worktree** is checked out by up to eight processes at once (`checkout.workers`), where git uses one.
- **Not made sooner:** a worktree itself (it runs the project's hooks and adds a branch: an effect before Send), an agent
  in a worktree that isn't there yet (it would miss the project's files), LM Studio and llama.cpp (what's behind their
  address isn't known), and the 100 ms a turn in a repository may wait for its checkpoint (what Undo goes back to).

## What didn't need changing

- **Idle timers.** A hidden Trek has nothing that ticks for nothing: in 20 seconds of `sample` its threads spent nearly all their
  time waiting, and its timers are a minute apart (the sidebar's clock, housekeeping) but for one that asks the system every
  2 seconds about reduced motion. The freeze watch (`trek_logging::freeze`) adds nothing to that: its thread waits for the
  main run loop's next pass while the loop is idle, and looks once a second only while it's working.
- **Long threads.** Older messages aren't loaded lazily: the whole history is read when a thread opens, off the main thread, and kept
  in memory, while rows are laid out only as they come on screen. At 10,000 items that's the time and memory above, so paging the
  history in wouldn't pay for itself yet. Items with much larger tool output than these cost more memory.

## Not measured

- **A real Intel Mac.** Below, the Intel build runs under Rosetta here, which says little about speed or an Intel GPU.
- **The window active.** A measurement must never take the keyboard, so the window is never frontmost. Active, its animations
  aren't capped at the 30 frames a second of an inactive window, and a focused field's caret blinks.
- **Real agents.** Only the mock, which costs nothing to run. A real agent's own process comes on top.
- **Hours of use.** The longest stream here is two minutes, and the memory run above is twenty
  minutes of a session's worth of threads, not a day.
- **Memory on Windows, or on an iPhone.** The same code bounds the same caches there; the Windows
  growth in [PERF.md](PERF.md) has to be measured again on that laptop.
- **Notes.** A note's pictures are still decoded whole and kept for the run (`note_images.rs`).

## Intel, under Rosetta

The Intel build (`docs/RELEASING.md`, "Intel Macs") on this Mac under Rosetta, at a load of 18 to 54. It runs, draws the same
(transcript, code highlighting, composer), and asks the updater for the Apple-silicon build. These say what Rosetta costs here,
not how an Intel Mac would do:

| What | Result |
|---|---|
| Launch to the first frame, warm, 100 threads | 318 ms |
| Launch, cold | 7.2 s the first time (Rosetta translates the file), then 356 and 362 ms |
| Memory while idle, 100 threads (footprint) | 60 MB |
| CPU while idle over 60 s | 0.03 % of one core |

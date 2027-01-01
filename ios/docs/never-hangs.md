# Trek on iPhone never hangs

Every way the app waits on a Mac has a deadline. When the deadline passes, the screen says the Mac didn't answer and offers a button that tries again. Demo mode needs no Mac and connects in 0.15 s.

Tests: `ios/TrekTests/NeverHangsTests.swift` (run with `sim_test`, scheme `Trek`, `TrekTests/NeverHangsTests`).
Proof screenshots: `ios/docs/never-hangs/`.

## Paths audited

| Path | Where | Deadline | What the user sees after it |
|---|---|---|---|
| First launch, unpaired | `PairingView` | none needed: nothing is dialled | Scan, Enter address and code, Explore the demo |
| Demo mode | `MockHost.start` | connected after 0.15 s, no network | The demo threads |
| One dial (TCP, TLS pin check, WebSocket upgrade) | `TrekClient.dial`, `SocketLink`, `NetworkLink` | `dialTimeout` 8 s (URLSession/NW timeout 10 s behind it) | That address counts as failed |
| The Mac's answer to `hello` / `pair` on an open socket | `TrekClient.opened` | `authTimeout` 8 s | Socket closed, counted as failed |
| Pairing, all told (QR code, typed code, deep link, `-TrekPair`) | `TrekClient.start` | **new:** `pairDeadline` 20 s, whatever Bonjour or the round is doing | "Pairing…" goes. Under the buttons: "Couldn't reach that Mac. Check the address…" with **Try again**, which pairs again with the same details |
| "Pairing…" overlay (pairing screen and scanner sheet) | `PairingProgress` | **new:** has **Cancel**; it is also bounded by `pairDeadline` | Cancel stops the dialling with no error; the scanner sheet stays open with what was typed |
| Paired Mac not answering (launch, back to the front, network change, a dropped connection) | `TrekClient.updateStatus`, `ReachStatus.searching` | **new:** `ReachStatus.answerDeadline` 20 s per search. Before this, "Found on Wi-Fi, connecting…" or "Connecting over Tailscale…" could spin while Bonjour kept turning up addresses | Banner: "Studio didn't answer. Check that it's awake with Trek open; Trek keeps trying." with **Try now**. The phone keeps retrying in the background (1, 2, 4, 8, then every 10 s) |
| A socket opens but the Mac never says welcome, round after round (Trek hung on the Mac, or another server on its port) | `TrekClient.updateStatus` while `live` is set | **new:** the same 20 s. Before this, the banner spun for good, because the words were never updated while a socket was open | The same banner with Try now. **Try now** also drops the half-open socket, where before it did nothing |
| Try now | `AppModel.retryNow` → `TrekClient.reconnect` | starts a fresh search at once, with the same 20 s deadline | Spinner, then connected or the banner again |
| A computer that went to sleep, left alone | `TrekClient.rest`, `.rouse`, `.look` (`Model/Wake.swift`) | `lookFor` 20 s for a look (one in `lookAgain` 300 s), Try now or a thread opened | "Went to sleep at 9:11 PM", with **Wake** where a connected computer can send the packet and **Try now** always. Nothing spins while it's left alone |
| Wake | `AppModel.wake` (`Model/Wake.swift`) | `wakeFor` 90 s, dialling again every 8 s; at once when every computer asked refuses | "Studio didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there.", with **Wake** and **Try now**. A message sent meanwhile stays in its composer, which says "Studio didn't answer. Nothing was sent.", with **Keep as a draft** and **Try again** |
| Bonjour resolve | `MacFinder` resolver | `resolveTimeout` 4 s | Nothing shown: the address isn't dialled |
| Bonjour browse | `MacFinder` | stays open on purpose; the words don't depend on it after the deadline | as above |
| Local Network turned off | `ReachStatus` | immediate | Banner with **Open Settings** |
| Heartbeat on an open connection | `Heartbeat` | 25 s silent, probe 4 s | Treated as a drop: "Reconnecting…", then the search deadline above |
| A request's reply | `HostLink.awaitReply`, `ReplyTimeout` | 20 s reads, 60 s actions, 180 s transfers | The caller gets "Studio didn't answer." |
| An ask made while reconnecting | `HostLink.hold` | `holdFor` 10 s | Fails, naming the machine |
| Mac settings, notification settings, permission rules, Basecamp, Usage pages | `MachineAsk`, `UsageView` | **new:** the reply timeout above. Before this, a timed-out or dropped ask left "Asking your Mac…" or "Asking your agents…" spinning for ever while the Mac stayed connected | "Studio didn't answer." with **Try again** (`HostLink.unanswered`) |
| Notes page | `NotesView` | reply timeout | "Can't load your notes" with Try again (already there) |
| Update from the Mac | `AppModel.updatePhone` | reply timeout (action) | The update card shows Failed |
| Live Activity button while away | `TurnActivities` | 20 s | Gives up |
| A spoken or Shortcuts request (What Needs Me, What's Running, Is My Agent Done, What Did My Agent Do, Allow, Deny, Answer the Agent, Read Me the Plan, Stop a Thread, Start a Thread) | `Voice.reach` (`ios/Trek/Intents/`) | **new:** `patience` 10 s for every paired machine to connect and list its threads; one that refuses this phone ends its wait at once. Then `replyPatience` 12 s for the machine to take an answer, a stop or a new thread, or to send the transcript a command reads, and 2 s for its default agent and model | What answered is used; the rest is named: "Couldn't reach Studio in time. Check that Trek is open there, and that this iPhone is on the same network or Tailscale." "Studio no longer knows this iPhone. Open Trek to pair again." An answer never acknowledged: "Trek didn't hear back in time. Open Trek to check whether it went through." Tests: `TrekTests/VoiceTests`, `TrekTests/VoiceThreadsTests` |

## Reproducing in the Simulator

Debug builds accept `-TrekSeedPaired <host:port>`, which saves a pairing to that address before boot. With `10.255.255.1:7420`, a blackholed address, the threads banner reaches **Try now** within 20 s. To check pairing, use `-TrekPair "trek://pair?…"` with the same address.

## Proof, iPhone 17 Simulator (iOS 27.2), 2026-12-07

| Shot | What it shows |
|---|---|
| `never-hangs/1-paired-mac-unreachable-try-now.png` | Launched with `-TrekSeedPaired 10.255.255.1:7420` at 12:58:03. Banner with **Try now** by 12:58:13 |
| `never-hangs/2-try-now-looks-again.png` | Try now tapped: "Looking for Studio on this Wi-Fi…" with a spinner, a fresh search |
| `never-hangs/3-try-now-ends-again.png` | The search ends again with Try now |
| `never-hangs/4-pairing-with-cancel.png` | `-TrekReset YES -TrekPair trek://pair?host=10.255.255.1:7420&…` at 12:58:26: "Pairing…" with **Cancel** |
| `never-hangs/5-pairing-failed-try-again.png` | By 12:58:37: "Couldn't reach that Mac…" with **Try again** |
| `never-hangs/6-try-again-pairs-again.png` | Try again: "Pairing…" again, same details |
| `never-hangs/7-cancel-leaves-no-error.png` | Cancel: back to the pairing screen, no error |
| `never-hangs/8-demo-starts-at-once.png` | Explore the demo: threads show at once, with no Mac |

`NeverHangsTests` passed (8 tests), and the whole `TrekTests` suite passed (396 tests). The real-network test `aBlackholedAddressEndsPairingWithinTheDeadline` ended in about 8 s.

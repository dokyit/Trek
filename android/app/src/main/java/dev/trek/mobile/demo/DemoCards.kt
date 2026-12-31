package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardCheck
import dev.trek.mobile.proto.CardCommit
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.CardStage
import dev.trek.mobile.proto.CheckState
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.RemoteCard

/**
 * The demo computer's live cards (a pull request, a CI run, a release), in every state the computer
 * draws them in, as the iPhone's demo has them (ios/Trek/Demo/DemoCards.swift). The `t-card` thread
 * opened a pull request, then watched CI and cut a release: each a card that moves on by itself and
 * waits where the user has a button to press (Resolve conflicts, Merge, Re-run). [held] keeps the
 * thread's card in one state instead (the pictures).
 */
internal object DemoCards {
    const val THREAD = "t-card"

    /** Every state, in the order the live demo plays them (each family from its start). */
    val states = listOf(
        "pr-creating", "pr-checking", "pr-cancelled", "pr-conflicted", "pr-resolving", "pr-ready", "pr-merging", "pr-merged",
        "run-running", "run-passed", "run-failed",
        "release-building", "release-publishing", "release-published", "release-failed",
    )

    /** The state the `t-card` thread's card is held in; null: it plays through them by itself. */
    @Volatile var held: String? = null
        set(value) { field = value?.takeIf { it in states } }

    fun family(state: String): String = state.substringBefore('-')

    /** A card's item: one per family, kept as the card moves on. */
    fun itemId(family: String): String = "i-card-$family"

    /** The thread's transcript up to its first card. [DemoData] adds the thread's row. */
    fun seed(data: DemoData) {
        val now = data.now
        val m = 60_000L
        val items = data.items.getOrPut(THREAD) { mutableListOf() }
        fun add(item: Item) = items.add(item.copy(seq = data.nextSeq()))
        add(data.user("Open a PR for the session refresh fix, watch its checks, merge it when it's green, then cut a nightly.", now - 6 * m))
        add(data.assistant("Pushing the branch and opening the pull request."))
        val first = held ?: "pr-creating"
        lead(family(first))?.let { add(data.assistant(it)) }
        val shown = item(first, now)
        // A held card that's finished finished a while ago: its chip has gone, as in the iPhone's
        // pictures, whatever the picture's timing.
        val card = shown.card
        add(if (held != null && card != null && card.phase.terminal) shown.copy(card = card.copy(phaseAtMs = now - 10_000)) else shown)
    }

    /** What the agent says as a family's card first comes in. */
    fun lead(family: String): String? = when (family) {
        "run" -> "Merged #128. CI is running on main."
        "release" -> "CI is green. Cutting a nightly."
        else -> null
    }

    fun item(state: String, now: Long) = Item(itemId(family(state)), kind = "card", card = card(state, now))

    /** The card in `state`, as a real computer would send it then. */
    fun card(state: String, now: Long): RemoteCard {
        val m = 60_000L
        val s = 1_000L
        val pr = RemoteCard(
            key = "https://github.com/example/trek/pull/128", kind = CardKind.PR, title = "Refresh sessions in the auth middleware",
            number = 128, url = "https://github.com/example/trek/pull/128", head = "feat/session-refresh", base = "main",
            repo = "example/trek", commits = 3,
            history = listOf(
                CardCommit("Add session refresh tests", "d29f50", "You", now - 20 * s),
                CardCommit("Refresh sessions near expiry", "c70a92", "You", now - 25 * m),
                CardCommit("Read session expiry from the token", "1f8e3b", "You", now - 40 * m),
            ),
            added = 128, removed = 36, createdMs = now - 5 * m, phaseAtMs = now,
        )
        val passed = listOf("build (macos)", "build (windows)", "clippy").map { CardCheck(it, CheckState.PASS) }
        val run = RemoteCard(
            key = "run-39779843418", kind = CardKind.RUN, title = "CI", number = 39_779_843_418,
            url = "https://github.com/example/trek/actions/runs/39779843418", head = "main",
            subject = "Side chat and AI side bar", event = "push", createdMs = now - 24 * m, phaseAtMs = now,
        )
        fun job(label: String, st: CheckState, took: Long?, started: Long) = CardStage(label, st, started, took?.let { started + it })
        val rel = RemoteCard(
            key = "release-0.4.28-nightly.20261030", kind = CardKind.RELEASE, title = "Release v0.4.28-nightly.20261030",
            version = "0.4.28-nightly.20261030", channel = "nightly", head = "main",
            url = "https://github.com/example/trek/actions/workflows/release.yml", createdMs = now - 14 * m, phaseAtMs = now,
        )
        return when (state) {
            "pr-creating" -> pr.copy(
                phase = CardPhase.CREATING, number = null, url = null, commits = null, added = null, removed = null,
                history = emptyList(), step = "Pushing 3 commits to origin",
            )
            "pr-checking" -> pr.copy(
                phase = CardPhase.CHECKING,
                checks = listOf(
                    CardCheck("build (macos)", CheckState.PASS), CardCheck("build (windows)", CheckState.RUNNING),
                    CardCheck("clippy", CheckState.QUEUED),
                ),
            )
            "pr-cancelled" -> pr.copy(
                phase = CardPhase.OPEN,
                checks = listOf(
                    CardCheck("build (macos)", CheckState.PASS), CardCheck("build (windows)", CheckState.SKIPPED),
                    CardCheck("clippy", CheckState.SKIPPED),
                ),
                step = "2 checks were cancelled", actions = listOf(CardAction.RERUN),
            )
            "pr-conflicted" -> pr.copy(
                phase = CardPhase.CONFLICTED, checks = passed, conflicts = listOf("src/middleware.ts", "src/auth.ts"),
                actions = listOf(CardAction.RESOLVE),
            )
            "pr-resolving" -> pr.copy(
                phase = CardPhase.CONFLICTED, checks = passed, conflicts = listOf("src/auth.ts"), resolved = listOf("src/middleware.ts"),
                resolving = true, step = "Resolving the conflicts",
            )
            "pr-ready" -> pr.copy(phase = CardPhase.READY, checks = passed, actions = listOf(CardAction.MERGE))
            "pr-merging" -> pr.copy(phase = CardPhase.MERGING, merging = true, checks = passed, step = "Merging the pull request")
            "pr-merged" -> pr.copy(phase = CardPhase.MERGED, checks = passed, branchDeleted = true)
            "run-running" -> {
                val start = now - 21 * m - 5 * s
                run.copy(
                    phase = CardPhase.CHECKING, startedMs = start,
                    stages = listOf(
                        job("Clippy", CheckState.PASS, 4 * m + 10 * s, start), job("Test (macOS)", CheckState.PASS, 18 * m + 22 * s, start),
                        job("Test (Windows)", CheckState.RUNNING, null, start),
                    ),
                )
            }
            "run-passed" -> {
                val start = now - 23 * m - 40 * s
                run.copy(
                    phase = CardPhase.PASSED, startedMs = start, endedMs = now,
                    stages = listOf(
                        job("Clippy", CheckState.PASS, 4 * m + 10 * s, start), job("Test (macOS)", CheckState.PASS, 18 * m + 22 * s, start),
                        job("Test (Windows)", CheckState.PASS, 23 * m + 31 * s, start),
                    ),
                )
            }
            "run-failed" -> {
                val start = now - 24 * m - 10 * s
                run.copy(
                    phase = CardPhase.FAILED, startedMs = start, endedMs = now, step = "2 of 214 tests failed in trek-remote",
                    stages = listOf(
                        job("Clippy", CheckState.PASS, 4 * m + 10 * s, start), job("Test (macOS)", CheckState.PASS, 18 * m + 22 * s, start),
                        job("Test (Windows)", CheckState.FAIL, 24 * m + 2 * s, start),
                    ),
                    actions = listOf(CardAction.RERUN),
                )
            }
            "release-building" -> {
                val start = now - 9 * m - 40 * s
                rel.copy(
                    phase = CardPhase.RELEASING, startedMs = start,
                    stages = listOf(
                        job("macOS app", CheckState.PASS, 9 * m + 12 * s, start), job("Windows build", CheckState.RUNNING, null, start),
                        CardStage("Publish", CheckState.QUEUED),
                    ),
                )
            }
            "release-publishing" -> {
                val start = now - 12 * m - 21 * s
                rel.copy(
                    phase = CardPhase.RELEASING, startedMs = start,
                    stages = listOf(
                        job("macOS app", CheckState.PASS, 9 * m + 12 * s, start), job("Windows build", CheckState.PASS, 11 * m + 40 * s, start),
                        job("Publish", CheckState.RUNNING, null, now - 40 * s),
                    ),
                )
            }
            "release-published" -> {
                val start = now - 13 * m - 11 * s
                rel.copy(
                    phase = CardPhase.PUBLISHED, startedMs = start,
                    stages = listOf(
                        job("macOS app", CheckState.PASS, 9 * m + 12 * s, start), job("Windows build", CheckState.PASS, 11 * m + 40 * s, start),
                        job("Publish", CheckState.PASS, 1 * m + 31 * s, start + 11 * m + 40 * s),
                    ),
                    notesUrl = "https://github.com/example/trek/releases",
                )
            }
            else -> {
                // "release-failed"
                val start = now - 11 * m - 52 * s
                rel.copy(
                    phase = CardPhase.FAILED, startedMs = start, step = "Release workflow failed",
                    stages = listOf(
                        job("macOS app", CheckState.PASS, 9 * m + 12 * s, start), job("Windows build", CheckState.FAIL, 11 * m + 40 * s, start),
                        CardStage("Publish", CheckState.SKIPPED),
                    ),
                    actions = listOf(CardAction.RERUN),
                )
            }
        }
    }

    /** The state a card moves on to by itself in the live demo (null: it stays), and after how long (ms). */
    fun next(after: String): Pair<String, Long>? = when (after) {
        "pr-creating" -> "pr-checking" to 2_500L
        "pr-checking" -> "pr-conflicted" to 3_000L
        "pr-resolving" -> "pr-ready" to 4_000L
        "pr-merging" -> "pr-merged" to 2_000L
        "pr-merged" -> "run-running" to 5_000L
        "run-running" -> "run-failed" to 4_000L
        "run-passed" -> "release-building" to 5_000L
        "release-building" -> "release-publishing" to 4_000L
        "release-publishing" -> "release-published" to 3_000L
        else -> null
    }

    /** What a card's button does to it in the demo. */
    fun after(action: CardAction, state: String): String? = when {
        action == CardAction.RESOLVE && state == "pr-conflicted" -> "pr-resolving"
        action == CardAction.MERGE && state == "pr-ready" -> "pr-merging"
        action == CardAction.RERUN && state == "pr-cancelled" -> "pr-checking"
        action == CardAction.RERUN && state == "run-failed" -> "run-running"
        action == CardAction.RERUN && state == "release-failed" -> "release-building"
        else -> null
    }
}

/**
 * The `t-card` thread's cards as the demo computer plays them: each moves on by itself, a new
 * family's card joins the thread, and a button pressed on the phone (`card_action`) moves its card
 * on, as on the iPhone's demo.
 */
internal class DemoCardPlay(
    private val append: (String, Item) -> Unit,
    private val replace: (String, Item) -> Unit,
    private val later: (String, Long, () -> Unit) -> Unit,
) {
    private val held = DemoCards.held
    private val first = held ?: "pr-creating"
    /** Each family's state, as the thread shows it. */
    private val states = mutableMapOf(DemoCards.family(first) to first)
    /** The state shown last: the one that moves on. */
    private var last = first
    private var rerun = false

    /** The demo is up (again): the newest card moves on, unless it's held. */
    fun start() {
        if (held == null) moveOn(last)
    }

    /** Called on the demo's lock. */
    fun act(m: ClientMessage.CardActionRequest) {
        val family = states.entries.firstOrNull { DemoCards.card(it.value, 0).key == m.key }?.key
        val state = family?.let { states[it] }
        if (m.threadId != DemoCards.THREAD || family == null || state == null) {
            throw RequestFailed("That card isn't in the thread any more.", "not_found")
        }
        val next = DemoCards.after(m.action, state) ?: throw RequestFailed("It can't do that right now.", "conflict")
        if (m.action == CardAction.RERUN && family == "run") rerun = true
        later(timers, 400) { show(next, then = held == null) }
    }

    /** The card of `state`'s family shows `state` (a new card when the family is new), and moves on when the demo says. */
    private fun show(state: String, then: Boolean) {
        val family = DemoCards.family(state)
        val item = DemoCards.item(state, System.currentTimeMillis())
        if (family in states) {
            replace(DemoCards.THREAD, item)
        } else {
            DemoCards.lead(family)?.let { append(DemoCards.THREAD, Item("i-card-lead-$family", kind = "assistant", text = it, streaming = false)) }
            append(DemoCards.THREAD, item)
        }
        states[family] = state
        last = state
        if (then) moveOn(state)
    }

    /** The cards' timers: their own, so Stop on the thread doesn't stop the cards (as on the computer). */
    private val timers = DemoCards.THREAD + "#cards"

    private fun moveOn(state: String) {
        val family = DemoCards.family(state)
        val next = if (state == "run-running" && rerun) "run-passed" to 4_000L else DemoCards.next(state)
        val (after, ms) = next ?: return
        later(timers, ms) {
            // Moved on meanwhile (a button was pressed): that one goes on from there.
            if (states[family] == state) show(after, then = true)
        }
    }
}

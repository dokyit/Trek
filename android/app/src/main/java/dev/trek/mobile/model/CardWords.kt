package dev.trek.mobile.model

import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.CardStage
import dev.trek.mobile.proto.CheckState
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.proto.ThreadSummary

// The words a card says, worked out as the computer and the iPhone work them out (`pr_card.rs`,
// ios/Trek/Model/Cards.swift). Plain Kotlin, so each rule has a test.

/** A run's name: its workflow's, once known. */
val RemoteCard.runName: String get() = title.ifEmpty { "Workflow" }

/**
 * Checks were cancelled and none failed ("5 checks were cancelled"): the computer says it in the
 * step, and the checks themselves come as skipped.
 */
val RemoteCard.checksCancelled: Boolean
    get() = kind == CardKind.PR && phase == CardPhase.OPEN && !step.startsWith("Merge failed") &&
        (step.endsWith("check was cancelled") || step.endsWith("checks were cancelled"))

/** Under it: how many of them passed. */
val RemoteCard.cancelledDetail: String
    get() = checks.count { it.state == CheckState.PASS }.let { if (it == 0) "None passed" else "$it passed" }

/** Something is still under way (a spinner, the state word in grey). */
val RemoteCard.busy: Boolean
    get() = resolving || phase in BUSY || (kind == CardKind.RUN && !phase.terminal)

private val BUSY = setOf(CardPhase.CREATING, CardPhase.CHECKING, CardPhase.MERGING, CardPhase.RELEASING)

/**
 * Until when the composer's chip shows it (ms): a good finish lingers a few seconds; a failure
 * stays until a message is sent; null while it's live.
 */
val RemoteCard.chipUntil: Long?
    get() = if (phase == CardPhase.MERGED || phase == CardPhase.PUBLISHED || phase == CardPhase.PASSED) {
        maxOf(phaseAtMs, createdMs) + 4_000
    } else null

private fun RemoteCard.has(state: CheckState) = stages.any { it.state == state }

/** The chip's two halves: "#128" and "Ready to merge". */
val RemoteCard.chipParts: Pair<String, String>
    get() {
        val what = when (kind) {
            CardKind.PR -> number?.let { "#$it" } ?: "PR"
            CardKind.RELEASE -> {
                val v = version.split('-', '+').firstOrNull { it.isNotEmpty() }.orEmpty()
                if (v.isEmpty()) "Release" else "v$v"
            }
            CardKind.RUN, CardKind.OTHER -> runName
        }
        val state = when (kind) {
            CardKind.PR -> when {
                resolving -> "Resolving"
                phase == CardPhase.CONFLICTED && conflicts.size == 1 -> "1 conflict"
                phase == CardPhase.CONFLICTED && conflicts.size > 1 -> "${conflicts.size} conflicts"
                checksCancelled -> "Checks cancelled"
                else -> phase.label
            }
            else -> if ((phase == CardPhase.FAILED || phase == CardPhase.CLOSED) && has(CheckState.FAIL)) failedJobs else pipelineState
        }
        return what to state
    }

/** One line for where the card isn't drawn: "Pull request #128 · Merged". */
val RemoteCard.summary: String
    get() = when (kind) {
        CardKind.PR -> "Pull request${number?.let { " #$it" } ?: ""} · ${phase.label}"
        CardKind.RELEASE -> "Release $version · ${phase.label}"
        CardKind.RUN, CardKind.OTHER -> "$runName run · ${phase.label}"
    }

/** "Building 2 of 3", "2 of 3 passed", "Publishing", "1 failed". */
val RemoteCard.pipelineState: String
    get() {
        val total = stages.size
        val passed = stages.count { it.state == CheckState.PASS }
        val failed = stages.count { it.state == CheckState.FAIL }
        return when (phase) {
            CardPhase.PUBLISHED -> "Published"
            CardPhase.PASSED -> "Passed"
            CardPhase.FAILED, CardPhase.CLOSED -> when {
                step == "Cancelled" -> "Cancelled"
                kind == CardKind.RELEASE -> "Failed"
                failed > 0 -> "$failed failed"
                else -> "Failed"
            }
            else -> if (kind == CardKind.RELEASE) {
                when {
                    stages.any { it.isPublish && it.state == CheckState.RUNNING } -> "Publishing"
                    total > 1 -> "Building ${minOf(passed + 1, total)} of $total"
                    else -> "Releasing"
                }
            } else if (total > 0) "$passed of $total passed" else "Starting"
        }
    }

/** "Windows build failed", "2 jobs failed". */
val RemoteCard.failedJobs: String
    get() {
        val failed = stages.filter { it.state == CheckState.FAIL }
        return when (failed.size) {
            0 -> "Something failed"
            1 -> "${failed[0].label} failed"
            else -> "${failed.size} jobs failed"
        }
    }

/** Trimmed of spaces and tabs, as the iPhone trims (not line breaks). */
private fun String.trimSpaces(): String = trim { it == '\t' || Character.getType(it) == Character.SPACE_SEPARATOR.toInt() }

/** A step that only restates the failure. */
private val RemoteCard.genericFailure: Boolean
    get() {
        val s = step.trimSpaces()
        return s.isEmpty() || s.startsWith("Failed: ") || s == "Run failed" || s == "Release workflow failed"
    }

/** A failed run's or release's title: the job that failed, else the watcher's own words. */
val RemoteCard.failureTitle: String
    get() = if (has(CheckState.FAIL) || genericFailure) failedJobs else step.trimSpaces()

/** Under it: what the step adds (the error), or how the other jobs did. */
val RemoteCard.failureDetail: String
    get() {
        val s = step.trimSpaces()
        if (!genericFailure && s != failureTitle) return s
        val total = stages.size
        val passed = stages.count { it.state == CheckState.PASS }
        return when {
            total == 0 -> ""
            passed + 1 == total -> "The other jobs passed"
            passed == 0 -> "No job passed"
            else -> "$passed of $total jobs passed"
        }
    }

/** Under Ready to merge. */
val RemoteCard.readyDetail: String
    get() {
        val names = checks.filter { it.state == CheckState.PASS }.map { it.name }
        return when (names.size) {
            0 -> "No conflicts"
            in 1..3 -> "No conflicts · ${CardWords.andList(names)} passed"
            else -> "No conflicts · all ${names.size} checks passed"
        }
    }

/** "Mac + Windows" from a release's jobs; "3 jobs" when the names don't say. */
val RemoteCard.platforms: String
    get() {
        fun has(w: String) = stages.any { it.label.lowercase().contains(w) }
        val names = listOfNotNull("Mac".takeIf { has("mac") }, "Windows".takeIf { has("windows") }, "Linux".takeIf { has("linux") })
        return if (names.isEmpty()) CardWords.jobs(stages.size) else names.joinToString(" + ")
    }

/** "Mac and Windows" for a published release's line; "The" when its jobs don't say. */
val RemoteCard.platformsForSub: String
    get() {
        val p = platforms
        return when {
            p.contains("+") -> p.replace(" + ", " and ")
            p.endsWith("job") || p.endsWith("jobs") || p.isEmpty() -> "The"
            else -> p
        }
    }

/** The run's trigger as its badge says it: "Push", "Pull request", "Manual". */
val RemoteCard.eventLabel: String
    get() = when (event) {
        "" -> ""
        "push" -> "Push"
        "pull_request", "pull_request_target" -> "Pull request"
        "workflow_dispatch" -> "Manual"
        "schedule" -> "Scheduled"
        "release" -> "Release"
        else -> event.replace("_", " ").capitalizedFirst()
    }

val RemoteCard.channelLabel: String get() = channel.capitalizedFirst()

private fun String.capitalizedFirst(): String = take(1).uppercase() + drop(1)

/**
 * How long the run has taken (to its end once it has one), or the release (to when it settled);
 * 0 before it starts.
 */
fun RemoteCard.tookMs(now: Long): Long {
    if (kind == CardKind.RELEASE) {
        val began = if (startedMs > 0) startedMs else createdMs
        val end = if (phase.terminal) maxOf(phaseAtMs, createdMs) else now
        return maxOf(0, end - began)
    }
    if (startedMs <= 0) return 0
    return maxOf(0, (if (endedMs > 0) endedMs else now) - startedMs)
}

/** A pull request's conflicts left, as the footer counts them. */
val RemoteCard.conflictsTitle: String
    get() {
        if (resolving && conflicts.isEmpty() && resolved.isNotEmpty()) return "Conflicts resolved"
        return "${CardWords.conflictsLabel(conflicts.size)} with ${base.ifEmpty { "main" }}"
    }

/** The base branch, "main" when the card doesn't say. */
val RemoteCard.baseOrMain: String get() = base.ifEmpty { "main" }

/** The merge's question: "Merge #128 into main?". */
val RemoteCard.mergeQuestion: String get() = "Merge ${number?.let { "#$it" } ?: "the pull request"} into $baseOrMain?"

/** Under it: "It merges on GitHub and deletes feat/x.". */
val RemoteCard.mergeMessage: String get() = "It merges on GitHub and deletes ${head.ifEmpty { "the branch" }}."

/**
 * A pull request's checks while they're the news: some still running, or one failed. Once all
 * have passed they're said in a line under Ready to merge, and the commits show instead.
 */
val RemoteCard.showsChecks: Boolean
    get() = checksCounted > 0 && (phase == CardPhase.CHECKING || phase == CardPhase.OPEN) && checks.any { it.state != CheckState.PASS }

/** How many of its checks count, as on the computer: the skipped ones don't. */
val RemoteCard.checksCounted: Int get() = checks.count { it.counts }

/** "1 failed", "2 of 3 passed": beside CHECKS. */
val RemoteCard.checksState: String
    get() {
        val failed = checks.count { it.state == CheckState.FAIL }
        if (failed > 0) return "$failed failed"
        return "${checks.count { it.state == CheckState.PASS }} of $checksCounted passed"
    }

/** Commits beyond the three shown: "2 earlier", or 0. */
val RemoteCard.earlierCommits: Int get() = (commits ?: history.size) - minOf(3, history.size)

/** Under "Merged into main": "feat/x was deleted · 2m ago", "3 commits landed · just now". */
fun RemoteCard.mergedDetail(now: Long): String {
    val whenSaid = CardWords.ago(maxOf(phaseAtMs, createdMs), now)
    val n = commits ?: 0
    return when {
        branchDeleted && head.isNotEmpty() -> "$head was deleted · $whenSaid"
        n > 0 -> "$n commit${if (n == 1) "" else "s"} landed · $whenSaid"
        else -> whenSaid
    }
}

/** A pull request still open whose merge failed or whose checks are red: what, and the detail. */
val RemoteCard.openFailure: Pair<String, String>?
    get() {
        if (phase != CardPhase.OPEN || !(step.startsWith("Merge failed") || step.contains("failing"))) return null
        val i = step.indexOf(": ")
        return if (i < 0) step to "" else step.substring(0, i) to step.substring(i + 2)
    }

/** A finished run's or release's title. */
val RemoteCard.doneTitle: String
    get() = if (kind == CardKind.RUN) {
        if (stages.isEmpty()) "Passed" else "All checks passed"
    } else if (channel.isEmpty() || channel == "stable") "Published" else "Published to $channel"

/** Under it: the jobs and the time, or where the downloads are. */
fun RemoteCard.doneDetail(now: Long): String = if (kind == CardKind.RUN) {
    val took = CardWords.duration(tookMs(now))
    if (stages.isEmpty()) took else "${CardWords.andList(stages.map { it.label })} · $took"
} else {
    "$platformsForSub downloads are up · ${CardWords.ago(maxOf(phaseAtMs, createdMs), now)}"
}

/** A release's header: "Release" strong, then its version ("v0.4.28-nightly…"), if any. */
val RemoteCard.releaseName: Pair<String, String?>
    get() {
        val parts = title.split(" ", limit = 2).filter { it.isNotEmpty() }
        val name = parts.firstOrNull() ?: "Release"
        val v = if (parts.size > 1) parts[1] else version.takeIf { it.isNotEmpty() }?.let { "v$it" }
        return name to v
    }

val CardStage.isPublish: Boolean
    get() = label.lowercase().let { it.contains("publish") || it.contains("upload") || it.contains("deploy") }

/** How long it took, or has taken so far; 0 before it starts. */
fun CardStage.tookMs(now: Long): Long {
    val start = startedMs?.takeIf { it > 0 } ?: return 0
    endedMs?.takeIf { it > 0 }?.let { return maxOf(0, it - start) }
    return if (state.pending) maxOf(0, now - start) else 0
}

/** Its time on the right of its row: "9m 12s", or "4m" while it runs; nothing before it starts. */
fun CardStage.timeLabel(now: Long): String {
    val ms = tookMs(now)
    if (ms <= 0) return ""
    if (state == CheckState.RUNNING) return if (ms >= 60_000) "${ms / 60_000}m" else "${ms / 1000}s"
    return CardWords.duration(ms)
}

object CardWords {
    fun conflictsLabel(n: Int): String = when (n) {
        0 -> "Conflicts"
        1 -> "1 conflict"
        else -> "$n conflicts"
    }

    fun jobs(n: Int): String = when (n) {
        0 -> ""
        1 -> "1 job"
        else -> "$n jobs"
    }

    /** "Clippy, Test (macOS) and Test (Windows)". */
    fun andList(names: List<String>): String = when (names.size) {
        0 -> ""
        1 -> names[0]
        else -> names.dropLast(1).joinToString(", ") + " and " + names.last()
    }

    /** "45s", "3m 12s", "1h 4m". */
    fun duration(ms: Long): String {
        val s = maxOf(0, ms / 1000)
        return when {
            s < 60 -> "${s}s"
            s < 3600 -> "${s / 60}m ${(s % 60).toString().padStart(2, '0')}s"
            else -> "${s / 3600}h ${s % 3600 / 60}m"
        }
    }

    /** "just now", "2m ago". */
    fun ago(ms: Long, now: Long): String {
        val s = maxOf(0, (now - ms) / 1000)
        return when {
            s < 60 -> "just now"
            s < 3600 -> "${s / 60}m ago"
            s < 86400 -> "${s / 3600}h ago"
            else -> "${s / 86400}d ago"
        }
    }

    /** A commit's age beside its hash: "now", "25m". */
    fun shortAgo(ms: Long, now: Long): String = ago(ms, now).replace(" ago", "").replace("just now", "now")

    /** A wake note Trek writes into a thread ("[Trek] …"): not a message from the user. */
    private const val WAKE = "[Trek] "

    /**
     * The card the composer's chip shows, and its item: the newest card, unless it finished well
     * more than a few seconds ago (`now`), or failed and a message has been sent since.
     */
    fun chipCard(items: List<Item>, now: Long): Item? {
        val i = items.indexOfLast { it.kind == "card" && it.card != null }
        if (i < 0) return null
        val card = items[i].card!!
        card.chipUntil?.let { if (now >= it) return null }
        if (card.phase == CardPhase.FAILED || card.phase == CardPhase.CLOSED) {
            val since = items.subList(i + 1, items.size)
            if (since.any { it.kind == "user" && it.aside != true && !it.text.orEmpty().startsWith(WAKE) }) return null
        }
        return items[i]
    }

    /** The thread's newest card, for the sheet the chip opens. */
    fun newest(items: List<Item>): RemoteCard? = items.lastOrNull { it.kind == "card" && it.card != null }?.card

    /** What the Create PR chip sends the agent, as the computer's does. */
    const val CREATE_PR = "Create PR"

    /**
     * The computer's "Create PR" chip is offered: the thread's branch has work on it that isn't the
     * default branch's (files changed or commits ahead), no pull request card is out, and the agent
     * isn't working.
     */
    fun createPrOffered(t: ThreadSummary?, items: List<Item>): Boolean {
        if (t == null || t.run_state == "working") return false
        val branch = t.branch ?: return false
        val git = t.git ?: return false
        if (branch == (git.default_branch ?: "main") || (git.changed <= 0 && git.ahead <= 0)) return false
        return items.none { it.kind == "card" && it.card?.kind == CardKind.PR }
    }

    /** A pull request on its way, no number yet: the chip reads "Creating PR". */
    fun creatingPr(card: RemoteCard): Boolean = card.kind == CardKind.PR && card.number == null && card.phase == CardPhase.CREATING

    /** What a refused card action says: the computer's words. */
    fun refusal(message: String?): String = message?.takeIf { it.isNotBlank() } ?: "Couldn't do that. Try again."
}

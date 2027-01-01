package dev.trek.mobile.demo

import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullProblem
import dev.trek.mobile.proto.PullSection
import dev.trek.mobile.proto.PullSection.CLOSED
import dev.trek.mobile.proto.PullSection.NEEDS_YOU
import dev.trek.mobile.proto.PullSection.OPEN
import dev.trek.mobile.proto.PullState
import dev.trek.mobile.proto.PullStatus
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put

/**
 * The demo computer's pull requests: the whole list when the page opens, then one that changes a
 * moment later, as a real one sends them. [DemoSwitches.pulls] shows another state of the page:
 * `empty`, `signed-out`, `no-gh`, `no-projects`, `limited` or `long`. The iPhone's `DemoPulls`.
 */
internal object DemoPulls {
    private const val MIN = 60_000L
    private val REPOS = mapOf("p-trek" to "trek", "p-api" to "trek-api", "p-atlas" to "atlas-web", "p-field" to "fieldnotes-ios", "p-mobile" to "mobile")

    fun list(which: String?, now: Long): ServerMessage.Reply {
        val (pulls, status) = when (which) {
            "empty" -> closed(now) to PullStatus(read_at = now)
            "signed-out" -> emptyList<Pull>() to PullStatus(problems = listOf(PullProblem("signed_out")))
            "no-gh" -> emptyList<Pull>() to PullStatus(problems = listOf(PullProblem("no_gh")))
            "no-projects" -> emptyList<Pull>() to PullStatus(no_projects = true)
            "limited" -> needs(now) + open(now) + closed(now) to PullStatus(read_at = now - 24 * MIN, problems = listOf(PullProblem("limited", until = now + 18 * MIN)))
            "long" -> long(now) + needs(now).takeLast(2) + open(now) + closed(now) to
                PullStatus(read_at = now, left_out = 12, problems = listOf(PullProblem("no_access", listOf("p-mobile"))))
            else -> needs(now) + open(now) + closed(now) to PullStatus(read_at = now)
        }
        return reply("pull_requests", buildJsonObject {
            put("rev", 1)
            put("pulls", wireJson.encodeToJsonElement(pulls))
            put("status", wireJson.encodeToJsonElement(status))
        })
    }

    /** The last of the stack has its checks done. */
    fun later(now: Long) = reply("pull_requests_changed", buildJsonObject {
        put("from", 1)
        put("rev", 2)
        put("pulls", wireJson.encodeToJsonElement(listOf(
            pull(134, "Show where you're signed in", "p-atlas", NEEDS_YOU, PullState.AFTER, 0, now, stack = 128, after = 131, passed = 14, thread = "t-docs"),
        )))
        put("status", wireJson.encodeToJsonElement(PullStatus(read_at = now)))
    })

    private fun reply(type: String, o: JsonObject) = ServerMessage.Reply(type, null, o)

    private fun pull(
        number: Long, title: String, project: String, section: PullSection, state: PullState, ago: Long, now: Long, needs: Boolean = false,
        stack: Long? = null, after: Long? = null, passed: Int = 0, left: Int = 0, failing: List<String> = emptyList(), approved: Boolean = false,
        author: String? = null, thread: String? = null,
    ): Pull {
        val repo = "acme/${REPOS.getValue(project)}"
        return Pull(
            "$repo#$number", number, title, "https://github.com/$repo/pull/$number", project, section, needs, state, stack?.let { "$repo#$it" }, after,
            "main", passed, left, failing.size, failing, approved, author, now - ago * MIN, thread,
        )
    }

    private fun needs(now: Long) = listOf(
        pull(128, "Refresh sessions in the auth middleware", "p-atlas", NEEDS_YOU, PullState.READY, 4, now, needs = true, stack = 128, passed = 14, approved = true, thread = "t-settings"),
        pull(131, "Sign out every device at once", "p-atlas", NEEDS_YOU, PullState.AFTER, 4, now, stack = 128, after = 128, passed = 14, approved = true, thread = "t-settings"),
        pull(134, "Show where you're signed in", "p-atlas", NEEDS_YOU, PullState.RUNNING, 1, now, stack = 128, after = 131, passed = 8, left = 6, thread = "t-docs"),
        pull(87, "Keep drafts when the connection drops", "p-field", NEEDS_YOU, PullState.FAILING, 12, now, needs = true, passed = 9, failing = listOf("clippy", "Test (macOS)"), thread = "t-offline"),
        pull(412, "Limit how often a login can fail", "p-api", NEEDS_YOU, PullState.NEEDS_REVIEW, 120, now, needs = true, passed = 9, author = "sample-dev"),
    )

    private fun open(now: Long) = listOf(
        pull(90, "Search notes by what's in their pictures", "p-field", OPEN, PullState.RUNNING, 2, now, left = 3, approved = true, thread = "t-onboarding"),
        pull(57, "Put the Tailscale address in the pairing code", "p-trek", OPEN, PullState.CONFLICTS, 40, now, passed = 11, thread = "t-tailscale"),
        pull(409, "Streaks on the home screen", "p-mobile", OPEN, PullState.WAITING, 180, now, passed = 9, thread = "t-flaky"),
        pull(140, "Try the new build tool", "p-atlas", OPEN, PullState.DRAFT, 1_440, now, passed = 14, thread = "t-vite"),
    )

    private fun closed(now: Long) = listOf(
        pull(126, "Read session expiry from the token", "p-atlas", CLOSED, PullState.MERGED, 60, now, thread = "t-settings"),
        pull(84, "Faster first load of a long note", "p-field", CLOSED, PullState.MERGED, 300, now, thread = "t-onboarding"),
        pull(55, "Swap the queue library", "p-trek", CLOSED, PullState.CLOSED, 1_440, now, thread = "t-tokio"),
        pull(405, "Name every limit in the settings", "p-api", CLOSED, PullState.MERGED, 2_880, now, author = "sample-dev"),
    )

    private fun long(now: Long) = listOf(
        pull(
            143, "Move every settings page onto the shared form so labels, hints and errors line up, and drop the four old form kits that are left over from the first version",
            "p-atlas", NEEDS_YOU, PullState.CHANGES_REQUESTED, 9, now, needs = true, passed = 14, thread = "t-settings",
        ),
        pull(
            88, "Run every check on every kind of computer", "p-field", NEEDS_YOU, PullState.FAILING, 11, now, needs = true, passed = 2,
            failing = listOf("Build and test the whole workspace (macOS, release, with every feature)", "clippy", "Windows"), thread = "t-offline",
        ),
    )
}

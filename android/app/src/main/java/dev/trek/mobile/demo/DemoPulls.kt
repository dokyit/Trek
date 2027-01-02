package dev.trek.mobile.demo

import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullProblem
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
 * `empty`, `signed-out`, `limited` or `long`. The iPhone's `DemoPulls`.
 */
internal object DemoPulls {
    private const val MIN = 60_000L
    private val REPOS = mapOf("p-api" to "trek-api", "p-atlas" to "atlas-web", "p-field" to "fieldnotes-ios")

    fun list(which: String?, now: Long, changed: Boolean = false): ServerMessage.Reply {
        val (pulls, status) = when (which) {
            "empty" -> emptyList<Pull>() to PullStatus(read_at = now)
            "signed-out" -> emptyList<Pull>() to PullStatus(problems = listOf(PullProblem("signed_out")))
            "limited" -> PULLS to PullStatus(read_at = now - 24 * MIN, problems = listOf(PullProblem("limited", until = now + 18 * MIN)))
            "long" -> LONG + PULLS to PullStatus(read_at = now, problems = listOf(PullProblem("no_access", listOf("p-mobile"))))
            else -> (if (changed) PULLS + NEW else PULLS) to PullStatus(read_at = now)
        }
        return reply("pull_requests", buildJsonObject {
            put("rev", if (changed) 2 else 1)
            put("pulls", wireJson.encodeToJsonElement(pulls))
            put("status", wireJson.encodeToJsonElement(status))
        })
    }

    /** One more has its checks done. */
    fun later(now: Long) = reply("pull_requests_changed", buildJsonObject {
        put("from", 1)
        put("rev", 2)
        put("pulls", wireJson.encodeToJsonElement(listOf(NEW)))
        put("status", wireJson.encodeToJsonElement(PullStatus(read_at = now)))
    })

    private fun reply(type: String, o: JsonObject) = ServerMessage.Reply(type, null, o)

    private fun pull(number: Int, title: String, project: String, state: PullState, failed: Int = 0, thread: String? = null): Pull {
        val repo = "acme/${REPOS.getValue(project)}"
        return Pull("$repo#$number", title, "https://github.com/$repo/pull/$number", project, needs_you = true, state, failed, thread)
    }

    private val PULLS = listOf(
        pull(128, "Refresh sessions in the auth middleware", "p-atlas", PullState.READY, thread = "t-settings"),
        pull(87, "Keep drafts when the connection drops", "p-field", PullState.FAILING, failed = 2, thread = "t-offline"),
        pull(412, "Limit how often a login can fail", "p-api", PullState.NEEDS_REVIEW),
    )

    private val NEW = pull(90, "Search notes by what's in their pictures", "p-field", PullState.READY, thread = "t-onboarding")

    private val LONG = listOf(
        pull(
            143, "Move every settings page onto the shared form so labels, hints and errors line up, and drop the four old form kits that are left over from the first version",
            "p-atlas", PullState.CHANGES_REQUESTED, thread = "t-settings",
        ),
    )
}

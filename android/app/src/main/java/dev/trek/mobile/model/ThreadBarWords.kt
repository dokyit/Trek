package dev.trek.mobile.model

import dev.trek.mobile.proto.FailingChecks
import dev.trek.mobile.proto.OfflineWait

/** What the bars over the composer say, in the computer's words. */
object ThreadBarWords {
    /** How often a project sends one pull request's failing checks by itself, at most. */
    const val AUTO_TRIES = 2

    fun checksTitle(c: FailingChecks): String = if (c.stopped) "CI still failing" else "CI failed"

    /** "#212: clippy, test (macos)", and that Trek gave up on it. */
    fun checksDetail(c: FailingChecks): String {
        val names = c.failing.joinToString(", ")
        val what = listOfNotNull(c.number?.let { "#$it" }, names.ifEmpty { null }).joinToString(": ")
        return if (c.stopped) "$what. Trek stopped sending it after $AUTO_TRIES tries." else what
    }

    /** "Trying again in 2 min". */
    fun offline(wait: OfflineWait, now: Long): String {
        val at = wait.retries_at ?: return "Trying again now"
        val left = Math.floorDiv(at - now + 999, 1000L)
        return when {
            left <= 0 -> "Trying again now"
            left < 60 -> "Trying again in $left s"
            else -> "Trying again in ${(left + 59) / 60} min"
        }
    }

    /** "Muse can message for 52 min"; null once it's over. */
    fun muse(until: Long, now: Long): String? =
        if (until <= now) null else "Muse can message for ${maxOf(1, (until - now + 59_999) / 60_000)} min"
}

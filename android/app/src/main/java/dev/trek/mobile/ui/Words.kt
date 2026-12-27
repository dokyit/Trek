package dev.trek.mobile.ui

import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.asleepWords
import dev.trek.mobile.model.wakeWords
import dev.trek.mobile.model.words
import dev.trek.mobile.net.ConnectionState

/** A computer's connection in words, as the iPhone's Settings and Threads list say it. */
fun HostUi.stateWords(): String = asleepWords() ?: when (val s = state) {
    is ConnectionState.Connected -> s.words
    is ConnectionState.Searching -> wakeWords ?: s.detail
    is ConnectionState.Unauthorized -> s.text
    is ConnectionState.IdentityChanged -> "This computer's identity changed"
    is ConnectionState.Refused -> s.text
    ConnectionState.Stopped -> "Not connected"
}

/** "3m", "2h", "Yesterday": a row's time. */
fun relativeTime(ms: Long, now: Long = System.currentTimeMillis()): String {
    if (ms <= 0) return ""
    val s = (now - ms) / 1000
    return when {
        s < 60 -> "now"
        s < 3600 -> "${s / 60}m"
        s < 86_400 -> "${s / 3600}h"
        s < 2 * 86_400 -> "Yesterday"
        s < 7 * 86_400 -> "${s / 86_400}d"
        else -> "${s / (7 * 86_400)}w"
    }
}

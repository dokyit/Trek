package dev.trek.mobile.model

import dev.trek.mobile.net.ConnectionState
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.serialization.Serializable

/** What a computer's sleep does to Trek there (its snapshot's `power`). */
@Serializable
data class HostPower(
    /** Windows pauses Trek until somebody is at the computer (Modern Standby). */
    val pauses: Boolean = false,
    val on_battery: Boolean = false,
)

/** Its times are shortened by a test. */
object Asleep {
    /**
     * Windows may run Trek for some seconds in the middle of a sleep: one that's back counts as
     * awake once it has been for this long, and then still answers.
     */
    @Volatile var settledMs = 8_000L
    @Volatile var answersMs = 5_000L
    /** One that said it would sleep, and whose connection holds, is asked after this. */
    @Volatile var stillHereMs = 45_000L

    fun time(ms: Long, zone: ZoneId = ZoneId.systemDefault()): String =
        DateTimeFormatter.ofPattern(if (Clock.hours24) "HH:mm" else "h:mm a", Locale.US).format(Instant.ofEpochMilli(ms).atZone(zone))
}

/** Trek there is paused as it sleeps, as it last said of itself. */
val HostUi.pauses: Boolean get() = power?.pauses ?: false

/** Its snapshot said this of its power; null from one whose sleep doesn't matter here. */
fun HostUi.hears(power: HostPower?): HostUi = copy(power = power).let { if (it.pauses) it else it.copy(sleptAt = null) }

fun HostUi.saysItSleeps(now: Long): HostUi = if (pauses) copy(sleptAt = now) else this

/** What to say of one that can't be reached, when a sleep would explain that. */
fun HostUi.asleepWords(): String? {
    val searching = state as? ConnectionState.Searching ?: return null
    if (!pauses) return null
    val pausesTrek = if (power?.on_battery == true) "Windows pauses Trek while it sleeps on battery." else "Windows pauses Trek while it sleeps."
    sleptAt?.let {
        return "Went to sleep at ${Asleep.time(it)}. $pausesTrek Press a key on it to go on."
    }
    // Off, asleep and out of reach look the same from here.
    return if (searching.waiting) "No answer. If it's asleep, press a key on it: $pausesTrek" else null
}

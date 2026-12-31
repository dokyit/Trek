package dev.trek.mobile.model

import java.time.Instant
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale

/** Times in words, as Trek on iPhone says them. */
object Clock {
    /** Whether times show as 9:00 AM or 09:00: Android's own setting, read when the app starts. */
    @Volatile var hours24: Boolean = false

    /** "now", "3m", "2h", "5d", "3w". */
    fun short(ms: Long, now: Long = System.currentTimeMillis()): String {
        val s = maxOf(0, now - ms) / 1000
        return when {
            s < 60 -> "now"
            s < 3600 -> "${s / 60}m"
            s < 86_400 -> "${s / 3600}h"
            s < 7 * 86_400 -> "${s / 86_400}d"
            else -> "${s / (7 * 86_400)}w"
        }
    }

    /** "12s", "3m 7s", "1h 2m". */
    fun duration(secs: Long): String = when {
        secs < 60 -> "${secs}s"
        secs < 3600 -> "${secs / 60}m ${secs % 60}s"
        else -> "${secs / 3600}h ${(secs % 3600) / 60}m"
    }

    /** When a snoozed thread wakes: "Until 5:00 PM" today, else "Until Tue 9:00 AM". */
    fun until(ms: Long?, now: Long = System.currentTimeMillis(), zone: ZoneId = ZoneId.systemDefault()): String? {
        if (ms == null) return null
        val at = Instant.ofEpochMilli(ms).atZone(zone)
        return "Until " + if (at.toLocalDate() == Instant.ofEpochMilli(now).atZone(zone).toLocalDate()) time(at) else weekday(at)
    }

    /** A time of day by itself, as [time] says one. */
    fun time(hour: Int, minute: Int): String = java.time.LocalTime.of(hour.coerceIn(0, 23), minute.coerceIn(0, 59)).format(pattern(if (hours24) "HH:mm" else "h:mm a"))

    /** "9:00 AM", or "09:00". */
    fun time(at: ZonedDateTime): String = at.format(pattern(if (hours24) "HH:mm" else "h:mm a"))

    /** "Tue 9:00 AM". */
    fun weekday(at: ZonedDateTime): String = at.format(pattern(if (hours24) "EEE HH:mm" else "EEE h:mm a"))

    /** When something happened: "9:00 AM" today, "Tue 9:00 AM" this week, else "Oct 3, 9:00 AM". */
    fun day(ms: Long, now: Long = System.currentTimeMillis(), zone: ZoneId = ZoneId.systemDefault()): String {
        val at = Instant.ofEpochMilli(ms).atZone(zone)
        return when {
            at.toLocalDate() == Instant.ofEpochMilli(now).atZone(zone).toLocalDate() -> time(at)
            now - ms < 6 * 86_400_000L -> weekday(at)
            else -> at.format(pattern(if (hours24) "MMM d, HH:mm" else "MMM d, h:mm a"))
        }
    }

    /** After "It went to sleep": "at 9:00 AM" today, else with its day ("Tue 9:00 AM"). */
    fun at(ms: Long, now: Long = System.currentTimeMillis(), zone: ZoneId = ZoneId.systemDefault()): String {
        val whole = day(ms, now, zone)
        return if (whole == time(Instant.ofEpochMilli(ms).atZone(zone))) "at $whole" else whole
    }

    /** Tomorrow at 9:00, what the snooze picker starts at. */
    fun tomorrowMorning(now: ZonedDateTime = ZonedDateTime.now()): ZonedDateTime =
        now.plusDays(1).with(LocalTime.of(9, 0)).truncatedTo(ChronoUnit.MINUTES)

    private fun pattern(p: String) = DateTimeFormatter.ofPattern(p, Locale.getDefault())
}

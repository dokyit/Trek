package dev.trek.mobile.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.*
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale

@Serializable data class BotLast(val text: String, val at: Long, val mine: Boolean = false, val name: String? = null)
@Serializable data class BotLook(val character: String, val dressed: Boolean = false, val mood: String = "idle") {
    /** Its number, as [forRole] reads it. Null: a character this app doesn't know. */
    val number: Int? get() = characters.indexOf(character).takeIf { it >= 0 }?.let { it + 1 + if (dressed) 0 else characters.size }

    /** What it wears when dressed, as the computer says it. */
    val wears: String get() = when (character) {
        "bunny" -> "Bow"
        "axolotl" -> "Headphones"
        "frog", "bear" -> "Glasses"
        "dragon" -> "Bow tie"
        "fox" -> "Beanie"
        else -> "Scarf"
    }

    companion object {
        val characters = listOf("kitten", "bunny", "axolotl", "yeti", "frog", "bear", "dragon", "fox")

        fun forRole(pal: Int): BotLook {
            val animal = characters.getOrNull((pal - 1) % characters.size) ?: "bear"
            return BotLook(animal, pal <= characters.size)
        }
    }
}
@Serializable data class BotMessage(val id: String, val from: String, val text: String, val at: Long,
    val name: String? = null, val cut: Boolean = false, val files: List<String> = emptyList())
@Serializable data class BotConversation(val id: String, val title: String? = null, val at: Long, val waits: Boolean = false)
@Serializable data class BotUnsent(val id: String, val text: String, val why: String, val at: Long)
@Serializable data class BotChat(val bot_id: String, val conversation: String? = null,
    val messages: List<BotMessage> = emptyList(), val more: Boolean = false, val working: Boolean = false,
    val conversations: List<BotConversation> = emptyList(), val unsent: List<BotUnsent> = emptyList(),
    val cant_send: String? = null)
@Serializable data class BotThread(val thread_id: String, val title: String, val at: Long,
    val words: String? = null, val failed: Boolean = false)
@Serializable data class BotDid(val at: Long, val text: String, val failed: Boolean = false)
@Serializable data class BotMay(val words: String = "", val uses: List<String> = emptyList(), val starts: List<String> = emptyList(),
    /** What its hand-holding is called on the computer ("Supervised"). */
    val level: String = "")
@Serializable data class BotMemory(val text: String, val at: Long, val pinned: Boolean = false,
    /** What a change names it by, on a computer that takes one. */
    val id: String? = null)
@Serializable data class BotDetails(val bot_id: String, val instructions: String = "",
    val threads: List<BotThread> = emptyList(), val did: List<BotDid> = emptyList(),
    val schedule: String? = null, val next_run: Long? = null, val routine: String = "",
    val may: BotMay? = null, val memory: List<BotMemory> = emptyList(),
    @SerialName("edit") val editJson: JsonElement? = null) {
    /** What a form starts with, where the computer takes changes. In a shape this app doesn't know, there's none. */
    val edit: BotEditable? by lazy { editJson?.let { runCatching { wireJson.decodeFromJsonElement<BotEditable>(it) }.getOrNull() } }
}

data class ReadBotChat(val bot: String, val conversation: String? = null, val before: String? = null) : ClientMessage {
    override fun encode(id: String?) = obj("bot_chat", id) {
        put("bot_id", bot)
        conversation?.let { put("conversation", it) }
        before?.let { put("before", it) }
    }
}
data class BotSend(val bot: String, val conversation: String?, val text: String) : ClientMessage {
    override fun encode(id: String?) = obj("bot_send", id) {
        put("bot_id", bot)
        conversation?.let { put("conversation", it) }
        put("text", text)
    }
    override fun toString() = "BotSend($bot)"
}
data class BotSeen(val bot: String, val conversation: String?, val taken: List<String> = emptyList()) : ClientMessage {
    override fun encode(id: String?) = obj("bot_seen", id) {
        put("bot_id", bot)
        conversation?.let { put("conversation", it) }
        if (taken.isNotEmpty()) put("taken", buildJsonArray { taken.forEach { add(it) } })
    }
}
data class ReadBotPage(val bot: String) : ClientMessage {
    override fun encode(id: String?) = obj("bot_page", id) { put("bot_id", bot) }
}

fun List<BotRow>.chatOrder(): List<BotRow> {
    val lead = firstOrNull { it.lead }
    return sortedWith(compareBy<BotRow> {
        when {
            it == lead -> -1
            it.state in setOf(BotState.needs_you, BotState.needs_key, BotState.signed_out) -> 0
            it.state == BotState.working -> 1
            else -> 2
        }
    }.thenByDescending { it.last?.at })
}

fun botClock(at: Long): String = Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault())
    .format(DateTimeFormatter.ofPattern("h:mm a", Locale.US))

fun botTime(at: Long, now: Long, day: Boolean = false): String {
    val zone = ZoneId.systemDefault()
    val date = Instant.ofEpochMilli(at).atZone(zone)
    val days = ChronoUnit.DAYS.between(date.toLocalDate(), Instant.ofEpochMilli(now).atZone(zone).toLocalDate())
    return when {
        day && days == 0L -> "Today"
        day && days == 1L -> "Yesterday"
        !day && at <= now && now - at < 60000 -> "now"
        !day && days == 0L -> date.format(DateTimeFormatter.ofPattern("h:mm a", Locale.US))
        else -> date.format(DateTimeFormatter.ofPattern(if (days in 1..6) "EEE" else "MMM d", Locale.US))
    }
}

fun BotRow.line(now: Long, standing: Boolean = false): Pair<String?, String?> {
    val minutes = ((now - (since ?: now)) / 60000).coerceAtLeast(0)
    val stateWord = when (state) {
        BotState.needs_you -> "Needs you"
        BotState.needs_key -> "Needs its key"
        BotState.signed_out -> "Signed out"
        BotState.working -> "Working" + when {
            minutes >= 60 -> " ${minutes / 60}h ${minutes % 60}m"
            minutes > 0 -> " ${minutes}m"
            else -> ""
        }
        BotState.paused -> "Paused"
        BotState.error -> "Stopped"
        else -> words.trim().takeIf { it.isNotEmpty() && ' ' !in it && it != "Connected" }
    }
    val said = last?.takeIf { it.text.isNotEmpty() }?.let {
        when {
            it.mine -> "You: " + it.text
            !it.name.isNullOrBlank() -> it.name + ": " + it.text
            else -> it.text
        }
    }
    val more = words.trim().let {
        when {
            it == "Connected" || it.isEmpty() -> null
            stateWord != null && it.startsWith(stateWord, true) ->
                it.drop(stateWord.length).takeIf { rest -> rest.startsWith(':') }?.drop(1)?.trim()?.ifBlank { null }
            else -> it
        }
    }
    val detailText = when {
        state in setOf(BotState.error, BotState.needs_key, BotState.signed_out) -> more ?: said ?: detail
        standing -> doing?.takeIf { state == BotState.working || state == BotState.needs_you }
        state == BotState.working -> doing?.ifBlank { null } ?: said ?: detail
        else -> said ?: more ?: detail
    }
    return (stateWord ?: "Ready".takeIf { standing }) to detailText
}

package dev.trek.mobile.proto

import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import java.util.Locale

// A bot set up from here as on the computer (feature `bot_setup`, docs/MOBILE.md "Setting up a
// bot"): every kind New bot offers there with what it has to be given, and a change to one of
// Trek's own. What a bot may do is only read: its level, its connections and its rules are
// changed on the computer.

/** What a kind has to be given before it can work. */
@Serializable(with = BotNeedsSerializer::class)
enum class BotNeeds(val wire: String) {
    /** One of the user's mailboxes, and whose emails or what about start it. */
    MAIL("mail"),
    /** The CV, the job search, the GitHub profile: its `gives`. */
    CAREER("career"),
    /** A project that is a repository. */
    PROJECT("project"),
    /** Something this app doesn't know: that kind is made on the computer. */
    UNKNOWN("unknown"),
}

/** Read as text, not as an enum: a need this app doesn't know must not read as no need at all. */
object BotNeedsSerializer : KSerializer<BotNeeds> {
    override val descriptor = PrimitiveSerialDescriptor("dev.trek.BotNeeds", PrimitiveKind.STRING)
    override fun serialize(encoder: Encoder, value: BotNeeds) = encoder.encodeString(value.wire)
    override fun deserialize(decoder: Decoder): BotNeeds {
        val word = decoder.decodeString()
        return BotNeeds.entries.firstOrNull { it.wire == word } ?: BotNeeds.UNKNOWN
    }
}

/** Something a new bot can be given, by a switch. `on`: it starts on. */
@Serializable
data class BotGive(val key: String, val title: String, val note: String = "", val on: Boolean = false)

/** A kind of bot, as New bot on the computer lists it: a role, and what it takes to make one. */
@Serializable
data class BotKind(
    val key: String,
    val title: String,
    val blurb: String = "",
    val name: String = "",
    val pal: Int = 0,
    val instructions: String = "",
    /** The group it's in ("On a schedule"). None for Your own. */
    @SerialName("when") val group: String? = null,
    /** "Mondays at 09:00". */
    val runs: String = "",
    val schedule: String = "",
    val routine: String = "",
    val needs: BotNeeds? = null,
    @Serializable(with = LossyList::class) val gives: List<BotGive> = emptyList(),
    /** Why there's nothing to give it yet. */
    val missing: String? = null,
    @SerialName("may") val mayJson: JsonElement? = null,
    /** What it does with its work, whatever it may do. */
    val ends: String? = null,
    /** The character one made now gets, where another bot has the kind's own already. */
    val free: Int? = null,
) {
    /** In a shape this app doesn't know, it's left out and doesn't lose the kind. */
    val may: BotMay? by lazy { mayJson?.let { runCatching { wireJson.decodeFromJsonElement<BotMay>(it) }.getOrNull() } }

    /** Nothing is filled in for it. */
    val isOwn: Boolean get() = key == "own"

    /** The character its form starts with: none for Your own, until one is picked. */
    val stands: Int? get() = if (isOwn) null else free ?: pal

    /** A Study partner's instructions, schedule and folder are made on the computer. */
    val isStudyPartner: Boolean get() = key == "study"
}

/** The reply to `bot_kinds`. A kind in a shape this app doesn't know loses that kind, not the list. */
@Serializable
data class BotKinds(@Serializable(with = LossyList::class) val kinds: List<BotKind> = emptyList()) {
    /** In the computer's order, under its headings; Your own has none and comes last. */
    val groups: List<Pair<String?, List<BotKind>>> get() = kinds.groupBy { it.group }.toList()
}

/** What a bot's page says beside what it shows, for a form to change it. */
@Serializable
data class BotEditable(
    val name: String,
    val role: String = "",
    /** The agent it runs on; none: the default one. */
    val agent: String? = null,
    /** As [BotRuns] writes it; empty: it has no schedule. */
    val schedule: String = "",
    /** The page has only the start of these ("instructions", "routine"): they're changed on the computer. */
    val cut: List<String> = emptyList(),
    /** Why only its memory can be changed now. */
    val fixed: String? = null,
    /** Its character's number ([BotLook.forRole]); none: it has a picture of the user's own. */
    val pal: Int? = null,
)

/** A change to what a bot remembers. */
sealed interface NoteEdit {
    data class Add(val text: String) : NoteEdit
    data class Change(val id: String, val text: String) : NoteEdit
    data class Pin(val id: String, val pinned: Boolean) : NoteEdit
    data class Forget(val id: String) : NoteEdit

    fun json(): JsonObject = buildJsonObject {
        when (val note = this@NoteEdit) {
            is Add -> { put("kind", "add"); put("text", note.text) }
            is Change -> { put("kind", "change"); put("note_id", note.id); put("text", note.text) }
            is Pin -> { put("kind", "pin"); put("note_id", note.id); put("pinned", note.pinned) }
            is Forget -> { put("kind", "forget"); put("note_id", note.id) }
        }
    }
}

/** `bot_edit`: what isn't said (null) stays as it is. */
data class BotEdit(
    val botId: String,
    val name: String? = null,
    val role: String? = null,
    val instructions: String? = null,
    /** Empty: the default agent. */
    val agent: String? = null,
    /** Empty: no schedule. */
    val schedule: String? = null,
    val routine: String? = null,
    val memory: NoteEdit? = null,
    /** Another character, by its number ([BotLook.forRole]). */
    val pal: Int? = null,
) {
    /** It says nothing: there's nothing to save. */
    val isEmpty: Boolean get() = this == BotEdit(botId)

    companion object {
        /**
         * What was changed on `page`'s form, and nothing else: an edit made on the computer
         * meanwhile stays. `runs` is null while a schedule this app can't read is left as it is.
         */
        fun of(page: BotDetails, form: BotEditable, name: String, role: String, instructions: String, routine: String, agent: String, runs: BotRuns?, pal: Int? = form.pal): BotEdit {
            fun changed(now: String, was: String) = now.trim().takeIf { it != was.trim() }
            return BotEdit(
                page.bot_id,
                name = changed(name, form.name),
                role = changed(role, form.role),
                instructions = if ("instructions" in form.cut) null else changed(instructions, page.instructions),
                agent = changed(agent, form.agent.orEmpty()),
                schedule = runs?.let { changed(it.text, form.schedule) },
                routine = if ("routine" in form.cut) null else changed(routine, page.routine),
                pal = pal.takeIf { it != form.pal },
            )
        }
    }
}

/**
 * When a bot runs by itself, as it's picked: the computer takes it in the words of its own
 * schedule field, and runs it by its own clock.
 */
data class BotRuns(
    val kind: Kind = Kind.ASKED,
    val hour: Int = 9,
    val minute: Int = 0,
    /** 0 is Monday. */
    val day: Int = 0,
    /** 1 to 24. */
    val every: Int = 4,
) {
    enum class Kind(val title: String) {
        ASKED("When I ask"), DAILY("Every day"), WEEKDAYS("On weekdays"), WEEKLY("Once a week"), HOURS("Every few hours");

        /** It runs at a time of day. */
        val timed: Boolean get() = this == DAILY || this == WEEKDAYS || this == WEEKLY
    }

    /** "09:00". */
    val time: String get() = "%02d:%02d".format(Locale.US, hour.coerceIn(0, 23), minute.coerceIn(0, 59))
    private val weekday: String get() = days[day.coerceIn(0, 6)]
    private val gap: Int get() = every.coerceIn(1, 24)

    /** As the computer takes it: "daily 09:00", "weekdays 08:30", "mondays 09:00", "every 4h". Empty: it works when it's asked. */
    val text: String
        get() = when (kind) {
            Kind.ASKED -> ""
            Kind.DAILY -> "daily $time"
            Kind.WEEKDAYS -> "weekdays $time"
            Kind.WEEKLY -> "${weekday.lowercase(Locale.US)}s $time"
            Kind.HOURS -> "every ${gap}h"
        }

    /** In a sentence: "Every day at 09:00", "Mondays at 09:00", "Every 4 hours". */
    val said: String get() = said(time)

    /** As [said], with the time as [at] has it. */
    fun said(at: String): String = when (kind) {
        Kind.ASKED -> "When you ask"
        Kind.DAILY -> "Every day at $at"
        Kind.WEEKDAYS -> "On weekdays at $at"
        Kind.WEEKLY -> "${weekday}s at $at"
        Kind.HOURS -> hours(gap)
    }

    companion object {
        val days = listOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")

        /** "Every hour", "Every 4 hours". */
        fun hours(every: Int): String = if (every == 1) "Every hour" else "Every $every hours"

        /**
         * A schedule in the computer's words, back as what's picked. Null for one written some
         * other way: only what [text] writes itself is read.
         */
        fun of(text: String): BotRuns? {
            if (text.isEmpty()) return BotRuns()
            val first = text.substringBefore(' ')
            val rest = text.substringAfter(' ')
            val read = if (first == "every") {
                rest.removeSuffix("h").toIntOrNull()?.let { BotRuns(Kind.HOURS, every = it) }
            } else {
                val hour = rest.substringBefore(':').toIntOrNull() ?: return null
                val minute = rest.substringAfter(':').toIntOrNull() ?: return null
                when (first) {
                    "daily" -> BotRuns(Kind.DAILY, hour, minute)
                    "weekdays" -> BotRuns(Kind.WEEKDAYS, hour, minute)
                    else -> days.indexOfFirst { it.lowercase(Locale.US) + "s" == first }.takeIf { it >= 0 }
                        ?.let { BotRuns(Kind.WEEKLY, hour, minute, day = it) }
                }
            }
            return read?.takeIf { it.text == text }
        }
    }
}

data object GetBotKinds : ClientMessage {
    override fun encode(id: String?) = obj("bot_kinds", id) {}
}

/** Changes one of Trek's own bots; the reply is its page after. */
data class EditBot(val edit: BotEdit) : ClientMessage {
    override fun encode(id: String?) = obj("bot_edit", id) {
        put("bot_id", edit.botId)
        edit.name?.let { put("name", it) }
        edit.role?.let { put("role", it) }
        edit.instructions?.let { put("instructions", it) }
        edit.agent?.let { put("agent", it) }
        edit.schedule?.let { put("schedule", it) }
        edit.pal?.let { put("pal", it) }
        edit.routine?.let { put("routine", it) }
        edit.memory?.let { put("memory", it.json()) }
    }
    /** What it remembers about the user isn't for a log. */
    override fun toString() = "EditBot(${edit.botId})"
}

package dev.trek.mobile.model

import dev.trek.mobile.proto.CommandInfo

/**
 * The `/` picker over the composer, as the iPhone's `CommandPicker`: typing `/` at the start lists
 * the thread's slash commands (Trek's own first, then the agent's commands, skills and agents),
 * narrowed as the user types.
 */
object CommandRules {
    /** The text after the slash, while the message is still a command being named; null otherwise. */
    fun query(text: String): String? = if (text.startsWith("/") && '\n' !in text) text.drop(1) else null

    /** Names starting with the query first, then names containing it, then descriptions. */
    fun matches(commands: List<CommandInfo>, query: String): List<CommandInfo> {
        val q = query.lowercase()
        if (q.isEmpty()) return commands
        val prefix = commands.filter { it.name.lowercase().startsWith(q) }
        // A command typed out with its arguments under way: nothing left to pick.
        if (' ' in q) return prefix.filter { it.name.lowercase() != q.trim() }
        val inName = commands.filter { !it.name.lowercase().startsWith(q) && q in it.name.lowercase() }
        val inText = if (q.length < 2) emptyList() else commands.filter { q !in it.name.lowercase() && q in it.description.lowercase() }
        return prefix + inName + inText
    }
}

/** `/side`, as the composer reads it before anything goes to the computer. */
object SideCommand {
    const val NAME = "side"

    /**
     * What follows `/side` in [text] ("" for the command alone), or null when it isn't the command:
     * another one that starts the same (`/sidebar`), or a message that only mentions it.
     */
    fun question(text: String): String? {
        val t = text.trim()
        val command = "/$NAME"
        if (t.length < command.length || !t.substring(0, command.length).equals(command, ignoreCase = true)) return null
        val rest = t.substring(command.length)
        if (rest.isNotEmpty() && !rest[0].isWhitespace()) return null
        return rest.trim()
    }

    /** The message [question] came from, quotes first: how it goes back in the thread's composer. */
    fun typed(question: String): String {
        val (quotes, words) = Quote.split(question)
        return Quote.prepend(quotes, if (words.isEmpty()) "/$NAME" else "/$NAME $words")
    }

    /** Its row in the `/` picker, one of Trek's own. */
    val info = CommandInfo(NAME, "Ask a quick question beside this thread", "command", trek = true)

    /**
     * The computer's commands with `/side` among Trek's own: after the last of them, before the
     * agent's. A list not in yet stays empty (the picker waits for the computer's), and a computer
     * that lists one of its own keeps it.
     */
    fun adding(commands: List<CommandInfo>): List<CommandInfo> {
        if (commands.isEmpty() || commands.any { it.name == NAME }) return commands
        val at = commands.indexOfLast { it.trek } + 1
        return commands.toMutableList().apply { add(at, info) }
    }
}

/**
 * A message that is a slash command: it's read as one only where it comes first, so words quoted
 * ahead of it would make it an ordinary message.
 */
object SlashCommand {
    /** Trek's own, for a thread whose list isn't in yet. */
    private val TREK = setOf("new", "clear", "compact", "consult", "restate", "permissions", "access", "mode",
        "model", "usage", "context", "cost")
    const val NOT_QUOTED = "A command goes without quotes. Take the quote off, then send it again."

    /** Whether [text] starts with one of [commands] (or Trek's own); a path (`/usr/bin`) doesn't. */
    fun starts(text: String, commands: List<CommandInfo>): Boolean {
        if (!text.startsWith("/")) return false
        val name = text.drop(1).takeWhile { !it.isWhitespace() }.lowercase()
        return name.isNotEmpty() && (name in TREK || commands.any { it.name.substringBefore(' ').lowercase() == name })
    }
}

/** What the side chat's sheet shows. */
sealed interface SideChatPhase {
    /** The computer is being asked for the thread's side chat. */
    data object Finding : SideChatPhase
    /** None yet, or a new one asked for: the first message starts it. */
    data object Draft : SideChatPhase
    /** The side chat, by its qualified key. */
    data class Chat(val key: String) : SideChatPhase
    /** The computer couldn't say: why. */
    data class Unavailable(val why: String) : SideChatPhase

    companion object {
        /**
         * Where the sheet goes once the computer has said which side chat the thread has ([found],
         * null for none). A draft the user asked for ([fresh]) stays a draft.
         */
        fun found(now: SideChatPhase, found: String?, fresh: Boolean): SideChatPhase =
            if (fresh && now == Draft) now else found?.let(::Chat) ?: Draft

        /** The computer couldn't be asked: a chat or a draft on screen stays; a sheet still waiting says why. */
        fun failed(now: SideChatPhase, why: String): SideChatPhase = if (now == Finding) Unavailable(why) else now
    }
}

object SideChatWords {
    /** What a side chat is, in a sentence or two, naming the thread's agent and project. */
    fun blurb(agent: String, project: String?): String {
        // A project's name stays in one piece: no line ends at the hyphen in "trek-api".
        val place = project?.let { " in ${it.replace("-", "\u2060-\u2060")}" }.orEmpty()
        return "A side chat has a session of its own$place, so $agent carries on in the thread and hears none of it. It asks before every edit and command."
    }
}

object SwitchWords {
    /**
     * What the bar says, by whether a turn would be stopped (the computer's `switch_bar::sentence`,
     * with the phone's room): the lead, and what follows it.
     */
    fun sentence(to: String, running: Boolean): Pair<String, String> =
        "Your next message switches to $to." to
            if (running) "It stops this turn, and the conversation so far goes with it." else "The conversation so far goes with it."
}

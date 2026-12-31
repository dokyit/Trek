package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.ServerMessage
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update

/**
 * What to clone, read from what was typed: `owner/repo` on GitHub, or a repository's URL. The
 * computer checks it again (`CloneProjectRequest::check`).
 */
data class CloneSource(
    /** As git takes it. */
    val url: String,
    /** The repository's own name, for the project and its folder. */
    val name: String,
) {
    /**
     * The folder it goes in unless another is typed: its own, in the home folder there. Without the
     * dots a name starts with (`.github`): the computer takes no hidden folder.
     */
    val folder: String get() = "~/${name.trimStart('.').ifEmpty { "repo" }}"

    companion object {
        private val SCHEMES = setOf("https", "http", "ssh", "git")

        /** What was typed as a repository, or null when it isn't one. */
        fun of(text: String): CloneSource? {
            val typed = text.trim()
            if (typed.isEmpty() || typed.toByteArray().size > 2_048 || typed.startsWith("-") ||
                typed.any { it.isWhitespace() || it.code < 32 || it.code == 127 }) return null
            val scheme = typed.indexOf("://")
            val colon = typed.indexOf(':')
            val url = when {
                scheme >= 0 -> {
                    val rest = typed.substring(scheme + 3)
                    if (typed.substring(0, scheme).lowercase() !in SCHEMES || rest.isEmpty() || rest.startsWith("-")) return null
                    repository(typed, rest)
                }
                colon >= 0 -> {
                    // `user@host:path`: not a path on the computer, nor git's own helpers (`ext::…`).
                    val host = typed.substring(0, colon)
                    val path = typed.substring(colon + 1)
                    if (host.length < 2 || '/' in host || path.isEmpty() || path.startsWith(":")) return null
                    typed
                }
                else -> {
                    var parts = typed.split('/')
                    if (parts.last().isEmpty()) parts = parts.dropLast(1)
                    // A page's address pasted without its `https://`.
                    if (parts.size >= 3 && '.' in parts[0]) repository("https://$typed", typed)
                    else {
                        if (parts.size != 2 || !parts.all(::isName)) return null
                        "https://github.com/${parts[0]}/${parts[1].removeSuffix(".git")}.git"
                    }
                }
            }
            val name = url.split('/', ':').lastOrNull { it.isNotEmpty() }.orEmpty().removeSuffix(".git")
            return if (name.isEmpty() || name == "." || name == "..") null else CloneSource(url, name)
        }

        private fun isName(part: String): Boolean = part.isNotEmpty() && part != "." && part != ".." &&
            part.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "-_." }

        /** A page inside a repository on GitHub (its issues, a file) is the repository's. [rest]: what follows [url]'s scheme. */
        private fun repository(url: String, rest: String): String {
            val parts = rest.takeWhile { it != '?' && it != '#' }.split('/').filter { it.isNotEmpty() }
            if (parts.size < 3 || parts[0].lowercase() !in setOf("github.com", "www.github.com")) return url
            return "https://github.com/${parts[1]}/${parts[2].removeSuffix(".git")}.git"
        }

        /** [typed] as the computer takes a folder: under the home folder when it isn't said where. */
        fun folder(typed: String): String {
            val folder = typed.trim()
            val absolute = folder.startsWith("/") || folder.startsWith("~") || folder.getOrNull(1) == ':'
            return if (folder.isEmpty() || absolute) folder else "~/$folder"
        }
    }
}

/** A clone running on a computer, or how the last one ended. */
data class CloneRun(
    val name: String,
    val folder: String,
    /** The last thing git said. */
    val line: String = "",
    /** The project it became, by its id on that computer. */
    val project: String? = null,
    /** Why it didn't. */
    val error: String? = null,
) {
    val running: Boolean get() = project == null && error == null

    /** How far the part git is at has come, where it says ("Receiving objects:  42% (…)"). */
    val fraction: Float?
        get() {
            val percent = line.indexOf('%')
            if (percent < 0) return null
            return line.substring(0, percent).takeLastWhile { it in '0'..'9' }.toIntOrNull()?.let { minOf(100, it) / 100f }
        }

    companion object {
        /** A large repository on a slow line takes this long, and the computer says how it ends. */
        const val WAIT_MS = 30 * 60_000L
    }
}

/**
 * The clone each computer runs for this phone, one at a time. Kept while the app runs, so closing
 * its sheet doesn't lose it: the computer goes on either way, and how it ended is said in a toast.
 */
class Clones(
    private val ask: suspend (hostId: String, message: HomeMessage.CloneProject) -> ServerMessage,
    private val name: (hostId: String) -> String,
    private val later: (suspend () -> Unit) -> Unit,
    private val show: (text: String, error: Boolean) -> Unit,
) {
    private val _runs = MutableStateFlow<Map<String, CloneRun>>(emptyMap())
    /** By computer: the clone running there, or how the last one asked for here ended. */
    val runs: StateFlow<Map<String, CloneRun>> = _runs

    /** Which asking a computer's run is: an answer to one before it changes nothing. Changed with the run, under its lock. */
    private val asked = HashMap<String, Any>()

    /** Computers whose clone sheet is up, and says how it goes. */
    private val sheets: MutableSet<String> = ConcurrentHashMap.newKeySet<String>()

    fun shown(hostId: String, up: Boolean) {
        if (up) sheets.add(hostId) else sheets.remove(hostId)
    }

    /** Clones [source] into [folder] on that computer, which adds it as a project. */
    fun start(hostId: String, source: CloneSource, folder: String) {
        val mine = Any()
        synchronized(asked) {
            if (_runs.value[hostId]?.running == true) return
            asked[hostId] = mine
            _runs.update { it + (hostId to CloneRun(source.name, folder)) }
        }
        val machine = name(hostId)
        later work@{
            var project: String? = null
            var error: String? = null
            try {
                project = (ask(hostId, HomeMessage.CloneProject(source.url, folder, source.name)) as? ServerMessage.Ack)?.projectId
                if (project == null) error = "$machine didn't say how it ended."
            } catch (e: RequestFailed) {
                // The computer goes on by itself: its project turns up in the list if it worked.
                error = if (e.code == RequestFailed.UNSURE) "$machine didn't say how it ended. If it worked, ${source.name} turns up among its projects."
                    else e.message ?: "$machine didn't take that."
            }
            // In one step: forgotten and asked again between the two, the answer would end the new one.
            synchronized(asked) {
                if (asked[hostId] !== mine) return@work
                change(hostId) { it.copy(project = project, error = error) }
            }
            if (hostId in sheets) return@work
            if (error == null) show("Cloned ${source.name} on $machine", false) else show("Couldn't clone ${source.name}: $error", true)
        }
    }

    /** `clone_progress`: a line git said. */
    fun progress(hostId: String, folder: String, line: String) =
        change(hostId) { if (it.running && it.folder == folder) it.copy(line = line) else it }

    /** The computer was unpaired, or its connection made anew: nothing tells how its clone goes any more. */
    fun forget(hostId: String) = synchronized(asked) {
        asked.remove(hostId)
        _runs.update { it - hostId }
    }

    private fun change(hostId: String, with: (CloneRun) -> CloneRun) =
        _runs.update { runs -> runs[hostId]?.let { runs + (hostId to with(it)) } ?: runs }
}

package dev.trek.mobile.phone

import dev.trek.mobile.model.Prefs
import dev.trek.mobile.model.StepWords
import dev.trek.mobile.proto.wireJson
import kotlin.random.Random
import kotlinx.serialization.encodeToString

// Several accounts of one service on this phone (docs/PHONE_STANDALONE.md, "Accounts"): two
// OpenRouter accounts, a work and a personal ChatGPT. Each is an agent of its own to threads
// (`direct:openrouter#…`), so a thread stays on the account it was started on until the user moves it.

/**
 * How an account is told from another of the same service: after a `#`, in the agent's key and in
 * the name its key, token and model list are kept under. One saved before there could be several has
 * none and stays as it is; no other is ever given its name.
 */
object AccountKey {
    const val MARK = '#'

    /** The service without the account: `openrouter#k3x` and `openrouter` are both `openrouter`. */
    fun base(key: String): String = key.substringBefore(MARK)

    /** Which account, where the key says. */
    fun slot(key: String): String? = if (MARK in key) key.substringAfter(MARK) else null

    /**
     * The name for one more account of `provider`: a slot nobody had (made from the time, so names
     * sort oldest first). Not the plain name when it's free: an account removed from here had that
     * one, and its threads aren't this account's.
     */
    fun next(provider: String, taken: Set<String>, now: Long): String {
        while (true) {
            val name = "$provider$MARK${now.toString(36)}${Random.nextInt(36, 1296).toString(36)}"
            if (name !in taken) return name
        }
    }
}

/** One account of a service this phone calls with a key or a sign-in of the user's. */
data class PhoneAccount(
    /** What its key is kept under ([AccountKey]). */
    val name: String,
    val provider: String,
    /** The user's own name for it. */
    val label: String? = null,
    /** Who it is, as the service said at the sign-in. */
    val who: String? = null,
    /** Signed in with the browser, not with a key pasted here. */
    val signedIn: Boolean = false,
    /** The sign-in has ended: it can't run anything until the user signs in again. */
    val ended: Boolean = false,
) {
    val agentKey: String get() = "direct:$name"

    /**
     * As lists show it. One nobody named is called by its service, and its number where there are
     * several: "MiniMax", "MiniMax 2".
     */
    fun title(all: List<PhoneAccount>): String {
        (label ?: who)?.let { return it }
        val service = PhoneCatalog.provider(provider)?.name ?: provider
        val i = all.sortedBy { it.name }.indexOfFirst { it.name == name }
        return if (all.size > 1 && i >= 0) "$service ${i + 1}" else service
    }
}

/** The names the user gives accounts. Not secrets. */
class AccountLabels(private val prefs: Prefs) {
    private fun all(): Map<String, String> = prefs.map(KEY)
    fun label(account: String): String? = all()[account]

    /** Null or nothing but spaces: the account's own name again. */
    @Synchronized
    fun set(label: String?, account: String) {
        val words = label.orEmpty().trim().take(LONGEST)
        prefs.keep(KEY, if (words.isEmpty()) all() - account else all() + (account to words))
    }

    companion object {
        /** As long as the computer allows (`accounts.rs`, `LABEL_MAX`). */
        const val LONGEST = 32
        private const val KEY = "account.labels"

        /** For a chip: an email without its domain, and nothing longer than a word or two. */
        fun short(label: String): String {
            val name = label.substringBefore('@')
            return if (name.length > 14) name.take(13) + "…" else name
        }
    }
}

/** Which account of a service new threads use, where there are several. */
class AccountDefaults(private val prefs: Prefs) {
    fun name(provider: String): String? = prefs.string("account.default.$provider")
    fun set(name: String?, provider: String) = prefs.set("account.default.$provider", name)
}

/** A turn stopped by the account's usage limit, or by its credit running out. `resets`: when it goes on, where the service says. */
open class PhoneLimitReached(words: String, val resets: Long? = null) : PhoneProviderError(words)

/**
 * The accounts that ran out, by agent key, until they reset; or for an hour where the service
 * doesn't say when (as the computer counts it), so another try isn't kept from the user for long.
 */
class PhoneLimits(private val prefs: Prefs, private val now: () -> Long = System::currentTimeMillis, private val changed: () -> Unit = {}) {
    private fun all(): Map<String, Long> = prefs.map(KEY)

    /** The agents at their limit now. */
    fun out(): Set<String> = now().let { t -> all().filterValues { it > t }.keys }
    fun isOut(agent: String): Boolean = agent in out()

    @Synchronized
    fun mark(agent: String, until: Long?) {
        val t = now()
        store(all().filterValues { it > t } + (agent to maxOf(until ?: 0, t + if (until == null) UNKNOWN else 1000)))
    }

    @Synchronized
    fun clear(agent: String) {
        val kept = all()
        if (agent in kept) store(kept - agent)
    }

    private fun store(all: Map<String, Long>) {
        prefs.keep(KEY, all)
        changed()
    }

    companion object {
        const val UNKNOWN = 3_600_000L
        private const val KEY = "account.limits"
    }
}

/**
 * What each account answered on this phone in the last seven days, counted here: for the services
 * that give no figure of their own, and beside those that do.
 */
class PhoneTally(private val prefs: Prefs, private val now: () -> Long = System::currentTimeMillis) {
    data class Week(val answers: Int = 0, val tokens: Int = 0) {
        /** "12 answers · 48K tokens on this phone in the last 7 days". */
        val words: String?
            get() {
                if (answers <= 0) return null
                val used = if (tokens > 0) " · ${StepWords.tokens(tokens.toLong())} tokens" else ""
                return "$answers answer${if (answers == 1) "" else "s"}$used on this ${ThisDevice.NOUN} in the last 7 days"
            }
    }

    /** By agent, then by day: answers and tokens. */
    private fun all(): Map<String, Map<Long, List<Int>>> = prefs.map(KEY)
    private val today get() = now() / 86_400_000

    @Synchronized
    fun add(agent: String, tokens: Int) {
        val kept = all()
        val days = kept[agent].orEmpty().filterKeys { it > today - 7 }
        val was = days[today]?.takeIf { it.size == 2 } ?: listOf(0, 0)
        prefs.keep(KEY, kept + (agent to days + (today to listOf(was[0] + 1, was[1] + maxOf(tokens, 0)))))
    }

    fun week(agent: String): Week = all()[agent].orEmpty().filter { (d, n) -> d > today - 7 && n.size == 2 }.values
        .fold(Week()) { sum, n -> Week(sum.answers + n[0], sum.tokens + n[1]) }

    @Synchronized
    fun forget(agent: String) = prefs.keep(KEY, all() - agent)

    private companion object { const val KEY = "account.tally" }
}

private inline fun <reified K, reified V> Prefs.map(key: String): Map<K, V> =
    string(key)?.let { runCatching { wireJson.decodeFromString<Map<K, V>>(it) }.getOrNull() }.orEmpty()

private inline fun <reified K, reified V> Prefs.keep(key: String, all: Map<K, V>) = set(key, if (all.isEmpty()) null else wireJson.encodeToString(all))

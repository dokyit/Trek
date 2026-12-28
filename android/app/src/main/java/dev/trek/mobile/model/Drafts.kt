package dev.trek.mobile.model

import dev.trek.mobile.proto.wireJson
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable

/**
 * What was typed and not sent, by thread (the iPhone's `DraftBook`): kept so that leaving a
 * thread, or Android ending the app in the background, doesn't lose it. Keys are qualified thread
 * keys (`host:thread`), so two computers' threads of the same id keep their own; the new-thread
 * sheet has a key of its own.
 *
 * Bounded: the newest [KEEP] drafts, each cut to [MAX_LENGTH] characters, none older than
 * [MAX_AGE_MS]. A plain value, so its rules are tested without a file or a screen.
 */
@Serializable
data class DraftBook(val entries: Map<String, Entry> = emptyMap()) {
    /** `at`: when it was last changed, in milliseconds since 1970. */
    @Serializable
    data class Entry(val text: String, val at: Long)

    fun text(key: String): String? = entries[key]?.text

    val isEmpty: Boolean get() = entries.isEmpty()

    /** Keeps `text` for `key`; nothing but whitespace is no draft. The same book when nothing changed. */
    fun set(key: String, text: String, now: Long): DraftBook {
        if (text.isBlank()) return clear(key)
        val kept = if (text.length > MAX_LENGTH) text.take(MAX_LENGTH) else text
        if (entries[key]?.text == kept) return this
        val all = entries + (key to Entry(kept, now))
        if (all.size <= KEEP) return DraftBook(all)
        // Over the count: the ones left longest go.
        val oldest = all.entries.filter { it.key != key }.sortedBy { it.value.at }.take(all.size - KEEP).map { it.key }.toSet()
        return DraftBook(all - oldest)
    }

    fun clear(key: String): DraftBook = if (key in entries) DraftBook(entries - key) else this

    /** Drops what hasn't been touched for [MAX_AGE_MS]. */
    fun prune(now: Long): DraftBook {
        val floor = now - MAX_AGE_MS
        val left = entries.filterValues { it.at >= floor }
        return if (left.size == entries.size) this else DraftBook(left)
    }

    /** Drops every draft for `host`'s threads (the computer was unpaired). */
    fun forget(host: String): DraftBook {
        val left = entries.filterKeys { !it.startsWith("$host:") }
        return if (left.size == entries.size) this else DraftBook(left)
    }

    companion object {
        const val KEEP = 50
        const val MAX_LENGTH = 20_000
        const val MAX_AGE_MS = 30L * 24 * 3600 * 1000
    }
}

/**
 * The drafts and where they're kept: the app's own preferences on this phone. A change is written
 * a moment later (with no [scope], at once); [flush] writes now, for when the app leaves the front.
 */
class DraftStore(private val prefs: Prefs, private val scope: CoroutineScope? = null, private val now: () -> Long = System::currentTimeMillis) {
    private var book = read()
    private var dirty = false
    private var scheduled = false
    private val _kept = MutableStateFlow(book.entries.keys.toSet())
    /** Whose drafts there are, for the list's pencil: the same with every letter typed in one. */
    val kept: StateFlow<Set<String>> = _kept

    init {
        val pruned = book.prune(now())
        if (pruned !== book) {
            book = pruned
            changed()
        }
    }

    /** Every draft kept, by key. */
    @Synchronized fun all(): Map<String, String> = book.entries.mapValues { it.value.text }

    @Synchronized fun text(key: String): String? = book.text(key)

    @Synchronized fun set(key: String, text: String) = update(book.set(key, text, now()))

    @Synchronized fun clear(key: String) = update(book.clear(key))

    @Synchronized fun forget(host: String) = update(book.forget(host))

    /** Writes now what's waiting to be written: the app is leaving the front, and Android may end it from here on. */
    @Synchronized fun flush() {
        if (!dirty) return
        dirty = false
        prefs.set(KEY, if (book.isEmpty) null else wireJson.encodeToString(DraftBook.serializer(), book))
    }

    private fun update(next: DraftBook) {
        if (next === book) return
        book = next
        changed()
    }

    private fun changed() {
        dirty = true
        _kept.value = book.entries.keys.toSet()
        val scope = scope ?: return flush()
        if (scheduled) return
        scheduled = true
        scope.launch {
            delay(WRITE_AFTER_MS)
            synchronized(this@DraftStore) { scheduled = false }
            flush()
        }
    }

    private fun read(): DraftBook =
        prefs.string(KEY)?.let { runCatching { wireJson.decodeFromString(DraftBook.serializer(), it) }.getOrNull() } ?: DraftBook()

    private companion object {
        const val KEY = "drafts"
        const val WRITE_AFTER_MS = 600L
    }
}

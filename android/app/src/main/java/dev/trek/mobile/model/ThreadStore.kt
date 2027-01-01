package dev.trek.mobile.model

import dev.trek.mobile.proto.Item

/**
 * One thread's transcript as the phone holds it: items in the order the computer sent them, each
 * replaced in place when it changes (text streaming, a tool finishing, a request answered).
 */
data class ThreadStore(
    val items: List<Item> = emptyList(),
    /** The newest seq seen, for `subscribe` with `after_seq`. */
    val seq: Long = 0,
    /** Earlier items exist that weren't sent (`transcript_before` pages them in). */
    val more: Boolean = false,
    val loaded: Boolean = false,
    /** Counts rewrites: a page asked for before one belongs to a transcript that no longer is. */
    val generation: Int = 0,
    /** What was kept below a page sent whole and isn't yet checked against it: [fill] does. */
    val gap: Gap? = null,
) {
    /**
     * Before the item [before] (the first of a page sent whole), [missing] items aren't here, and
     * the [limit] items before it are asked for: the missing ones and enough of what was kept to
     * see whether it still stands. [moved]: what was kept right before them doesn't (a card moved
     * down a long thread, and everything after it with another id), so more of it is asked for.
     */
    data class Gap(val before: String, val limit: Int, val missing: Int, val moved: Boolean = false)

    /**
     * A `transcript` reply. Not `reset`: its items continue what's here. `reset`: the page sent
     * whole, which doesn't say why (a rewind, a rewrite, this phone falling behind, a reconnect,
     * the computer dropping a turn's empty thoughts as it ends). The page tells ([fit]):
     * - it lines up with what's here: it continues it, and the earlier pages the reader went back
     *   to stay;
     * - it starts before everything here: it replaces it;
     * - anything else is a rewrite: the page replaces what's here from where it starts. The
     *   computer's ids are positions, and a rewrite only changes the transcript from some point
     *   on, so items held from before the page's first position are still what they were: they
     *   stay, and a reader up among them stays with them.
     * Items already held that are newer than the reply (sent after it was made) stay.
     */
    fun transcript(reset: Boolean, items: List<Item>, seq: Long, more: Boolean): ThreadStore {
        if (!reset) {
            var s = this
            for (i in items) s = s.upsert(i)
            return s.copy(seq = maxOf(seq, s.seq), loaded = true)
        }
        val f = if (loaded) fit(items, this.items) else Fit.Rewritten
        var s = when (f) {
            // A hole further up that's still being filled stays one.
            is Fit.Continues -> copy(items = closingMissed(this.items.take(f.keep), items))
            Fit.Covers -> copy(items = emptyList(), more = more, gap = null)
            Fit.Rewritten -> {
                val first = items.filter { it.id.startsWith("i") }.minByOrNull { position(it.id) ?: Long.MAX_VALUE }
                val start = first?.let { position(it.id) }
                // What's above a hole not filled yet goes: only what follows it runs on into the page.
                val held = gap?.takeIf { it.missing > 0 || it.moved }?.let { g -> this.items.dropWhile { it.id != g.before } } ?: this.items
                var kept = if (start == null || !more) emptyList()
                else held.filter { !it.id.startsWith("r") && (position(it.id) ?: Long.MAX_VALUE) < start }
                val top = kept.filter { it.id.startsWith("i") }.mapNotNull { position(it.id) }.maxOrNull()
                val missing = if (start != null && top != null) (start - top - 1).coerceIn(0L, BRIDGE.toLong() + 1).toInt() else 0
                // The page's first item is the one held under its id: nothing before it moved, so
                // what was kept stands. Otherwise (items dropped or added before it, or a hole) it's
                // checked against the items before the page, and the missing ones come with them.
                val stands = first != null && this.items.any { it.id == first.id && same(it, first) }
                val limit = missing + CHECK
                // Bound the whole catch-up, even for an implausibly large id.
                if (missing > BRIDGE) kept = emptyList()
                ThreadStore(
                    items = kept, more = if (kept.isEmpty()) more else this.more, generation = generation + 1,
                    gap = if (kept.isNotEmpty() && first != null && (missing > 0 || !stands)) Gap(first.id, minOf(limit, MAX_FILL), missing) else null,
                )
            }
        }
        val page = when (f) {
            is Fit.Continues -> keepingAnswered(this.items.drop(f.keep), items)
            Fit.Covers -> keepingAnswered(this.items, items)
            Fit.Rewritten -> items
        }
        for (i in page) s = s.upsert(i)
        for (newer in this.items.filter { it.seq > seq }) s = s.upsert(newer)
        return s.copy(seq = maxOf(seq, s.seq), loaded = true)
    }

    /** How a page sent whole sits on what's here. */
    sealed interface Fit {
        /** It carries on from the item at this index here: the items before it stay. */
        data class Continues(val keep: Int) : Fit
        /** It starts before everything here and holds all of it. */
        data object Covers : Fit
        /** It isn't what's here any more, or shares nothing with it. */
        data object Rewritten : Fit
    }

    /**
     * An `item`: a new id is appended, a known one replaced where it stands, unless what's held is
     * newer (a higher `seq`): an older copy never undoes a later change.
     */
    fun upsert(item: Item): ThreadStore {
        val i = items.indexOfFirst { it.id == item.id }
        if (i >= 0 && items[i].seq > item.seq) return this
        val next = if (i >= 0) items.toMutableList().also { it[i] = item } else items + item
        return copy(items = next, seq = maxOf(seq, item.seq))
    }

    /**
     * The items before [gap] (a `transcript_page`), checked against what was kept: kept items stay
     * up to the first that the computer no longer has as it was, and the page's items take over
     * from there, the missing ones included. When that's the page's very first, what was kept
     * before it is checked too: another [gap]. A page for an earlier [generation] is for a
     * transcript that no longer is.
     */
    fun fill(found: List<Item>, generation: Int): ThreadStore {
        val gap = gap ?: return this
        if (generation != this.generation) return this
        val at = items.indexOfFirst { it.id == gap.before }.takeIf { it >= 0 } ?: return copy(gap = null)
        val head = items.take(at)
        val tail = items.drop(at)
        val later = tail.mapTo(HashSet()) { it.id }
        val got = found.distinctBy { it.id }.filter { it.id !in later && position(it.id) != null }
        if (got.isEmpty()) return copy(gap = null)
        val held = head.associateBy { it.id }
        val from = got.firstOrNull { f -> held[f.id]?.let { !same(it, f) } ?: true }?.let { position(it.id) } ?: Long.MAX_VALUE
        // What still stands is taken as the computer has it now (a thought that has its words).
        val now = got.associateBy { it.id }
        val keep = head.filter { (position(it.id) ?: Long.MIN_VALUE) < from }.map { now[it.id] ?: it }
        val add = got.filter { position(it.id)!! >= from }
        val first = got.first()
        val further = position(first.id) == from && keep.isNotEmpty()
        return copy(items = keep + add + tail, gap = if (further) Gap(first.id, MAX_FILL, missing = 0, moved = true) else null)
    }

    /** A page of earlier items: put before what's here, each id once, leaving out ids already held. */
    fun page(earlier: List<Item>, more: Boolean): ThreadStore {
        val held = items.mapTo(HashSet()) { it.id }
        return copy(items = earlier.distinctBy { it.id }.filter { it.id !in held } + items, more = more)
    }

    /**
     * Where the next page of earlier items ends: the first item that stands in order (`i…`, or a
     * turn's changes, `c…`). Requests (`r…`) sit at a page's end and don't count.
     */
    val pageBefore: String? get() = items.firstOrNull { it.id.startsWith("i") || it.id.startsWith("c") }?.id

    /** Requests still waiting for an answer, oldest first: what's pinned over the composer. */
    val pending: List<Item> get() = items.filter { it.isPendingRequest }

    companion object {
        /** The most items one page fills in after a page sent whole (the computer's `transcript_before` limit). */
        const val MAX_FILL = 500
        const val BRIDGE = 12_000

        /** How many items kept below a page sent whole are checked against the computer's. */
        const val CHECK = 100

        /** Items that stand in order on both sides: not requests (a page puts them at its end) nor a turn's changes. */
        private fun stands(i: Item) = i.kind !in setOf("approval", "question", "plan", "changes") && !i.id.startsWith("r")

        /**
         * Whether `page` (the last items as the computer has them now) is the transcript `here`,
         * further on (the iPhone's `ThreadStore.fit`). Where they overlap each pair must be the
         * same item ([same]), not only the same id; and the page must reach as far as what's here.
         */
        fun fit(page: List<Item>, here: List<Item>): Fit {
            val mine = here.indices.filter { stands(here[it]) }
            val theirs = page.filter(::stands)
            val first = theirs.firstOrNull() ?: return Fit.Rewritten
            val oldest = mine.firstOrNull() ?: return Fit.Rewritten
            val at = mine.indexOfFirst { here[it].id == first.id }
            if (at >= 0) {
                val tail = mine.drop(at)
                if (tail.size > theirs.size || !tail.zip(theirs).all { (h, t) -> same(here[h], t) }) return Fit.Rewritten
                return Fit.Continues(mine[at])
            }
            val from = theirs.indexOfFirst { it.id == here[oldest].id }
            if (from >= 0) {
                val tail = theirs.drop(from)
                if (mine.size > tail.size || !mine.zip(tail).all { (h, t) -> same(here[h], t) }) return Fit.Rewritten
                return Fit.Covers
            }
            return Fit.Rewritten
        }

        /** `b` is `a` as it is now: the same id, and what an item keeps for life the same. */
        fun same(a: Item, b: Item): Boolean = a.id == b.id && alike(a, b)

        /**
         * `b` says what `a` says, whatever its id: a message's words and time, a tool call's id,
         * a turn end's time, a card's key, how an answer or thought starts. What changes as an item goes on (an
         * answer growing, a tool finishing) doesn't count. Used to find the reader's row again
         * after the ids moved.
         */
        fun alike(a: Item, b: Item): Boolean {
            if (a.kind != b.kind) return false
            return when (a.kind) {
                "user" -> a.text == b.text && a.at == b.at
                "tool" -> a.call_id == b.call_id
                "assistant", "reasoning" -> {
                    val x = a.text.orEmpty(); val y = b.text.orEmpty()
                    val n = minOf(x.length, y.length, 48)
                    x.take(n) == y.take(n) && (n > 0 || a.at == b.at)
                }
                "turn_end" -> a.at == b.at
                // It has neither words nor a time of its own.
                "card" -> a.card?.key == b.card?.key
                else -> a.at == b.at && a.text == b.text
            }
        }

        /**
         * What an item says, as a key that stays when its id moves ([alike]): how the reader's row
         * is found again after a page sent whole.
         */
        fun mark(i: Item): String = when (i.kind) {
            "user" -> "user|${i.at}|${i.text}"
            "tool" -> "tool|${i.call_id ?: i.id}"
            "assistant", "reasoning" -> i.text.orEmpty().take(48).let { if (it.isEmpty()) "${i.kind}|${i.at}" else "${i.kind}|$it" }
            "turn_end" -> "turn_end|${i.at}"
            "card" -> "card|${i.card?.key}"
            else -> "${i.kind}|${i.at}|${i.text.orEmpty().take(48)}"
        }

        /** An item's place in the transcript: `i<n>` and its turn's changes `c<n>`; null for others. */
        fun position(id: String): Long? =
            if (id.length > 1 && (id[0] == 'i' || id[0] == 'c')) id.substring(1).toLongOrNull() else null

        /** `kept` with each request still waiting there but not open in `open` (a page carries every open one) closed. */
        /** Older computers can omit answers after a reconnect. Preserve their place only on a matching page. */
        fun keepingAnswered(replaced: List<Item>, page: List<Item>): List<Item> {
            val sent = page.mapTo(hashSetOf()) { it.id }
            val after = mutableMapOf<String, MutableList<Item>>()
            var previous: String? = null
            for (item in replaced) {
                if (item.kind == "approval" || item.kind == "question" || item.kind == "plan") {
                    if (!item.isPendingRequest && item.id !in sent && previous != null)
                        after.getOrPut(previous) { mutableListOf() }.add(item)
                } else if (item.id in sent) previous = item.id
            }
            if (after.isEmpty()) return page
            return buildList { for (item in page) { add(item); addAll(after[item.id].orEmpty()) } }
        }

        private fun closingMissed(kept: List<Item>, open: List<Item>): List<Item> {
            val stillOpen = open.filter { it.isPendingRequest }.mapTo(HashSet()) { it.id }
            return kept.filter { !it.isPendingRequest || it.id in stillOpen }
        }
    }
}

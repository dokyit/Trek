package dev.trek.mobile.proto

import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

// The live cards a thread's agent leaves for work it pushed out: a pull request, a workflow run, a
// release (on the wire a `card` item, crates/trek-remote/src/protocol/cards.rs). The computer sends
// a card again, under the same item id, whenever it moves on. Read leniently, as the iPhone reads
// it: a missing field gets its default, a value this app doesn't know gets the fallback, and a
// list element that doesn't read is left out.

enum class CardKind(val wire: String) {
    PR("pr"), RELEASE("release"), RUN("run"), OTHER("other");

    companion object {
        fun of(s: String?): CardKind = entries.firstOrNull { it.wire == s && it != OTHER } ?: OTHER
    }
}

enum class CardPhase(val wire: String, val label: String) {
    CREATING("creating", "Creating"),
    OPEN("open", "Open"),
    CHECKING("checking", "Checking"),
    CONFLICTED("conflicted", "Conflicts"),
    READY("ready", "Ready to merge"),
    MERGING("merging", "Merging"),
    MERGED("merged", "Merged"),
    CLOSED("closed", "Closed"),
    RELEASING("releasing", "Releasing"),
    PUBLISHED("published", "Published"),
    PASSED("passed", "Passed"),
    FAILED("failed", "Failed"),
    OTHER("other", "Updated");

    /** Nothing more to follow. */
    val terminal: Boolean get() = this == MERGED || this == CLOSED || this == PUBLISHED || this == PASSED || this == FAILED

    companion object {
        fun of(s: String?): CardPhase = entries.firstOrNull { it.wire == s && it != OTHER } ?: OTHER
    }
}

enum class CheckState(val wire: String) {
    QUEUED("queued"), RUNNING("running"), PASS("pass"), FAIL("fail"), SKIPPED("skipped");

    val pending: Boolean get() = this == QUEUED || this == RUNNING

    companion object {
        /** Skipped, neutral, cancelled and anything newer read as skipped. */
        fun of(s: String?): CheckState = entries.firstOrNull { it.wire == s } ?: SKIPPED
    }
}

/** A card's buttons, as on the computer. */
enum class CardAction(val wire: String) {
    MERGE("merge"), RESOLVE("resolve"), RERUN("rerun");

    companion object {
        fun of(s: String?): CardAction? = entries.firstOrNull { it.wire == s }
    }
}

/** [cancelled]: it was cancelled; its [state] is then skipped. */
data class CardCheck(val name: String, val state: CheckState, val cancelled: Boolean = false) {
    /** It counts in "26 of 36 passed": all but the skipped, which were never going to run here. */
    val counts: Boolean get() = state != CheckState.SKIPPED || cancelled
}

/** A run's or release's job. */
data class CardStage(val label: String, val state: CheckState, val startedMs: Long? = null, val endedMs: Long? = null)

data class CardCommit(val title: String, val oid: String, val author: String? = null, val committedMs: Long? = null)

/** A card as the computer sends it. Every field may be missing (the computer leaves out empty ones). */
data class RemoteCard(
    /** Stable for the card in its thread: what `card_action` names and the composer's chip follows. */
    val key: String = "",
    val kind: CardKind = CardKind.PR,
    val phase: CardPhase = CardPhase.CREATING,
    val title: String = "",
    val number: Long? = null,
    val url: String? = null,
    val head: String = "",
    val base: String = "",
    val repo: String? = null,
    val commits: Int? = null,
    /** Newest first. */
    val history: List<CardCommit> = emptyList(),
    val added: Int? = null,
    val removed: Int? = null,
    val checks: List<CardCheck> = emptyList(),
    val conflicts: List<String> = emptyList(),
    val resolved: List<String> = emptyList(),
    val resolving: Boolean = false,
    val merging: Boolean = false,
    val branchDeleted: Boolean = false,
    val step: String = "",
    val version: String = "",
    val channel: String = "",
    val stages: List<CardStage> = emptyList(),
    val subject: String = "",
    val event: String = "",
    val createdMs: Long = 0,
    val phaseAtMs: Long = 0,
    val startedMs: Long = 0,
    val endedMs: Long = 0,
    val actions: List<CardAction> = emptyList(),
    val notesUrl: String? = null,
) {
    /** As the computer would send it. */
    fun toJson(): JsonObject = buildJsonObject {
        put("key", key)
        put("kind", kind.wire)
        put("phase", phase.wire)
        put("title", title)
        number?.let { put("number", it) }
        url?.let { put("url", it) }
        if (head.isNotEmpty()) put("head", head)
        if (base.isNotEmpty()) put("base", base)
        repo?.let { put("repo", it) }
        commits?.let { put("commits", it) }
        if (history.isNotEmpty()) put("history", buildJsonArray {
            history.forEach { c ->
                add(buildJsonObject {
                    put("title", c.title)
                    put("oid", c.oid)
                    c.author?.let { put("author", it) }
                    c.committedMs?.let { put("committed_ms", it) }
                })
            }
        })
        added?.let { put("added", it) }
        removed?.let { put("removed", it) }
        if (checks.isNotEmpty()) put("checks", buildJsonArray {
            checks.forEach { c -> add(buildJsonObject { put("name", c.name); put("state", c.state.wire); if (c.cancelled) put("cancelled", true) }) }
        })
        if (conflicts.isNotEmpty()) put("conflicts", buildJsonArray { conflicts.forEach { add(JsonPrimitive(it)) } })
        if (resolved.isNotEmpty()) put("resolved", buildJsonArray { resolved.forEach { add(JsonPrimitive(it)) } })
        if (resolving) put("resolving", true)
        if (merging) put("merging", true)
        if (branchDeleted) put("branch_deleted", true)
        if (step.isNotEmpty()) put("step", step)
        if (version.isNotEmpty()) put("version", version)
        if (channel.isNotEmpty()) put("channel", channel)
        if (stages.isNotEmpty()) put("stages", buildJsonArray {
            stages.forEach { s ->
                add(buildJsonObject {
                    put("label", s.label)
                    put("state", s.state.wire)
                    s.startedMs?.let { put("started_ms", it) }
                    s.endedMs?.let { put("ended_ms", it) }
                })
            }
        })
        if (subject.isNotEmpty()) put("subject", subject)
        if (event.isNotEmpty()) put("event", event)
        if (createdMs != 0L) put("created_ms", createdMs)
        if (phaseAtMs != 0L) put("phase_at_ms", phaseAtMs)
        if (startedMs != 0L) put("started_ms", startedMs)
        if (endedMs != 0L) put("ended_ms", endedMs)
        if (actions.isNotEmpty()) put("actions", buildJsonArray { actions.forEach { add(JsonPrimitive(it.wire)) } })
        notesUrl?.let { put("notes_url", it) }
    }

    companion object {
        /** A card from its JSON, leniently. */
        fun read(o: JsonObject): RemoteCard = RemoteCard(
            key = o.text("key") ?: "",
            // A missing kind is a pull request (the computer's default); an unknown one is `other`.
            kind = if (o.containsKey("kind")) CardKind.of(o.text("kind")) else CardKind.PR,
            // A phase that isn't a word reads as missing; an unknown word is `other`.
            phase = o.text("phase")?.let(CardPhase::of) ?: CardPhase.CREATING,
            title = o.text("title") ?: "",
            number = o.whole("number"),
            url = o.text("url"),
            head = o.text("head") ?: "",
            base = o.text("base") ?: "",
            repo = o.text("repo"),
            commits = o.whole("commits")?.toInt(),
            history = o.each("history") { c ->
                CardCommit(c.text("title") ?: return@each null, c.text("oid") ?: return@each null, c.text("author"), c.whole("committed_ms"))
            },
            added = o.whole("added")?.toInt(),
            removed = o.whole("removed")?.toInt(),
            checks = o.each("checks") { c ->
                CardCheck(c.text("name") ?: return@each null, CheckState.of(c.text("state") ?: return@each null), c.flag("cancelled"))
            },
            conflicts = o.texts("conflicts"),
            resolved = o.texts("resolved"),
            resolving = o.flag("resolving"),
            merging = o.flag("merging"),
            branchDeleted = o.flag("branch_deleted"),
            step = o.text("step") ?: "",
            version = o.text("version") ?: "",
            channel = o.text("channel") ?: "",
            stages = o.each("stages") { s ->
                CardStage(
                    s.text("label") ?: return@each null, CheckState.of(s.text("state") ?: return@each null),
                    s.whole("started_ms"), s.whole("ended_ms"),
                )
            },
            subject = o.text("subject") ?: "",
            event = o.text("event") ?: "",
            createdMs = o.whole("created_ms") ?: 0,
            phaseAtMs = o.whole("phase_at_ms") ?: 0,
            startedMs = o.whole("started_ms") ?: 0,
            endedMs = o.whole("ended_ms") ?: 0,
            actions = (o["actions"] as? JsonArray)?.mapNotNull { CardAction.of((it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content) }.orEmpty(),
            notesUrl = o.text("notes_url"),
        )

        private fun JsonObject.text(k: String): String? = (this[k] as? JsonPrimitive)?.takeIf { it.isString }?.contentOrNull
        private fun JsonObject.whole(k: String): Long? = (this[k] as? JsonPrimitive)?.takeIf { !it.isString }?.longOrNull
        private fun JsonObject.flag(k: String): Boolean = (this[k] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull ?: false
        private fun JsonObject.texts(k: String): List<String> =
            (this[k] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content }.orEmpty()
        private fun <T> JsonObject.each(k: String, read: (JsonObject) -> T?): List<T> =
            (this[k] as? JsonArray)?.mapNotNull { (it as? JsonObject)?.let(read) }.orEmpty()
    }
}

/** An item's `card`: read leniently; one that isn't an object leaves the item out, as any item that doesn't read. */
object RemoteCardSerializer : KSerializer<RemoteCard> {
    override val descriptor: SerialDescriptor = JsonObject.serializer().descriptor

    override fun deserialize(decoder: Decoder): RemoteCard {
        val e: JsonElement = (decoder as? JsonDecoder)?.decodeJsonElement() ?: throw SerializationException("A card is read from JSON")
        return RemoteCard.read(e as? JsonObject ?: throw SerializationException("A card is an object"))
    }

    override fun serialize(encoder: Encoder, value: RemoteCard) {
        (encoder as? JsonEncoder)?.encodeJsonElement(value.toJson()) ?: throw SerializationException("A card is written as JSON")
    }
}

package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ServerMessage

/** Ask backwards until the old transcript and the latest page overlap. A partial bridge must
 * never look continuous, even when a page is shortened by the computer's byte limit. */
internal suspend inline fun ThreadStore.Gap.bridge(
    fetch: (String, Int) -> ServerMessage.TranscriptPage,
): List<Item> {
    val first = ThreadStore.position(before) ?: throw RequestFailed("Missing transcript position.")
    val overlap = first - missing - 1
    var cursor = before
    val pages = ArrayDeque<List<Item>>()
    var count = 0
    do {
        val page = fetch(cursor, minOf(limit, ThreadStore.BRIDGE - count))
        val earliest = page.items.firstOrNull { it.id.startsWith("i") && ThreadStore.position(it.id) != null }
        val at = earliest?.let { ThreadStore.position(it.id) }
        if (at == null || at >= (ThreadStore.position(cursor) ?: first)) {
            if (missing > 0) throw RequestFailed("Earlier messages didn't arrive.")
            break
        }
        pages.addFirst(page.items)
        count += page.items.size
        if (at <= overlap || !page.more) break
        if (count >= ThreadStore.BRIDGE) throw RequestFailed("Too many earlier messages.")
        cursor = earliest.id
    } while (true)
    return pages.flatten()
}

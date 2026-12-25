package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.BotChat
import dev.trek.mobile.proto.BotUnsent
import dev.trek.mobile.proto.ReadBotChat

/** Drafts belong to one computer, bot and destination, even when switching chats during a send. */
data class BotTarget(val bot: String, val conversation: String?)

internal enum class Delivery { Sending, Accepted, Unconfirmed }

internal data class PendingReply(
    val text: String, val after: String?, val previousFailures: Set<String>, val retry: String?,
    val delivery: Delivery = Delivery.Sending,
) {
    override fun toString() = "PendingReply($delivery)"
}

internal data class TalkDraft(
    val text: String = "",
    val failed: BotUnsent? = null,
    val pending: List<PendingReply> = emptyList(),
    val claimed: Set<String> = emptySet(),
    val taken: Set<String> = emptySet(),
) {
    val busy get() = pending.any { it.delivery == Delivery.Sending }
    override fun toString() = "TalkDraft(busy=$busy)"

    fun available(entry: BotUnsent) = entry.id !in taken && pending.none { it.retry == entry.id }

    /** A receipt belongs to one copy, even if the same words were sent twice. */
    fun settle(page: BotChat): TalkDraft {
        val failures = page.unsent.mapTo(mutableSetOf()) { it.id }
        val used = claimed.intersect(failures + page.messages.map { it.id }).toMutableSet()
        val handled = taken.intersect(failures).toMutableSet()
        val waiting = pending.filter { copy ->
            val words = copy.text.trim()
            val start = page.messages.indexOfLast { it.id == copy.after } + 1
            val sent = page.messages.subList(start, page.messages.size).firstOrNull { message ->
                message.from == "you" && message.id !in used &&
                    (if (message.cut) message.text.trim().take(256) == words.take(256) else message.text.trim() == words)
            }
            val receipt = sent?.id ?: page.unsent.firstOrNull {
                it.id !in copy.previousFailures && it.id !in used && it.text.trim() == words
            }?.id
            if (receipt != null) {
                used.add(receipt)
                copy.retry?.takeIf { it in failures }?.let { handled.add(it) }
            }
            receipt == null
        }
        return copy(pending = waiting, claimed = if (waiting.isEmpty()) emptySet() else used, taken = handled)
    }

    fun dismiss(reply: PendingReply): TalkDraft {
        val next = finish(reply, null)
        return if (reply.retry == null) next else next.copy(taken = next.taken + reply.retry)
    }

    fun finish(reply: PendingReply, result: Delivery?): TalkDraft {
        val waiting = pending.mapNotNull { if (it !== reply) it else result?.let { status -> reply.copy(delivery = status) } }
        return copy(pending = waiting, claimed = if (waiting.isEmpty()) emptySet() else claimed)
    }
}

internal fun BotChat?.poll(bot: String, chosen: String?) = ReadBotChat(bot, chosen ?: this?.conversation)

internal fun ReadBotChat.gone(error: RequestFailed) = conversation != null && error.code == "not_found"

internal fun Integrations.receiveChat(request: ReadBotChat, current: BotChat?, fresh: BotChat): BotChat {
    if (fresh.bot_id != request.bot || (request.conversation != null && fresh.conversation != request.conversation))
        throw RequestFailed("That chat is no longer open.")
    val target = BotTarget(fresh.bot_id, fresh.conversation)
    talk.value[target]?.let { keep(target, it.settle(fresh)) }
    val previous = current?.takeIf { it.conversation == fresh.conversation }
    val before = previous?.messages.orEmpty().takeWhile { it.id != fresh.messages.firstOrNull()?.id }
    return if (before.isNotEmpty() && fresh.more) fresh.copy(messages = (before + fresh.messages).distinctBy { it.id },
        more = previous?.more == true) else fresh
}

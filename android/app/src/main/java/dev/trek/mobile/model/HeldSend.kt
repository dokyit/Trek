package dev.trek.mobile.model

import dev.trek.mobile.net.ConnectionState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * A message whose computer didn't answer. It stays in its composer, which says why it didn't go;
 * woken from there, it goes once by itself when the computer is back.
 */
data class HeldSend(
    val stage: Stage,
    /** What goes, as it was then: the words, and what's attached by id. */
    val box: Box,
    /** Sends what's in the composer, as a tap on Send does. */
    val go: () -> Unit,
) {
    data class Box(val text: String, val attached: List<String>) {
        val isEmpty get() = text.isEmpty() && attached.isEmpty()
    }

    sealed interface Stage {
        /** It hasn't gone, and nothing will send it by itself. */
        data object Asked : Stage
        /** Its computer is being woken since then: it goes once that one is back. */
        data class Waking(val since: Long) : Stage
        /** Waking it didn't work: why, when every computer asked refused. Nothing sends it any more. */
        data class Failed(val why: String? = null) : Stage
    }

    val isWaking get() = stage is Stage.Waking

    /** What its notice says: `strong` goes before the rest, in the ink. */
    data class Words(val title: String, val text: String, val strong: String? = null)

    fun words(h: HostUi): Words = when (stage) {
        Stage.Asked -> {
            val kept = "Your message hasn't been sent. It's still in the box."
            // Asleep only when it said so itself. One that pauses only somebody at it brings back.
            if (h.sleptAt != null) Words("${h.name} is asleep", "It went to sleep ${Clock.at(h.sleptAt)}. ${if (h.pauses) "Press a key on it to go on. " else ""}$kept")
            else Words(
                "${h.name} isn't answering",
                h.offlineSince?.let { "Offline since ${Clock.day(it)}. " }.orEmpty() + (if (h.pauses) "If it's asleep, press a key on it. " else "") + kept,
            )
        }
        is Stage.Waking -> Words("Waking ${h.name}", "This can take up to 90 seconds. Your message is safe and sends by itself when ${h.name} wakes.")
        is Stage.Failed ->
            if (stage.why != null) Words("Couldn't wake ${h.name}", stage.why.replaceFirstChar(Char::uppercase).sentence(), "Nothing was sent.")
            else Words("${h.name} didn't answer", "${h.name} may be off or not set to wake, or Trek may be closed there.", "Nothing was sent.")
    }

    companion object {
        /** "24 seconds so far". */
        fun soFar(ms: Long): String = maxOf(0, ms / 1000).let { "$it second${if (it == 1L) "" else "s"} so far" }
    }
}

/** The threads' messages that wait, by thread. Each connection calls in on a thread of its own. */
class HeldSends(
    private val scope: CoroutineScope,
    private val host: (hostId: String) -> HostUi?,
    /** What a thread's composer holds now. */
    private val box: (key: String) -> HeldSend.Box,
    /** Its screen is up, its computer still lists it and nothing of it is going already. */
    private val open: (key: String) -> Boolean,
    /** Runs on the main thread, in step with the typing. */
    private val main: (() -> Unit) -> Unit,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val _all = MutableStateFlow(emptyMap<String, HeldSend>())
    val all: StateFlow<Map<String, HeldSend>> = _all.asStateFlow()
    /** The computers whose list has come over the connection they have now. */
    private val listed: MutableSet<String> = java.util.concurrent.ConcurrentHashMap.newKeySet()

    private fun hostId(key: String) = key.substringBefore(':')

    private fun change(hostId: String, f: (HeldSend) -> HeldSend?) = _all.update { all ->
        all.mapNotNull { (key, held) -> (if (hostId(key) == hostId) f(held) else held)?.let { key to it } }.toMap()
    }

    /**
     * Nothing can go to the thread's computer because that one doesn't answer. Not when it's
     * something else (it refuses this phone, or is still being looked for): that's said as before.
     */
    fun canHold(key: String): Boolean {
        val h = host(hostId(key)) ?: return false
        return !h.isPhone && h.state is ConnectionState.Searching && (h.lost || h.sleptAt != null || h.wakingSince != null)
    }

    /** Send was tapped then: the composer says what can be done. `go` is Send. */
    fun hold(key: String, go: () -> Unit) {
        if (!canHold(key)) return
        _all.update { it + (key to HeldSend(HeldSend.Stage.Asked, box(key), go)) }
        // It's being woken already: this one waits for it too.
        host(hostId(key))?.wakingSince?.let { arm(key, it) }
    }

    /** Put away, its thread left or gone: what's typed stays, and nothing sends it by itself. */
    fun drop(key: String) = _all.update { it - key }

    /**
     * What's in the box changed. Edited, a message waiting for its computer isn't the one that was
     * to go any more: it goes when it's sent again.
     */
    fun edited(key: String) {
        val held = _all.value[key] ?: return
        val holds = box(key)
        if (holds.isEmpty || (held.isWaking && holds != held.box)) drop(key)
    }

    /** The computer is being woken, from here or its banner: what's held for it goes once it's back. */
    fun waking(hostId: String) {
        val since = host(hostId)?.wakingSince ?: return
        for (key in _all.value.keys) if (hostId(key) == hostId) arm(key, since)
    }

    private fun arm(key: String, since: Long) {
        val stage = HeldSend.Stage.Waking(since)
        val holds = box(key)
        _all.update { all -> all[key]?.let { all + (key to it.copy(stage = stage, box = holds)) } ?: all }
        scope.launch {
            delay(Waking.WAKE_FOR - (now() - since))
            // Connected or not: one that's back and never sends its list leaves nothing to wait for.
            _all.update { all ->
                all[key]?.takeIf { it.stage == stage }?.let { all + (key to it.copy(stage = HeldSend.Stage.Failed())) } ?: all
            }
        }
    }

    /** Waking it didn't work: nothing goes by itself any more, whenever it comes back. */
    fun failed(hostId: String, why: String?) = change(hostId) { if (it.isWaking) it.copy(stage = HeldSend.Stage.Failed(why)) else it }

    /** Its connection moved from `was` to `state`, already on its [HostUi]. */
    fun moved(hostId: String, was: ConnectionState, state: ConnectionState) {
        when (state) {
            is ConnectionState.Connected -> {
                // Nothing is in the way of Send any more.
                change(hostId) { it.takeIf { it.isWaking } }
                send(hostId)
            }
            is ConnectionState.Refused, is ConnectionState.Unauthorized, is ConnectionState.IdentityChanged -> change(hostId) { null }
            is ConnectionState.Searching, ConnectionState.Stopped -> if (was is ConnectionState.Connected) {
                listed.remove(hostId)
                // It went again before it had said anything, and its time is up.
                change(hostId) { h ->
                    val since = (h.stage as? HeldSend.Stage.Waking)?.since
                    if (since != null && now() - since >= Waking.WAKE_FOR) h.copy(stage = HeldSend.Stage.Failed()) else h
                }
            }
        }
    }

    /** Its list has come over this connection. */
    fun listed(hostId: String) {
        listed.add(hostId)
        send(hostId)
    }

    /**
     * Its connection is up and its list has come: what waited for it goes, once. Not from a thread
     * that isn't on screen any more or is gone there, nor if what's in the box has changed.
     */
    private fun send(hostId: String) {
        for ((key, waits) in _all.value) if (hostId(key) == hostId && waits.isWaking) main {
            if (host(hostId)?.connected != true || hostId !in listed) return@main
            val held = _all.value[key]?.takeIf { it.isWaking } ?: return@main
            drop(key)
            if (open(key) && box(key) == held.box) held.go()
        }
    }

    /** For pictures and tests: as it would be at that stage. */
    internal fun put(key: String, stage: HeldSend.Stage) = _all.update { all -> all[key]?.let { all + (key to it.copy(stage = stage)) } ?: all }
}

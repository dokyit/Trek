package dev.trek.mobile.model

import dev.trek.mobile.net.Address
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.WakePeer
import dev.trek.mobile.store.Pairing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Waking a computer that's asleep (feature `wake`), as on the iPhone: the phone asks another
 * computer it's paired with, awake on that one's network. It introduces its computers to each other
 * while they're awake (`wake_peers`), and a computer answers with those it could wake now.
 *
 * What it knows of each computer is on its [HostUi]; each connection calls in on a thread of its own.
 */
class Waking(
    private val scope: CoroutineScope,
    private val hosts: () -> List<HostUi>,
    private val change: (hostId: String, (HostUi) -> HostUi) -> Unit,
    private val pairings: () -> List<Pairing>,
    private val ask: suspend (hostId: String, ClientMessage, timeoutMs: Long) -> ServerMessage,
    /** Dial it now, unless it's just answering. */
    private val redial: (hostId: String) -> Unit,
    /** It's being woken since now; and waking it didn't work, with why when every computer refused. */
    private val woken: (hostId: String) -> Unit = {},
    private val notWoken: (hostId: String, why: String?) -> Unit = { _, _ -> },
    /** The app has been in front for a while: when a connection goes now is when it went. */
    private val watched: () -> Boolean = { true },
    private val now: () -> Long = System::currentTimeMillis,
) {
    private var introductions = 0
    private var wakes = 0
    /** The last introduction each computer was sent: an answer to one before it no longer counts. */
    private val introduced = mutableMapOf<String, Int>()
    /** When each said it was going to sleep, until it's heard from again. */
    private val sleepSaid = mutableMapOf<String, Long>()

    private fun host(id: String) = hosts().firstOrNull { it.hostId == id }

    // What the connections tell

    /** Something came from it: it isn't asleep. */
    @Synchronized
    fun heard(hostId: String, message: ServerMessage) {
        if (message is ServerMessage.GoingToSleep) sleepSaid[hostId] = now()
        // On its way out it may still answer; a word later than that means it stayed up.
        else if (sleepSaid[hostId]?.let { now() - it > SLEEPS_WITHIN } == true) sleepSaid.remove(hostId)
    }

    /** Its connection moved from `was` to `state`, already on its [HostUi]. */
    @Synchronized
    fun moved(hostId: String, was: ConnectionState, state: ConnectionState) {
        when (state) {
            // It's there, whether or not it lets this phone in: nothing is left to say of waking it.
            is ConnectionState.Connected, is ConnectionState.Refused, is ConnectionState.Unauthorized, is ConnectionState.IdentityChanged -> {
                sleepSaid.remove(hostId)
                val h = host(hostId)
                // It was woken for somebody here: it stays up for them. A connection alone doesn't say so.
                if (state is ConnectionState.Connected && h?.waking != null && Feature.WAKE in h.features) scope.launch {
                    try { ask(hostId, ClientMessage.InUse, 20_000) } catch (_: RequestFailed) { }
                }
                change(hostId) { it.copy(waking = null, wakingSince = null, wakeFailed = null, sleptAt = it.sleptAt.takeIf { _ -> it.pauses }, lost = false, offlineSince = null) }
            }
            is ConnectionState.Searching, ConnectionState.Stopped -> {
                if (state is ConnectionState.Searching && state.waiting) change(hostId) { it.copy(lost = true) }
                if (was is ConnectionState.Connected) {
                    val slept = sleepSaid.remove(hostId)
                    val since = if (watched()) now() else null
                    // One that pauses keeps its own word for it, through a moment awake (`HostUi.saysItSleeps`).
                    change(hostId) { it.copy(sleptAt = if (it.pauses) it.sleptAt else slept, offlineSince = since) }
                }
            }
        }
        if (was is ConnectionState.Connected && state !is ConnectionState.Connected) {
            introduced.merge(hostId, 1, Int::plus)
            change(hostId) { it.copy(canWake = emptySet()) }
        }
        if (state is ConnectionState.Connected) introduceSoon()
    }

    // Introducing

    /**
     * A computer connected, was paired or was forgotten: those that can wake others hear who this
     * phone's computers are now, a moment after the last of them came or went.
     */
    @Synchronized
    fun introduceSoon() {
        val n = ++introductions
        scope.launch {
            delay(INTRODUCE_AFTER)
            if (isLatest(n)) introduce()
        }
    }

    @Synchronized
    private fun isLatest(n: Int) = introductions == n

    @Synchronized
    private fun introduce() {
        val asleep = hosts().filter { it.sleptAt != null && !it.connected }.map { it.hostId }.toSet()
        val all = pairings()
        // The ticket is a secret: only over an encrypted link.
        for (h in hosts()) if (h.connected && h.encrypted && !h.isPhone && Feature.WAKE in h.features) {
            val n = introduced.merge(h.hostId, 1, Int::plus)
            val peers = all.filter { it.hostId != h.hostId }.mapNotNull { it.introduction()?.copy(asleep = it.hostId in asleep) }.take(WakePeer.MOST)
            // With none left it's told so too: it forgets the ones this phone has forgotten.
            // It may take seconds (it meets each of them first): nothing waits on it.
            scope.launch {
                val reply = try { ask(h.hostId, ClientMessage.WakePeers(peers), 60_000) } catch (_: RequestFailed) { null }
                if (reply is ServerMessage.WakePeers) answered(h.hostId, n, reply.can)
            }
        }
    }

    @Synchronized
    private fun answered(hostId: String, n: Int?, can: List<String>) {
        if (introduced[hostId] == n) change(hostId) { it.copy(canWake = can.toSet()) }
    }

    // Waking

    /** Asks every computer that can to wake this one, and looks for it until it answers. */
    @Synchronized
    fun wake(hostId: String) {
        val all = hosts()
        val asked = all.wakersOf(hostId)
        if (asked.isEmpty() || all.none { it.hostId == hostId && it.waking == null }) return
        val n = ++wakes
        val since = now()
        change(hostId) { it.copy(waking = n, wakingSince = since, wakeFailed = null) }
        woken(hostId)
        scope.launch {
            while (host(hostId)?.waking == n) {
                redial(hostId)
                delay(REDIAL)
            }
        }
        scope.launch {
            delay(WAKE_FOR)
            failed(hostId, n, null) { "${it.name} didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there." }
        }
        val refusals = mutableListOf<String>()
        for (waker in asked) scope.launch {
            try {
                ask(waker.hostId, ClientMessage.Wake(hostId), 20_000)
            } catch (e: RequestFailed) {
                // One that didn't say may have sent it all the same: only a refusal counts.
                if (e.code == RequestFailed.UNSURE) return@launch
                val everyone = synchronized(refusals) {
                    refusals.add(e.message.orEmpty())
                    refusals.size == asked.size
                }
                if (everyone) failed(hostId, n, refusals.first()) { "Couldn't wake ${it.name}: ${refusals.first().sentence()}" }
            }
        }
    }

    @Synchronized
    private fun failed(hostId: String, n: Int, why: String?, words: (HostUi) -> String) {
        if (host(hostId)?.waking != n) return
        change(hostId) { it.copy(waking = null, wakingSince = null, wakeFailed = words(it)) }
        notWoken(hostId, why)
    }

    /** "Try now": back to what the search itself says. */
    fun tryingAgain(hostId: String) = change(hostId) { it.copy(wakeFailed = null) }

    companion object {
        /** How long a computer has to answer once Wake was tapped, and how often it's dialled meanwhile. */
        const val WAKE_FOR = 90_000L
        const val REDIAL = 8_000L
        const val INTRODUCE_AFTER = 1_000L
        /** How long after "going to sleep" a computer may still be heard from before it slept. */
        const val SLEEPS_WITHIN = 30_000L
    }
}

/** A computer's refusal is a clause: the sentence it ends gets its full stop. */
internal fun String.sentence() = if (lastOrNull()?.let { it in ".!?…" } == true) this else "$this."

/**
 * The connected computers that can wake this one: none can one that Windows pauses as it sleeps ([pauses]), nor can one
 * that's paused itself, though its connection still looks up.
 */
private fun List<HostUi>.wakersOf(hostId: String) =
    if (any { it.hostId == hostId && it.pauses }) emptyList()
    else filter { it.hostId != hostId && it.connected && !(it.pauses && it.sleptAt != null) && hostId in it.canWake }

/** Wake on a held message's notice: offered while a computer can do it, also as this one is looked for. */
fun UiState.canWakeHeld(h: HostUi): Boolean = h.waking == null && h.state is ConnectionState.Searching && hosts.wakersOf(h.hostId).isNotEmpty()

/** "Wake" shows for it: it can't be reached, and a connected computer can wake it. */
fun UiState.offersWake(h: HostUi): Boolean = h.unreachable && hosts.wakersOf(h.hostId).isNotEmpty()

/** What there is to say of waking it or of its sleep, in place of how the search for it goes. */
val HostUi.wakeWords: String?
    get() = when {
        state !is ConnectionState.Searching -> null
        waking != null -> "Waking $name…"
        wakeFailed != null -> wakeFailed
        else -> sleptAt?.let { "Went to sleep ${Clock.at(it)}" }
    }

/**
 * This computer as it's introduced to another; null without its whole certificate fingerprint (an
 * unencrypted pairing): the other has no way to know it's this one.
 */
internal fun Pairing.introduction(): WakePeer? {
    val pin = (transport as? Transport.Tls)?.pin as? CertificatePin.Full ?: return null
    return WakePeer(hostId, name, pin.fingerprint, wakeRoutes(candidates), WakePeer.ticket(token))
}

/** The addresses worth trying from another computer: `ip:port` ones, the local network's first (it's looked for only there). */
internal fun wakeRoutes(all: List<String>): List<String> {
    val plain = all.distinct().filter { a ->
        val (ip, port) = a.split(':').takeIf { it.size == 2 } ?: return@filter false
        val parts = ip.split('.')
        parts.size == 4 && parts.all { p -> p.length in 1..3 && p.all(Char::isDigit) && p.toInt() <= 255 } && port.toIntOrNull() in 1..65535
    }
    val (local, rest) = plain.partition { Address.isLocal(it) && !Address.isTailnet(it) }
    return (local + rest).take(WakePeer.MOST_ROUTES)
}

/** The ticket for the computer that gave this phone `token`. */
internal fun WakePeer.Companion.ticket(token: String): String = ticketOfHash(Fingerprint.of(token.encodeToByteArray()))
/** The computer keeps only the token's hash, so it can work this out; nobody gets the token back from it. */
internal fun WakePeer.Companion.ticketOfHash(tokenHash: String): String = Fingerprint.of("trek-wake:$tokenHash".encodeToByteArray())

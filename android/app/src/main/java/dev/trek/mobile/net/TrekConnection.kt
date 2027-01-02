package dev.trek.mobile.net

import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.proto.onlyReads
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.ServerMessage
import java.util.concurrent.atomic.AtomicLong
import javax.net.ssl.SSLException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

/** What a connection is doing, in states the screens put into words. */
sealed interface ConnectionState {
    /**
     * Looking: `detail` says where, or why nothing answered yet. `waiting`: nothing did, and it
     * looks again in a while (or when the user says so).
     */
    data class Searching(val detail: String, val waiting: Boolean = false) : ConnectionState
    data class Connected(val address: String) : ConnectionState
    /** Stopped for good until the user acts: unpaired, a code that didn't work, versions apart. */
    data class Unauthorized(val text: String) : ConnectionState
    /** The computer answered with another certificate than the pinned one. Stopped; no retries. */
    data class IdentityChanged(val paired: String, val presented: String) : ConnectionState
    /** The computer has the device but its owner hasn't let it in yet (`host_error`). Retried. */
    data class Refused(val text: String) : ConnectionState
    data object Stopped : ConnectionState
}

/** Why one dial ended. */
sealed interface LinkFailure {
    /** TLS refused the certificate: not the pinned one. */
    data class Mismatch(val presented: String) : LinkFailure
    /** The TLS handshake failed without a certificate to judge (it speaks plain, or was cut off). */
    data object NotTls : LinkFailure
    data class Other(val text: String) : LinkFailure
}

/** How long things take. Tests shorten them. */
data class Timings(
    /** How long a dial may take to open (TCP, TLS and the upgrade, all told). */
    val dialTimeoutMs: Long = 8_000,
    /** How long the computer may take to answer `hello` or `pair` on a socket that opened. */
    val authTimeoutMs: Long = 8_000,
    /** The longest a pairing may take, all told: after it, the pairing ends with the reason. */
    val pairDeadlineMs: Long = 20_000,
    val pingEveryMs: Long = 10_000,
    val silentAfterMs: Long = 25_000,
    val probeMs: Long = 4_000,
    val backoffMs: List<Long> = listOf(1_000, 2_000, 4_000, 8_000, 10_000),
    val redialAfterDropMs: Long = 500,
    /**
     * A connection that lasted this long worked. One that ended sooner, after another that did, is
     * made again after a longer and longer wait ([backoffMs]).
     */
    val worksAfterMs: Long = 10_000,
    /**
     * How long a computer that sleeps is looked for before it's left alone again, and how long after
     * one such look the next may come by itself. As the computer app has them (`ClientOptions`).
     */
    val lookMs: Long = LOOK_MS,
    val lookAgainMs: Long = 300_000,
) {
    companion object {
        const val LOOK_MS = 20_000L
    }
}

/** The decisions a round of dials comes to, as plain values (tested apart from sockets). */
object Reach {
    sealed interface Verdict {
        data object Retry : Verdict
        data class IdentityChanged(val presented: String) : Verdict
        data class StopPairing(val text: String) : Verdict
    }

    /**
     * Every dial of a round failed. A certificate that doesn't match the pin is never trusted. It
     * means "this computer's identity changed" when every address answered like that, or one that
     * is surely the computer's did (its tailnet address); a wrong certificate at another local
     * address is taken for another machine on this network. Pairing stops at a mismatch (nothing was
     * sent) or a failed handshake (it doesn't speak TLS): it never downgrades by itself.
     */
    fun afterRound(failures: Map<String, LinkFailure>, transport: Transport, pairing: Boolean): Verdict {
        val tls = transport as? Transport.Tls ?: return Verdict.Retry
        val mismatches = failures.filterValues { it is LinkFailure.Mismatch }
        if (pairing) {
            mismatches.values.firstOrNull()?.let {
                val presented = Fingerprint.short((it as LinkFailure.Mismatch).presented)
                return Verdict.StopPairing("That computer's fingerprint is $presented, not ${tls.pin.short}. Nothing was sent to it.")
            }
            if (failures.values.any { it is LinkFailure.NotTls }) {
                return Verdict.StopPairing("That computer didn't answer with an encrypted connection. Nothing was sent to it.")
            }
            return Verdict.Retry
        }
        if (mismatches.isEmpty()) return Verdict.Retry
        val every = failures.isNotEmpty() && mismatches.size == failures.size
        val own = mismatches.keys.any { Address.isTailnet(it) }
        if (every || own) {
            val presented = (mismatches.values.first() as LinkFailure.Mismatch).presented
            return Verdict.IdentityChanged(Fingerprint.short(presented))
        }
        return Verdict.Retry
    }
}

/** A request the computer didn't answer, or answered with an error. */
class RequestFailed(message: String, val code: String? = null) : Exception(message) {
    companion object {
        /** The request went out but no reply came: the computer may have acted on it. */
        const val UNSURE = "unsure"
        /** An answer came that this app can't read: asking again gets the same. */
        const val UNREADABLE = "unreadable"
        /** There was no connection to send it on. */
        const val NOT_SENT = "not_sent"
    }
}

/**
 * One paired computer (or one being paired): dials every address it knows at once over pinned TLS,
 * and the first to open wins and alone sends `pair` or `hello`. Then it keeps the connection
 * alive (a ping every 10 s; 25 s of silence drops it) and looks again when it drops. All state is
 * touched on one serial dispatcher.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class TrekConnection(
    private val base: OkHttpClient,
    parent: CoroutineScope,
    @Volatile var auth: Auth,
    @Volatile var transport: Transport,
    private val candidates: () -> List<String>,
    private val appVersion: String,
    private val listener: Listener,
    private val timings: Timings = Timings(),
    private val name: () -> String = { "your computer" },
    /** Whether it may be looked for by itself as it sleeps: not while it's being woken, before the packet is on its way. */
    private val mayLook: () -> Boolean = { true },
) : HostLink {
    sealed interface Auth {
        data class Pair(val code: String, val deviceId: String, val deviceName: String) : Auth
        data class Hello(val deviceId: String, val token: String) : Auth
    }

    interface Listener {
        fun onState(state: ConnectionState) {}
        /** Pairing worked: keep `token`, pinned to `transport`, for `host`. */
        fun onPaired(token: String, host: HostInfo, transport: Transport, address: String, routes: List<String>) {}
        fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) {}
        fun onMessage(message: ServerMessage) {}
    }

    private val serial = Dispatchers.IO.limitedParallelism(1)
    // A supervisor, so one failed step (a listener that throws) doesn't end every later one.
    private val scope = CoroutineScope(
        parent.coroutineContext + serial + SupervisorJob(parent.coroutineContext[Job]) +
            CoroutineExceptionHandler { _, _ -> },
    )

    private class Dial(val address: String, val socket: WebSocket, val trust: PinningTrustManager?) {
        var failure: LinkFailure? = null
        var open = false
    }

    private var dials = mutableMapOf<String, Dial>()
    private var live: Dial? = null
    private var authenticated = false
    private var stopped = true
    private var attempt = 0
    private var lastHeard = 0L
    /** When the computer last said welcome, and how many connections in a row ended soon after it. */
    private var welcomedAt = 0L
    private var soonOver = 0
    private var retry: Job? = null
    private var heartbeat: Job? = null
    private var generation = 0
    /** The computer sleeps, and isn't dialled: on some networks that alone wakes it halfway. */
    private var resting = false
    /** The connection it had as it went to sleep, only listened to: it says there that it's awake. */
    private var kept: Dial? = null
    /** Roused from a rest: it's looked for, and rests again once the time for that is up. */
    private enum class Look { UNDER, OVER }
    private var looking: Look? = null
    /** Raised to call off the end of a look. */
    private var looks = 0
    /** When [lookOnce] last looked. */
    private var lookedAt: Long? = null
    /** It said it's awake since it last said it's going to sleep: a rest asked for before that is off. */
    private var stayedUp = false
    private val nextId = AtomicLong(1)
    private val waiting = mutableMapOf<String, CompletableDeferred<ServerMessage>>()

    @Volatile var state: ConnectionState = ConnectionState.Stopped
        private set

    val isConnected: Boolean get() = state is ConnectionState.Connected

    private var starts = 0

    override fun start() {
        scope.launch { begin() }
    }

    private fun CoroutineScope.begin() {
        stopped = false
        attempt = 0
        starts++
        val s = starts
        // A pairing doesn't go on looking: a mistyped or unreachable address ends it, with the reason.
        // Set before the first search, so nothing in it can keep the deadline from being set.
        if (auth is Auth.Pair) launch {
            delay(timings.pairDeadlineMs)
            if (starts == s && !stopped && !authenticated) {
                val tailnet = candidates().isNotEmpty() && candidates().all { Address.isTailnet(it) }
                halt(
                    ConnectionState.Refused(
                        if (tailnet) "Couldn't reach ${name()} over Tailscale. Is Tailscale on, on this phone?"
                        else "Couldn't reach ${name()}. Check the address, and that it's awake with Trek open on this network.",
                    ),
                )
            }
        }
        search()
    }

    override fun stop() {
        scope.launch {
            stopped = true
            endRest()
            looking = null
            teardown()
            setState(ConnectionState.Stopped)
        }
    }

    /** Back in front, or the network changed: check a live connection at once, or look again now. */
    override fun wake() {
        scope.launch {
            // One that sleeps is looked for once, now and then, if it may not be able to say it's awake.
            if (!resting && looking == null) checkNow()
            else if (resting && (kept == null || System.currentTimeMillis() - lastHeard >= timings.lookAgainMs)) lookOnce()
        }
    }

    override fun rouse(forMs: Long) {
        scope.launch {
            if (stopped) return@launch
            if (resting || looking != null) look(forMs) else if (live == null) checkNow()
        }
    }

    // A computer that sleeps

    override fun rest() {
        scope.launch { if (!stayedUp) leaveAlone() }
    }

    /**
     * Say nothing to it until it's wanted ([rouse]) or says it's awake, on the connection it has, if
     * that's still there.
     */
    private fun leaveAlone() {
        if (stopped || resting || auth is Auth.Pair) return
        resting = true
        looking = null
        lastHeard = System.currentTimeMillis()
        retry?.cancel()
        // Dials under way report late: not to this round.
        generation++
        if (authenticated) {
            kept = live
            dials = mutableMapOf()
        }
        teardown()
        lostRequests()
        setState(noAnswer())
    }

    private fun CoroutineScope.look(forMs: Long) {
        endRest()
        looking = Look.UNDER
        val n = ++looks
        launch {
            delay(forMs)
            if (looks != n || looking == null) return@launch
            looking = Look.OVER
            lookedEnough()
        }
        // One that's being asked who this is isn't cut short.
        if (live == null) checkNow()
    }

    private fun lookOnce() {
        if (!mayLook()) return
        val now = System.currentTimeMillis()
        if (lookedAt?.let { now - it < timings.lookAgainMs } == true) return
        lookedAt = now
        scope.look(timings.lookMs)
    }

    /**
     * Back to rest once the time to look is up. One that opened in time may still say welcome: it's
     * up, or woken already.
     */
    private fun lookedEnough(): Boolean {
        if (looking != Look.OVER || live != null || stopped) return false
        leaveAlone()
        return true
    }

    private fun endRest() {
        resting = false
        val link = kept
        kept = null
        link?.socket?.cancel()
    }

    private fun keptSaid(text: String) {
        lastHeard = System.currentTimeMillis()
        // What else it sends in a half-wake doesn't count.
        if (ServerMessage.decode(text) != ServerMessage.Awake) return
        // Told first: however the search goes now, it isn't asleep.
        listener.onMessage(ServerMessage.Awake)
        endRest()
        checkNow()
    }

    private fun checkNow() {
        if (stopped) return
        // Connections that ended soon until now, and this one if it goes, don't make the next wait.
        soonOver = 0
        welcomedAt = 0
        val link = live
        if (link != null && authenticated) {
            probe(link)
        } else if (state !is ConnectionState.IdentityChanged && state !is ConnectionState.Unauthorized) {
            attempt = 0
            search()
        }
    }

    /** Sends without waiting for a reply. False when there's no connection. */
    override fun send(message: ClientMessage): Boolean {
        val link = live ?: return false
        if (!authenticated) return false
        return link.socket.send(message.encode(null))
    }

    /**
     * Sends with an `id` and waits for the reply that names it (`re`). Fails with the computer's
     * own words on an `error`, or "<name> didn't answer." after `timeoutMs`. Never sent again by itself.
     */
    override suspend fun request(message: ClientMessage, timeoutMs: Long): ServerMessage {
        val id = "a${nextId.getAndIncrement()}"
        val reply = CompletableDeferred<ServerMessage>()
        val sent = kotlinx.coroutines.withContext(serial) {
            val link = live
            if (link == null || !authenticated) return@withContext false
            waiting[id] = reply
            link.socket.send(message.encode(id))
        }
        if (!sent) {
            kotlinx.coroutines.withContext(serial) { waiting.remove(id) }
            throw RequestFailed("${name()} isn't connected.", RequestFailed.NOT_SENT)
        }
        val got = withTimeoutOrNull(timeoutMs) { reply.await() }
        kotlinx.coroutines.withContext(serial) { waiting.remove(id) }
        return when (got) {
            null -> throw RequestFailed(
                if (message.onlyReads) "${name()} didn't answer." else "${name()} didn't answer. Check that it went through before trying again.",
                RequestFailed.UNSURE,
            )
            is ServerMessage.Error -> throw RequestFailed(
                MachineNames.naming(name(), got.message).ifEmpty { "${name()} refused that (${got.code})." }, got.code,
            )
            else -> got
        }
    }

    // Looking

    private fun search() {
        if (stopped || resting) return
        retry?.cancel()
        teardown()
        generation++
        val gen = generation
        val known = candidates().distinct()
        // Only what can be dialled, as the iPhone's `dialable`: a typo can't stop the search.
        val addresses = known.filter { Address.url(it, transport.isEncrypted) != null }
        if (state !is ConnectionState.Refused) setState(ConnectionState.Searching("Looking for ${name()}…"))
        if (addresses.isEmpty()) {
            when {
                known.isEmpty() -> setState(ConnectionState.Searching("No address to reach ${name()} at."))
                auth is Auth.Pair ->
                    halt(ConnectionState.Refused("${known.first()} isn't an address Trek can reach. Check it, and enter it as the computer shows it."))
                // A paired computer's addresses may change (a later `welcome`): look again later.
                else -> roundLost()
            }
            return
        }
        for (address in addresses) dial(address, gen)
        // No address could even be dialled: nothing will call back, so count the round as lost now.
        if (dials.values.all { it.failure != null }) roundLost()
    }

    private fun dial(address: String, gen: Int) {
        val url = Address.url(address, transport.isEncrypted) ?: run {
            dials[address] = Dial(address, NoSocket, null).also { it.failure = LinkFailure.Other("Not an address") }
            return
        }
        // OkHttp dials a socket's `ws`/`wss` URL as `http`/`https`: parsed here, never thrown later.
        val http = if (url.startsWith("wss://")) "https://" + url.removePrefix("wss://") else "http://" + url.removePrefix("ws://")
        val request = http.toHttpUrlOrNull()?.let { Request.Builder().url(it).build() } ?: run {
            dials[address] = Dial(address, NoSocket, null).also { it.failure = LinkFailure.Other("Not an address") }
            return
        }
        val (client, trust) = PinnedClient.build(base, transport, timings.dialTimeoutMs)
        lateinit var dial: Dial
        val socket = client.newWebSocket(request, object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                scope.launch { opened(dial, gen) }
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                scope.launch { received(dial, text) }
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(1000, null)
                scope.launch { ended(dial, gen, LinkFailure.Other(reason.ifEmpty { "Closed" })) }
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                val why = when {
                    trust?.rejected != null -> LinkFailure.Mismatch(trust.rejected ?: "")
                    transport.isEncrypted && t is SSLException -> LinkFailure.NotTls
                    else -> LinkFailure.Other(t.message ?: t.javaClass.simpleName)
                }
                scope.launch { ended(dial, gen, why) }
            }
        })
        dial = Dial(address, socket, trust)
        dials[address] = dial
        // TLS and the upgrade count too: a dial that hasn't opened in time is given up on.
        scope.launch {
            delay(timings.dialTimeoutMs)
            if (dials[address] === dial && !dial.open && dial.failure == null) {
                socket.cancel()
                ended(dial, gen, LinkFailure.Other("Timed out"))
            }
        }
    }

    private fun opened(dial: Dial, gen: Int) {
        if (gen != generation || stopped || live != null) {
            dial.socket.close(1000, null)
            return
        }
        // The dial's own trust manager must have judged this certificate and accepted it. Each dial
        // has a fresh SSL context, so no session is resumed past it; if it never ran, nothing was
        // accepted and the socket goes. (OkHttp's `handshake.peerCertificates` can't serve here:
        // its chain cleaner finds no trusted root for a self-signed certificate and returns none.)
        val pin = (transport as? Transport.Tls)?.pin
        if (pin != null) {
            val seen = dial.trust?.seen
            if (seen == null || !pin.matches(seen)) {
                dial.socket.cancel()
                return
            }
        }
        dial.open = true
        live = dial
        lastHeard = System.currentTimeMillis()
        for (other in dials.values) if (other !== dial) other.socket.cancel()
        dials = mutableMapOf(dial.address to dial)
        val version = appVersion
        val hello = when (val a = auth) {
            is Auth.Pair -> ClientMessage.Pair(a.code, a.deviceId, a.deviceName, version)
            is Auth.Hello -> ClientMessage.Hello(a.deviceId, a.token, version)
        }
        if (state !is ConnectionState.Refused) setState(ConnectionState.Searching("Found ${name()}, connecting…"))
        dial.socket.send(hello.encode("hello"))
        // A computer that opens and never answers is given up on.
        scope.launch {
            delay(timings.authTimeoutMs)
            if (live === dial && !authenticated && !stopped) {
                dial.socket.cancel()
                dropped()
            }
        }
    }

    private fun received(dial: Dial, text: String) {
        if (dial === kept) return keptSaid(text)
        if (dial !== live) return
        lastHeard = System.currentTimeMillis()
        val message = ServerMessage.decode(text) ?: return
        when (message) {
            is ServerMessage.Paired -> {
                val seen = dial.trust?.seen
                // Typed pairing pinned 16 hex characters; from now on, the whole certificate.
                if (transport is Transport.Tls && seen != null) transport = Transport.Tls(CertificatePin.Full(seen))
                val deviceId = when (val a = auth) {
                    is Auth.Pair -> a.deviceId
                    is Auth.Hello -> a.deviceId
                }
                auth = Auth.Hello(deviceId, message.token)
                welcomed()
                listener.onPaired(message.token, message.host, transport, dial.address, message.routes)
                listener.onWelcome(message.host, dial.address, message.routes, message.features)
                setState(ConnectionState.Connected(dial.address))
                return
            }
            is ServerMessage.Welcome -> {
                welcomed()
                listener.onWelcome(message.host, dial.address, message.routes, message.features)
                setState(ConnectionState.Connected(dial.address))
                return
            }
            is ServerMessage.GoingToSleep -> stayedUp = false
            ServerMessage.Awake -> stayedUp = true
            is ServerMessage.Error -> if (!authenticated) {
                when (message.code) {
                    "unauthorized" -> halt(ConnectionState.Unauthorized("This phone isn't paired with ${name()} any more. Pair again."))
                    "pairing_failed" -> halt(ConnectionState.Unauthorized(message.message.ifEmpty { "That code didn't work. Codes last 10 minutes." }))
                    "unsupported_protocol" -> halt(ConnectionState.Unauthorized("Update Trek on your computer or this app: they speak different versions."))
                    else -> {
                        // It's awake, then.
                        looking = null
                        // A pairing the computer turned down is over: the code isn't sent again.
                        if (auth is Auth.Pair) halt(ConnectionState.Refused(message.message.ifEmpty { "${name()} couldn't pair with this phone." }))
                        else if (message.message.isNotEmpty()) setState(ConnectionState.Refused(message.message))
                    }
                }
                return
            }
            else -> Unit
        }
        message.re?.let { re ->
            waiting.remove(re)?.let {
                it.complete(message)
                // A transcript is also handed on here, in the order it came, so items sent after it
                // are never applied before it: whoever waited needn't apply it.
                if (message !is ServerMessage.Transcript) return
            }
        }
        listener.onMessage(message)
    }

    private fun welcomed() {
        authenticated = true
        looking = null
        stayedUp = false
        attempt = 0
        welcomedAt = System.currentTimeMillis()
        startHeartbeat()
    }

    private fun ended(dial: Dial, gen: Int, why: LinkFailure) {
        if (dial === kept) {
            // It may be up, and can't say so any more.
            kept = null
            lookOnce()
            return
        }
        if (dial === live) {
            dropped()
            return
        }
        if (gen != generation || live != null || stopped) return
        // A dial from a round already torn down (a drop cleared it) reports its cancelled socket
        // late: that round was counted when it ended.
        if (dials[dial.address] !== dial) return
        // Counted once: a dial given up on reports again when its socket is cancelled.
        if (dial.failure != null) return
        dial.failure = why
        if (dials.values.any { it.failure == null }) return
        roundLost()
    }

    private fun roundLost() {
        val failures = dials.mapValues { it.value.failure!! }
        val pairing = auth is Auth.Pair
        when (val v = Reach.afterRound(failures, transport, pairing)) {
            is Reach.Verdict.IdentityChanged -> {
                val paired = (transport as Transport.Tls).pin.short
                halt(ConnectionState.IdentityChanged(paired, v.presented))
            }
            is Reach.Verdict.StopPairing -> halt(ConnectionState.Unauthorized(v.text))
            Reach.Verdict.Retry -> {
                if (state !is ConnectionState.Refused) {
                    setState(noAnswer())
                }
                retryLater()
            }
        }
    }

    private fun noAnswer() =
        ConnectionState.Searching("${name()} isn't answering. Is it awake, with Trek open and on this network or Tailscale?", waiting = true)

    private fun retryLater() {
        val wait = timings.backoffMs[minOf(attempt, timings.backoffMs.size - 1)]
        attempt++
        retry?.cancel()
        retry = scope.launch {
            delay(wait)
            search()
        }
    }

    private fun dropped() {
        val wasAuthenticated = authenticated
        teardown()
        lostRequests()
        if (stopped || state is ConnectionState.Unauthorized || state is ConnectionState.IdentityChanged) return
        if (!wasAuthenticated) {
            if (lookedEnough()) return
            // Closed before welcome (the computer held or refused this phone): back off, and keep its reason on screen.
            if (state !is ConnectionState.Refused) setState(ConnectionState.Searching("Looking for ${name()}…"))
            retryLater()
            return
        }
        setState(ConnectionState.Searching("Reconnecting to ${name()}…"))
        retry?.cancel()
        // A welcome alone isn't a connection that works: one that keeps going right after it is
        // made again less and less often.
        soonOver = if (System.currentTimeMillis() - welcomedAt < timings.worksAfterMs) soonOver + 1 else 0
        val wait = if (soonOver < 2) timings.redialAfterDropMs else timings.backoffMs[minOf(soonOver - 2, timings.backoffMs.size - 1)]
        retry = scope.launch {
            delay(wait)
            search()
        }
    }

    /** What was sent may have reached the computer before the link went: never say it didn't. */
    private fun lostRequests() {
        for (w in waiting.values) {
            w.completeExceptionally(
                RequestFailed("Lost the connection to ${name()} before it answered. Check that it went through before trying again.", RequestFailed.UNSURE),
            )
        }
        waiting.clear()
    }

    private fun startHeartbeat() {
        heartbeat?.cancel()
        val link = live ?: return
        heartbeat = scope.launch {
            while (true) {
                delay(timings.pingEveryMs)
                if (live !== link) return@launch
                if (System.currentTimeMillis() - lastHeard > timings.silentAfterMs) {
                    link.socket.cancel()
                    dropped()
                    return@launch
                }
                link.socket.send(ClientMessage.Ping.encode("ping"))
            }
        }
    }

    private fun probe(link: Dial) {
        val before = lastHeard
        link.socket.send(ClientMessage.Ping.encode("ping"))
        scope.launch {
            delay(timings.probeMs)
            if (live === link && lastHeard == before) {
                link.socket.cancel()
                dropped()
            }
        }
    }

    private fun halt(s: ConnectionState) {
        stopped = true
        looking = null
        teardown()
        setState(s)
    }

    private fun teardown() {
        heartbeat?.cancel()
        heartbeat = null
        authenticated = false
        for (d in dials.values) d.socket.cancel()
        dials = mutableMapOf()
        live = null
    }

    private fun setState(s: ConnectionState) {
        if (state == s) return
        state = s
        listener.onState(s)
    }

    private object NoSocket : WebSocket {
        override fun cancel() {}
        override fun close(code: Int, reason: String?) = true
        override fun queueSize() = 0L
        override fun request() = throw UnsupportedOperationException()
        override fun send(text: String) = false
        override fun send(bytes: okio.ByteString) = false
    }
}

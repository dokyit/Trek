package dev.trek.mobile.net

import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ServerMessage

/**
 * A computer the app talks to: a paired one over the network ([TrekConnection]), or the demo's
 * pretend one. What it hears comes back through a [TrekConnection.Listener].
 */
interface HostLink {
    fun start()
    fun stop()
    /** Back in front, or the network changed: check the link now. */
    fun wake()
    /**
     * It's wanted: look for it now, unless it answered already and is being asked who it is. One
     * that sleeps, for this long and no longer.
     */
    fun rouse(forMs: Long) = wake()
    /** It sleeps: leave it alone until it says it's awake, or it's wanted. */
    fun rest() = Unit
    /** Sends without waiting for a reply. False when there's no connection. */
    fun send(message: ClientMessage): Boolean
    /** Sends and waits for the reply that names it; fails with the computer's own words. */
    suspend fun request(message: ClientMessage, timeoutMs: Long = 60_000): ServerMessage
}

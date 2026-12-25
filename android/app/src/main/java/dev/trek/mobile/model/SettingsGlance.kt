package dev.trek.mobile.model

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.net.Address
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.phone.ThisDevice

/** How a computer's connection stands, as Settings tells it: the iPhone's `ConnectionState`. */
enum class LinkState { CONNECTED, CONNECTING, OFFLINE, REFUSED, IDENTITY_CHANGED }

/**
 * What the top of Settings says at a glance: what this phone is connected to and how. Plain
 * values, so the words can be checked without a computer.
 */
data class MachineGlance(
    val name: String,
    val link: LinkState,
    /** What the connection is doing, in words ("Connected over Tailscale"). */
    val detail: String? = null,
    val encrypted: Boolean = true,
    /** It answered, and won't let this phone in for now. */
    val notLetIn: Boolean = false,
)

val HostUi.link: LinkState
    get() = when (state) {
        is ConnectionState.Connected -> LinkState.CONNECTED
        is ConnectionState.Searching -> if (unreachable) LinkState.OFFLINE else LinkState.CONNECTING
        is ConnectionState.Refused, ConnectionState.Stopped -> LinkState.OFFLINE
        is ConnectionState.Unauthorized -> LinkState.REFUSED
        is ConnectionState.IdentityChanged -> LinkState.IDENTITY_CHANGED
    }

val HostUi.glance: MachineGlance
    get() = MachineGlance(name, link, (state as? ConnectionState.Connected)?.words, encrypted, notLetIn)

/** "Connected over Wi-Fi", "Connected over Tailscale", or plainly "Connected" at an address that says neither. */
val ConnectionState.Connected.words: String
    get() = when {
        Address.isTailnet(address) -> "Connected over Tailscale"
        Address.isLocal(address) -> "Connected over Wi-Fi"
        else -> "Connected"
    }

/** The demo's pretend computer. */
val HostUi.isDemo: Boolean get() = hostId == DemoHost.ID

object SettingsGlance {
    private const val OVER = "Connected over "

    /**
     * "Connected to Sam's MacBook Pro", "Connected to 2 machines", "1 of 2 machines connected",
     * "Connecting to Studio…", "Can't reach Studio", "Studio hasn't let this phone in yet".
     */
    fun headline(machines: List<MachineGlance>, demo: Boolean): String {
        if (demo) return "Exploring the demo"
        val first = machines.firstOrNull() ?: return "Not connected"
        if (machines.size == 1) {
            if (first.notLetIn) return "${first.name} hasn't let this ${ThisDevice.NOUN} in yet"
            return when (first.link) {
                LinkState.CONNECTED -> "Connected to ${first.name}"
                LinkState.CONNECTING -> "Connecting to ${first.name}…"
                LinkState.OFFLINE -> "Can't reach ${first.name}"
                LinkState.REFUSED, LinkState.IDENTITY_CHANGED -> "${first.name} needs pairing again"
            }
        }
        val connected = machines.count { it.link == LinkState.CONNECTED }
        return if (connected == machines.size) "Connected to ${machines.size} machines" else "$connected of ${machines.size} machines connected"
    }

    /** How many connections aren't encrypted and pinned. */
    fun unencrypted(machines: List<MachineGlance>): Int = machines.count { !it.encrypted }

    /** The way to a machine in a word or two, for its chip: "Tailscale" while connected over it, else what's wrong. */
    fun way(m: MachineGlance): String = if (m.notLetIn) "Not let in yet" else when (m.link) {
        LinkState.CONNECTED -> m.detail?.takeIf { OVER in it }?.substringAfter(OVER) ?: "Connected"
        LinkState.CONNECTING -> "Connecting"
        LinkState.OFFLINE -> "Offline"
        LinkState.REFUSED -> "Refused"
        LinkState.IDENTITY_CHANGED -> "Pair again"
    }

    /** "2 working · 1 waiting on you", or that all is quiet. */
    fun activity(working: Int, waiting: Int): String = listOfNotNull(
        if (working > 0) "$working working" else null, if (waiting > 0) "$waiting waiting on you" else null,
    ).joinToString(" · ").ifEmpty { "Nothing at work right now" }

    /** "Trek 0.4.42 · 4 agents · 6 projects": null until it has said. */
    fun runs(version: String?, agents: Int, projects: Int): String? = listOfNotNull(
        version?.ifEmpty { null }?.let { "Trek $it" },
        if (agents > 0) (if (agents == 1) "1 agent" else "$agents agents") else null,
        if (projects > 0) (if (projects == 1) "1 project" else "$projects projects") else null,
    ).joinToString(" · ").ifEmpty { null }
}

package dev.trek.mobile

import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.LinkState
import dev.trek.mobile.model.MachineGlance
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.SettingsGlance
import dev.trek.mobile.model.glance
import dev.trek.mobile.model.link
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ModelOption
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The words at the top of Settings: what this phone is connected to, and how (the iPhone's SettingsGlanceTests). */
class SettingsGlanceTest {
    private fun mac(
        link: LinkState = LinkState.CONNECTED, name: String = "Sam's MacBook Pro", detail: String? = "Connected over Tailscale", encrypted: Boolean = true,
    ) = MachineGlance(name, link, detail, encrypted)

    private fun headline(vararg machines: MachineGlance) = SettingsGlance.headline(machines.toList(), demo = false)

    @Test fun oneMachineIsNamed() {
        assertEquals("Connected to Sam's MacBook Pro", headline(mac()))
        assertEquals("Connecting to Sam's MacBook Pro…", headline(mac(LinkState.CONNECTING)))
        assertEquals("Can't reach Sam's MacBook Pro", headline(mac(LinkState.OFFLINE)))
        // It answered, and waits for its owner: not out of reach.
        val asking = mac(LinkState.OFFLINE).copy(notLetIn = true)
        assertEquals("Sam's MacBook Pro hasn't let this phone in yet", headline(asking))
        assertEquals("Not let in yet", SettingsGlance.way(asking))
        assertEquals("Sam's MacBook Pro needs pairing again", headline(mac(LinkState.REFUSED)))
    }

    /** What the page offers follows from it: Try now, Pair again, or nothing to do. */
    @Test fun aConnectionStandsAsItIs() {
        fun host(state: ConnectionState) = HostUi("h", "Mac", state, Transport.Plain, "10.0.0.5:7420")
        assertEquals(LinkState.CONNECTED, host(ConnectionState.Connected("10.0.0.5:7420")).link)
        assertEquals(LinkState.CONNECTING, host(ConnectionState.Searching("Looking…")).link)
        assertEquals(LinkState.OFFLINE, host(ConnectionState.Searching("Nothing answered", waiting = true)).link)
        assertEquals(LinkState.OFFLINE, host(ConnectionState.Refused("Not let in")).link)
        assertEquals(LinkState.REFUSED, host(ConnectionState.Unauthorized("Unpaired")).link)
        assertEquals(LinkState.IDENTITY_CHANGED, host(ConnectionState.IdentityChanged("a", "b")).link)
        assertEquals("Wi-Fi", SettingsGlance.way(host(ConnectionState.Connected("10.0.0.5:7420")).glance))
        assertEquals("Tailscale", SettingsGlance.way(host(ConnectionState.Connected("100.90.1.2:7420")).glance))
    }

    @Test fun severalAreCounted() {
        assertEquals("Connected to 2 machines", headline(mac(), mac(name = "Studio")))
        assertEquals("1 of 2 machines connected", headline(mac(), mac(LinkState.OFFLINE, "Studio")))
    }

    @Test fun theDemoSaysSo() {
        assertEquals("Exploring the demo", SettingsGlance.headline(listOf(mac()), demo = true))
        assertEquals("Not connected", headline())
    }

    @Test fun theWayIsTheLinkItRunsOver() {
        assertEquals("Tailscale", SettingsGlance.way(mac()))
        assertEquals("Connected", SettingsGlance.way(mac(detail = null)))
        assertEquals("Connecting", SettingsGlance.way(mac(LinkState.CONNECTING, detail = "Looking for it on this Wi-Fi…")))
        assertEquals("Pair again", SettingsGlance.way(mac(LinkState.IDENTITY_CHANGED)))
    }

    @Test fun unencryptedConnectionsAreCounted() {
        assertEquals(0, SettingsGlance.unencrypted(listOf(mac(), mac(name = "Studio"))))
        assertEquals(1, SettingsGlance.unencrypted(listOf(mac(), mac(name = "Studio", encrypted = false))))
    }

    @Test fun whatRunsThereIsSaidOnceItsKnown() {
        assertEquals("Trek 0.4.42 · 1 agent · 6 projects", SettingsGlance.runs("0.4.42", 1, 6))
        assertNull(SettingsGlance.runs(null, 0, 0))
        assertEquals("2 working · 1 waiting on you", SettingsGlance.activity(2, 1))
        assertEquals("Nothing at work right now", SettingsGlance.activity(0, 0))
    }

    @Test fun newThreadsStartWithTheirPickElseTheAgentsDefault() {
        val claude = AgentOption("claude-code", "Claude Code", "claude-sonnet-5", listOf(ModelOption("claude-sonnet-5", "Sonnet 5"), ModelOption("claude-opus-5-5", "Opus 5.5")))
        assertEquals("Opus 5.5", ModelNaming.current(null, claude)?.label)
        assertEquals("Sonnet 5", ModelNaming.current("claude-sonnet-5-20260101", claude)?.label)
        assertEquals("GPT-6", ModelNaming.current("gpt-6", claude)?.label)
        assertEquals("One", ModelNaming.defaultModel(AgentOption("x", "X", "gone", listOf(ModelOption("one", "One"))))?.label)
        // OpenCode's is the one the computer names, and never simply the first it lists.
        val listed = listOf(ModelOption("opencode/gpt-5", "GPT-5"), ModelOption("opencode/hy4-flash-free", "Hy4 flash Free"))
        assertNull(ModelNaming.defaultModel(AgentOption("opencode", "OpenCode", null, listed)))
        assertEquals("Hy4 flash Free", ModelNaming.defaultModel(AgentOption("opencode", "OpenCode", listed[1].id, listed))?.label)
        assertNull(ModelNaming.current(null, null))
    }
}

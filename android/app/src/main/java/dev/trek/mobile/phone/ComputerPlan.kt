package dev.trek.mobile.phone

import dev.trek.mobile.proto.AgentOption

/**
 * A subscription whose maker lets it run in its own app alone: that app runs on a paired computer,
 * signed in with the maker's own sign-in, and its threads are started and followed from here.
 */
data class ComputerPlan(
    val id: String,
    val name: String,
    /** Which subscriptions it takes. */
    val plans: String,
    /** The keys of its agent on a computer, the usual one first. */
    val agents: List<String>,
) {
    /** Its agent among a computer's, signed in. */
    fun agent(among: List<AgentOption>): AgentOption? = agents.firstNotNullOfOrNull { key -> among.firstOrNull { it.key == key } }

    companion object {
        val all = listOf(
            ComputerPlan("claude-code", "Claude", "Pro, Max or Team", listOf("claude-code")),
            ComputerPlan("gemini", "Gemini", "Google AI plans, in Antigravity", listOf("acp:antigravity", "acp:antigravity-acp")),
            ComputerPlan("grok", "Grok", "SuperGrok or X Premium", listOf("acp:grok")),
            ComputerPlan("github-copilot", "GitHub Copilot", "Any Copilot plan", listOf("acp:github-copilot")),
            ComputerPlan("cursor", "Cursor", "Any Cursor plan", listOf("acp:cursor")),
        )
    }
}

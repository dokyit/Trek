package dev.trek.mobile.model

import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.ModelOption

/** Names a thread's model as the computer's composer does (its `model_name` and `default_model`). */
object ModelNaming {
    /** True when [id] is [candidate] or a dated snapshot of it ("claude-haiku-4-5-20251001"). */
    fun same(id: String, candidate: String): Boolean {
        if (id == candidate) return true
        if (!id.startsWith("$candidate-")) return false
        val date = id.drop(candidate.length + 1)
        return date.length == 8 && date.all { it.isDigit() }
    }

    /**
     * The agent's model when the thread hasn't picked one: Opus 5.6 for Claude, or 5.5, else the first.
     * OpenCode's is only the one the computer names: the first it lists may cost money.
     */
    fun defaultModel(agent: AgentOption?): ModelOption? = agent?.models?.let { models ->
        PREFERRED.firstNotNullOfOrNull { p -> models.firstOrNull { it.id == p } } ?: models.firstOrNull { it.id == agent.default_model }
            ?: models.firstOrNull()?.takeIf { agent.key != "opencode" }
    }

    /** Claude's models a thread starts on, best first, when it hasn't picked one. */
    val PREFERRED = listOf("claude-opus-5-6", "claude-opus-5-5")

    /** The model a thread runs: its own pick, else its agent's default. */
    fun current(id: String?, agent: AgentOption?): ModelOption? =
        if (id == null) defaultModel(agent) else agent?.models?.firstOrNull { same(id, it.id) } ?: ModelOption(id, display(id))

    /**
     * A model the agent didn't name, named from its id: `claude-opus-5-5` is "Opus 5.5",
     * `gpt-5.6-sol` "GPT-5.6 Sol", `kimi-k3` "Kimi K3". The id itself is never shown.
     */
    fun display(id: String): String {
        val words = id.split('-').filter { it.isNotEmpty() }.toMutableList()
        // A dated snapshot and the vendor before the family say nothing more.
        if (words.lastOrNull()?.let { it.length == 8 && it.all(Char::isDigit) } == true) words.removeAt(words.lastIndex)
        if (words.size > 1 && words[0].lowercase() in listOf("claude", "anthropic")) words.removeAt(0)
        val out = mutableListOf<String>()
        for (w in words) {
            val prev = out.lastOrNull()
            when {
                w.lowercase() == "gpt" -> out += "GPT"
                // `gpt-5.6` is "GPT-5.6".
                prev == "GPT" && w.first().isDigit() -> out[out.lastIndex] = "GPT-$w"
                // Version digits split by hyphens (`5-5`) join with a dot.
                prev != null && w.all { it.isDigit() } && prev.all { it.isDigit() || it == '.' } -> out[out.lastIndex] = "$prev.$w"
                else -> out += w.replaceFirstChar { it.uppercase() }
            }
        }
        return if (out.isEmpty()) id else out.joinToString(" ")
    }

    /** The models whose name or id has every word of [query]. */
    fun filter(models: List<ModelOption>, query: String): List<ModelOption> {
        val words = query.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
        return if (words.isEmpty()) models else models.filter { m -> "${m.label} ${m.id}".lowercase().let { hay -> words.all { it in hay } } }
    }
}

/** Fast mode: some models have it, on a computer that serves it. */
object FastMode {
    /** Whether the model a thread runs ([modelId], else its agent's default) has it there. */
    fun has(features: Collection<String>, agent: AgentOption?, modelId: String?): Boolean =
        Feature.FAST in features && ModelNaming.current(modelId, agent)?.fast == true
}

/**
 * What the new-thread sheet starts with: the agent, model and effort the computer's own "New
 * thread" would (its settings' defaults), as far as it offers them; else its first agent, with that
 * agent's own default model.
 */
object NewThreadStart {
    /** A null [model] is the agent's own default, a null [effort] the computer's default for the model. */
    data class Choice(val agent: String? = null, val model: String? = null, val effort: String? = null)

    fun choice(agents: List<AgentOption>, defaultAgent: String?, defaultModel: String?, defaultEffort: String?): Choice {
        val chosen = agents.filter { !it.unchosen }
        val agent = chosen.firstOrNull { it.key == defaultAgent } ?: return Choice(chosen.firstOrNull()?.key)
        // A default the agent no longer offers falls back to the agent's own.
        val model = defaultModel?.let { id -> agent.models.firstOrNull { ModelNaming.same(id, it.id) } }
        val efforts = (model ?: ModelNaming.defaultModel(agent))?.efforts.orEmpty()
        return Choice(agent.key, model?.id, defaultEffort?.takeIf { it in efforts })
    }
}

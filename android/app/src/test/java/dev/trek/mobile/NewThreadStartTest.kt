package dev.trek.mobile

import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.NewThreadStart
import dev.trek.mobile.model.NewThreadStart.Choice
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The new-thread sheet starts from the computer's own defaults (the iPhone's NewThreadStartTests). */
class NewThreadStartTest {
    private val agents = listOf(
        AgentOption("claude-code", "Claude Code", "claude-opus-5-5", listOf(
            ModelOption("claude-opus-5-5", "Opus 5.5", listOf("low", "high")),
            ModelOption("claude-sonnet-5-5", "Sonnet 5.5", listOf("low", "high", "max")),
        )),
        AgentOption("codex", "Codex", "gpt-6-astra", listOf(
            ModelOption("gpt-6-astra", "GPT-6 Astra", listOf("medium", "xhigh")),
            ModelOption("gpt-5.6-sol", "GPT-5.6 Sol", listOf("medium", "xhigh")),
        )),
    )

    private fun start(agent: String?, model: String?, effort: String?) = NewThreadStart.choice(agents, agent, model, effort)

    @Test fun itStartsFromTheComputersDefaultAgentAndModel() =
        assertEquals(Choice("codex", "gpt-5.6-sol", "xhigh"), start("codex", "gpt-5.6-sol", "xhigh"))

    @Test fun withoutSettingsItIsTheFirstAgent() {
        assertEquals(Choice("claude-code"), start(null, null, null))
        assertEquals(Choice(), NewThreadStart.choice(emptyList(), null, null, null))
    }

    /** A plan none is in use of (the one that was has to be signed in to again) isn't started on unasked. */
    @Test fun anAgentNobodyChoseIsntStartedOn() {
        val unchosen = agents.map { it.copy(unchosen = it.key == "claude-code") }
        assertEquals(Choice("codex"), NewThreadStart.choice(unchosen, null, null, null))
        assertEquals(Choice(), NewThreadStart.choice(unchosen.take(1), null, null, null))
    }

    @Test fun aDefaultTheComputerNoLongerOffersFallsBack() {
        // An agent it doesn't list (removed since): the first one.
        assertEquals(Choice("claude-code"), start("gemini", "gemini-4", "high"))
        // A model the agent doesn't list: its own default; an effort the model doesn't take: the computer's.
        assertEquals(Choice("codex"), start("codex", "gpt-4", "max"))
        // No default model: the agent's own, with the default effort when it takes it.
        assertEquals(Choice("codex", null, "medium"), start("codex", null, "medium"))
        // A dated snapshot of a model it lists is that model.
        assertEquals(Choice("claude-code", "claude-sonnet-5-5", "max"), start("claude-code", "claude-sonnet-5-5-20261001", "max"))
    }

    @Test fun aModelIsNamedNeverShownByItsId() {
        assertEquals("Opus 5.5", ModelNaming.display("claude-opus-5-5"))
        assertEquals("GPT-5.6 Sol", ModelNaming.display("gpt-5.6-sol"))
        assertEquals("Kimi K3", ModelNaming.display("kimi-k3"))
        assertEquals("Haiku 4.5", ModelNaming.display("claude-haiku-4-5-20251001"))
        assertTrue(ModelNaming.same("claude-haiku-4-5-20251001", "claude-haiku-4-5"))
        assertFalse(ModelNaming.same("gpt-5.6-sol-mini", "gpt-5.6-sol"))
        assertEquals("GPT-4", ModelNaming.current("gpt-4", agents[1])?.label)
        assertEquals("gpt-6-astra", ModelNaming.current(null, agents[1])?.id)
    }

    @Test fun aLongModelListNarrowsByEveryWord() {
        val models = listOf(
            ModelOption("anthropic/claude-opus-5-5", "Anthropic: Claude Opus 5.5"),
            ModelOption("openai/gpt-5.5", "OpenAI: GPT-5.5"), ModelOption("meta/llama-4", "Meta: Llama 4"),
        )
        assertEquals(3, ModelNaming.filter(models, "").size)
        assertEquals(listOf("anthropic/claude-opus-5-5"), ModelNaming.filter(models, "claude opus").map { it.id })
        assertEquals(listOf("openai/gpt-5.5"), ModelNaming.filter(models, "OPENAI").map { it.id })
        assertTrue(ModelNaming.filter(models, "nothing").isEmpty())
    }

    @Test fun whatWasPickedGoesWithTheThreadAndNothingElse() {
        fun sent(m: ClientMessage) = wireJson.parseToJsonElement(m.encode("1")).jsonObject
        val all = sent(ClientMessage.NewThread("p", "codex", "gpt-6-astra", "x", true, effort = "high", access = "auto", plan = true))
        assertEquals("high", all["effort"]!!.jsonPrimitive.content)
        assertEquals("auto", all["access"]!!.jsonPrimitive.content)
        assertEquals("true", all["plan"]!!.jsonPrimitive.content)
        val plain = sent(ClientMessage.NewThread("p", "codex", null, "x", true))
        for (key in listOf("effort", "access", "plan", "images", "files", "study")) assertNull(key, plain[key])
    }
}

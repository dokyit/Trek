package dev.trek.mobile.model

import dev.trek.mobile.phone.AccountKey
import dev.trek.mobile.phone.CustomServer
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.PhoneCatalog
import dev.trek.mobile.phone.PhoneProviderInfo
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.OpenSideChat
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.wireJson
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.coroutines.resume
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.getAndUpdate
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

// Asking before the first message leaves the phone. What's typed or attached here goes to the paired
// computer and from there to the agent the thread uses, which is usually a cloud AI service the user
// signed in to on that computer; or, from the phone's own models, straight to that service. The sheet
// says so, [SharingConsent] keeps the yes, and [AppModel] lets nothing with the user's words in it go
// without one. The demo's sample computer lives in the app, so it's never asked about.

/** Where a message ends up. */
data class SharingRecipient(
    /** The agent's name as the computer gives it ("Claude Code"); null when the phone doesn't know which it is. */
    val agent: String? = null,
    /** The company whose service that agent sends it to, when its key says so. */
    val company: String? = null,
    /** A model server on the computer itself (Ollama, LM Studio, llama.cpp). */
    val local: Boolean = false,
    /** Sent by this phone itself, straight to the provider, with no computer between. */
    val direct: Boolean = false,
    /** Paid by a plan or an account of the user's there, not an API key's bill. */
    val onAccount: Boolean = false,
    /** That company passes it to whoever runs the model. */
    val passesOn: Boolean = false,
    /** On the user's ChatGPT plan, not an API key: its own yes, as the account is another. */
    val chatGPT: Boolean = false,
    /** A server the user added: its host and port. A yes is for that address. */
    val server: String? = null,
    /** That server is on the user's own network. */
    val nearby: Boolean = false,
) {
    /**
     * What a yes is kept under: one per company, one for the computer's own model servers, and one for
     * every agent the phone can't place (they all get the same general words).
     */
    val id: String
        get() = when {
            local -> LOCAL
            chatGPT -> DIRECT + CHATGPT
            server != null -> DIRECT + SERVER + server
            // A yes to a computer's agent isn't one to this phone's own calls, nor the other way round.
            !direct -> base
            // One that passes it on is asked about by that: an earlier yes that didn't say so (only
            // Hugging Face's did) isn't one.
            else -> DIRECT + base + if (passesOn && company != "Hugging Face") PASSED_ON else ""
        }
    private val base: String get() = company?.lowercase(Locale.ROOT) ?: OTHER

    companion object {
        private const val DIRECT = "phone:"
        private const val PASSED_ON = "+"
        private const val SERVER = "server:"
        private const val CHATGPT = "chatgpt"
        const val LOCAL = "local"
        const val OTHER = "other"

        /**
         * The recipient for an agent by its key on the computer (`AgentId::key` in trek-core). Only keys
         * that say where the words go name a company; `opencode`, `droid` and most ACP agents take
         * whichever provider the user set up there, which the phone can't see.
         */
        fun of(key: String?, name: String?): SharingRecipient {
            val said = name?.ifEmpty { null }
            if (key in listOf("direct:ollama", "direct:lmstudio", "direct:llamacpp")) return SharingRecipient(said, local = true)
            return SharingRecipient(said, when (key) {
                "claude-code", "direct:anthropic" -> "Anthropic"
                "codex", "direct:openai" -> "OpenAI"
                "acp:gemini", "gemini", "direct:google" -> "Google"
                "direct:openrouter" -> "OpenRouter"
                "direct:deepseek" -> "DeepSeek"
                "direct:xai" -> "xAI"
                "direct:mistral" -> "Mistral"
                "direct:groq" -> "Groq"
                "direct:huggingface" -> "Hugging Face"
                "direct:kimi-code" -> "Kimi"
                "direct:minimax" -> "MiniMax"
                "direct:opencode-go" -> "OpenCode"
                "direct:ollama-cloud" -> "Ollama"
                "direct:kilo" -> "Kilo"
                "direct:nanogpt" -> "NanoGPT"
                else -> null
            })
        }

        fun of(agent: AgentRef?): SharingRecipient = of(agent?.key, agent?.name)

        /**
         * The recipient for an agent this phone runs itself; `server`: the user's own it stands for, if it
         * does. A yes is to the company, whichever of the user's accounts there it goes to.
         */
        fun onPhone(key: String?, name: String?, server: CustomServer?): SharingRecipient = when {
            PhoneAgents.isChatGPT(key) -> SharingRecipient(name, "OpenAI", direct = true, chatGPT = true)
            server != null -> SharingRecipient(server.name, direct = true, server = server.place, nearby = server.isNearby)
            else -> PhoneCatalog.ofAgent(key).let { p ->
                of(key?.let(AccountKey::base), name)
                    .copy(direct = true, onAccount = p != null && p.pays != PhoneProviderInfo.Pays.KEY, passesOn = p?.passesOn == true)
            }
        }

        /** How a kept yes names it in Settings. */
        fun label(id: String): String = when {
            id.startsWith(DIRECT) && id.endsWith(PASSED_ON) -> label(id.removeSuffix(PASSED_ON))
            id.startsWith(DIRECT) -> "${label(id.removePrefix(DIRECT))} from this ${ThisDevice.NOUN}"
            id.startsWith(SERVER) -> id.removePrefix(SERVER)
            else -> when (id) {
                LOCAL -> "models on your computer"
                CHATGPT -> "ChatGPT"
                "hugging face" -> "Hugging Face"
                OTHER -> "other agents"
                "openai" -> "OpenAI"
                "openrouter" -> "OpenRouter"
                "deepseek" -> "DeepSeek"
                "xai" -> "xAI"
                "minimax" -> "MiniMax"
                "opencode" -> "OpenCode"
                "nanogpt" -> "NanoGPT"
                else -> id.replaceFirstChar { it.uppercase() }
            }
        }
    }
}

/** The yes: which wording it was given to, for which recipients ([SharingRecipient.id]), and when. */
@Serializable
data class SharingConsent(val version: Int, val recipients: List<String>, val at: Long) {
    fun covers(recipient: SharingRecipient): Boolean = version == CURRENT && recipient.id in recipients
    /** Still a yes to today's wording, for someone. */
    val stands: Boolean get() = version == CURRENT && recipients.isNotEmpty()

    /** Settings' line about it: "Allowed 19 Nov 2026: Anthropic, OpenAI". */
    fun line(): String {
        val day = DateTimeFormatter.ofPattern("d MMM yyyy").format(Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault()))
        return "Allowed $day: ${recipients.joinToString(", ") { SharingRecipient.label(it) }}"
    }

    companion object {
        /**
         * The wording of [SharingWords]. Raise it when what the sheet says changes in substance (a new
         * recipient, something else sent): every yes given to an earlier wording stops counting, and the
         * phone asks again.
         */
        const val CURRENT = 1

        /** What a request hears back when the user said "Not now". */
        const val NOT_SENT = "Not sent. Nothing left this ${ThisDevice.NOUN}."
        /** Settings' line while there's no yes. */
        const val ASKS = "Trek asks before your first message goes to an agent"
        /** The policy the sheet and Settings link to. */
        const val POLICY = "https://trekdesktop.com/privacy/"

        /** `old` with `recipient` added (starting over when it was given to an older wording). */
        fun allowing(recipient: SharingRecipient, old: SharingConsent?, at: Long): SharingConsent =
            SharingConsent(CURRENT, (old?.takeIf { it.version == CURRENT }?.recipients.orEmpty() + recipient.id).distinct(), at)

        private const val KEY = "sharingConsent"
        fun load(prefs: Prefs): SharingConsent? = prefs.string(KEY)?.let { runCatching { wireJson.decodeFromString<SharingConsent>(it) }.getOrNull() }
        /** Keeps `consent` (null: takes it back). */
        fun save(consent: SharingConsent?, prefs: Prefs) = prefs.set(KEY, consent?.let { wireJson.encodeToString(it) })
    }
}

/**
 * What the sheet says, in order. Kept apart from the view so the words can be read (and tested) as
 * sentences. Changing what they promise means raising [SharingConsent.CURRENT].
 */
data class SharingWords(
    val title: String,
    /** To the paired computer, or straight out. */
    val computer: String,
    /** On to the agent, and whose service that is. */
    val agent: String,
    /** Trek's own part. */
    val trek: String,
) {
    companion object {
        private const val TREK = "Trek has no servers in between and keeps no copy on servers of its own."
        private const val STRAIGHT = "What you type, dictate or attach in this thread goes from this ${ThisDevice.NOUN} straight to"

        fun of(r: SharingRecipient, machine: String): SharingWords {
            val company = r.company ?: "the service you set up"
            return when {
                r.server != null -> SharingWords(
                    "Send to ${r.agent ?: r.server}?",
                    "$STRAIGHT ${r.server}, ${if (r.nearby) "a server on your own network" else "a server you added"}.",
                    "Whoever runs that server decides what it keeps and where it sends it.",
                    "$TREK If the server has a key, it stays on this ${ThisDevice.NOUN}, encrypted.",
                )
                r.chatGPT -> SharingWords(
                    "Send to ChatGPT?",
                    "$STRAIGHT OpenAI, a cloud AI service, on your ChatGPT plan.",
                    "OpenAI answers it under your ChatGPT account and its own privacy terms. It counts towards your plan's usage.",
                    "$TREK Your sign-in stays on this ${ThisDevice.NOUN}, encrypted.",
                )
                r.direct -> SharingWords(
                    "Send to $company?",
                    "$STRAIGHT $company, a cloud AI service, ${if (r.onAccount) "on your $company account" else "with your own API key"}.",
                    if (r.passesOn) "$company passes it to the company that runs the model you picked, and each has its own privacy terms."
                    else "$company answers it under that account and its own privacy terms.",
                    "$TREK Your ${if (r.onAccount) "sign-in or key" else "key"} stays on this ${ThisDevice.NOUN}, encrypted.",
                )
                else -> {
                    val who = r.agent ?: "the agent you chose there"
                    SharingWords(
                        r.agent?.let { "Send to $it?" } ?: "Send to your agent?",
                        "What you type, dictate or attach here goes to $machine, your paired computer.",
                        when {
                            r.local -> "From there it goes to $who, which runs on that computer. It stays there unless you set it up otherwise."
                            r.company != null -> "From there $who sends it to $company, a cloud AI service, under the account you use on that computer."
                            else -> "From there it goes to $who, which may send it to a cloud AI service, depending on how it's set up on that computer."
                        },
                        TREK,
                    )
                }
            }
        }
    }
}

/** The question on screen: who it's about, and whose computer it goes to first. */
data class SharingAsk(val recipient: SharingRecipient, val machine: String)

/** The yes the user gave, and the question on screen while something waits for one. */
class Sharing(private val prefs: Prefs, private val now: () -> Long = System::currentTimeMillis) {
    private val _consent = MutableStateFlow(SharingConsent.load(prefs))
    val consent: StateFlow<SharingConsent?> = _consent.asStateFlow()

    /** What's asked, and what waits on the answer: true sends it, false says nothing went. */
    class Waiting(val ask: SharingAsk, internal val answered: (Boolean) -> Unit)
    private val _waiting = MutableStateFlow<Waiting?>(null)
    val waiting: StateFlow<Waiting?> = _waiting.asStateFlow()

    fun allows(recipient: SharingRecipient): Boolean = _consent.value?.covers(recipient) == true

    /**
     * Runs `answered` with whether something for `recipient` may go: at once when it was allowed
     * before, else when the sheet has been answered. One question at a time: whatever waited on an
     * earlier one didn't go.
     */
    fun ask(recipient: SharingRecipient, machine: String, answered: (Boolean) -> Unit) {
        if (allows(recipient)) return answered(true)
        val next = Waiting(SharingAsk(recipient, machine), answered)
        _waiting.getAndUpdate { next }?.answered?.invoke(false)
    }

    suspend fun agreed(recipient: SharingRecipient, machine: String): Boolean =
        suspendCancellableCoroutine { c -> ask(recipient, machine) { if (c.isActive) c.resume(it) } }

    /** The sheet's two buttons; swiped away is "Not now". An answer to a question that has gone does nothing. */
    fun answer(to: Waiting, allow: Boolean) {
        if (!_waiting.compareAndSet(to, null)) return
        if (allow) keep(SharingConsent.allowing(to.ask.recipient, _consent.value, now()))
        to.answered(allow)
    }

    /** Settings › Privacy: the yes taken back. The next message asks again. */
    fun withdraw() = keep(null)

    private fun keep(consent: SharingConsent?) {
        SharingConsent.save(consent, prefs)
        _consent.value = consent
    }
}

/** Who gets the user's own words with a message: a thread's agent, or the agent of a new one. */
sealed interface SharedWith {
    data class Thread(val threadId: String) : SharedWith
    data class Agent(val key: String) : SharedWith
}

/** Null for everything that carries none of the user's words (taps, reads, settings). */
val ClientMessage.sharedWith: SharedWith?
    get() = when (this) {
        is dev.trek.mobile.proto.BotSend -> SharedWith.Agent("bot:$bot")
        is ClientMessage.Send -> SharedWith.Thread(threadId)
        is ClientMessage.NewThread -> SharedWith.Agent(agent)
        is ClientMessage.Answer -> when (val r = response) {
            is AnswerResponse.Approval -> null
            is AnswerResponse.Questions -> SharedWith.Thread(threadId)
            is AnswerResponse.Plan -> if (r.feedback.isNullOrBlank()) null else SharedWith.Thread(threadId)
            is AnswerResponse.Secret -> if (r.value == null) null else SharedWith.Thread(threadId)
            // It goes to the connection that asked, not to the agent's provider.
            is AnswerResponse.Server -> null
        }
        // Asked again: the conversation goes to the agent once more.
        is ClientMessage.TurnAction -> if (action == "retry") SharedWith.Thread(threadId) else null
        is HomeMessage.Act -> if (action == ThreadAction.TryAgain || action is ThreadAction.ContinueOnAccount) SharedWith.Thread(threadId) else null
        is ClientMessage.QueueAction -> if (edit != null || kind == "send" || kind == "read_now") SharedWith.Thread(threadId) else null
        is OpenSideChat -> if (text != null) SharedWith.Thread(threadId) else null
        is ClientMessage.SubAgentAction -> if (text.isNullOrEmpty()) null else SharedWith.Thread(threadId)
        else -> null
    }

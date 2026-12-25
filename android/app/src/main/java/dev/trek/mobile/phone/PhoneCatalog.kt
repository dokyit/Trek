package dev.trek.mobile.phone

import dev.trek.mobile.BuildConfig
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonObject

/**
 * A provider this phone calls with the user's own key: the cloud rows of the desktop's
 * `trek_core::catalog::DIRECT_PROVIDERS`, same ids, addresses and wires, and the ones only the
 * phone offers: Hugging Face's Inference Providers, and the plans and accounts whose own terms let
 * any app use them (docs/PHONE_STANDALONE.md, "Subscription sign-ins"). Ollama, LM Studio and llama.cpp are servers the user adds by address
 * ([CustomServers]).
 */
data class PhoneProviderInfo(
    val id: String,
    val name: String,
    val baseURL: String,
    /** What a key looks like, for the field's placeholder. */
    val keyHint: String,
    /** Where the user makes a key. */
    val keysPage: String,
    /** One line under its name: what it's good for, or what pays for it. */
    val blurb: String,
    val wire: Wire = Wire.OPENAI_CHAT,
    /** The models offered before the provider's own list has been read. */
    val starters: List<ModelOption> = emptyList(),
    /** Takes `stream_options.include_usage` (token counts at the end of a stream). */
    val streamUsage: Boolean = true,
    /** What a subscription there gives, where it's worth knowing before setting it up. */
    val detail: String? = null,
    val pays: Pays = Pays.KEY,
) {
    enum class Wire { ANTHROPIC, OPENAI_CHAT }

    /** What pays for what's run on it. */
    enum class Pays {
        /** An API account billed for what's used. */
        KEY,
        /** A subscription, with the key it gives out for tools. */
        PLAN,
        /** The user's account there, signed in to with the browser: its credits. */
        ACCOUNT,
    }

    /** Signed in to with the browser, with nothing to copy. */
    val signsIn: Boolean get() = id in listOf("openrouter", HuggingFace.ID, "kilo", "nanogpt")
    /** A key can be pasted. Kilo's tokens last minutes: there it's the sign-in or nothing. */
    val takesKey: Boolean get() = id != "kilo"
    /** What the service calls what's pasted. */
    val noun: String get() = if (id == HuggingFace.ID) "token" else "key"
    /** Passes what's sent to the company that runs the model picked. */
    val passesOn: Boolean get() = id in listOf("openrouter", HuggingFace.ID, "opencode-go", "kilo", "nanogpt")

    val agentKey: String get() = "direct:$id"

    /** The empty key field's words: what goes in it and what one looks like, where that says more. */
    val keyPrompt: String
        get() {
            val word = if (id == HuggingFace.ID) "Access token" else "API key"
            return if (keyHint.isEmpty() || keyHint.equals(word, ignoreCase = true)) word else "$word ($keyHint)"
        }
}

object PhoneCatalog {
    val REASONING_EFFORTS = listOf("low", "medium", "high")

    val huggingFace = PhoneProviderInfo(
        HuggingFace.ID, "Hugging Face", "https://router.huggingface.co/v1", "hf_…", HuggingFace.TOKENS_PAGE,
        "Open models on your account's credits", detail = "PRO includes more credits each month.", pays = PhoneProviderInfo.Pays.ACCOUNT,
    )

    private val KIMI_EFFORTS = listOf("low", "high", "max")

    /** Plans with a key of their own for other tools, and accounts signed in to with the browser. Each one's terms were read first. */
    val plans: List<PhoneProviderInfo> = listOf(
        PhoneProviderInfo(
            "kimi-code", "Kimi Code", "https://api.kimi.ai/coding/v1", "sk-kimi-…", "https://www.kimi.ai/code/console", "Your Kimi membership's coding usage",
            // Its list isn't documented: these are the plan's, from its docs.
            starters = listOf(
                ModelOption("k3.1-pro", "Kimi K3.1 Pro", KIMI_EFFORTS),
                ModelOption("k3.1-pro-highspeed", "Kimi K3.1 Pro Highspeed", KIMI_EFFORTS),
                ModelOption("kimi-for-coding", "Kimi K2.8 Preview", KIMI_EFFORTS),
                ModelOption("kimi-for-coding-highspeed", "Kimi K2.7 Code Highspeed"),
            ),
            detail = "For coding. The models you get depend on your membership.", pays = PhoneProviderInfo.Pays.PLAN,
        ),
        PhoneProviderInfo(
            "minimax", "MiniMax", "https://api.minimax.io/v1", "", "https://platform.minimax.io/console/plan", "Your MiniMax M Plan",
            starters = listOf(ModelOption("MiniMax-M4", "MiniMax M4")),
            detail = "Use the plan's own key, not a pay-as-you-go one.", pays = PhoneProviderInfo.Pays.PLAN,
        ),
        PhoneProviderInfo(
            "opencode-go", "OpenCode Go", "https://opencode.ai/inference/go/openai/v1", "", "https://opencode.ai/auth",
            "Coding models on your Go subscription", pays = PhoneProviderInfo.Pays.PLAN,
        ),
        PhoneProviderInfo(
            "ollama-cloud", "Ollama Cloud", "https://ollama.com/v1", "", "https://ollama.com/settings/keys",
            "Open models on your Ollama plan", pays = PhoneProviderInfo.Pays.PLAN,
        ),
        PhoneProviderInfo(
            "kilo", "Kilo", "https://ai-gateway.kilo.ai/api/v1", "", "https://uts.kiloapps.io/signin/apps",
            "Your Kilo credits, personal or your team's", pays = PhoneProviderInfo.Pays.ACCOUNT,
        ),
        PhoneProviderInfo(
            "nanogpt", "NanoGPT", "https://api.nano-gpt.com/api/v1", "sk-nano-…", "https://nano-gpt.com/api",
            "Pay as you go from a balance, with a cap if you like", pays = PhoneProviderInfo.Pays.ACCOUNT,
        ),
    )

    val desktop: List<PhoneProviderInfo> = listOf(
        PhoneProviderInfo(
            "anthropic", "Anthropic API", "https://api.anthropic.com", "sk-ant-…", "https://console.anthropic.com/settings/keys",
            "Claude: Opus, Sonnet, Haiku and Fable", PhoneProviderInfo.Wire.ANTHROPIC, PhoneAgents.anthropicAgent().models,
            detail = "Claude Max, Ultra and Team plans include monthly API credits.",
        ),
        PhoneProviderInfo("openai", "OpenAI API", "https://api.openai.com/v1", "sk-…", "https://platform.openai.com/api-keys", "GPT models on your OpenAI account"),
        PhoneProviderInfo(
            "google", "Google Gemini API", "https://generativelanguage.googleapis.com/v1beta/openai", "AIza…", "https://aistudio.google.com/apikey",
            "Gemini, with a key from Google AI Studio", detail = "Google AI Pro and Ultra include credits for the API.",
        ),
        PhoneProviderInfo(
            "openrouter", "OpenRouter", "https://openrouter.ai/api/v1", "sk-or-…", "https://openrouter.ai/settings/keys",
            "Hundreds of models from many labs, on one account", pays = PhoneProviderInfo.Pays.ACCOUNT,
        ),
        PhoneProviderInfo("deepseek", "DeepSeek", "https://api.deepseek.com/v1", "sk-…", "https://platform.deepseek.com/api_keys", "DeepSeek's chat and reasoning models"),
        PhoneProviderInfo("xai", "xAI", "https://api.x.ai/v1", "xai-…", "https://console.x.ai", "Grok, with an xAI API key"),
        PhoneProviderInfo(
            "mistral", "Mistral", "https://api.mistral.ai/v1", "API key", "https://console.mistral.ai/api-keys",
            "Mistral's models, on your account", streamUsage = false,
            detail = "Pro and Team plans include API usage each month.", pays = PhoneProviderInfo.Pays.PLAN,
        ),
        PhoneProviderInfo("groq", "Groq", "https://api.groq.com/openai/v1", "gsk_…", "https://console.groq.com/keys", "Open models, answered very fast"),
    )

    val providers: List<PhoneProviderInfo> = desktop + huggingFace + plans

    /** Those that are, or take, a subscription or an account's credits: what Settings lists first. */
    val subscriptions: List<PhoneProviderInfo> = providers.filter { it.pays != PhoneProviderInfo.Pays.KEY }
    val keyed: List<PhoneProviderInfo> = providers.filter { it.pays == PhoneProviderInfo.Pays.KEY }

    /**
     * How Trek names itself to the services. Always itself: Kimi's terms end the membership of a tool
     * that says it's another.
     */
    const val userAgent = "Trek/${BuildConfig.VERSION_NAME}"

    fun provider(id: String): PhoneProviderInfo? = providers.firstOrNull { it.id == id }

    /** The provider an agent key (`direct:openai`, or an account of it, `direct:openai#…`) names. */
    fun ofAgent(agent: String?): PhoneProviderInfo? = agent?.takeIf { it.startsWith("direct:") }?.let { provider(AccountKey.base(it.removePrefix("direct:"))) }

    // Model lists

    /**
     * A provider's `/models` answer as the model picker lists it: chat models only, named as the
     * provider names them (`parse_direct_models`).
     */
    fun models(body: String, provider: String): List<ModelOption> {
        val o = parseObject(body) ?: return emptyList()
        val items = o.objects("data") ?: o.objects("models") ?: return emptyList()
        val seen = mutableSetOf<String>()
        val out = items.mapNotNull { m ->
            val id = (m.text("id") ?: m.text("name") ?: return@mapNotNull null).removePrefix("models/")
            if (!isChat(id, provider) || !writesText(m, id) || id.endsWith(":batch") || !seen.add(id)) return@mapNotNull null
            // Kimi's plan and MiniMax's, by the names their docs give.
            provider(provider)?.starters?.firstOrNull { it.id == id && provider != "anthropic" }?.let { return@mapNotNull it }
            val name = m.text("display_name") ?: m.text("name").takeIf { provider in NAMED } ?: plainName(id, provider)
            ModelOption(id, name.removePrefix("models/").ifBlank { id }, efforts(id, provider, m).orEmpty())
        }
        // Newest first where the list says when (OpenAI, OpenRouter: `created`), as the desktop sorts.
        if (items.none { "created" in it }) return out
        val created = items.asReversed().associate { it.text("id").orEmpty() to (it.number("created") ?: 0.0) }
        return out.sortedByDescending { created[it.id] ?: 0.0 }
    }

    /**
     * A model its list doesn't name: from its id; on the user's own server, or a list of
     * repositories, the id itself without its folder (it's how they know it).
     */
    private fun plainName(id: String, provider: String): String =
        if (provider != HuggingFace.ID && !provider.startsWith(CustomServers.PREFIX)) ModelNaming.display(id)
        else (id.split('/', '\\').lastOrNull { it.isNotEmpty() } ?: id).removeSuffix(".gguf")

    /** Answers in text only (OpenRouter's `output_modalities`): image, audio and video makers left out, its own routers kept. */
    private fun writesText(entry: JsonObject, id: String): Boolean {
        // OpenCode's list has its embedding and decision models in it.
        entry.text("type")?.let { if (it != "chat" && it != "model") return false }
        val out = entry.obj("architecture")?.texts("output_modalities") ?: return true
        return out == listOf("text") || (id.startsWith("openrouter/") && "text" in out)
    }

    /** Those whose list gives each model a name people read. */
    private val NAMED = listOf("openrouter", "kilo", "nanogpt", "opencode-go")

    private val NEVER = listOf(
        "embed", "tts", "whisper", "transcribe", "dall-e", "image", "moderation", "realtime", "audio",
        "search-preview", "computer-use", "babbage", "davinci", "rerank", "guard", "veo", "imagen", "aqa", "ocr",
    )

    /** Not embeddings, speech, images, moderation or realtime: what a chat can't use. */
    private fun isChat(id: String, provider: String): Boolean {
        val l = id.lowercase()
        if (NEVER.any { it in l }) return false
        return when (provider) {
            "openai" -> listOf("gpt-", "o1", "o3", "o4", "chatgpt-").any(l::startsWith)
            "google" -> l.startsWith("gemini") || l.startsWith("gemma")
            "xai" -> l.startsWith("grok")
            "minimax" -> listOf("speech", "video", "hailuo", "music").none { it in l }
            else -> true
        }
    }

    /** The efforts a model takes, where its provider says or its family is known to. */
    private fun efforts(id: String, provider: String, entry: JsonObject): List<String>? {
        val l = id.lowercase()
        val listed = entry.obj("reasoning")?.texts("supported_efforts")
        return when (provider) {
            "openrouter", "kilo" -> {
                val options = entry.obj("opencode")?.objects("reasoning_options")?.firstOrNull { it.text("type") == "effort" }?.texts("values")
                val params = entry.texts("supported_parameters").orEmpty()
                if ("reasoning" !in params && "include_reasoning" !in params) null
                // Faster to smarter, whatever order the list gives them in.
                else listOf("minimal", "low", "medium", "high", "xhigh").filter { it in (listed ?: options ?: REASONING_EFFORTS) }.ifEmpty { REASONING_EFFORTS }
            }
            HuggingFace.ID, "nanogpt", "opencode-go" -> {
                val said = if (provider == "opencode-go") entry.obj("capabilities")?.obj("reasoning") else entry.obj("reasoning")
                val efforts = said?.texts("supported_efforts") ?: said?.texts("effort").orEmpty()
                ALL_EFFORTS.filter { it in efforts }.ifEmpty { null }
            }
            "openai" -> REASONING_EFFORTS.takeIf { listOf("gpt-5", "o1", "o3", "o4").any(l::startsWith) && "chat" !in l }
            "google" -> REASONING_EFFORTS.takeIf { l.startsWith("gemini-2.5") || l.startsWith("gemini-3") }
            else -> null
        }
    }

    val ALL_EFFORTS = listOf("minimal", "low", "medium", "high", "xhigh", "max")
}

/** Each account's models as its provider's list last said, kept between launches (`cache_direct_models`) under the account's name. */
class PhoneModelLists(private val prefs: Prefs, private val now: () -> Long = System::currentTimeMillis) {
    private fun key(provider: String) = "models.$provider"

    fun cached(provider: String): List<ModelOption> =
        prefs.string(key(provider))?.let { runCatching { wireJson.decodeFromString<List<ModelOption>>(it) }.getOrNull() }.orEmpty()

    fun store(models: List<ModelOption>, provider: String) {
        prefs.set(key(provider), wireJson.encodeToString(models))
        prefs.set(key(provider) + ".at", now().toString())
    }

    fun forget(provider: String) {
        prefs.set(key(provider), null)
        prefs.set(key(provider) + ".at", null)
    }

    /** Read more than six hours ago (or never): worth asking again. */
    fun stale(provider: String): Boolean {
        val at = prefs.string(key(provider) + ".at")?.toLongOrNull() ?: return true
        return now() - at > 6 * 3_600_000L
    }

    /** The models to offer: the provider's list where it has been read, else the starters. */
    fun models(p: PhoneProviderInfo, account: String = p.id): List<ModelOption> = cached(account).ifEmpty { p.starters }
}

/** The agents this phone offers, as the new-thread screen and the model picker list them. */
object PhoneAgents {
    const val ANTHROPIC = "direct:anthropic"
    /** Turns on the user's ChatGPT plan. Not `direct:openai`, which is the API with a key: another wire, another bill, another consent. */
    const val CHATGPT = "phone:chatgpt"

    /**
     * A thread's key says whose plan too (`phone:chatgpt#<client id>`). On its own, as threads from
     * before there could be several have it, it's the account in use.
     */
    fun chatGPT(account: String) = "$CHATGPT${AccountKey.MARK}$account"
    /** Whether `agent` is a ChatGPT plan on this phone, whichever account's. */
    fun isChatGPT(agent: String?): Boolean = agent != null && AccountKey.base(agent) == CHATGPT

    val CLAUDE_EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

    /**
     * The effort a Claude model starts at: medium, where Anthropic starts them, and high for Fable.
     * Null for another provider's model.
     */
    fun claudeEffort(model: String?): String? = when {
        model == null || !model.startsWith("claude-") -> null
        model.startsWith("claude-fable-") -> "high"
        else -> "medium"
    }

    fun anthropicAgent() = AgentOption(
        ANTHROPIC, "Anthropic API", "claude-opus-5-6",
        listOf(
            ModelOption("claude-opus-5-6", "Opus 5.6", CLAUDE_EFFORTS),
            ModelOption("claude-sonnet-5-6", "Sonnet 5.6", CLAUDE_EFFORTS),
            ModelOption("claude-haiku-5-5", "Haiku 5.5", CLAUDE_EFFORTS),
            ModelOption("claude-fable-5-2", "Fable 5.2", CLAUDE_EFFORTS),
            ModelOption("claude-opus-5-5", "Opus 5.5", CLAUDE_EFFORTS),
            ModelOption("claude-sonnet-5-5", "Sonnet 5.5", CLAUDE_EFFORTS),
        ),
        logo = "anthropic",
    )
}

package dev.trek.mobile.phone

import dev.trek.mobile.proto.Limit
import java.io.IOException
import java.text.NumberFormat
import java.time.OffsetDateTime
import java.util.Currency
import java.util.Locale
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

/** How much of an account is used, as its service says it. */
data class AccountUsage(
    /** Windows with a limit (5 hours, a week), as the computer's Usage shows an agent's. */
    val limits: List<Limit> = emptyList(),
    /** Money left or spent, in words. */
    val lines: List<String> = emptyList(),
    /** Nothing more runs on it now. */
    val out: Boolean = false,
    /** When it does again (ms), where the service says. */
    val resets: Long? = null,
) {
    val isEmpty: Boolean get() = limits.isEmpty() && lines.isEmpty()

    /** With a window's limit, and when it lets go if it's the one that's used up. */
    internal fun and(label: String, percent: Double, resets: Long?, spent: Boolean, window: String? = null) = copy(
        limits = limits + Limit(label, percent.coerceIn(0.0, 100.0), resets, window),
        out = out || spent,
        resets = if (spent && resets != null) maxOf(this.resets ?: 0, resets) else this.resets,
    )

    internal fun and(line: String) = copy(lines = lines + line)
}

/**
 * Reading an account's usage from the services that tell it (each one's documented endpoint), and
 * the page where the user manages it for the ones that don't.
 */
object PhoneUsage {
    /** Where the service shows and manages usage. */
    fun page(provider: String): String? = when (provider) {
        "anthropic" -> "https://platform.claude.com/usage"
        "openai" -> "https://platform.openai.com/usage"
        "google" -> "https://aistudio.google.com/usage"
        "openrouter" -> "https://openrouter.ai/activity"
        "deepseek" -> "https://platform.deepseek.com/usage"
        "xai" -> "https://console.x.ai"
        "mistral" -> "https://console.mistral.ai/usage"
        "groq" -> "https://console.groq.com/dashboard/usage"
        HuggingFace.ID -> HuggingFace.USAGE
        "kimi-code" -> "https://www.kimi.ai/code/console"
        "minimax" -> "https://platform.minimax.io/console/usage"
        "opencode-go" -> "https://opencode.ai/auth"
        "ollama-cloud" -> "https://ollama.com/settings"
        "kilo" -> "https://app.kilo.ai/usage"
        "nanogpt" -> "https://nano-gpt.com/usage"
        else -> null
    }

    private val ADDRESSES = mapOf(
        "openrouter" to "https://openrouter.ai/api/v1/key",
        "deepseek" to "https://api.deepseek.com/user/balance",
        "minimax" to "https://api.minimax.io/backend/account/token_plan/remains_percent",
        "opencode-go" to "https://opencode.ai/inference/go/v1/usage",
        "ollama-cloud" to "https://ollama.com/api/balance",
        "kilo" to "https://ai-gateway.kilo.ai/api/v1/profile",
        "nanogpt" to "https://api.nano-gpt.com/api/check-balance",
    )

    /** The services that say how much is used. */
    val TOLD: Set<String> = ADDRESSES.keys

    /** Asks the service how much of the account `token` is for is used. `at`: tests' own address. */
    fun request(provider: String, token: String, at: String? = null): Request? {
        val url = at ?: ADDRESSES[provider] ?: return null
        return Request.Builder().url(url).header("Authorization", "Bearer $token").header("User-Agent", PhoneCatalog.userAgent)
            .apply { if (provider == "nanogpt") post(ByteArray(0).toRequestBody()) }.build()
    }

    /** The account's usage now; null when its service says nothing, or couldn't be asked. */
    suspend fun read(account: String, tokens: SignInTokens, http: OkHttpClient, at: String? = null): AccountUsage? {
        val provider = AccountKey.base(account)
        if (provider !in TOLD) return null
        return try {
            val token = (if (provider == "kilo") tokens.profile(account) else tokens.token(account))?.takeIf { it.isNotEmpty() && PhoneKeys.sendable(it) } ?: return null
            val heard = http.within(15).ask(request(provider, token, at) ?: return null)
            if (heard.status == 200) parse(heard.body, provider) else null
        } catch (_: PhoneProviderError) { null } catch (_: IOException) { null }
    }

    // Each service's answer

    fun parse(body: String, provider: String): AccountUsage? {
        val o = parseObject(body) ?: return null
        val none = JsonObject(emptyMap())
        return when (provider) {
            "openrouter" -> openRouter(o.obj("data") ?: none)
            "deepseek" -> deepSeek(o)
            "minimax" -> miniMax(o)
            "opencode-go" -> openCodeGo(o.obj("usage") ?: none)
            "ollama-cloud" -> ollama(o)
            "kilo" -> kilo(o.obj("balance") ?: none)
            "nanogpt" -> nanoGPT(o)
            else -> null
        }?.takeUnless { it.isEmpty }
    }

    /** A number, or one written as text ("12.5", "40%"). */
    private fun number(v: JsonElement?): Double? = (v as? JsonPrimitive)?.let { if (it.isString) it.content.replace("%", "").toDoubleOrNull() else it.doubleOrNull }
    private fun JsonObject.bool(key: String): Boolean? = (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull

    fun money(v: Double, currency: String = "USD"): String =
        NumberFormat.getCurrencyInstance(Locale.US).apply { runCatching { this.currency = Currency.getInstance(currency) } }.format(v)

    private fun date(v: JsonElement?): Long? = v.text()?.let { runCatching { OffsetDateTime.parse(it).toInstant().toEpochMilli() }.getOrNull() }

    /** Credits a key has used, and what's left of the cap put on it, if one was. */
    private fun openRouter(d: JsonObject): AccountUsage {
        var u = AccountUsage()
        number(d["usage_monthly"])?.let { u = u.and("${money(it)} used this month") }
        val limit = number(d["limit"])
        val left = number(d["limit_remaining"])
        if (limit != null && limit > 0 && left != null) u = u.and("This key's limit", (limit - left) / limit * 100, null, spent = left <= 0)
        return u
    }

    private fun deepSeek(o: JsonObject): AccountUsage =
        AccountUsage(
            lines = o.objects("balance_infos").orEmpty().mapNotNull { b -> number(b["total_balance"])?.let { "${money(it, b.text("currency") ?: "USD")} left" } },
            out = o.bool("is_available") == false,
        )

    private fun miniMax(o: JsonObject): AccountUsage? {
        if ((number(o.obj("base_resp")?.get("status_code")) ?: 0.0) != 0.0) return null
        val m = o.objects("model_remains")?.firstOrNull() ?: return null
        var u = AccountUsage()
        for ((label, window, name, end) in listOf(listOf("5-hour limit", "5h", "current_interval", "end_time"), listOf("Weekly limit", "7d", "current_weekly", "weekly_end_time"))) {
            // 1 is active, 2 used up, 3 no limit.
            val status = number(m["${name}_status"])?.takeIf { it != 3.0 } ?: continue
            u = u.and(label, number(m["${name}_used_percent"]) ?: continue, number(m[end])?.toLong(), spent = status == 2.0, window)
        }
        return u
    }

    private fun openCodeGo(o: JsonObject): AccountUsage {
        var u = AccountUsage()
        for ((label, window, name) in listOf(Triple("5-hour limit", "5h", "rolling"), Triple("Weekly limit", "7d", "weekly"), Triple("Monthly limit", "30d", "monthly"))) {
            val m = o.obj(name) ?: continue
            u = u.and(label, number(m["percent"]) ?: continue, date(m["resetsAt"]), spent = m.text("status") == "rate-limited", window)
        }
        return u
    }

    private fun ollama(o: JsonObject): AccountUsage {
        var u = AccountUsage()
        val included = o.obj("included") ?: JsonObject(emptyMap())
        val left = number(included["balance_usd"])
        val all = number(included["allowance_usd"])
        if (left != null && all != null && all > 0) {
            u = u.and("Included credits", (all - left) / all * 100, date(included.obj("period")?.get("until")), spent = left <= 0)
        }
        // Plans from before credits.
        for ((label, window, name) in listOf(Triple("Session limit", "5h", "session"), Triple("Weekly limit", "7d", "weekly"))) {
            val m = included.obj(name) ?: continue
            val remains = number(m["remaining_percent"]) ?: continue
            u = u.and(label, 100 - remains, date(m["resets_at"]), spent = remains <= 0, window)
        }
        val bought = number(o.obj("purchased")?.get("balance_usd")) ?: 0.0
        // They carry on where the plan stops.
        return if (bought > 0) u.and("${money(bought)} of bought credits left").copy(out = false, resets = null) else u
    }

    private fun kilo(b: JsonObject): AccountUsage =
        number(b["credits"])?.let { AccountUsage(lines = listOf("${money(it)} left"), out = b.bool("isDepleted") == true) } ?: AccountUsage()

    private fun nanoGPT(o: JsonObject): AccountUsage =
        (number(o["usd_spendable_balance"]) ?: number(o["usd_balance"]))?.let { AccountUsage(lines = listOf("${money(it)} left"), out = it <= 0) } ?: AccountUsage()
}

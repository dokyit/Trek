package dev.trek.mobile.proto

import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

// Bots and Connections, as the computer's sidebar › Bots and Settings › Connections have them
// (`crates/trek-remote/src/protocol/integrations.rs`; features `bots` and `connections`). A
// computer that doesn't list a feature doesn't get its section shown.
//
// What's typed here for a key, a token or a client's secret goes to the computer in the request
// and is kept in its keychain only: nothing on this phone stores it or logs it (the messages that
// carry one don't print it), and the field is cleared once it's sent.

/** A list read element by element: one that doesn't decode is left out, not the whole reply. */
class LossyList<T>(private val element: KSerializer<T>) : KSerializer<List<T>> {
    private val list = ListSerializer(element)
    override val descriptor = list.descriptor
    override fun serialize(encoder: Encoder, value: List<T>) = list.serialize(encoder, value)
    override fun deserialize(decoder: Decoder): List<T> {
        val json = decoder as? JsonDecoder ?: return list.deserialize(decoder)
        val array = json.decodeJsonElement() as? JsonArray ?: return emptyList()
        return array.mapNotNull { runCatching { json.json.decodeFromJsonElement(element, it) }.getOrNull() }
    }
}

// Bots

@Suppress("EnumEntryName")
@Serializable
enum class BotState { connected, working, paused, error, needs_you, needs_key, signed_out, unknown }

@Serializable
data class BotRow(
    val id: String,
    val name: String,
    val platform: String,
    val detail: String? = null,
    val state: BotState = BotState.unknown,
    val words: String = "",
    val on: Boolean,
    val can_pause: Boolean? = null,
    val can_take_over: Boolean? = null,
    val busy: Boolean? = null,
    val avatar: String? = null,
    /** Checked on the computer; shown as it is, never as Markdown or a link. */
    val answer: String? = null,
    val last: BotLast? = null,
    val unread: Int = 0,
    val thread_id: String? = null,
    val about_thread_id: String? = null,
    val look: BotLook? = null,
    val lead: Boolean = false,
    val schedule: String? = null,
    val next_run: Long? = null,
    val doing: String? = null,
    val since: Long? = null,
)

@Serializable
data class BotPlatform(
    val key: String,
    val name: String,
    val blurb: String = "",
    val credential: String? = null,
    val credential_page: String? = null,
    val credential_optional: Boolean? = null,
    val endpoint: String? = null,
    val signs_in: Boolean? = null,
    val picks_model: Boolean? = null,
    val remote_id: String? = null,
    val names_bot: Boolean? = null,
) {
    val isTrek: Boolean get() = key == "trek"
}

@Serializable
data class BotRole(
    val key: String,
    val title: String,
    val blurb: String = "",
    val name: String = "",
    val pal: Int = 0,
    val instructions: String? = null,
) {
    /** A Study partner's instructions, schedule and folder are made on the computer. */
    val isStudyPartner: Boolean get() = key == "study"
}

@Serializable
data class BotAgent(val key: String, val name: String)

/** The reply to `bots`, `bot_action`, `bot_add` and `bot_hire`. */
@Serializable
data class BotsList(
    @Serializable(with = LossyList::class) val bots: List<BotRow> = emptyList(),
    @Serializable(with = LossyList::class) val platforms: List<BotPlatform> = emptyList(),
    @Serializable(with = LossyList::class) val roles: List<BotRole> = emptyList(),
    @Serializable(with = LossyList::class) val agents: List<BotAgent> = emptyList(),
    /** A character's hash, by number from 1. */
    val pals: List<String> = emptyList(),
    @kotlinx.serialization.SerialName("muse") val museJson: JsonElement? = null,
) {
    /**
     * Muse, once it's been added on a computer that says so. In a shape this app doesn't know, it's
     * left out and doesn't lose the bots.
     */
    val muse: MuseRow? by lazy { museJson?.let { runCatching { wireJson.decodeFromJsonElement<MuseRow>(it) }.getOrNull() } }

    fun platform(key: String): BotPlatform? = platforms.firstOrNull { it.key == key }
    fun pal(n: Int): String? = pals.getOrNull(n - 1)

    /** Something is under way at a platform, or Muse is on its way: the page asks again shortly. */
    val moving: Boolean
        get() = muse?.state == MuseState.connecting || bots.any { it.busy == true || it.state == BotState.working }
}

/** Whether Muse can use Trek on the computer now. */
@Suppress("EnumEntryName")
@Serializable
enum class MuseState {
    off, connecting, connected,
    /** On, and the computer can't reach its Worker or isn't let in. */
    cant_reach,
    unknown,
}

/** Muse (Meta's assistant), and what it may do in Trek on the computer. */
@Serializable
data class MuseRow(
    val id: String,
    val name: String,
    val avatar: String? = null,
    val state: MuseState = MuseState.unknown,
    val words: String,
    /** What it may do, in the computer's words. None while it's off. */
    val may: String? = null,
    @Serializable(with = LossyList::class) val projects: List<MuseProject> = emptyList(),
    /** Newest first. */
    @Serializable(with = LossyList::class) val activity: List<MuseNote> = emptyList(),
) {
    /** What it may do here. */
    val mayHere: String get() = if (state == MuseState.off) "Nothing in Trek" else may ?: words

    /** Where the rest is done: a phone only turns it off. */
    fun changedOn(machine: String): String =
        if (state == MuseState.off) "Turn it on in Trek on $machine." else "To let it do more, use Trek on $machine."

    companion object {
        /** Muse's chat: its app opens it where it's installed, else the browser does. */
        const val PAGE = "https://muse.ai/chat"
    }
}

@Serializable
data class MuseProject(val name: String)

/** `at` in milliseconds since 1970; `failed`: refused, or it went wrong. */
@Serializable
data class MuseNote(val at: Long, val text: String, val failed: Boolean? = null)

@Serializable
data class BotRemote(val id: String, val name: String, val detail: String? = null, val added: Boolean? = null)

@Serializable
data class BotAccount(
    val name: String,
    val bots: List<BotRemote>? = null,
    val note: String? = null,
    val models: List<String>? = null,
)

/** The reply to `bot_check`: MausBot's code while Allow waits, the account, or why it failed. */
@Serializable
data class BotCheckReply(
    val check_id: String,
    val code: String? = null,
    val account: BotAccount? = null,
    val error: String? = null,
)

sealed interface BotAction {
    val name: String
    val botId: String

    data class Pause(override val botId: String) : BotAction { override val name get() = "pause" }
    data class Resume(override val botId: String) : BotAction { override val name get() = "resume" }
    data class Remove(override val botId: String) : BotAction { override val name get() = "remove" }
    data class TakeOver(override val botId: String) : BotAction { override val name get() = "take_over" }
    /** Muse can't use Trek any more, from now. */
    data class TurnOff(override val botId: String) : BotAction { override val name get() = "turn_off" }
    /** Its credential again, kept in the computer's keychain. */
    data class SetKey(override val botId: String, val secret: String) : BotAction {
        override val name get() = "set_key"
        override fun toString() = "SetKey($botId)"
    }
}

/** One of Trek's own bots, as New bot makes it. */
data class BotHire(
    val roleKey: String = "",
    val name: String = "",
    val role: String = "",
    val instructions: String = "",
    val agent: String? = null,
    val schedule: String = "",
    val routine: String = "",
    val pal: Int? = null,
    /** What its kind needs, on a computer that lists them (`bot_kinds`): the project it works in. */
    val projectId: String? = null,
    /** The keys of what it's given ([BotGive]). */
    val gives: List<String> = emptyList(),
    /** Whose emails start it, and what about, with commas between. */
    val people: String = "",
    val about: String = "",
    /** The user chose [pal]: it's that one, though another bot has it too. */
    val picked: Boolean = false,
)

// Connections

@Suppress("EnumEntryName")
@Serializable
enum class ServerState {
    connected, off, checking, error, signing_in, needs_sign_in, needs_key, unknown;

    /** Something is under way: the page asks again shortly. */
    val moving: Boolean get() = this == checking || this == signing_in
}

/** What a server's row offers next: `sign_in`, `cancel`, `sign_out`, `add_key` (with `from`) or `none`. */
@Serializable
data class ConnectionStep(val kind: String, val from: String? = null)

/** `code`: one to enter at `url`; none: the computer's browser has the sign-in. */
@Serializable
data class SignInStep(val url: String, val code: String? = null)

@Serializable
data class ConnectionRow(
    val name: String,
    val entry: String? = null,
    val title: String,
    val summary: String? = null,
    val remote: Boolean? = null,
    val on: Boolean,
    val state: ServerState = ServerState.unknown,
    val words: String = "",
    val detail: String? = null,
    val next: ConnectionStep,
    val sign_in: SignInStep? = null,
    val logo: String? = null,
    /** The group another account of it is added to, for one that takes several. */
    val another: String? = null,
)

/** One app of an account (Gmail, Drive) and whether it's on. */
@Serializable
data class ConnectionApp(
    val entry: String,
    val title: String,
    val logo: String? = null,
    val on: Boolean,
    val words: String? = null,
    /** The sign-in came back without it: switched on, it's asked for again. */
    val refused: Boolean? = null,
)

/** One account of a group, with its apps. */
@Serializable
data class ConnectionAccount(
    /** What its actions name it by. */
    val name: String,
    /** Its address, or what it has while the computer doesn't know that. */
    val title: String,
    val on: Boolean,
    val state: ServerState = ServerState.unknown,
    /** What it needs or what went wrong; none while all's well. */
    val words: String? = null,
    val next: ConnectionStep,
    /** What its sign-in is cancelled by, while one is under way. */
    val key: String? = null,
    val sign_in: SignInStep? = null,
    /** As [ConnectionAdding.other_client], with `key`. */
    val other_client: String? = null,
    val apps: List<ConnectionApp>? = null,
    /** The servers shown here instead of by themselves. */
    val connections: List<String>? = null,
)

/** A sign-in to another account, on its way. */
@Serializable
data class ConnectionAdding(
    val key: String,
    val words: String,
    val failed: Boolean? = null,
    val sign_in: SignInStep? = null,
    /**
     * What to call starting it over as the other client, the computer's words: Google's page may
     * let only one of Trek's and the user's own in, and never comes back to say so.
     */
    val other_client: String? = null,
)

/** Connections that belong together, by account: Google's apps, or an app with two accounts. */
@Serializable
data class ConnectionGroup(
    val id: String,
    val name: String,
    val logo: String? = null,
    @Serializable(with = LossyList::class) val accounts: List<ConnectionAccount> = emptyList(),
    @Serializable(with = LossyList::class) val adding: List<ConnectionAdding> = emptyList(),
    /** The computer is finding out whose some of them are. */
    val finding: Boolean = false,
    /** Another account can be signed in to now. */
    val can_add: Boolean = false,
)

@Serializable
data class ConnectionsList(
    /** Every server, those of `groups` among them. */
    @Serializable(with = LossyList::class) val servers: List<ConnectionRow> = emptyList(),
    /** Those that belong together; none from a computer that doesn't know of groups. */
    @Serializable(with = LossyList::class) val groups: List<ConnectionGroup> = emptyList(),
) {
    /** The servers shown by themselves: those in no group. */
    val single: List<ConnectionRow>
        get() {
            val grouped = groups.flatMap { it.accounts }.flatMap { it.connections.orEmpty() }.toSet()
            return servers.filter { it.name !in grouped }
        }

    fun group(id: String?): ConnectionGroup? = groups.firstOrNull { it.id == id }

    /**
     * The account with connection `name`. An account goes by its first connection, which a new
     * sign-in can change, so it's found by any it has.
     */
    fun account(name: String): ConnectionAccount? =
        groups.flatMap { it.accounts }.firstOrNull { it.name == name || it.connections?.contains(name) == true }

    /** Something is under way on the computer: the page asks again shortly. */
    val moving: Boolean
        get() = servers.any { it.state.moving } || groups.any { g ->
            g.finding || g.accounts.any { it.state.moving } || g.adding.any { it.failed != true }
        }
}

/**
 * How a listed server lets a client in (`kind`: sign_in, open, token, own_client, device_code,
 * cli), with what that kind carries.
 */
@Serializable
data class CatalogAccess(
    val kind: String,
    val from: String? = null,
    val vendor: String? = null,
    val vendor_name: String? = null,
    val console: String? = null,
    val steps: List<String>? = null,
    val otherwise: String? = null,
    val has_client: Boolean? = null,
    val login: String? = null,
) {
    val needsClient: Boolean get() = kind == "own_client" && has_client != true
}

@Serializable
data class CatalogAsk(val label: String, val hint: String? = null, val secret: Boolean? = null, val optional: Boolean? = null)

@Serializable
data class CatalogEntry(
    val id: String,
    val name: String,
    val about: String,
    val category: String,
    val url: String,
    val note: String? = null,
    val docs: String,
    val access: CatalogAccess,
    val asks: List<CatalogAsk>? = null,
    val added: Boolean? = null,
    val runtime: String? = null,
    val logo: String? = null,
    /** The group whose accounts have it, with one sign-in for all of the group's apps. */
    val group: String? = null,
)

@Serializable
data class CatalogCategory(val key: String, val name: String)

@Serializable
data class ConnectionCatalog(
    @Serializable(with = LossyList::class) val categories: List<CatalogCategory> = emptyList(),
    @Serializable(with = LossyList::class) val entries: List<CatalogEntry> = emptyList(),
    val featured: List<String> = emptyList(),
) {
    fun entry(id: String?): CatalogEntry? = id?.let { i -> entries.firstOrNull { it.id == i } }
    fun category(key: String): CatalogCategory? = categories.firstOrNull { it.key == key }

    /**
     * The entries `query` asks for, as the computer's search finds them: every word of it in the
     * name, id, line, category, address or note, whatever the case; those whose name starts with
     * it first. Within `category` when one is picked.
     */
    fun search(query: String, category: String? = null): List<CatalogEntry> {
        val q = query.trim().lowercase()
        val words = q.split(Regex("\\s+")).filter { it.isNotEmpty() }
        val found = entries.filter { e ->
            if (category != null && e.category != category) return@filter false
            val all = listOf(e.name, e.id, e.about, category(e.category)?.name.orEmpty(), e.url, e.note.orEmpty())
                .joinToString(" ").lowercase()
            words.all { it in all }
        }
        if (q.isEmpty()) return found
        val (starts, rest) = found.partition { it.name.lowercase().startsWith(q) }
        return starts + rest
    }
}

sealed interface ConnectionAction {
    /** The action's name, then its fields. */
    val wire: Pair<String, JsonObjectBuilder.() -> Unit>

    /** Add a listed server with what it asks for, in order. */
    data class Add(val entryId: String, val values: List<String>) : ConnectionAction {
        override val wire get() = action("add") { put("entry_id", entryId); put("values", strings(values)) }
        override fun toString() = "Add($entryId)"
    }
    data class Remove(val name: String) : ConnectionAction { override val wire get() = named("remove", name) }
    data class SetOn(val name: String, val on: Boolean) : ConnectionAction {
        override val wire get() = action("set_on") { put("name", name); put("on", on) }
    }
    data class SignIn(val name: String) : ConnectionAction { override val wire get() = named("sign_in", name) }
    data class CancelSignIn(val name: String) : ConnectionAction { override val wire get() = named("cancel_sign_in", name) }
    data class SignOut(val name: String) : ConnectionAction { override val wire get() = named("sign_out", name) }
    data class Check(val name: String) : ConnectionAction { override val wire get() = named("check", name) }
    data class SetClient(val vendor: String, val entryId: String, val clientId: String, val clientSecret: String) : ConnectionAction {
        override val wire get() = action("set_client") {
            put("vendor", vendor); put("entry_id", entryId); put("client_id", clientId); put("client_secret", clientSecret)
        }
        override fun toString() = "SetClient($vendor, $entryId)"
    }
    data class SetValues(val name: String, val values: List<String>) : ConnectionAction {
        override val wire get() = action("set_values") { put("name", name); put("values", strings(values)) }
        override fun toString() = "SetValues($name)"
    }
    /** Sign in to another account of a group, for some of its apps (none named: all). */
    data class AddAccount(val group: String, val apps: List<String> = emptyList()) : ConnectionAction {
        override val wire get() = action("add_account") { put("group", group); put("apps", strings(apps)) }
    }
    data class RetryAccount(val key: String) : ConnectionAction { override val wire get() = keyed("retry_account", key) }
    data class OtherClient(val key: String) : ConnectionAction { override val wire get() = keyed("other_client", key) }
    data class CancelAccount(val key: String) : ConnectionAction { override val wire get() = keyed("cancel_account", key) }
    data class AccountOn(val name: String, val on: Boolean) : ConnectionAction {
        override val wire get() = action("account_on") { put("name", name); put("on", on) }
    }
    data class AppOn(val name: String, val entryId: String, val on: Boolean) : ConnectionAction {
        override val wire get() = action("app_on") { put("name", name); put("entry_id", entryId); put("on", on) }
    }
    data class AccountSignIn(val name: String) : ConnectionAction { override val wire get() = named("account_sign_in", name) }
    data class CheckAccount(val name: String) : ConnectionAction { override val wire get() = named("check_account", name) }
    data class RemoveAccount(val name: String) : ConnectionAction { override val wire get() = named("remove_account", name) }
}

private fun action(name: String, body: JsonObjectBuilder.() -> Unit): Pair<String, JsonObjectBuilder.() -> Unit> = name to body
private fun named(action: String, name: String) = action(action) { put("name", name) }
private fun keyed(action: String, key: String) = action(action) { put("key", key) }
private fun strings(list: List<String>) = buildJsonArray { list.forEach { add(JsonPrimitive(it)) } }

/** The reply to `icon`: a PNG in base64; `template`: a shape to tint. */
@Serializable
data class IconReply(val png: String = "", val template: Boolean? = null)

// Phone → computer

/** The computer's bots. */
data object GetBots : ClientMessage {
    override fun encode(id: String?) = obj("bots", id) {}
}

data class DoBotAction(val action: BotAction) : ClientMessage {
    override fun encode(id: String?) = obj("bot_action", id) {
        put("action", action.name)
        put("bot_id", action.botId)
        (action as? BotAction.SetKey)?.let { put("secret", it.secret) }
    }
}

/** Check a credential, or (`checkId` alone) how a check that waits stands. */
data class CheckBot(val platform: String?, val secret: String?, val endpoint: String?, val checkId: String? = null) : ClientMessage {
    override fun encode(id: String?) = obj("bot_check", id) {
        put("platform", platform.orEmpty())
        secret?.let { put("secret", it) }
        endpoint?.takeIf { it.isNotEmpty() }?.let { put("endpoint", it) }
        checkId?.let { put("check_id", it) }
    }
    override fun toString() = "CheckBot($platform, $checkId)"
}

data class AddBots(
    val checkId: String, val remoteIds: List<String>, val name: String, val model: String?, val remoteId: String?,
) : ClientMessage {
    override fun encode(id: String?) = obj("bot_add", id) {
        put("check_id", checkId)
        put("remote_ids", strings(remoteIds))
        put("name", name)
        model?.takeIf { it.isNotEmpty() }?.let { put("model", it) }
        remoteId?.takeIf { it.isNotEmpty() }?.let { put("remote_id", it) }
    }
}

data class HireBot(val hire: BotHire) : ClientMessage {
    override fun encode(id: String?) = obj("bot_hire", id) {
        put("role_key", hire.roleKey)
        put("name", hire.name)
        put("role", hire.role)
        put("instructions", hire.instructions)
        put("schedule", hire.schedule)
        put("routine", hire.routine)
        hire.agent?.let { put("agent", it) }
        hire.pal?.let { put("pal", it) }
        if (hire.picked) put("picked", true)
        hire.projectId?.let { put("project_id", it) }
        if (hire.gives.isNotEmpty()) put("gives", buildJsonArray { hire.gives.forEach { add(JsonPrimitive(it)) } })
        if (hire.people.isNotEmpty()) put("people", hire.people)
        if (hire.about.isNotEmpty()) put("about", hire.about)
    }
}

data object GetConnections : ClientMessage {
    override fun encode(id: String?) = obj("connections", id) {}
}

data object GetConnectionCatalog : ClientMessage {
    override fun encode(id: String?) = obj("connection_catalog", id) {}
}

data class DoConnectionAction(val action: ConnectionAction) : ClientMessage {
    override fun encode(id: String?): String {
        val (name, fields) = action.wire
        return obj("connection_action", id) {
            put("action", name)
            fields()
        }
    }
}

/** A listed server's logo, a bot's picture, one of Trek's characters, the icon chosen for a project, or an added agent's. */
data class IntegrationIcon(
    val integration: String? = null, val bot: String? = null, val pal: Int? = null, val project: String? = null, val agent: String? = null,
) : ClientMessage {
    override fun encode(id: String?) = obj("icon", id) {
        agent?.let { put("agent", it) }
        integration?.let { put("integration", it) }
        bot?.let { put("bot", it) }
        pal?.let { put("pal", it) }
        project?.let { put("project_id", it) }
    }
}

/**
 * It carries something secret the user typed: sent now or not at all, only over an encrypted
 * link, and never logged.
 */
val ClientMessage.carriesSecret: Boolean
    get() = when (this) {
        is CheckBot -> secret != null
        is ClientMessage.WakePeers -> true
        is DoBotAction -> action is BotAction.SetKey
        is DoPhoneSignIn -> step !is PhoneSignInStep.Cancel
        is DoConnectionAction -> action is ConnectionAction.Add || action is ConnectionAction.SetClient || action is ConnectionAction.SetValues
        is ClientMessage.Answer -> (response as? AnswerResponse.Secret)?.value != null
        else -> false
    }

/** Only asks: when no answer comes, there's nothing that may have gone through (and waking twice does no harm). */
val ClientMessage.onlyReads: Boolean
    get() = this is GetBots || this is GetBotKinds || this is GetGitStatus || this is GetGitDiff || this is TurnDiff || this is GetToolOutput || this is GetGitBranches || this is GetConnections || this is GetConnectionCatalog || (this is CheckBot && platform == null) ||
        this is GetPullRequests || this is ClosePullRequests ||
        this is ClientMessage.TurnPreview || this is ClientMessage.BackgroundOutput ||
        this is ClientMessage.WakePeers || this is ClientMessage.Wake || this is ClientMessage.InUse

package dev.trek.mobile.demo

import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.BackgroundTask
import dev.trek.mobile.proto.CompactOffer
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.ContextUse
import dev.trek.mobile.proto.Cost
import dev.trek.mobile.proto.FailingChecks
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.Needs
import dev.trek.mobile.proto.OfflineWait
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.Question
import dev.trek.mobile.proto.QuestionOption
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.proto.RuleDraft
import dev.trek.mobile.proto.SecretAsk
import dev.trek.mobile.proto.SubAgent
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.TurnSignIn
import java.time.Instant
import java.time.ZoneId

/**
 * The demo's pretend computer: the same projects, agents, threads and transcripts the iPhone's demo
 * shows (ios/Trek/Demo/MockHost.swift, its seeding), all invented. Times are relative to `now`.
 */
internal class DemoData(val now: Long) {
    var projects = listOf(
        project("p-trek", "trek", 272, "main"),
        project("p-api", "trek-api", 175, "main"),
        project("p-atlas", "atlas-web", 145, "develop", icon = DemoIcons.COMPASS),
        project("p-field", "fieldnotes-ios", 300, "main", icon = DemoIcons.PHOTO),
        project("p-mobile", "mobile", 335, "main"),
    )
        private set

    /** A repository cloned there becomes a project. */
    fun cloned(name: String): ProjectSummary = project("p-clone-${projects.size}", name, 210, "main").also { projects = projects + it }

    private val efforts = listOf("low", "medium", "high", "xhigh", "max")

    var agents = listOf(
        agent("claude-code", "Claude Code", "claude-opus-5-5", "claude-code",
            "claude-opus-5-5" to "Opus 5.5", "claude-sonnet-5-5" to "Sonnet 5.5", "claude-haiku-4-5" to "Haiku 4.5"),
        agent("codex", "Codex", "gpt-6-astra", "codex",
            "gpt-6-astra" to "GPT-6 Astra", "gpt-5.6-sol" to "GPT-5.6 Sol", "gpt-5.6-luna" to "GPT-5.6 Luna"),
        agent("opencode", "OpenCode", "kimi-k3", "opencode", "kimi-k3" to "Kimi K3", "glm-5" to "GLM 5"),
        agent("acp:cursor", "Cursor", "composer-2", "cursor", "composer-2" to "Composer 2"),
        // An agent added on the computer, from the registry.
        agent("acp:mistral-vibe", "Mistral Vibe", "devstral-2", null, "devstral-2" to "Devstral 2"),
    )

    /** Every thread: the listed ones, sub-agents' (with a `parent_id`), and the snoozed one. */
    val threads = mutableListOf<ThreadSummary>()
    val items = mutableMapOf<String, MutableList<Item>>()
    private var seq = 0L
    private var ids = 0

    /** The visualizations thread's last answer, still being written: its item and what's left of it. */
    var vizStream: Pair<String, MutableList<String>>? = null

    /** The answer [DemoSwitches.stream] is writing: its thread, its item and what's left of it. */
    var streaming: Triple<String, String, MutableList<String>>? = null

    fun nextSeq(): Long = ++seq
    fun nextId(prefix: String = "i"): String = "$prefix${++ids}"

    private fun project(id: String, name: String, hue: Int, branch: String, icon: String? = null) =
        ProjectSummary(id, name, hue, monogram(name), branch, is_repo = true, icon = icon)

    private fun agent(key: String, name: String, default: String, logo: String?, vararg models: Pair<String, String>) =
        AgentOption(key, name, default, models.map { ModelOption(it.first, it.second, efforts, fast = it.first in FAST) }, logo)

    fun ref(pid: String): ProjectRef? = projects.firstOrNull { it.id == pid }?.ref

    fun agentRef(key: String): AgentRef = agents.first { it.key == key }.let { AgentRef(it.key, it.name, it.logo) }

    fun modelLabel(agent: String, model: String?): String? =
        agents.firstOrNull { it.key == agent }?.models?.firstOrNull { it.id == model }?.label

    private val m = 60_000L
    private val claude = AgentRef("claude-code", "Claude Code", "claude-code")
    private val codex = AgentRef("codex", "Codex", "codex")
    private val plan = Cost("≈ $1.84 at API prices", "plan", "Claude Max", "Included in your Claude Max plan", "92% cached",
        "157K of 171K prompt tokens came from the prompt cache, cheaper and faster than sending them again.")
    private val metered = Cost("$0.41", "metered", detail = "Billed per token by your API provider")

    /** A thread in no project: the computer's chat folder. */
    private val noProject = ProjectRef("", "No project", 272, "··")

    private fun t(
        id: String, title: String, pid: String, agent: String, model: String, state: String,
        needs: Needs? = null, section: String, unseen: Boolean = false, pinned: Boolean = false, branch: String?,
        worktree: Boolean = false, activity: String? = null, since: Long? = null, ago: Long, add: Int = 0, del: Int = 0,
    ): ThreadSummary = ThreadSummary(
        id = id, title = title, project = if (pid.isEmpty()) noProject else ref(pid), agent = agentRef(agent), model = model,
        model_label = modelLabel(agent, model), run_state = state, needs = needs, section = section, unseen = unseen,
        pinned = pinned, branch = branch, worktree = worktree, activity = activity,
        working_since = since?.let { now - it * m }, updated_at = now + seeded - ago * m, additions = add, deletions = del,
        effort = "high", effort_label = "High", access = "auto-accept-edits",
    )

    /** A sub-agent's thread of its own, in its parent's project, branch and folder; listed under its parent only. */
    private fun child(id: String, parent: String, title: String, agent: String, model: String, state: String,
                      needs: Needs? = null, activity: String? = null, ago: Long): ThreadSummary {
        val p = threads.first { it.id == parent }
        return ThreadSummary(
            id = id, title = title, project = p.project, agent = agentRef(agent), model = model, model_label = modelLabel(agent, model),
            run_state = state, needs = needs, section = if (state == "working") "working" else "inbox", branch = p.branch,
            worktree = p.worktree, activity = activity, working_since = if (state == "idle") null else now - ago * m,
            updated_at = now + seeded - (if (state == "idle") ago else 0) * m, additions = 0, deletions = 0, parent_id = parent,
            effort = "high", effort_label = "High", access = "auto-accept-edits",
        )
    }

    private val sentAt = mutableMapOf<String, Long?>()

    /**
     * Adds `item` to `tid`'s transcript. With `timed`, as the iPhone's seeding does, a turn's end
     * without a time of its own ends its took-seconds after the message that started it.
     */
    private fun add(tid: String, item: Item, timed: Boolean = true) {
        var placed = item
        if (timed && item.kind == "user") sentAt[tid] = item.at
        if (timed && item.kind == "turn_end" && item.at == null) {
            placed = item.copy(at = (sentAt[tid] ?: now) + (item.took_secs ?: 0) * 1000L)
        }
        items.getOrPut(tid) { mutableListOf() }.add(placed.copy(seq = nextSeq()))
    }

    fun user(text: String, at: Long?, images: Int = 0) = Item(nextId(), kind = "user", text = text, images = images, at = at)
    fun assistant(text: String, streaming: Boolean = false) = Item(nextId(), kind = "assistant", text = text, streaming = streaming)
    fun reasoning(text: String) = Item(nextId(), kind = "reasoning", text = text)
    fun tool(kind: String, title: String, detail: String, status: String = "done", out: String = "", added: Int? = null, removed: Int? = null) =
        Item(nextId(), kind = "tool", call_id = nextId("call-"), tool = kind, title = title, detail = detail, status = status,
            output = out, added = added, removed = removed)
    fun turnEnd(secs: Int, at: Long? = null) = Item(nextId(), kind = "turn_end", took_secs = secs, at = at)
    fun notice(text: String, id: String = nextId(), at: Long? = null) = Item(id, kind = "notice", text = text, at = at)
    fun error(text: String) = Item(nextId(), kind = "error", text = text)
    private fun changes(vararg files: ChangedFile) = Item(nextId("c"), kind = "changes", files = files.toList())
    private fun file(path: String, status: String, added: Int, removed: Int, from: String? = null, binary: Boolean = false) =
        ChangedFile(path, status, from, added, removed, binary)

    /** A row in a parent's transcript for a sub-agent it sent out. */
    private fun subAgentRow(call: String, tool: String, title: String, detail: String, link: SubAgentLink, out: String = "") =
        Item(nextId(), kind = "tool", call_id = call, tool = tool, title = title, detail = detail,
            status = if (link.state == "running" || link.state == "needs_you") "running" else "done", output = out, sub_agent = link)

    /** A link to another thread: one this one started or handed over to, or the one it came from. */
    private fun link(kind: String, to: String, state: String? = null): Item {
        val other = threads.first { it.id == to }
        return Item(nextId(), kind = "thread_link", link = kind, thread_id = other.id, title = other.title, state = state)
    }

    /** Tomorrow at 9:00, the computer's morning: what a snooze suggests. */
    private fun tomorrowMorning(): Long =
        Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).plusDays(1).withHour(9).withMinute(0).withSecond(0).withNano(0)
            .toInstant().toEpochMilli()

    /** Side chats, each to the thread it's beside: rows no list holds, found from their thread. */
    val sideOf = mutableMapOf<String, String>()

    /**
     * How much later than [now] each part is seeded, as on the iPhone, whose clock moves on between
     * them: of two rows of the same age, the one seeded later is the newer.
     */
    private var seeded = 0L

    init {
        seed()
        seeded = 1
        seedReach()
        seeded = 2
        seedLinks()
        seeded = 3
        seedCards()
        seeded = 4
        seedSide()
        // The iPhone demo's order, which breaks ties between rows of the same age.
        threads.sortBy { ORDER.indexOf(it.id).let { i -> if (i < 0) ORDER.size else i } }
    }

    // The iPhone demo sends these rows once, when the user first asks for Bots.
    private var botsLoaded = false

    fun seedBotChats(): List<ThreadSummary> {
        if (botsLoaded) return emptyList()
        botsLoaded = true
        val start = threads.size
        fun bot(id: String, title: String, state: String = "idle", ago: Long = 70, needs: Needs? = null) {
            threads += t(id, title, "", "claude-code", "claude-opus-5-5", state, needs,
                section = when (state) { "working" -> "working"; "needs-you" -> "inbox"; else -> "settled" },
                branch = null, since = if (state == "working") ago else null, ago = ago,
                activity = if (state == "working") "Reading the third page" else null)
        }
        bot("t-fern", "Compare three plans", "working", 4)
        add("t-fern", user("Put together this week's reading list.", now - 1440 * m))
        add("t-fern", assistant("The weekly reading list is ready: eight links, and two are worth your time. Both are about pricing a small team’s tools, which you asked me to watch."))
        add("t-fern", turnEnd(60, now - 1439 * m))
        add("t-fern", user("Compare the three plans on the pages I sent. Which one fits a team of five?", now - 4 * m))
        add("t-fern", assistant("I’ll read all three and line them up by seats, storage and price."))
        add("t-fern", tool("web", "Fetch", "northwind.example/pricing"))
        add("t-fern", tool("web", "Fetch", "harbor.example/plans"))
        add("t-fern", tool("web", "Fetch", "cedar.example/teams", "running"))
        bot("t-hazel", "This morning's reports", "needs-you", 5, Needs("approval", "May I close the two reports that say the same thing?"))
        add("t-hazel", user("Go through this morning's reports.", now - 5 * m))
        add("t-hazel", assistant("Seven new reports since yesterday. Five are labelled and passed on. Two say what an older one already says: the export button does nothing in a shared folder. May I close the two reports that say the same thing?"))
        add("t-hazel", Item("rr-hazel", kind = "approval", request_id = "r-hazel", title = "Run a command",
            detail = "gh issue close 219 221 --reason duplicate", state = "pending"))
        for (job in botJobs) {
            val done = now - job.minutes * m
            bot(job.id, job.title, if (job.failed) "failed" else "idle", job.minutes)
            add(job.id, user(job.ask, done))
            add(job.id, if (job.failed) error(job.answer) else assistant(job.answer))
            if (!job.failed) add(job.id, turnEnd(64, done + 64_000))
        }
        return threads.drop(start)
    }

    private fun seed() {
        threads += listOf(
            t("t-inbox", "Snoozed threads raise their hand", "p-trek", "claude-code", "claude-opus-5-5", "working",
                section = "pinned", pinned = true, branch = "inbox/raise-hand", worktree = true,
                activity = "Running cargo test -p trek-core", since = 6, ago = 0, add = 86, del = 21).copy(
                context = ContextUse(171_000, 200_000, 86), cost = plan,
                sub_agents = listOf(
                    SubAgent(codex, "Sol", "Review the inbox section rules", "running", now - 95_000, "t-inbox-review"),
                    SubAgent(claude, null, "Find every place that reads snoozed_until", "running", now - 40_000, call_id = "toolu-scout"),
                    SubAgent(AgentRef("acp:devin", "Devin", "devin"), "SWE-2", "Write the migration for settled_at", "running", now - 25_000),
                    SubAgent(claude, null, "Check the sidebar's empty state copy", "done", now - 300_000, call_id = "toolu-copy"),
                ),
                background = listOf("cargo watch -x 'test -p trek-core'"),
                background_tasks = listOf(
                    BackgroundTask("bg-watch", "shell", "cargo watch -x 'test -p trek-core'", "test result: ok. 214 passed; 0 failed",
                        now - 18 * 60_000, readable = true, stoppable = true),
                ),
                steers = DemoSwitches.steers,
                queued = listOf(
                    Queued("Once the tests pass, write a short note in CHANGELOG.md under Unreleased."),
                    Queued("Leave the release script as it is.", from = "Plan the release"),
                ),
            ),
            t("t-release", "Release notes for 0.3.3", "p-trek", "codex", "gpt-6-astra", "idle", section = "pinned", pinned = true,
                branch = "main", ago = 60 * 26, add = 48, del = 2),
            t("t-flaky", "Migrate the schema", "p-mobile", "claude-code", "claude-opus-5-5", "needs-you",
                needs = Needs("approval", "Run ./migrate"), section = "inbox", unseen = true,
                branch = "add-streaks", worktree = true, ago = 2, add = 38, del = 2).copy(context = ContextUse(61_200, 200_000, 31), cost = plan),
            t("t-ratelimit", "Rate limit the /login endpoint", "p-api", "codex", "gpt-6-astra", "needs-you",
                needs = Needs("question", "Where should the counters live?"), section = "inbox", unseen = true,
                branch = "feat/login-rate-limit", worktree = true, ago = 9, add = 12).copy(context = ContextUse(22_400, 272_000, 8), cost = metered),
            t("t-settings", "Migrate settings to the v2 schema", "p-atlas", "claude-code", "claude-sonnet-5-5", "needs-you",
                needs = Needs("plan", "Plan ready: 5 steps"), section = "inbox", unseen = true, branch = "develop", ago = 14),
            // Its agent asks for a secret, which the computer asks for in a card of its own.
            t(SECRET_THREAD, "Hut forecasts on the trail map", "p-mobile", "claude-code", "claude-opus-5-5", "needs-you",
                needs = Needs("question", DemoSecret.waiting(SECRET_NAME)), section = "inbox",
                branch = "feat/hut-weather", worktree = true, ago = 18, add = 37, del = 2).copy(secret = DemoSecret.ask),
            // A connection asks before it sends something.
            t(SERVER_THREAD, "Book the huts for July", "p-mobile", "claude-code", "claude-opus-5-5", "needs-you",
                needs = Needs("question", DemoServerAsk.waiting()), section = "inbox", branch = null, ago = 21)
                .copy(server = DemoServerAsk.ask()),
            t("t-vite", "Upgrade to Vite 7", "p-atlas", "opencode", "kimi-k3", "failed",
                needs = Needs("failed", "Build failed: 3 type errors"), section = "inbox", branch = "chore/vite-7",
                worktree = true, ago = 31, add = 120, del = 96),
            t("t-offline", "Offline banner and queued sends", "p-field", "claude-code", "claude-sonnet-5-5", "working",
                section = "working", branch = "feat/offline", worktree = true, activity = "Editing OfflineBanner.swift", since = 3,
                ago = 0, add = 64, del = 8).copy(
                context = ContextUse(88_000, 200_000, 44), cost = plan, background = listOf("xcodebuild -scheme Fieldnotes test"),
                background_tasks = listOf(
                    BackgroundTask("bg-xcode", "shell", "xcodebuild -scheme Fieldnotes test", "Test Suite 'OfflineBannerTests' passed",
                        now - 4 * 60_000, readable = true, stoppable = true),
                ),
            ),
            t("t-profile", "Profile the transcript renderer", "p-trek", "codex", "gpt-5.6-sol", "working", section = "working",
                branch = "perf/transcript", worktree = true, activity = "Reading thread_view.rs", since = 12, ago = 1).copy(
                sub_agents = listOf(
                    SubAgent(claude, "Sonnet 5.5", "Benchmark the scroll path", "needs_you", now - 240_000, "t-profile-bench"),
                    SubAgent(codex, null, "layout timer", "running", now - 70_000, call_id = "agent-layout"),
                ),
            ),
            t("t-docs", "Dark mode for the docs site", "p-atlas", "acp:cursor", "composer-2", "working", section = "working",
                branch = "docs/dark", activity = "Running pnpm build", since = 1, ago = 0, add = 31, del = 14),
            // Its pull request's checks failed: the computer's bar, and the row says so.
            t("t-tailscale", "Put the Tailscale address in the pairing QR", "p-trek", "claude-code", "claude-opus-5-5", "idle",
                needs = Needs("failed", "CI failed: test (ios) and 1 more"), section = "inbox", unseen = true,
                branch = "remote/tailscale", worktree = true, ago = 22, add = 54, del = 3).copy(
                context = ContextUse(104_000, 200_000, 52),
                cost = Cost("≈ $3.10 at API prices", "plan", "Claude Max", "Included in your Claude Max plan"),
                checks = FailingChecks("https://github.com/acme/trek/pull/212", 212, listOf("test (ios)", "lint"), bar = true),
            ),
            // On an agent added on the computer; its prompt cache has run out.
            t("t-worktree", "Explain the worktree cleanup job", "p-api", "acp:mistral-vibe", "devstral-2", "idle", section = "inbox",
                branch = "main", ago = 60 * 3).copy(
                cut_short = DemoSwitches.cut?.let { how ->
                    dev.trek.mobile.proto.CutShort(if (how == "failed") "failed" else "offered", "Reopens its Mistral Vibe session",
                        waiting = how == "waiting", asked = "Run the cleanup job on the staging box?",
                        why = if (how == "failed") "Its session is gone, and starting again from a recap failed." else null)
                },
                context = ContextUse(128_400, 200_000, 64),
                compact_offer = CompactOffer(
                    128_400, 200_000, last_active = now - 180 * 60_000L, lapses_at = now - 120 * 60_000L,
                    why = "The prompt cache has expired: it lasts about an hour on a subscription.\nYour next message re-reads all 128k tokens, and they count against your limits.\nCompact first to send less.",
                ),
            ),
            t("t-tokio", "Bump tokio and fix deprecations", "p-trek", "opencode", "kimi-k3", "idle", section = "settled",
                branch = "main", ago = 60 * 30, add = 18, del = 22),
            t("t-onboarding", "Onboarding copy pass", "p-field", "acp:cursor", "composer-2", "idle", section = "settled",
                branch = "main", ago = 60 * 24 * 4, add = 40, del = 37),
            // Failed, then settled: history, not something waiting on you.
            t("t-crash", "A crash report too long to send", "p-trek", "codex", "gpt-6-astra", "failed",
                needs = Needs("failed", "Client error: Protocol error (invalid_argument)"), section = "settled",
                branch = "main", ago = 60 * 20),
            // Native visualizations: one of each, one that won't draw, and one being written.
            t("t-viz", "Draw this week's numbers", "p-trek", "claude-code", "claude-opus-5-5", "working", section = "inbox",
                branch = "main", activity = "Writing the answer", since = 0, ago = 0),
            // Maths typeset inline and on its own.
            t("t-math", "Bayes’ rule, with numbers", "p-trek", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = "main", ago = 1),
            // A thread in no project: its chat folder has no git.
            t("t-chat", "What's a good name for the cat?", "", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = null, ago = 5).copy(project = ProjectRef("", "No project", 272, "··")),
            // An agent asking several things at once: taller than the screen, it scrolls.
            t("t-quiz", "Set up the release pipeline", "p-api", "claude-code", "claude-opus-5-5", "needs-you",
                needs = Needs("question", "Which CI should run the release?"), section = "inbox", unseen = true,
                branch = "ci/release", ago = 1),
            // Its turn is over, but a sub-agent's report is on its way to it: "Waiting".
            t("t-waiting", "Audit the dependencies", "p-trek", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = "main", ago = 2).copy(
                sub_agents = listOf(
                    SubAgent(claude, "Sonnet 5.5", "Audit tokio and hyper", "done", now - 300_000),
                    SubAgent(codex, "Sol", "Audit serde and its derive crates", "done", now - 200_000),
                ),
                busy_in_background = true,
            ),
            // Its turn ended an hour ago, but the dev server it started still runs.
            t("t-background", "Start the web app and check the proxy", "p-field", "claude-code", "claude-opus-5-5", "idle",
                section = "inbox", branch = "main", ago = 60, add = 24, del = 2).copy(
                context = ContextUse(48_000, 200_000, 24), cost = plan, background = listOf(DEV_COMMAND),
                background_tasks = listOf(
                    BackgroundTask("bg-dev", "shell", DEV_COMMAND, "GET /api/health 200 in 4ms", now - 61 * m + 38_000, readable = true, stoppable = true),
                ),
            ),
            // What the computer's transcript draws besides plain messages and answers.
            t("t-parity", "Cache the session lookups", "p-trek", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = "perf/session-cache", worktree = true, ago = 3, add = 64, del = 12).copy(
                // Another thread works in the same folder: the composer says so.
                context = ContextUse(132_000, 200_000, 66), cost = plan, shares_folder = true,
            ),
            // An answer written as agents write on the computer.
            t("t-markdown", "Keep the session cache across restarts", "p-trek", "claude-code", "claude-opus-5-5", "idle",
                section = "inbox", branch = "perf/session-cache", worktree = true, ago = 6, add = 92, del = 14),
            t("t-wrap", "Merge quick entry", "p-field", "claude-code", "claude-opus-5-5", "idle", section = "inbox", branch = "main", ago = 2).copy(
                offline_wait = OfflineWait(now + 95_000).takeIf { DemoSwitches.bar == "offline" },
                muse_until = (now + 52 * m).takeIf { DemoSwitches.bar == "muse" },
            ),
            // Stopped at its agent's usage limit, with a message waiting for the reset.
            t("t-limit", "Port the docs search to Rust", "p-atlas", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
                branch = "feat/search-rs", ago = 4).copy(
                pause = dev.trek.mobile.proto.LimitPause(now + 134 * m, other_account = dev.trek.mobile.proto.OtherAccount("acct-work", "Work")),
                context = ContextUse(88_000, 200_000, 44), cost = plan,
                queued = listOf(Queued("Then wire it into the docs build.", reset = true)),
            ),
        )

        var id = "t-crash"
        add(id, user(crashReport(), now - 21 * 60 * m))
        add(id, error("Client error: Protocol error (invalid_argument): the request was too large"))

        // Needs approval
        id = "t-flaky"
        add(id, user("Add a `streak_days` column to users and backfill it from the activity log.", now - 9 * m))
        add(id, reasoning("A new column needs a migration and a backfill. Let me read the schema and the last migration."))
        add(id, tool("read", "Read", "db/schema.sql"))
        add(id, tool("read", "Read", "db/migrations/0041_add_last_active.sql"))
        add(id, tool("search", "Search", "\"activity_log\" in src/"))
        add(id, reasoning("The activity log has one row per user per day."))
        add(id, tool("command", "Run", "./migrate --status", out = "41 applied\n0 pending"))
        add(id, assistant("The schema has no streak yet. The activity log keeps one row per user per day, so the count can be backfilled in the same migration that adds the column:\n\n```sql\nALTER TABLE users ADD streak_days INT;\n```\n\nI'll write migration 0042 with the backfill, then read the new column in the user model."))
        add(id, reasoning("Write the migration, then the model."))
        add(id, tool("edit", "Write", "db/migrations/0042_add_streak_days.sql", added = 24, removed = 0))
        add(id, tool("edit", "Edit", "src/models/user.rs", added = 14, removed = 2))
        add(id, assistant("Both edits are in. Migration 0042 is written but not applied, so I'd like to run `./migrate` on the development database. It applies 0042 and nothing else."))
        add(id, Item("rr-flaky", kind = "approval", request_id = "r-flaky", title = "Run command", detail = "./migrate", state = "pending",
            always_allow = RuleDraft("command", "./migrate"), about = "Claude Code says: Apply migration 0042 to the development database"))

        // Question
        id = "t-ratelimit"
        add(id, user("Rate limit /login: 5 attempts per minute per IP and per account. Return 429 with Retry-After.", now - 16 * m))
        add(id, tool("read", "Read", "src/routes/login.rs"))
        add(id, tool("read", "Read", "src/state.rs"))
        add(id, reasoning("Nothing limits /login yet. See what state the replicas already share before picking a store."))
        add(id, tool("search", "Search", "\"redis\" in Cargo.toml"))
        add(id, subAgentRow("agent-counters", "agent", "Agent", "counter scout",
            SubAgentLink(codex, "counter scout", "Done · 3 steps", "done", took_secs = 31),
            out = "Redis is already in: `AppState::cache` holds a pool (src/state.rs:18) used for sessions. A counter keyed by IP and by account with a 60 s expiry fits next to it, with no new dependency."))
        add(id, assistant("The handler is easy to wrap with a middleware. One decision first: the service runs **3 replicas** behind the load balancer, so an in-memory counter would let an attacker get 15 tries a minute."))
        add(id, Item("rr-rate", kind = "question", request_id = "r-rate", state = "pending", questions = listOf(
            Question("Store", "Where should the counters live?", listOf(
                QuestionOption("Redis", "Shared by all replicas; adds a dependency on the existing cache"),
                QuestionOption("Postgres", "No new infra; one UPSERT per attempt"),
                QuestionOption("In memory", "Per replica; simplest, but limits multiply"),
            )),
        )))

        // A secret, which the computer asks for in a card of its own
        id = SECRET_THREAD
        add(id, user("Show tomorrow’s weather beside each hut on the trail map.", now - 24 * m))
        add(id, tool("read", "Read", "app/map/HutPin.tsx"))
        add(id, tool("edit", "Write", "app/weather/forecast.ts", added = 29, removed = 0))
        add(id, tool("edit", "Edit", "app/map/HutPin.tsx", added = 8, removed = 2))
        add(id, assistant("The pins have room for tomorrow's high, low and wind. The forecast service wants a key with every request, so I'm asking you for it. It stays in a private file and never goes into the repository."))
        add(id, notice(DemoSecret.waiting(SECRET_NAME), id = "r${DemoSecret.ask.request_id}"))

        // A connection asks before it sends something
        id = SERVER_THREAD
        add(id, user("Ask Glacier Hut for two bunks, 18 to 20 July.", now - 22 * m))
        add(id, assistant("The hut takes bookings by mail. I've written it, and Gmail asks you before it goes."))
        add(id, notice(DemoServerAsk.waiting(), id = "r${DemoServerAsk.REQUEST}"))

        // Plan
        id = "t-settings"
        add(id, user("What's wrong with the v1 settings format?", now - 27 * m))
        add(id, tool("read", "Read", "src/settings/defaults.ts"))
        add(id, assistant("Three things hold it back:\n\n- **It's flat.** 23 keys at one level, so `theme`, `accent` and `fontSize` sit beside `emailDigest` and `pushQuiet`.\n- **No version.** Nothing in the stored blob says which format it is, so every change so far has been a guess at load time.\n- **Defaults live in two places**, `defaults.ts` and the settings screen, and they already disagree on `fontSize`.\n\nGrouping them into `appearance` and `notifications` with a version field fixes all three.").copy(at = now - 26 * m))
        add(id, user("Plan the migration of user settings to the v2 schema. Don't change anything yet.", now - 20 * m))
        add(id, tool("read", "Read", "src/settings/schema.ts"))
        add(id, tool("read", "Read", "src/settings/migrate.ts"))
        add(id, tool("search", "Search", "\"settings.v1\" in src/"))
        add(id, assistant("`settings.v1` is read in 11 places, 9 of them only for the theme. The stored settings carry no version, so the migration tells the two shapes apart by their keys, and nothing is lost if it runs twice. Here is the plan; nothing changes until you approve it."))
        add(id, Item("rr-plan", kind = "plan", request_id = "r-plan", state = "pending",
            markdown = "## Migrate settings to v2\n\n1. Add `SettingsV2` with the nested `appearance` and `notifications` groups\n2. Write `migrateV1toV2()` with defaults for the 4 new keys\n3. Run it on load, keep a `settings.v1.bak` copy for one release\n4. Update the 11 call sites that read `settings.theme` directly\n5. Tests: round-trip every v1 fixture through the migration"))

        // Failed
        id = "t-vite"
        add(id, user("Upgrade to Vite 7 and fix whatever breaks.", now - 40 * m))
        add(id, tool("edit", "Edit", "package.json", added = 6, removed = 6))
        add(id, tool("command", "Run", "pnpm install"))
        add(id, tool("edit", "Edit", "vite.config.ts", added = 14, removed = 9))
        add(id, tool("command", "Run", "pnpm build", "failed", out = "src/env.d.ts:3:1 - error TS2304: Cannot find name 'ImportMetaEnv'.\nsrc/main.ts:12:7 - error TS2339\nsrc/router.ts:40:3 - error TS2345\n\nFound 3 errors."))
        add(id, error("Build failed: 3 type errors in src/env.d.ts, src/main.ts and src/router.ts"))
        add(id, turnEnd(188))

        // Working (pinned)
        id = "t-inbox"
        add(id, user("Snoozed threads should come back to the inbox early when they need the user: an approval, a question, a failure or a finished turn. Make it work and test it.", now - 6 * m))
        add(id, reasoning("Section is computed in Thread::own_section. Snoozed wins over needs_you today."))
        add(id, tool("read", "Read", "crates/trek-core/src/store.rs"))
        add(id, tool("search", "Search", "\"Section::Snoozed\" in crates/"))
        add(id, tool("read", "Read", "crates/trek-app/src/sidebar.rs"))
        add(id, assistant("`own_section` returns **Snoozed** before it checks `needs_you()`, so a snoozed thread with a pending approval stays hidden. I'll check needs-you first and add a `raised_hand` flag so the sidebar can flash the row when it wakes."))
        // Sub-agents sent out: Trek's own (a thread of its own) and Claude Code's.
        add(id, subAgentRow("trek-task:t-inbox-review", "other", "Sub-agent", "Review the inbox section rules",
            SubAgentLink(codex, "GPT-5.6 Sol: Review the inbox section rules", "Running · Read crates/trek-app/src/sidebar.rs", "running", "t-inbox-review")))
        add(id, subAgentRow("toolu-scout", "agent", "Agent", "Find every place that reads snoozed_until",
            SubAgentLink(claude, "Find every place that reads snoozed_until", "Searching for snoozed_until · 4 steps", "running", since = now - 40_000)))
        add(id, subAgentRow("toolu-copy", "agent", "Agent", "Check the sidebar's empty state copy",
            SubAgentLink(claude, "Check the sidebar's empty state copy", "Done · 6 steps", "done", took_secs = 48),
            out = "Two of the three empty states read right as they are. **Snoozed** says “Nothing snoozed”, which stays true. The **Inbox**'s “You're all caught up” should become “You're all caught up. Snoozed threads come back here when they need you.”"))
        add(id, tool("edit", "Edit", "crates/trek-core/src/store.rs", added = 18, removed = 4))
        add(id, tool("edit", "Edit", "crates/trek-app/src/sidebar.rs", added = 22, removed = 6))
        add(id, tool("command", "Run", "cargo test -p trek-core inbox",
            out = "   Compiling trek-core v0.3.2\n    Finished test profile in 14.2s\n     Running unittests src/lib.rs\ntest result: ok. 29 passed; 0 failed"))

        // Other working threads
        id = "t-offline"
        add(id, user("Show a banner when the Mac is unreachable and queue sends until it's back.", now - 3 * m, images = 2))
        add(id, tool("read", "Read", "Fieldnotes/Sync/Connection.swift"))
        add(id, tool("edit", "Write", "Fieldnotes/Views/OfflineBanner.swift", added = 64, removed = 0))
        add(id, tool("edit", "Edit", "Fieldnotes/Views/RootView.swift", "running", added = 8, removed = 2))
        id = "t-profile"
        add(id, user("Scrolling a 3,000-item transcript drops frames. Profile it and tell me where the time goes before changing anything.", now - 12 * m))
        add(id, tool("command", "Run", "cargo build --release -p trek-app"))
        add(id, tool("read", "Read", "crates/trek-app/src/thread_view.rs"))
        add(id, subAgentRow("agent-layout", "agent", "Agent", "layout timer",
            SubAgentLink(codex, "layout timer", "Running cargo bench -p trek-app · 3 steps", "running", since = now - 70_000)))
        id = "t-docs"
        add(id, user("Add a dark theme to the docs site that follows the system setting.", now - 1 * m))
        add(id, tool("edit", "Edit", "docs/.vitepress/theme/style.css", added = 31, removed = 14))
        add(id, tool("command", "Run", "pnpm build", "running"))

        // Finished
        id = "t-tailscale"
        add(id, user("When Tailscale is up, put the tailnet address in the pairing QR instead of the LAN one.", now - 30 * m))
        add(id, tool("command", "Run", "tailscale ip -4"))
        add(id, tool("edit", "Edit", "crates/trek-remote/src/pairing.rs", added = 41, removed = 3))
        add(id, tool("edit", "Write", "crates/trek-remote/tests/pairing.rs", added = 13, removed = 0))
        add(id, tool("command", "Run", "cargo test -p trek-remote", out = "test result: ok. 37 passed; 0 failed"))
        add(id, assistant("Done. The QR now prefers the **tailnet address** (`100.x` or the MagicDNS name) when `tailscale status` reports the Mac online, and falls back to the LAN address otherwise.\n\n- `advertise_address()` picks the address\n- The QR text shows which network it uses\n- 3 new tests cover both paths and a stopped Tailscale"))
        add(id, turnEnd(412))

        id = "t-release"
        add(id, user("Draft release notes for 0.3.3 from the commits since 0.3.2.", now - 27 * 60 * m))
        add(id, tool("command", "Run", "git log v0.3.2..HEAD --oneline"))
        add(id, assistant("## Trek 0.3.3\n\n- **Reports parked by a quit stay parked** through later launches\n- Agent updates wait for background work to finish\n- Notes are told on delivery\n\nWant me to add the commit links?"))
        add(id, turnEnd(41))

        id = "t-worktree"
        add(id, user("What does the worktree cleanup job actually delete?", now - 3 * 60 * m))
        add(id, tool("read", "Read", "src/jobs/worktree_gc.rs"))
        add(id, assistant("It removes worktrees whose branch was **merged** into the default branch more than 7 days ago, and never touches one with uncommitted changes."))
        add(id, turnEnd(18))
        if (DemoSwitches.signedOut) {
            val hint = "Sign in to Codex again in Settings › Agents & Subscriptions."
            threads.replaceAll {
                if (it.id != id) it else it.copy(
                    agent = agentRef("codex"), model = "gpt-6-astra", model_label = modelLabel("codex", "gpt-6-astra"), run_state = "failed",
                    needs = Needs("failed", "Its sign-in has ended"), sign_in = TurnSignIn("codex", "Sign in to Codex", hint),
                )
            }
            add(id, user("Which job removes a merged worktree?", now - 3 * 60 * m))
            add(id, error("Unauthorized (401): the sign-in has ended. $hint"))
        }

        // The files finished turns changed, after their ends.
        add("t-tailscale", changes(file("crates/trek-remote/src/pairing.rs", "modified", 41, 3), file("crates/trek-remote/tests/pairing.rs", "added", 13, 0),
            file("crates/trek-remote/src/address.rs", "renamed", 6, 2, from = "crates/trek-remote/src/lan.rs")))
        add("t-vite", changes(file("package.json", "modified", 6, 6), file("pnpm-lock.yaml", "modified", 412, 389),
            file("vite.config.ts", "modified", 14, 9), file("src/legacy/polyfills.ts", "deleted", 0, 48),
            file("public/og.png", "modified", 0, 0, binary = true)))
        add("t-release", changes(file("CHANGELOG.md", "modified", 48, 2)))

        for (tid in listOf("t-tokio", "t-onboarding")) {
            add(tid, user(threads.first { it.id == tid }.title, now - 30 * 60 * m))
            add(tid, tool("command", "Run", "cargo update -p tokio"))
            add(tid, assistant("Done, and the build is clean."))
            add(tid, turnEnd(64))
        }

        id = "t-viz"
        add(id, user("Show me one of each native visualization, so I can check how they draw on the phone.", now - 2 * m))
        add(id, assistant(VIZ_ANSWER))
        add(id, assistant(VIZ_MENDED))
        add(id, turnEnd(38))
        add(id, user("And one more, drawn as you write it.", now - 10_000))
        // The rest is written in when the thread is opened, a few characters at a time.
        val fence = VIZ_STREAMING.indexOf("```trek-viz\n") + "```trek-viz\n".length
        val streamed = assistant(VIZ_STREAMING.substring(0, fence), streaming = true)
        add(id, streamed)
        vizStream = streamed.id to streamTokens(VIZ_STREAMING.substring(fence)).toMutableList()

        id = "t-math"
        add(id, user(MATH_ASK, now - 4 * m))
        add(id, assistant(MATH_ANSWER))
        add(id, turnEnd(52))

        id = "t-chat"
        add(id, user("Our new cat is grey with one white paw. Suggest a few names.", now - 6 * m))
        add(id, assistant("A few that suit a grey cat with one white paw: **Sock**, **Pewter**, **Mitt**, **Smoke** and **Earl Grey**."))
        add(id, turnEnd(6))
        if (DemoSwitches.stream == id) streamInto(id)

        id = "t-quiz"
        add(id, user("Set up a release pipeline for the API: build, test, tag and publish.", now - 3 * m))
        add(id, assistant("A few choices before I write it."))
        add(id, Item("rr-quiz", kind = "question", request_id = "r-quiz", state = "pending", questions = quiz))

        id = "t-waiting"
        add(id, user("Audit our dependencies for known advisories; use sub-agents for the big crates.", now - 8 * m))
        add(id, assistant("I've started two sub-agents on the largest crates and will report when they're done."))
        add(id, turnEnd(40))

        id = "t-background"
        add(id, user("Start the web app with the API proxy on and check /api/health answers through it.", now - 61 * m))
        add(id, tool("edit", "Edit", "web/vite.config.ts", added = 24, removed = 2))
        add(id, tool("command", "Run", DEV_COMMAND,
            out = "Command running in background with ID: bash_1. Output is being written to: /tmp/bash_1.log"))
        add(id, tool("command", "Run", "curl -s localhost:5173/api/health", out = "{\"ok\":true}"))
        add(id, assistant("The dev server is up on http://localhost:5173 with the proxy on: `/api/health` answers `{\"ok\":true}` through it. It keeps running in the background while you try the app."))
        add(id, turnEnd(52))

        // A consult, a restatement, sub-agents' reports, code, a thought in Markdown, a picture and a video.
        id = "t-parity"
        add(id, user(PARITY_CONSULT, now - 40 * m))
        add(id, tool("agent", "Subagent", "Review the cache design"))
        add(id, tool("agent", "Subagent", "Find every session read"))
        add(id, assistant("I've asked Sol and Opus to look over the design; I'll pick it up when they report."))
        add(id, turnEnd(34, now - 39 * m))
        add(id, user(PARITY_WAKE, now - 31 * m))
        add(id, reasoning(PARITY_THOUGHT))
        add(id, tool("read", "Read", "crates/trek-auth/src/session.rs"))
        add(id, tool("edit", "Edit", "crates/trek-auth/src/session.rs", added = 48, removed = 9))
        add(id, tool("edit", "Write", "crates/trek-auth/tests/session_cache.rs", added = 16, removed = 3))
        add(id, tool("command", "Run", "cargo test -p trek-auth session_cache", "failed", out = "test session_cache::rotated_token_misses ... FAILED"))
        add(id, tool("command", "Run", "cargo test -p trek-auth", out = "test result: ok. 41 passed; 0 failed"))
        add(id, tool("command", "Run", "./.agents/skills/verify-trek/scripts/trek-dev check", out = "{\"ok\": true}"))
        add(id, assistant(PARITY_ANSWER))
        add(id, turnEnd(412, now - 24 * m))
        add(id, user("Show me the settings page after the change.\n\n@/Users/demo/trek/docs/screens/before.mov", now - 20 * m))
        add(id, tool("other", "watch_video", "docs/screens/flow.mp4", out = "Manifest: /tmp/watch/manifest.json"))
        add(id, assistant(PARITY_SHOT))
        add(id, turnEnd(48, now - 18 * m))
        add(id, user(PARITY_RESTATE, now - 6 * m))
        add(id, assistant("You want the session cache to keep its entries across a restart of the server, so the first requests after a deploy don't all go to Postgres at once. Underneath: a cold cache after every deploy makes p99 spike for a minute. Is that what you meant?"))
        add(id, turnEnd(21, now - 5 * m))

        id = "t-markdown"
        add(id, user("Finish the session cache: make it survive a restart, then tell me what's left.", now - 12 * m))
        add(id, notice("**Compacted** the conversation so far: `96K` tokens freed.", at = now - 11 * m))
        add(id, assistant(MARKDOWN_ANSWER))
        add(id, turnEnd(318, now - 6 * m))

        id = "t-wrap"
        add(id, user("Merge the quick entry screen, then tell me where the release stands.", now - 9 * m))
        add(id, assistant(WRAP_ANSWER))
        add(id, turnEnd(1_412, now - 2 * m))

        // Codex handed it over, then Claude's usage limit stopped it.
        id = "t-limit"
        add(id, user("Port the docs site's search index from TypeScript to Rust, behind the same API.", now - 50 * m))
        add(id, Item(nextId(), kind = "handoff", from = "Codex", to = "Claude Code", at = now - 48 * m))
        add(id, tool("read", "Read", "search/index.ts"))
        add(id, assistant("The index is a plain inverted map with BM25 scoring; I'll port it as a `SearchIndex` struct with the same three calls."))
        add(id, Item(nextId(), kind = "limit", text = "Claude usage limit reached.", resets_at = now + 134 * m, at = now - 30 * m))
    }

    /** Sub-agents with threads of their own (at work, waiting on an approval, done) and a snoozed thread. */
    private fun seedReach() {
        threads += listOf(
            child("t-inbox-review", "t-inbox", "Review the inbox section rules", "codex", "gpt-5.6-sol", "working",
                activity = "Reading sidebar.rs", ago = 2),
            child("t-profile-bench", "t-profile", "Benchmark the scroll path", "claude-code", "claude-sonnet-5-5", "needs-you",
                needs = Needs("approval", "Run cargo bench -p trek-app --bench transcript_scroll"), ago = 4),
            child("t-tailscale-scout", "t-tailscale", "Check how pairing.rs picks its address", "codex", "gpt-6-astra", "idle", ago = 26),
        )
        // The parent whose sub-agent waits on the user says so, in the inbox.
        val i = threads.indexOfFirst { it.id == "t-profile" }
        threads[i] = threads[i].copy(needs = Needs("approval", "Sub-agent needs you"), needs_thread = "t-profile-bench", section = "inbox")
        threads += ThreadSummary(
            id = "t-glass", title = "Try the Liquid Glass tab bar", project = ref("p-field"), agent = agentRef("claude-code"),
            model = "claude-sonnet-5-5", model_label = "Sonnet 5.5", run_state = "idle", section = "snoozed", branch = "main",
            updated_at = now + seeded - 50 * m, additions = 12, deletions = 4, snoozed_until = tomorrowMorning(),
            effort = "high", effort_label = "High", access = "auto-accept-edits",
        )

        var id = "t-inbox-review"
        add(id, user("Review how `own_section` orders snoozed, needs-you and settled threads. Advise only: list anything that looks wrong, with file and line.", now - 2 * m), timed = false)
        add(id, tool("read", "Read", "crates/trek-core/src/store.rs"), timed = false)
        add(id, tool("search", "Search", "\"own_section(\" in crates/"), timed = false)
        add(id, tool("read", "Read", "crates/trek-app/src/sidebar.rs", "running"), timed = false)

        id = "t-profile-bench"
        add(id, user("Benchmark scrolling a 3,000-item transcript before and after caching row heights. Report frames dropped per second.", now - 4 * m), timed = false)
        add(id, tool("read", "Read", "crates/trek-app/benches/transcript_scroll.rs"), timed = false)
        add(id, assistant("The bench exists already. I'll run it on the current build first, for the baseline."), timed = false)
        // What it asks, for its parent's thread to show: an approval, or (DemoSwitches.subAsk) one
        // that looks destructive, a question, a plan or a secret.
        when (DemoSwitches.subAsk) {
            "risky" -> add(id, Item("rr-bench", kind = "approval", request_id = "r-bench", title = "Run command",
                detail = "rm -rf target/criterion && cargo bench -p trek-app --bench transcript_scroll", state = "pending"), timed = false)
            "question" -> {
                add(id, Item("rr-bench", kind = "question", request_id = "r-bench", state = "pending", questions = listOf(
                    Question("Baseline", "Which build is the baseline?", listOf(
                        QuestionOption("main", "What's released now"),
                        QuestionOption("This branch, before the cache", "Isolates the change itself"),
                    )),
                )), timed = false)
                needs(id, "t-profile", Needs("question", "Which build is the baseline?"))
            }
            "plan" -> {
                add(id, Item("rr-bench", kind = "plan", request_id = "r-bench", state = "pending",
                    markdown = "## Benchmark the scroll path\n\n1. Build `main` and this branch in release\n2. Run `transcript_scroll` five times on each\n3. Report dropped frames per second, with the spread"), timed = false)
                needs(id, "t-profile", Needs("plan", "Plan ready: 3 steps"))
            }
            "secret" -> {
                add(id, notice(DemoSecret.waiting(DemoSecret.SUB_NAME), id = "r${DemoSecret.subAsk.request_id}"), timed = false)
                needs(id, "t-profile", Needs("question", DemoSecret.waiting(DemoSecret.SUB_NAME)), DemoSecret.subAsk)
            }
            else -> add(id, Item("rr-bench", kind = "approval", request_id = "r-bench", title = "Run command",
                detail = "cargo bench -p trek-app --bench transcript_scroll", state = "pending"), timed = false)
        }

        id = "t-tailscale-scout"
        add(id, user("How does pairing.rs choose the address it puts in the QR code?", now - 30 * m), timed = false)
        add(id, tool("read", "Read", "crates/trek-remote/src/pairing.rs"), timed = false)
        add(id, assistant("`advertise_address()` takes the first private IPv4 address of an interface that's up. It never looks at Tailscale, so a phone on the tailnet gets the LAN address."), timed = false)
        add(id, turnEnd(48), timed = false)

        id = "t-glass"
        add(id, user("Try the Liquid Glass tab bar on the main screen and tell me how it looks with the map behind it.", now - 52 * m), timed = false)
        add(id, assistant("It reads well over the map in light mode. In dark mode the labels lose contrast over the satellite layer; a slightly stronger tint fixes it."), timed = false)
        add(id, turnEnd(95), timed = false)
    }

    /** A sub-agent asks something other than an approval: it and its parent say so. */
    private fun needs(kid: String, parent: String, needs: Needs, secret: SecretAsk? = null) {
        val k = threads.indexOfFirst { it.id == kid }
        threads[k] = threads[k].copy(needs = needs, secret = secret)
        val p = threads.indexOfFirst { it.id == parent }
        threads[p] = threads[p].copy(needs = Needs(needs.kind, "Sub-agent needs you"))
    }

    /** The answer being written into `tid` ([DemoSwitches.stream]): its message, and the answer part-way. */
    private fun streamInto(tid: String) {
        val text = DemoStream.answer(1)
        val shown = DemoStream.held(text)
        add(tid, user("Step 1: carry on", now))
        val item = assistant(text.substring(0, shown), streaming = true)
        add(tid, item)
        streaming = Triple(tid, item.id, DemoStream.tokens(text.substring(shown)))
        val i = threads.indexOfFirst { it.id == tid }
        threads[i] = threads[i].copy(run_state = "working", activity = "Writing the answer", working_since = now, section = "working")
    }

    /** A thread whose agent started two threads and then handed its work to a fresh one, and those threads. */
    private fun seedLinks() {
        fun row(id: String, title: String, agent: String, model: String, state: String, needs: Needs? = null,
                activity: String? = null, ago: Long) = t(
            id, title, "p-atlas", agent, model, state, needs = needs,
            section = if (needs != null) "inbox" else if (state == "working") "working" else "inbox",
            branch = "develop", activity = activity, since = if (state == "working") ago else null, ago = ago,
        )
        val lead = "t-split"
        threads += listOf(
            row(lead, "Split up the settings migration", "claude-code", "claude-opus-5-5", "idle", ago = 2),
            row("t-split-next", "Finish the settings migration", "claude-code", "claude-opus-5-5", "idle", ago = 1),
            row("t-split-docs", "Document the v2 settings schema", "codex", "gpt-6-astra", "working",
                activity = "Editing docs/settings.md", ago = 3),
            row("t-split-tests", "Migration tests for old settings files", "claude-code", "claude-sonnet-5-5", "needs-you",
                needs = Needs("approval", "Run pnpm test settings"), ago = 5),
        )

        add(lead, user("The settings migration is too big for one go. Split it: docs and tests in threads of their own, and carry on with the code.", now - 40 * m), timed = false)
        add(lead, assistant("I'll start a thread for the schema docs and one for the migration tests, so they run alongside, then do the loader myself."), timed = false)
        add(lead, link("started", "t-split-docs", "working"), timed = false)
        add(lead, link("started", "t-split-tests", "working"), timed = false)
        add(lead, assistant("Both are running. The loader now reads v1 files and writes v2; my context is nearly full, so I'm handing the rest to a fresh thread with a brief."), timed = false)
        add(lead, link("continued_in", "t-split-next", "working"), timed = false)
        add(lead, turnEnd(214), timed = false)

        add("t-split-next", link("continued_from", lead), timed = false)
        add("t-split-next", user("You're taking over from another thread. Goal: migrate settings to v2. Done: the loader reads v1 and writes v2. Next: drop the v1 writer, then run the suite.", now - 6 * m), timed = false)
        add("t-split-next", assistant("The v1 writer is gone and the suite passes. The docs and tests threads are still yours to check."), timed = false)
        add("t-split-next", turnEnd(260), timed = false)

        add("t-split-docs", link("started_by", lead), timed = false)
        add("t-split-docs", user("Write docs/settings.md for the v2 schema: every key, its type and default.", now - 30 * m), timed = false)
        add("t-split-docs", Item(nextId(), kind = "tool", call_id = "c-docs", tool = "edit", title = "Edit", detail = "docs/settings.md", status = "running", output = ""), timed = false)
        add("t-split-tests", link("started_by", lead), timed = false)
        add("t-split-tests", user("Add tests that load every v1 settings file in fixtures/ and check the v2 result.", now - 30 * m), timed = false)
        add("t-split-tests", Item("rr-split", kind = "approval", request_id = "r-split", title = "Run command", detail = "pnpm test settings", state = "pending"), timed = false)
    }

    /**
     * A side chat from earlier, beside `t-tailscale`: its sheet finds it again. And, while
     * [DemoComposer.held], a move to Claude Code waiting for `t-release`'s next message.
     */
    private fun seedSide() {
        val p = threads.first { it.id == DemoComposer.SIDE_PARENT }
        val id = DemoComposer.SIDE_THREAD
        threads += p.copy(
            id = id, title = "Where does the QR code get drawn?", needs = null, section = "settled", unseen = false,
            updated_at = now + seeded - 18 * m, additions = 0, deletions = 0, context = null, cost = null, sub_agents = null,
            access = "supervised", git = null,
        )
        sideOf[id] = p.id
        add(id, user("Where does the QR code get drawn? Just point me at the file.", now - 19 * m))
        add(id, tool("search", "Search", "\"qr\" in crates/trek-app/src"))
        add(id, assistant("In `crates/trek-app/src/settings/phone.rs`: `pairing_qr()` builds the `trek://pair…` link and `qr_image()` draws it. The address in the link comes from `remote_endpoint()` in `remote.rs`."))
        add(id, turnEnd(6, now - 18 * m))
        if (DemoComposer.held) {
            val i = threads.indexOfFirst { it.id == DemoComposer.SWITCH_THREAD }
            threads[i] = threads[i].copy(pending_switch = DemoComposer.switch(threads[i]))
        }
    }

    /**
     * A thread whose agent opened a pull request, to watch its checks and cut a release. Its live
     * cards (pull request, CI run, release) come from [DemoCards], which also plays them.
     */
    private fun seedCards() {
        threads += t(DemoCards.THREAD, "Ship the session refresh fix", "p-trek", "claude-code", "claude-opus-5-5", "idle", section = "inbox",
            branch = "feat/session-refresh", worktree = true, ago = 0, add = 128, del = 36)
        DemoCards.seed(this)
    }

    companion object {
        /** The thread whose agent asks for a secret, under an invented name. */
        const val SECRET_THREAD = "t-weather"
        const val SECRET_NAME = "SUMMIT_WEATHER_KEY"

        /** The thread where a connection asks before it sends a message. */
        const val SERVER_THREAD = DemoServerAsk.THREAD

        /** The models with a fast mode. */
        private val FAST = setOf("claude-opus-5-5", "gpt-6-astra")

        /** Every thread, in the order the iPhone's demo keeps them. */
        private val ORDER = listOf(
            "t-inbox", "t-card", "t-release", "t-viz", "t-math", "t-split", "t-split-next", "t-split-docs", "t-split-tests",
            "t-waiting", "t-limit", "t-parity", "t-wrap", "t-markdown", "t-background", "t-quiz", "t-chat", "t-flaky",
            "t-ratelimit", "t-settings", SECRET_THREAD, SERVER_THREAD, "t-vite", "t-offline", "t-profile", "t-docs", "t-tailscale",
            "t-worktree", "t-tokio", "t-onboarding", "t-crash", "t-inbox-review", "t-profile-bench", "t-tailscale-scout", "t-glass",
        )

        fun monogram(name: String): String {
            val words = name.split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
            return when (words.size) {
                0 -> "·"
                1 -> words[0].take(2).uppercase()
                else -> "${words[0].take(1)}${words[1].take(1)}".uppercase()
            }
        }

        val quiz = listOf(
            Question("CI", "Which CI should run the release?", listOf(
                QuestionOption("GitHub Actions", "Where the tests already run"),
                QuestionOption("Buildkite", "The self-hosted agents, faster for Rust"),
                QuestionOption("Both", "Build on Buildkite, publish from Actions"))),
            Question("Trigger", "What starts a release?", listOf(
                QuestionOption("A tag", "Push v1.2.3 and it goes"),
                QuestionOption("A button", "Run the workflow by hand"),
                QuestionOption("Every merge to main", "Continuous delivery"))),
            Question("Targets", "Which targets should it build?", listOf(
                QuestionOption("Linux x86-64", "The servers"),
                QuestionOption("Linux arm64", "The Graviton fleet"),
                QuestionOption("macOS", "For local runs"),
                QuestionOption("Windows", "Nobody asked yet")), multi = true),
            Question("Publish", "Where should the artefacts go?", listOf(
                QuestionOption("GitHub Releases", "Next to the tag"),
                QuestionOption("S3", "The internal bucket"),
                QuestionOption("A container registry", "As an image")), multi = true),
        )
    }
}

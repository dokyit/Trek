package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.GetGitBranches
import dev.trek.mobile.proto.GetGitDiff
import dev.trek.mobile.proto.GetGitStatus
import dev.trek.mobile.proto.GitBranches
import dev.trek.mobile.proto.GitCommit
import dev.trek.mobile.proto.GitDiff
import dev.trek.mobile.proto.GitPush
import dev.trek.mobile.proto.GitStatus
import dev.trek.mobile.proto.GitSummary
import dev.trek.mobile.proto.GitSwitch
import dev.trek.mobile.proto.GitTarget
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetViewed
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.WorktreeMerge
import dev.trek.mobile.proto.WorktreeRemove
import dev.trek.mobile.proto.WorktreeStatus
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/**
 * The demo computer's git, as the iPhone's demo has it (`DemoMac` and `MockHost`): every thread in
 * a project on a branch, a worktree thread's changes against main with a merge that waits on two
 * uncommitted files, and the same diff for every file.
 */
internal class DemoGit(
    private val data: DemoData,
    private val update: (String, (ThreadSummary) -> ThreadSummary) -> Unit,
    private val append: (String, Item) -> Unit,
) {
    /** Files ticked viewed, by thread. */
    private val viewed = mutableMapOf<String, MutableSet<String>>()

    init {
        // What the computer's rows carry: each thread's git, and a worktree's base.
        data.threads.replaceAll { t ->
            if (t.project == null || t.project.isNone) t
            else t.copy(git = summary(t.id), base = if (t.worktree) "main" else t.base)
        }
        // A file of t-tailscale's turn read already, as the computer's Git panel would have ticked it.
        status(thread("t-tailscale")).files.firstOrNull()?.let { viewed["t-tailscale"] = mutableSetOf(it.path) }
    }

    private fun summary(id: String) = when (id) {
        "t-inbox" -> GitSummary(3, 2, 0, "main")
        "t-flaky" -> GitSummary(2, 1, 0, "main")
        "t-parity" -> GitSummary(2, 3, 0, "main")
        "t-offline" -> GitSummary(2, 0, 3, "main")
        else -> GitSummary(0, 0, 0, "main")
    }

    /** How long the computer takes over a request, past its usual moment. */
    fun extraDelay(m: ClientMessage): Long = when (m) {
        is GitCommit -> 480
        is GitPush -> 680
        is GitSwitch -> 180
        is WorktreeRemove -> 380
        is GetGitStatus, is GetGitDiff -> 80
        else -> 0
    }

    /** The answer to a git request; null for any other. */
    fun answer(m: ClientMessage): ServerMessage? = when (m) {
        is GetGitStatus -> {
            val t = noFolder(m.target)
            reply("git_status", withViewed(status(t), m.target.id))
        }
        is GetGitBranches -> {
            noFolder(m.target)
            reply("git_branches", BRANCHES)
        }
        is GetGitDiff -> reply("git_diff", diff(m.path))
        is dev.trek.mobile.proto.TurnDiff -> {
            val change = data.items[m.thread]?.firstOrNull { it.id == m.item && it.kind == "changes" }
            if (change?.files?.none { it.path == m.path } != false) throw RequestFailed("This file wasn't changed in that turn.", "not_found")
            reply("git_diff", diff(m.path))
        }
        is dev.trek.mobile.proto.GetToolOutput -> {
            val item = data.items[m.thread]?.firstOrNull { it.call_id == m.call } ?: throw RequestFailed("No such call.", "not_found")
            val output = item.output.orEmpty()
            reply("tool_output", dev.trek.mobile.proto.ToolOutput(m.thread, m.call, output, output.toByteArray().size.toLong()))
        }
        is GitCommit -> if (m.message.isBlank()) throw RequestFailed("Write a commit message first.", "bad_request") else ack()
        is GitPush -> ack()
        is GitSwitch -> {
            val t = thread(m.target)
            when {
                t?.worktree == true -> throw RequestFailed("This thread works in a worktree: its branch stays checked out there.", "conflict")
                t?.run_state == "working" -> throw RequestFailed("A thread is working in this folder: switch once it's done.", "conflict")
                else -> {
                    t?.let { update(it.id) { r -> r.copy(branch = m.branch) } }
                    ack()
                }
            }
        }
        is WorktreeMerge ->
            if (thread(m.threadId)?.worktree == true) throw RequestFailed("2 files aren't committed yet. Commit or revert them first.", "conflict")
            else throw RequestFailed("This thread has no worktree.", "bad_request")
        is WorktreeRemove -> {
            val t = thread(m.threadId)?.takeIf { it.worktree } ?: throw RequestFailed("This thread has no worktree.", "bad_request")
            if (!m.force) {
                val branch = t.branch ?: "its branch"
                val lose = if (m.deleteBranch) "$branch has 2 commits that main doesn't have." else "$branch keeps its 2 commits that main doesn't have."
                throw RequestFailed("2 uncommitted changes in the worktree would be lost. $lose", "conflict")
            }
            update(t.id) { it.copy(worktree = false, base = null, branch = "main") }
            append(t.id, data.notice("Its worktree was removed. The thread runs in the project folder now, in a new agent session."))
            ack()
        }
        is SetViewed -> {
            val marked = viewed.getOrPut(m.target.id) { mutableSetOf() }
            if (m.viewed) marked += m.path else marked -= m.path
            reply("git_status", withViewed(status(thread(m.target)), m.target.id))
        }
        else -> null
    }

    /** A thread in no project works in a chat folder of its own: the computer refuses its git. */
    private fun noFolder(target: GitTarget): ThreadSummary? {
        val t = thread(target)
        if (t?.project?.isNone == true) throw RequestFailed("This thread has no folder of its own", "bad_request")
        return t
    }

    private fun thread(target: GitTarget) = (target as? GitTarget.Thread)?.let { thread(it.id) }
    private fun thread(id: String) = data.threads.firstOrNull { it.id == id }

    private fun withViewed(s: GitStatus, tid: String): GitStatus {
        val marked = viewed[tid].orEmpty()
        return s.copy(viewed = s.files.map { it.path }.filter { it in marked })
    }

    /** As the iPhone's `DemoMac.gitStatus`: a finished turn's files are still uncommitted, so their diffs can be shown. */
    fun status(t: ThreadSummary?): GitStatus {
        fun f(path: String, status: String, added: Int, removed: Int) = ChangedFile(path, status, added = added, removed = removed)
        val turn = t?.let { data.items[it.id]?.lastOrNull { i -> i.kind == "changes" }?.files }.orEmpty()
        if (t == null || !t.worktree) {
            val working = t?.run_state == "working"
            return GitStatus(
                is_repo = true, branch = t?.branch ?: "main", default_branch = "main", ahead = 0, behind = 2, has_upstream = true,
                files = turn + listOf(f("README.md", "modified", 12, 4), f("docs/phone.md", "untracked", 38, 0)),
                can_switch = !working,
                switch_blocked = if (working) "A thread is working in this folder: switch once it's done." else null,
            )
        }
        val branch = t.branch ?: "trek/work"
        val base = t.base ?: "main"
        return GitStatus(
            is_repo = true, branch = branch, default_branch = "main", ahead = 2, behind = 0, has_upstream = false,
            files = turn.ifEmpty {
                listOf(
                    f("crates/trek-core/src/store.rs", "modified", 18, 4), f("crates/trek-app/src/sidebar.rs", "modified", 22, 6),
                    f("crates/trek-core/tests/inbox.rs", "untracked", 46, 0),
                )
            },
            worktree = WorktreeStatus(
                branch, base, uncommitted = 2, merge_blocked = "2 files aren't committed yet. Commit or revert them first.", unmerged = 2,
            ),
            can_switch = false,
            switch_blocked = "This thread works in a worktree: $branch stays checked out there. Merge it into $base instead.",
        )
    }

    private inline fun <reified T> reply(type: String, body: T): ServerMessage.Reply {
        val o = wireJson.encodeToJsonElement(body).jsonObject
        return ServerMessage.Reply(type, null, JsonObject(o + ("type" to JsonPrimitive(type))))
    }

    private fun ack() = ServerMessage.Ack(null, null, null, JsonObject(emptyMap()))

    companion object {
        val BRANCHES = GitBranches("main", "main", listOf("main", "inbox/raise-hand", "remote/tailscale", "perf/transcript", "release/0.3"))

        fun diff(path: String) = GitDiff(
            path,
            """
            diff --git a/$path b/$path
            --- a/$path
            +++ b/$path
            @@ -212,9 +212,14 @@ impl Thread {
                 pub fn own_section(&self, now: i64) -> Section {
            -        if self.snoozed_until.is_some_and(|t| t > now) {
            -            return Section::Snoozed;
            -        }
            +        // A thread that needs the user raises its hand, snoozed or not.
            +        if self.needs_you() {
            +            return Section::Inbox;
            +        }
            +        if self.snoozed_until.is_some_and(|t| t > now) {
            +            return Section::Snoozed;
            +        }
                     if self.run_state == RunState::Working {
            @@ -240,3 +245,3 @@ impl Thread {
                 pub fn wake(&mut self, now: i64) {
            -        self.snoozed_until = None;
            +        self.snoozed_until = self.next_wake(now);
                 }
            """.trimIndent(),
        )
    }
}

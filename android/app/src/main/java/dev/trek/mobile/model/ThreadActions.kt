package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.ProjectSwitch
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * What a thread's row can do from the list: the actions of Trek's own thread menu, as a computer
 * with the matching `features` serves them. A refusal is the computer's own words, as a notice.
 */
class ThreadActions(private val model: AppModel) {
    /** Whether the thread's computer serves an optional request. */
    fun serves(row: HostThread, feature: String): Boolean =
        model.ui.value.hosts.firstOrNull { it.hostId == row.hostId }?.features?.contains(feature) == true

    /** Asks for `action`; once the computer took it, `done` says so. `refused`: it didn't, and a notice says why. */
    fun act(row: HostThread, action: ThreadAction, done: String? = null, refused: () -> Unit = {}) = model.inBackground {
        try {
            request(row, action)
            done?.let { model.notice(it, isError = false) }
        } catch (e: RequestFailed) {
            model.notice(e.message ?: "The computer didn't take that.")
            refused()
        }
    }

    /** Asks for `action` with what it does shown at once. Refused, the row is as it was, unless the computer has sent a newer one since. */
    private fun atOnce(row: HostThread, action: ThreadAction, change: (ThreadSummary) -> ThreadSummary) {
        val before = model.row(row.key)?.thread ?: return
        val after = change(before)
        model.patchRow(row.key) { after }
        act(row, action, refused = { model.patchRow(row.key) { if (it == after) before else it } })
    }

    /** Hide the offer while its reply travels. A later event for this thread always wins. */
    fun interrupted(row: HostThread, action: ThreadAction) {
        val before = row.thread.cut_short ?: return
        if (before.state == "resuming") return
        val dismiss = action == ThreadAction.DismissInterrupted
        val pending = if (dismiss) null else before.copy(state = "resuming")
        val changed = row.thread.copy(cut_short = pending, cut_left = dismiss)
        model.patchRow(row.key) { if (it == row.thread) changed else it }
        if (model.row(row.key)?.thread !== changed) return
        model.inBackground {
            try { request(row, action) } catch (e: RequestFailed) {
                model.patchRow(row.key) { if (it === changed) row.thread else it }
                model.notice(e.message ?: "The computer didn't take that.")
            }
        }
    }

    fun pin(row: HostThread) = act(row, ThreadAction.Pin, "Pinned")
    fun unpin(row: HostThread) = act(row, ThreadAction.Unpin)
    fun rename(row: HostThread, title: String) = act(row, ThreadAction.Rename(title))
    fun archive(row: HostThread) = act(row, ThreadAction.Archive, "Archived")
    fun settle(row: HostThread) = act(row, ThreadAction.Settle, "Settled")
    fun unsettle(row: HostThread) = act(row, ThreadAction.Unsettle)
    fun wake(row: HostThread) = act(row, ThreadAction.Wake, "Back in the inbox")
    fun regenerateTitle(row: HostThread) = act(row, ThreadAction.RegenerateTitle, "Writing a new title…")
    fun compact(row: HostThread, refused: () -> Unit = {}) = act(row, ThreadAction.Compact, "Compacting", refused)

    fun sendFailedChecks(row: HostThread) = act(row, ThreadAction.SendFailedChecks, "Sent to ${row.thread.agent.name.ifEmpty { "the agent" }}")

    /** Dealt with: gone here at once, and on the computer. */
    fun dismissFailedChecks(row: HostThread) = atOnce(row, ThreadAction.DismissFailedChecks) { t ->
        t.copy(checks = null, needs = t.needs.takeUnless { it?.kind == "failed" && t.runState != RunState.FAILED })
    }

    /** Whether a project sends its failing checks by itself: every bar of the project says so at once. */
    fun sendChecksByItself(hostId: String, project: String, on: Boolean) {
        val changed = model.ui.value.threads.filter { it.hostId == hostId && it.thread.project?.id == project && it.thread.checks?.auto == !on }
        fun show(on: Boolean) = changed.forEach { r -> model.patchRow(r.key) { it.copy(checks = it.checks?.copy(auto = on)) } }
        show(on)
        model.changeSettings(hostId, SettingsChange(sendFailedChecks = ProjectSwitch(project, on)), refused = { show(!on) })
    }

    /** Muse asks again before it messages the thread. */
    fun endMuseHour(row: HostThread) = atOnce(row, ThreadAction.EndMuseHour) { it.copy(muse_until = null) }

    fun snooze(row: HostThread, preset: SnoozePreset) = act(row, ThreadAction.Snooze(preset = preset), snoozed(preset))

    fun snooze(row: HostThread, until: Long) =
        act(row, ThreadAction.Snooze(until = until), "Snoozed until ${Clock.weekday(Instant.ofEpochMilli(until).atZone(ZoneId.systemDefault()))}")

    /** Read: here at once, and on the computer. */
    fun markRead(row: HostThread) {
        model.patchRow(row.key) { it.copy(unseen = false) }
        model.markSeen(row.key)
    }

    /** Unread again: here at once, and on the computer; back as it was if the computer refuses. */
    fun markUnread(row: HostThread) = atOnce(row, ThreadAction.MarkUnread) { it.copy(unseen = true) }

    fun stop(row: HostThread) = model.inBackground { model.interrupt(row.key)?.let { model.notice(it) } }

    /**
     * Deletes a thread. The computer asks first: `confirm` gets its words (what goes with the
     * thread) on the main thread, and the thread goes only once the user agrees (`confirmed`);
     * `gone` once it has.
     */
    fun delete(row: HostThread, confirmed: Boolean = false, confirm: (String) -> Unit = {}, gone: () -> Unit = {}) = model.inBackground {
        try {
            request(row, ThreadAction.Delete(confirmed))
            model.notice("Deleted", isError = false)
            withContext(Dispatchers.Main) { gone() }
        } catch (e: RequestFailed) {
            if (e.code == "conflict" && !confirmed) withContext(Dispatchers.Main) { confirm(e.message.orEmpty()) }
            else model.notice(e.message ?: "The computer didn't take that.")
        }
    }

    /** Asks before it goes, where it sends the conversation on (Try again). */
    private suspend fun request(row: HostThread, action: ThreadAction) = model.tell(row.hostId, HomeMessage.Act(row.thread.id, action), timeoutMs = 60_000)

    companion object {
        /** "Snoozed for 1 hour", "Snoozed until tomorrow morning". */
        fun snoozed(preset: SnoozePreset): String = "Snoozed " + preset.label.replaceFirstChar { it.lowercase() }
    }
}

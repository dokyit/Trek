package dev.trek.mobile

import dev.trek.mobile.model.HeldPulls
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.PullsFeed
import dev.trek.mobile.model.UiState
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Transport
import dev.trek.mobile.phone.PhoneHost
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ClosePullRequests
import dev.trek.mobile.proto.GetPullRequests
import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullChange
import dev.trek.mobile.proto.PullList
import dev.trek.mobile.proto.PullProblem
import dev.trek.mobile.proto.PullState
import dev.trek.mobile.proto.PullStatus
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.onlyReads
import dev.trek.mobile.proto.wireJson
import java.io.File
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Runnable
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The pull requests (feature `pull_requests`): the lines crates/trek-remote writes to
 * pull-requests-wire.jsonl decode and the phone's asks are the ones it reads, a change goes onto
 * the list it was made for and no other, the page lists only what needs the user, what it says
 * where it can't be read, and when it opens and closes. The iPhone's PullRequestsTests.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class PullRequestsTest {
    private val lines = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "ios/TrekTests/Fixtures/pull-requests-wire.jsonl") }
        .first { it.exists() }.readLines().filter { it.isNotBlank() }

    private fun json(text: String): JsonObject = wireJson.parseToJsonElement(text).jsonObject
    private fun list() = PullList.of((ServerMessage.decode(lines[3]) as ServerMessage.Reply).raw)!!
    private fun change() = PullChange.of((ServerMessage.decode(lines[4]) as ServerMessage.Reply).raw)!!
    private fun row(number: Long, state: PullState = PullState.OTHER, needs: Boolean = false, project: String = "p1") =
        Pull("acme/web#$number", "Change $number", "https://github.com/acme/web/pull/$number", project, needs, state)

    private fun applied(t: PullList.Taken) = (t as PullList.Taken.Applied).list
    private fun whole(rev: Long, vararg keys: Long) = ServerMessage.decode(
        """{"type":"pull_requests","rev":$rev,"pulls":[${keys.joinToString { """{"key":"acme/web#$it","number":$it,"title":"Change $it","project_id":"p1"}""" }}]}""",
    ) as ServerMessage.Reply
    private fun changed(from: Long, rev: Long, vararg keys: Long) = ServerMessage.decode(
        """{"type":"pull_requests_changed","from":$from,"rev":$rev,"pulls":[${keys.joinToString { """{"key":"acme/web#$it","number":$it,"title":"Change $it","project_id":"p1"}""" }}]}""",
    ) as ServerMessage.Reply

    // The wire

    @Test fun theAsksAreTheOnesTheComputerReads() {
        for ((ask, line) in listOf(GetPullRequests(), GetPullRequests(again = true), ClosePullRequests).zip(lines)) assertEquals(json(line), json(ask.encode("1")))
    }

    @Test fun theComputersListDecodesWhole() {
        val list = list()
        assertEquals(7L, list.rev)
        assertEquals(15, list.pulls.size)
        val first = list.pulls.first()
        assertEquals("acme/atlas-web#128", first.key)
        assertTrue(first.needs_you && first.state == PullState.READY && first.thread_id == "t1")
        assertEquals("https://github.com/acme/atlas-web/pull/128", first.page)
        assertEquals(PullStatus(1_798_000_100_000, reading = true, left_out = 12, problems = listOf(PullProblem("no_access", listOf("p2")))), list.status)
    }

    @Test fun aStateFromANewerComputerIsStillRead() {
        val line = """{"type":"pull_requests","rev":1,"pulls":[{"key":"a/b#1","number":1,"title":"One","project_id":"p1","needs_you":true,"state":"queued","at":5},{"number":2}]}"""
        val list = PullList.of((ServerMessage.decode(line) as ServerMessage.Reply).raw)!!
        // The row that can't be read is left out, not the list.
        assertEquals(1, list.pulls.size)
        assertTrue(list.pulls[0].needs_you)
        assertEquals("Needs you", list.pulls[0].words)
        assertNull(list.pulls[0].page)
    }

    @Test fun onlyASecureWebPageIsOpened() {
        for (bad in listOf("http://github.com/a/b/pull/1", "javascript:alert(1)", "trek://open?thread=t1", "https://", "")) assertNull(bad, row(1).copy(url = bad).page)
    }

    // Changes

    @Test fun aChangeGoesOntoTheListItWasMadeFor() {
        val list = applied(list().take(change()))
        assertEquals(8L, list.rev)
        // Its order says what is there, and in which order.
        assertEquals(listOf("acme/atlas-web#90", "acme/atlas-web#128"), list.pulls.map { it.key })
        assertFalse(list.pulls[0].needs_you)
        assertEquals(listOf(PullProblem("limited", until = 1_798_000_900_000)), list.status.problems)
        // The same again is known already; one further on means something was missed.
        assertEquals(PullList.Taken.Known, list.take(change()))
        assertEquals(PullList.Taken.Lost, list.take(PullChange(11, 12)))
    }

    @Test fun withoutAnOrderRowsStayWhereTheyStood() {
        val list = applied(PullList(1, listOf(row(1), row(2), row(3))).take(PullChange(1, 2, listOf(row(3, PullState.READY), row(4)), listOf("acme/web#1"))))
        assertEquals(listOf("acme/web#2", "acme/web#3", "acme/web#4"), list.pulls.map { it.key })
        assertEquals(PullState.READY, list.pulls[1].state)
    }

    // The page

    /**
     * Of a stack only the one that needs the user is listed: the computer's list has #128, ready,
     * and #131 that comes after it in one section.
     */
    @Test fun aStackBringsInOnlyTheOneThatNeedsYou() {
        val held = HeldPulls(list())
        assertTrue(held.list!!.pulls.any { it.key == "acme/atlas-web#131" })
        assertEquals(listOf("acme/atlas-web#128", "acme/atlas-web#87", "acme/atlas-web#412", "acme/atlas-web#143"), held.shown.map { it.key })
        assertEquals(listOf("Ready to merge", "2 checks failing", "Needs your review", "Changes requested"), held.shown.map { it.words })
    }

    @Test fun aProjectIsPickedOnlyAmongSeveral() {
        val (one, two) = row(1, PullState.READY, needs = true) to row(2, PullState.READY, needs = true, project = "p2")
        val held = HeldPulls(PullList(1, listOf(one, two, row(3, project = "p3"))), project = "p2")
        assertEquals(setOf("p1", "p2"), held.projects)
        assertEquals(listOf(two), held.shown)
        // Its last one is done with: the others are listed again, and there's nothing to pick from.
        val later = held.copy(list = PullList(2, listOf(one)))
        assertNull(later.picked)
        assertEquals(listOf(one), later.shown)
    }

    /** This phone, which runs models too, isn't one of the computers. */
    @Test fun theComputerIsNamedOnlyAmongSeveral() {
        fun host(id: String) = HostUi(id, id, ConnectionState.Connected("a"), Transport.Plain, "a")
        val studio = host("Studio")
        assertNull(UiState(hosts = listOf(studio, host(PhoneHost.HOST_ID))).nameAmong(studio))
        assertEquals("Studio", UiState(hosts = listOf(studio, host("Office"))).nameAmong(studio))
    }

    // With a computer

    /** A computer that answers when it's told to. */
    private class Computer(scope: TestScope) {
        val asked = mutableListOf<ClientMessage>()
        val answers = ArrayDeque<CompletableDeferred<ServerMessage>>()
        val feed = PullsFeed(scope.backgroundScope) { m ->
            asked += m
            if (m is GetPullRequests) CompletableDeferred<ServerMessage>().also { answers += it }.await() else throw RequestFailed("")
        }
        val keys get() = feed.held.value.list?.pulls?.map { it.key.substringAfter('#').toLong() }
    }

    @Test fun thePageAsksAsItOpensAndLetsGoAsItCloses() = runTest {
        val mac = Computer(this)
        val page = launch { mac.feed.run() }
        runCurrent()
        assertEquals(listOf<ClientMessage>(GetPullRequests()), mac.asked)
        assertTrue(mac.feed.held.value.waits)
        mac.answers.removeFirst().complete(whole(3, 1))
        runCurrent()
        assertEquals(listOf(1L), mac.keys)
        // What changes comes by itself.
        mac.feed.heard(changed(3, 4, 2))
        runCurrent()
        assertEquals(listOf(1L, 2L), mac.keys)
        assertEquals(1, mac.asked.size)
        // One that goes on from a list this phone never had: the whole is asked for.
        mac.feed.heard(changed(8, 9, 5))
        runCurrent()
        assertEquals(2, mac.asked.size)
        mac.answers.removeFirst().complete(whole(9, 5))
        runCurrent()
        // A whole list nobody asked for stands for the one before it.
        mac.feed.heard(whole(12, 7, 8))
        assertEquals(listOf(7L, 8L), mac.keys)
        page.cancel()
        runCurrent()
        assertEquals(ClosePullRequests, mac.asked.last())
        // Closed, a change it can't place asks for nothing.
        mac.feed.heard(changed(40, 41, 1))
        runCurrent()
        assertEquals(3, mac.asked.size)
    }

    /** Closed before its answer came and opened again: the computer has to hear of both. */
    @Test fun thePageAsksAgainWhenItWasClosedBeforeTheAnswer() = runTest {
        val mac = Computer(this)
        val first = launch { mac.feed.run() }
        runCurrent()
        first.cancel()
        runCurrent()
        val second = launch { mac.feed.run() }
        runCurrent()
        assertEquals(listOf(GetPullRequests(), ClosePullRequests, GetPullRequests()), mac.asked)
        second.cancel()
    }

    @Test fun anAskWithNoAnswerChangedNothing() = assertTrue(GetPullRequests().onlyReads && ClosePullRequests.onlyReads)

    /** The answer and what changes after it come by different ways, so the change may be heard first. */
    @Test fun aChangeHeardBeforeTheAnswerItGoesOnFromIsKept() = runTest {
        val mac = Computer(this)
        val page = launch { mac.feed.run() }
        runCurrent()
        mac.feed.heard(changed(3, 4, 2))
        runCurrent()
        mac.answers.removeFirst().complete(whole(3, 1))
        runCurrent()
        assertEquals(listOf(1L, 2L), mac.keys)
        assertEquals(1, mac.asked.size)
        page.cancel()
    }

    @Test fun aFailedAskSaysWhyAndKeepsTheList() = runTest {
        val mac = Computer(this)
        val page = launch { mac.feed.run() }
        runCurrent()
        mac.answers.removeFirst().complete(whole(3, 1))
        runCurrent()
        mac.feed.load(again = true)
        runCurrent()
        assertEquals(GetPullRequests(again = true), mac.asked.last())
        assertTrue(mac.feed.held.value.asking)
        mac.answers.removeFirst().completeExceptionally(RequestFailed("Studio didn't answer."))
        runCurrent()
        assertEquals("Studio didn't answer.", mac.feed.held.value.failed)
        assertEquals(listOf(1L), mac.keys)
        assertFalse(mac.feed.held.value.asking)
        // The computer is heard again: that ask is no matter any more.
        mac.feed.heard(changed(3, 4, 2))
        assertNull(mac.feed.held.value.failed)
        page.cancel()
    }

    /** Asked twice, and answered the other way round: the later ask's answer stands. */
    @Test fun aLateAnswerDoesNotReplaceANewerOne() = runTest {
        val mac = Computer(this)
        val page = launch { mac.feed.run() }
        runCurrent()
        mac.feed.load(again = true)
        runCurrent()
        val (first, second) = mac.answers.toList()
        second.complete(whole(9, 1, 2))
        runCurrent()
        first.complete(whole(3, 1))
        runCurrent()
        assertEquals(listOf(1L, 2L), mac.keys)
        assertFalse(mac.feed.held.value.asking)
        page.cancel()
    }

    /**
     * A whole list comes unasked while an ask is on its way: the newer of the two stands. After it, a
     * computer that was started again counts from the beginning.
     */
    @Test fun anOlderAnswerDoesNotReplaceAListThatCameUnasked() = runTest {
        for ((unasked, answer) in listOf(11L to 10L, 10L to 11L)) {
            val mac = Computer(this)
            mac.feed.load()
            runCurrent()
            mac.feed.heard(whole(unasked, unasked))
            mac.feed.heard(changed(11, 12, 12))
            mac.answers.removeFirst().complete(whole(answer, answer))
            runCurrent()
            assertEquals(12L, mac.feed.held.value.list?.rev)
            assertEquals(listOf(11L, 12L), mac.keys)
            mac.feed.load()
            runCurrent()
            mac.answers.removeFirst().complete(whole(1, 1))
            runCurrent()
            assertEquals(1L, mac.feed.held.value.list?.rev)
        }
    }

    /** Whatever order the app's own tasks are run in: the close goes out before the next opening. */
    @Test fun aPageOpenedAgainIsHeardOfAfterItWasClosed() = runTest {
        val tasks = ArrayDeque<Runnable>()
        val lastFirst = object : CoroutineDispatcher() {
            override fun dispatch(context: CoroutineContext, block: Runnable) = tasks.addFirst(block)
        }
        val asked = mutableListOf<ClientMessage>()
        val feed = PullsFeed(CoroutineScope(lastFirst)) { asked += it; whole(1) }
        val first = launch { feed.run() }
        runCurrent()
        while (tasks.isNotEmpty()) tasks.removeFirst().run()
        first.cancel()
        runCurrent()
        val second = launch { feed.run() }
        runCurrent()
        while (tasks.isNotEmpty()) tasks.removeFirst().run()
        assertEquals(listOf(GetPullRequests(), ClosePullRequests, GetPullRequests()), asked)
        second.cancel()
    }

    @Test fun aListReadAWhileAgoSaysFromWhen() {
        val now = 1_798_000_000_000
        fun from(ago: Long, connected: Boolean = true, vararg problems: PullProblem) =
            HeldPulls(PullList(1, listOf(row(1, PullState.READY, needs = true)), PullStatus(now - ago * 60_000, problems = problems.toList()))).from(connected, now)
        assertNull(from(4))
        assertEquals(now - 11 * 60_000, from(11))
        assertNotNull(from(4, true, PullProblem("limited")))
        // What was read before stays listed, whatever the reason.
        for (why in listOf("signed_out", "no_gh", "failed", "offline")) assertNotNull(why, from(4, true, PullProblem(why)))
        assertNotNull(from(4, true, PullProblem("failed", listOf("p1"))))
        assertNull("nothing of it is listed", from(4, true, PullProblem("failed", listOf("p2"))))
        assertNull(from(4, true, PullProblem("no_access", listOf("p1"))))
        assertNotNull(from(4, connected = false))
    }

    @Test fun whatCouldNotBeReadIsSaid() {
        fun held(vararg problems: PullProblem, readAt: Long? = null) = HeldPulls(PullList(1, emptyList(), PullStatus(readAt, problems = problems.toList())))
        fun said(held: HeldPulls, computer: String? = null) = held.problems(computer, { "9:40 AM" }) { id -> "tidepool".takeIf { id == "p2" } }
        assertTrue(HeldPulls().waits)
        // Nothing could be asked: an empty page says that, never that nothing needs the user.
        val door = held(PullProblem("signed_out"))
        assertEquals(listOf("GitHub isn't signed in on your computer. Run gh auth login there."), said(door))
        assertTrue(door.blocked && !door.waits)
        val limited = held(PullProblem("limited", until = 5), readAt = 5)
        assertEquals(listOf("GitHub asked Trek to wait until 9:40 AM."), said(limited))
        assertTrue(limited.blocked)
        val none = HeldPulls(PullList(1, emptyList(), PullStatus(no_projects = true)))
        assertEquals(listOf("None of your projects is on GitHub."), said(none))
        assertTrue(none.blocked)
        val hidden = held(PullProblem("no_access", listOf("p2")))
        assertEquals(listOf("Your GitHub account can't see tidepool."), said(hidden))
        assertTrue(hidden.blocked)
        // The rest was read: this is said over it.
        val one = held(PullProblem("signed_out", listOf("p2")), readAt = 5)
        assertEquals(listOf("GitHub isn't signed in for tidepool."), said(one))
        assertFalse(one.blocked)
        // Not all of it was read: one that needs the user may be missing.
        assertEquals(listOf("Couldn't read everything in tidepool from GitHub."), said(held(PullProblem("failed", listOf("p2")), readAt = 5)))
        // The computer has its name where there are several.
        assertEquals(listOf("Your computer can't reach GitHub."), said(held(PullProblem("offline"))))
        assertEquals(listOf("Studio can't reach GitHub."), said(held(PullProblem("offline")), "Studio"))
        // All read, and nothing.
        assertFalse(held(readAt = 5).run { blocked || waits })
        // Not all read yet: what there is doesn't need the user, the rest isn't known.
        assertTrue(HeldPulls(PullList(1, listOf(row(1)), PullStatus(reading = true))).waits)
    }
}

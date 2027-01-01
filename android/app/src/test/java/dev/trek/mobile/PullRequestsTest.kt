package dev.trek.mobile

import dev.trek.mobile.model.HeldPulls
import dev.trek.mobile.model.PullsFeed
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ClosePullRequests
import dev.trek.mobile.proto.GetPullRequests
import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullChange
import dev.trek.mobile.proto.PullList
import dev.trek.mobile.proto.PullPlace
import dev.trek.mobile.proto.PullProblem
import dev.trek.mobile.proto.PullSection
import dev.trek.mobile.proto.PullState
import dev.trek.mobile.proto.PullStatus
import dev.trek.mobile.proto.PullTone
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.onlyReads
import dev.trek.mobile.proto.reviewWords
import dev.trek.mobile.proto.tone
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.proto.words
import java.io.File
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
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
 * the list it was made for and no other, a stack stays together, what each row says and its
 * colour, and when the page opens and closes. The iPhone's PullRequestsTests.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class PullRequestsTest {
    private val lines = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "ios/TrekTests/Fixtures/pull-requests-wire.jsonl") }
        .first { it.exists() }.readLines().filter { it.isNotBlank() }

    private fun json(text: String): JsonObject = wireJson.parseToJsonElement(text).jsonObject
    private fun list() = PullList.of((ServerMessage.decode(lines[3]) as ServerMessage.Reply).raw)!!
    private fun change() = PullChange.of((ServerMessage.decode(lines[4]) as ServerMessage.Reply).raw)!!
    private fun row(
        number: Long, state: PullState = PullState.OPEN, section: PullSection = PullSection.OPEN, stack: String? = null, needs: Boolean = false, project: String = "p1",
    ) = Pull("acme/web#$number", number, "Change $number", "https://github.com/acme/web/pull/$number", project, section, needs, state, stack, at = 1_798_000_000_000)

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
        assertTrue(first.section == PullSection.NEEDS_YOU && first.needs_you && first.state == PullState.READY)
        assertTrue(first.passed == 14 && first.approved && first.thread_id == "t1" && first.author == "sample-dev")
        assertEquals("https://github.com/acme/atlas-web/pull/128", first.page)
        // Every state the computer has is one this app knows.
        assertEquals(PullState.entries.toSet(), list.pulls.map { it.state }.toSet())
        assertEquals(PullStatus(1_798_000_100_000, reading = true, left_out = 12, problems = listOf(PullProblem("no_access", listOf("p2")))), list.status)
    }

    @Test fun aStateOrASectionFromANewerComputerReadsAsOpen() {
        val line = """{"type":"pull_requests","rev":1,"pulls":[{"key":"a/b#1","number":1,"title":"One","project_id":"p1","section":"later","state":"queued","at":5},{"number":2}]}"""
        val list = PullList.of((ServerMessage.decode(line) as ServerMessage.Reply).raw)!!
        // The row that can't be read is left out, not the list.
        assertEquals(1, list.pulls.size)
        assertTrue(list.pulls[0].state == PullState.OPEN && list.pulls[0].section == PullSection.OPEN && !list.pulls[0].needs_you)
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
        assertEquals(listOf(90L, 128L), list.pulls.map { it.number })
        assertEquals(PullState.WAITING, list.pulls[0].state)
        assertEquals(listOf(PullProblem("limited", until = 1_798_000_900_000)), list.status.problems)
        // The same again is known already; one further on means something was missed.
        assertEquals(PullList.Taken.Known, list.take(change()))
        assertEquals(PullList.Taken.Lost, list.take(PullChange(11, 12)))
    }

    @Test fun withoutAnOrderRowsStayWhereTheyStood() {
        val list = applied(PullList(1, listOf(row(1), row(2), row(3))).take(PullChange(1, 2, listOf(row(3, PullState.DRAFT), row(4)), listOf("acme/web#1"))))
        assertEquals(listOf(2L, 3L, 4L), list.pulls.map { it.number })
        assertEquals(PullState.DRAFT, list.pulls[1].state)
    }

    // The page

    @Test fun aStackStaysTogetherAndCountsOnlyWhatNeedsYou() {
        val places = PullPlace.of(list().pulls, PullSection.NEEDS_YOU)
        assertEquals(listOf(128L, 131L, 87L, 412L, 143L), places.map { it.pull.number })
        assertEquals(listOf(1 to 2, 2 to 2, 1 to 1, 1 to 1, 1 to 1), places.map { it.n to it.of })
        assertEquals(4, places.count { it.pull.needs_you })
        // No line inside a stack, none under the last.
        assertEquals(listOf(true, false, false, false, true), places.map { it.last })
        // Two stacks that follow each other stay two.
        val two = PullPlace.of(listOf(row(1, stack = "a"), row(2, stack = "a"), row(3, stack = "b"), row(4), row(5)), PullSection.OPEN)
        assertEquals(listOf(2, 2, 1, 1, 1), two.map { it.of })
        assertEquals(listOf(2L), PullPlace.of(listOf(row(1), row(2, project = "p2")), PullSection.OPEN, "p2").map { it.pull.number })
    }

    @Test fun eachRowSaysHowItStands() {
        assertEquals(
            listOf(
                "Ready to merge", "After #128", "2 checks failing", "Needs your review", "Changes requested", "3 checks left", "Conflicts with main",
                "Waiting for review", "Draft", "Approved", "Checks cancelled", "Base #126 merged", "Open", "Merged", "Closed unmerged",
            ),
            list().pulls.map { it.words },
        )
        assertNull(list().pulls.first { it.state == PullState.APPROVED }.reviewWords)
    }

    /** Ember is for what waits for the user: someone else's that could be merged is quiet. */
    @Test fun onlyWhatNeedsYouIsEmber() {
        assertEquals(PullTone.NEEDS_YOU, row(1, PullState.READY, needs = true).tone)
        assertEquals(PullTone.PLAIN, row(1, PullState.READY).tone)
        assertEquals(PullTone.PLAIN, row(1, PullState.CHANGES_REQUESTED).tone)
        assertEquals(PullTone.FAILED, row(1, PullState.FAILING, needs = true).tone)
    }

    @Test fun aRowIsReadOutWhole() {
        val places = PullPlace.of(list().pulls, PullSection.NEEDS_YOU)
        assertEquals(
            "Refresh sessions in the auth middleware, Ready to merge, 14 passed, Approved, pull request 128 in atlas-web, 1 of 2 in a stack, thread Ship it, 4m ago",
            places[0].spoken("atlas-web", "Ship it", "4m ago"),
        )
        assertEquals(
            "Keep drafts when the connection drops, 2 checks failing, clippy, Test (macOS), pull request 87, by sample-dev, just now",
            places[2].spoken(null, null, "just now"),
        )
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
        val keys get() = feed.held.value.list?.pulls?.map { it.number }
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
        page.cancel()
    }

    @Test fun aListReadAWhileAgoSaysFromWhen() {
        val now = 1_798_000_000_000
        fun from(ago: Long, connected: Boolean = true, vararg problems: PullProblem) =
            HeldPulls(PullList(1, listOf(row(1)), PullStatus(now - ago * 60_000, problems = problems.toList()))).from(connected, now)
        assertNull(from(4))
        assertEquals(now - 11 * 60_000, from(11))
        assertNotNull(from(4, true, PullProblem("limited")))
        assertNull(from(4, true, PullProblem("no_access")))
        assertNotNull(from(4, connected = false))
    }

    @Test fun whatCouldNotBeReadIsSaid() {
        fun held(list: PullList) = HeldPulls(list)
        val door = held(PullList(1, emptyList(), PullStatus(problems = listOf(PullProblem("signed_out")))))
        assertEquals("signed_out", door.closedDoor)
        assertTrue(door.problems("Studio", { "" }) { null }.isEmpty())
        // No login for one server: the rest can be read.
        val one = held(PullList(1, emptyList(), PullStatus(problems = listOf(PullProblem("signed_out", listOf("p2"))))))
        assertNull(one.closedDoor)
        assertEquals(listOf("The GitHub CLI on Studio isn't signed in for tidepool."), one.problems("Studio", { "" }) { "tidepool" })
        val some = held(PullList(2, listOf(row(1)), PullStatus(problems = listOf(PullProblem("no_access", listOf("p2")), PullProblem("offline"), PullProblem("limited", until = 5)))))
        assertNull(some.closedDoor)
        assertEquals(
            listOf("The GitHub account on Studio can't see tidepool.", "Studio can't reach GitHub.", "GitHub asked Trek to wait until 9:40 AM."),
            some.problems("Studio", { "9:40 AM" }) { id -> "tidepool".takeIf { id == "p2" } },
        )
    }
}

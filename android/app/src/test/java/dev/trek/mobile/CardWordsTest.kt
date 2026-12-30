package dev.trek.mobile

import dev.trek.mobile.model.CardWords
import dev.trek.mobile.model.busy
import dev.trek.mobile.model.channelLabel
import dev.trek.mobile.model.checksCounted
import dev.trek.mobile.model.checksState
import dev.trek.mobile.model.chipParts
import dev.trek.mobile.model.chipUntil
import dev.trek.mobile.model.conflictsTitle
import dev.trek.mobile.model.doneDetail
import dev.trek.mobile.model.doneTitle
import dev.trek.mobile.model.earlierCommits
import dev.trek.mobile.model.eventLabel
import dev.trek.mobile.model.failedJobs
import dev.trek.mobile.model.failureDetail
import dev.trek.mobile.model.failureTitle
import dev.trek.mobile.model.isPublish
import dev.trek.mobile.model.mergeMessage
import dev.trek.mobile.model.mergeQuestion
import dev.trek.mobile.model.mergedDetail
import dev.trek.mobile.model.openFailure
import dev.trek.mobile.model.pipelineState
import dev.trek.mobile.model.platforms
import dev.trek.mobile.model.platformsForSub
import dev.trek.mobile.model.readyDetail
import dev.trek.mobile.model.releaseName
import dev.trek.mobile.model.runName
import dev.trek.mobile.model.showsChecks
import dev.trek.mobile.model.summary
import dev.trek.mobile.model.timeLabel
import dev.trek.mobile.model.tookMs
import dev.trek.mobile.proto.CardCheck
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.CardStage
import dev.trek.mobile.proto.CheckState
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.GitSummary
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.cards.Badge
import dev.trek.mobile.ui.cards.HeaderSpec
import dev.trek.mobile.ui.cards.Meta
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The words a card says, one rule a test, as the iPhone's Cards.swift says them. */
class CardWordsTest {
    private val m = 60_000L
    private fun pr(phase: CardPhase = CardPhase.OPEN, number: Long? = 128) = RemoteCard(kind = CardKind.PR, phase = phase, number = number)
    private fun run(phase: CardPhase, vararg stages: CardStage, step: String = "") =
        RemoteCard(kind = CardKind.RUN, phase = phase, title = "CI", stages = stages.toList(), step = step)
    private fun release(phase: CardPhase, vararg stages: CardStage, step: String = "") =
        RemoteCard(kind = CardKind.RELEASE, phase = phase, version = "0.4.28-nightly.20261030", stages = stages.toList(), step = step)
    private fun job(label: String, state: CheckState) = CardStage(label, state)

    @Test fun aRunWithNoTitleIsAWorkflow() {
        assertEquals("Workflow", RemoteCard(kind = CardKind.RUN).runName)
        assertEquals("CI", RemoteCard(kind = CardKind.RUN, title = "CI").runName)
    }

    @Test fun busyWhileMakingCheckingMergingReleasingResolvingOrARunGoes() {
        assertTrue(pr(CardPhase.CREATING).busy)
        assertTrue(pr(CardPhase.CHECKING).busy)
        assertTrue(pr(CardPhase.MERGING).busy)
        assertTrue(release(CardPhase.RELEASING).busy)
        assertTrue(pr(CardPhase.CONFLICTED).copy(resolving = true).busy)
        assertTrue(run(CardPhase.OPEN).busy)
        assertFalse(pr(CardPhase.READY).busy)
        assertFalse(run(CardPhase.PASSED).busy)
    }

    @Test fun aGoodFinishLingersFourSecondsAndAFailureStays() {
        assertEquals(14_000L, pr(CardPhase.MERGED).copy(createdMs = 5_000, phaseAtMs = 10_000).chipUntil)
        assertEquals(9_000L, run(CardPhase.PASSED).copy(createdMs = 5_000).chipUntil)
        assertNull(run(CardPhase.FAILED).chipUntil)
        assertNull(pr(CardPhase.READY).chipUntil)
    }

    @Test fun chipNamesAPullRequestByNumber() {
        assertEquals("#128" to "Ready to merge", pr(CardPhase.READY).chipParts)
        assertEquals("PR" to "Creating", pr(CardPhase.CREATING, number = null).chipParts)
    }

    @Test fun chipCountsConflictsAndSaysResolving() {
        assertEquals("1 conflict", pr(CardPhase.CONFLICTED).copy(conflicts = listOf("a.ts")).chipParts.second)
        assertEquals("2 conflicts", pr(CardPhase.CONFLICTED).copy(conflicts = listOf("a.ts", "b.ts")).chipParts.second)
        assertEquals("Conflicts", pr(CardPhase.CONFLICTED).chipParts.second)
        assertEquals("Resolving", pr(CardPhase.CONFLICTED).copy(resolving = true, conflicts = listOf("a.ts")).chipParts.second)
    }

    @Test fun chipNamesAReleaseByItsVersionWithoutItsBuild() {
        assertEquals("v0.4.28", release(CardPhase.RELEASING).chipParts.first)
        assertEquals("v1.2.0", release(CardPhase.RELEASING).copy(version = "1.2.0+abc").chipParts.first)
        assertEquals("Release", release(CardPhase.RELEASING).copy(version = "").chipParts.first)
    }

    @Test fun chipSaysWhichJobFailed() {
        val failed = run(CardPhase.FAILED, job("Clippy", CheckState.PASS), job("Test (Windows)", CheckState.FAIL))
        assertEquals("CI" to "Test (Windows) failed", failed.chipParts)
        assertEquals("CI" to "1 of 2 passed", run(CardPhase.CHECKING, job("Clippy", CheckState.PASS), job("Test", CheckState.RUNNING)).chipParts)
    }

    @Test fun summaryIsOneLine() {
        assertEquals("Pull request #128 · Merged", pr(CardPhase.MERGED).summary)
        assertEquals("Pull request · Creating", pr(CardPhase.CREATING, null).summary)
        assertEquals("Release 0.4.28-nightly.20261030 · Published", release(CardPhase.PUBLISHED).summary)
        assertEquals("CI run · Failed", run(CardPhase.FAILED).summary)
    }

    @Test fun pipelineStateOfARunCountsPassedJobs() {
        assertEquals("Starting", run(CardPhase.CHECKING).pipelineState)
        assertEquals("2 of 3 passed", run(CardPhase.CHECKING, job("a", CheckState.PASS), job("b", CheckState.PASS), job("c", CheckState.RUNNING)).pipelineState)
        assertEquals("Passed", run(CardPhase.PASSED).pipelineState)
        assertEquals("1 failed", run(CardPhase.FAILED, job("a", CheckState.FAIL)).pipelineState)
        assertEquals("Failed", run(CardPhase.FAILED).pipelineState)
        assertEquals("Cancelled", run(CardPhase.CLOSED, step = "Cancelled").pipelineState)
    }

    @Test fun pipelineStateOfAReleaseBuildsThenPublishes() {
        val building = release(CardPhase.RELEASING, job("macOS app", CheckState.PASS), job("Windows build", CheckState.RUNNING), job("Publish", CheckState.QUEUED))
        assertEquals("Building 2 of 3", building.pipelineState)
        val publishing = release(CardPhase.RELEASING, job("macOS app", CheckState.PASS), job("Windows build", CheckState.PASS), job("Publish", CheckState.RUNNING))
        assertEquals("Publishing", publishing.pipelineState)
        assertEquals("Releasing", release(CardPhase.RELEASING, job("Build", CheckState.RUNNING)).pipelineState)
        assertEquals("Failed", release(CardPhase.FAILED, job("Build", CheckState.FAIL)).pipelineState)
        assertEquals("Published", release(CardPhase.PUBLISHED).pipelineState)
    }

    @Test fun failedJobsNamesOneOrCountsMany() {
        assertEquals("Something failed", run(CardPhase.FAILED).failedJobs)
        assertEquals("Windows build failed", run(CardPhase.FAILED, job("Windows build", CheckState.FAIL)).failedJobs)
        assertEquals("2 jobs failed", run(CardPhase.FAILED, job("a", CheckState.FAIL), job("b", CheckState.FAIL)).failedJobs)
    }

    @Test fun failureTitleIsTheJobElseTheWatchersOwnWords() {
        assertEquals("Test failed", run(CardPhase.FAILED, job("Test", CheckState.FAIL), step = "2 tests failed").failureTitle)
        assertEquals("Something failed", run(CardPhase.FAILED, step = "Release workflow failed").failureTitle)
        assertEquals("Something failed", run(CardPhase.FAILED, step = "Failed: exit 1").failureTitle)
        assertEquals("Runner lost", run(CardPhase.FAILED, step = "  Runner lost ").failureTitle)
    }

    @Test fun failureDetailIsTheErrorElseHowTheOthersDid() {
        val one = run(CardPhase.FAILED, job("a", CheckState.PASS), job("b", CheckState.FAIL), step = "2 of 214 tests failed")
        assertEquals("2 of 214 tests failed", one.failureDetail)
        assertEquals("The other jobs passed", run(CardPhase.FAILED, job("a", CheckState.PASS), job("b", CheckState.FAIL)).failureDetail)
        assertEquals("No job passed", run(CardPhase.FAILED, job("a", CheckState.FAIL), job("b", CheckState.FAIL)).failureDetail)
        assertEquals(
            "1 of 3 jobs passed",
            run(CardPhase.FAILED, job("a", CheckState.PASS), job("b", CheckState.FAIL), job("c", CheckState.FAIL)).failureDetail,
        )
        assertEquals("", run(CardPhase.FAILED).failureDetail)
        // Words that only restate the title add nothing.
        assertEquals("", run(CardPhase.FAILED, step = "Runner lost").failureDetail)
    }

    @Test fun readyDetailNamesUpToThreePassedChecks() {
        fun ready(vararg names: String) = pr(CardPhase.READY).copy(checks = names.map { CardCheck(it, CheckState.PASS) })
        assertEquals("No conflicts", ready().readyDetail)
        assertEquals("No conflicts · clippy passed", ready("clippy").readyDetail)
        assertEquals("No conflicts · a, b and c passed", ready("a", "b", "c").readyDetail)
        assertEquals("No conflicts · all 4 checks passed", ready("a", "b", "c", "d").readyDetail)
    }

    @Test fun platformsComeFromTheJobNames() {
        assertEquals("Mac + Windows", release(CardPhase.RELEASING, job("macOS app", CheckState.PASS), job("Windows build", CheckState.PASS)).platforms)
        assertEquals("3 jobs", release(CardPhase.RELEASING, job("a", CheckState.PASS), job("b", CheckState.PASS), job("c", CheckState.PASS)).platforms)
        assertEquals("", release(CardPhase.RELEASING).platforms)
    }

    @Test fun platformsForSubJoinWithAndOrSayThe() {
        assertEquals("Mac and Windows", release(CardPhase.PUBLISHED, job("macOS", CheckState.PASS), job("Windows", CheckState.PASS)).platformsForSub)
        assertEquals("Linux", release(CardPhase.PUBLISHED, job("Linux", CheckState.PASS)).platformsForSub)
        assertEquals("The", release(CardPhase.PUBLISHED, job("a", CheckState.PASS)).platformsForSub)
        assertEquals("The", release(CardPhase.PUBLISHED).platformsForSub)
    }

    @Test fun eventLabelSaysWhatStartedTheRun() {
        fun e(s: String) = RemoteCard(kind = CardKind.RUN, event = s).eventLabel
        assertEquals("", e(""))
        assertEquals("Push", e("push"))
        assertEquals("Pull request", e("pull_request"))
        assertEquals("Pull request", e("pull_request_target"))
        assertEquals("Manual", e("workflow_dispatch"))
        assertEquals("Scheduled", e("schedule"))
        assertEquals("Release", e("release"))
        assertEquals("Merge group", e("merge_group"))
    }

    @Test fun channelLabelIsCapitalised() {
        assertEquals("Nightly", release(CardPhase.RELEASING).copy(channel = "nightly").channelLabel)
    }

    @Test fun aRunTakesFromItsStartToItsEndOrNow() {
        assertEquals(0L, run(CardPhase.CHECKING).tookMs(10 * m))
        assertEquals(4 * m, run(CardPhase.CHECKING).copy(startedMs = m).tookMs(5 * m))
        assertEquals(2 * m, run(CardPhase.PASSED).copy(startedMs = m, endedMs = 3 * m).tookMs(9 * m))
    }

    @Test fun aReleaseTakesUntilItSettles() {
        assertEquals(5 * m, release(CardPhase.RELEASING).copy(createdMs = m).tookMs(6 * m))
        assertEquals(3 * m, release(CardPhase.PUBLISHED).copy(startedMs = 2 * m, createdMs = m, phaseAtMs = 5 * m).tookMs(60 * m))
    }

    @Test fun conflictsTitleCountsAgainstTheBase() {
        assertEquals("2 conflicts with main", pr(CardPhase.CONFLICTED).copy(conflicts = listOf("a", "b")).conflictsTitle)
        assertEquals("1 conflict with develop", pr(CardPhase.CONFLICTED).copy(conflicts = listOf("a"), base = "develop").conflictsTitle)
        assertEquals("Conflicts resolved", pr(CardPhase.CONFLICTED).copy(resolving = true, resolved = listOf("a")).conflictsTitle)
    }

    @Test fun mergeAsksBeforeItGoes() {
        val c = pr(CardPhase.READY).copy(head = "feat/x", base = "main")
        assertEquals("Merge #128 into main?", c.mergeQuestion)
        assertEquals("It merges on GitHub and deletes feat/x.", c.mergeMessage)
        assertEquals("Merge the pull request into main?", pr(CardPhase.READY, null).mergeQuestion)
        assertEquals("It merges on GitHub and deletes the branch.", pr(CardPhase.READY).mergeMessage)
    }

    /** The same count as the computer's card: skipped checks aren't in it, cancelled ones are. */
    @Test fun skippedChecksArentCounted() {
        val c = pr(CardPhase.CHECKING).copy(checks = listOf(
            CardCheck("a", CheckState.PASS), CardCheck("b", CheckState.RUNNING), CardCheck("c", CheckState.QUEUED),
            CardCheck("d", CheckState.SKIPPED), CardCheck("e", CheckState.SKIPPED, cancelled = true),
        ))
        assertFalse(c.copy(checks = listOf(c.checks[0], c.checks[3])).showsChecks)
        assertTrue(c.copy(checks = listOf(c.checks[0], c.checks[4])).showsChecks)
        assertEquals(4, c.checksCounted)
        assertEquals("1 of 4 passed", c.checksState)
        assertFalse(c.copy(checks = listOf(CardCheck("d", CheckState.SKIPPED))).showsChecks)
    }

    @Test fun checksShowWhileTheyreTheNews() {
        val running = pr(CardPhase.CHECKING).copy(checks = listOf(CardCheck("a", CheckState.PASS), CardCheck("b", CheckState.RUNNING)))
        assertTrue(running.showsChecks)
        assertEquals("1 of 2 passed", running.checksState)
        val red = pr(CardPhase.OPEN).copy(checks = listOf(CardCheck("a", CheckState.FAIL)))
        assertTrue(red.showsChecks)
        assertEquals("1 failed", red.checksState)
        assertFalse(pr(CardPhase.CHECKING).copy(checks = listOf(CardCheck("a", CheckState.PASS))).showsChecks)
        assertFalse(pr(CardPhase.READY).copy(checks = listOf(CardCheck("a", CheckState.RUNNING))).showsChecks)
    }

    @Test fun commitsBeyondThreeAreCountedAsEarlier() {
        val c = pr().copy(commits = 7, history = List(3) { dev.trek.mobile.proto.CardCommit("c$it", "$it") })
        assertEquals(4, c.earlierCommits)
        assertEquals(0, pr().copy(history = List(2) { dev.trek.mobile.proto.CardCommit("c$it", "$it") }).earlierCommits)
    }

    @Test fun mergedSaysTheBranchWentOrTheCommitsLanded() {
        val now = 10 * m
        assertEquals("feat/x was deleted · 2m ago", pr(CardPhase.MERGED).copy(head = "feat/x", branchDeleted = true, phaseAtMs = 8 * m).mergedDetail(now))
        assertEquals("3 commits landed · just now", pr(CardPhase.MERGED).copy(commits = 3, phaseAtMs = now).mergedDetail(now))
        assertEquals("1 commit landed · just now", pr(CardPhase.MERGED).copy(commits = 1, phaseAtMs = now).mergedDetail(now))
        assertEquals("just now", pr(CardPhase.MERGED).copy(phaseAtMs = now).mergedDetail(now))
    }

    @Test fun anOpenPullRequestsFailureSplitsAtTheColon() {
        assertEquals("Merge failed" to "not mergeable", pr().copy(step = "Merge failed: not mergeable").openFailure)
        assertEquals("2 checks failing" to "", pr().copy(step = "2 checks failing").openFailure)
        assertNull(pr().copy(step = "Waiting").openFailure)
        assertNull(pr(CardPhase.READY).copy(step = "Merge failed: x").openFailure)
    }

    @Test fun doneTitleAndDetailForARun() {
        val passed = run(CardPhase.PASSED, job("Clippy", CheckState.PASS), job("Test", CheckState.PASS)).copy(startedMs = m, endedMs = 4 * m + 12_000)
        assertEquals("All checks passed", passed.doneTitle)
        assertEquals("Clippy and Test · 3m 12s", passed.doneDetail(0))
        assertEquals("Passed", run(CardPhase.PASSED).doneTitle)
    }

    @Test fun doneTitleAndDetailForARelease() {
        val r = release(CardPhase.PUBLISHED, job("macOS app", CheckState.PASS), job("Windows build", CheckState.PASS)).copy(phaseAtMs = m)
        assertEquals("Published", r.doneTitle)
        assertEquals("Published to nightly", r.copy(channel = "nightly").doneTitle)
        assertEquals("Published", r.copy(channel = "stable").doneTitle)
        assertEquals("Mac and Windows downloads are up · just now", r.doneDetail(m))
    }

    @Test fun aReleasesHeaderIsReleaseThenItsVersion() {
        assertEquals("Release" to "v0.4.28", RemoteCard(kind = CardKind.RELEASE, title = "Release v0.4.28").releaseName)
        assertEquals("Release" to "v1.0", RemoteCard(kind = CardKind.RELEASE, version = "1.0").releaseName)
        assertEquals("Release" to null, RemoteCard(kind = CardKind.RELEASE).releaseName)
    }

    @Test fun aStagePublishesWhenItsNameSaysSo() {
        assertTrue(job("Publish", CheckState.QUEUED).isPublish)
        assertTrue(job("Upload assets", CheckState.QUEUED).isPublish)
        assertTrue(job("Deploy site", CheckState.QUEUED).isPublish)
        assertFalse(job("Build", CheckState.QUEUED).isPublish)
    }

    @Test fun aStagesTimeIsMinutesWhileItRunsAndExactOnceDone() {
        assertEquals("", CardStage("a", CheckState.QUEUED).timeLabel(m))
        assertEquals("4m", CardStage("a", CheckState.RUNNING, startedMs = 0 + 1, endedMs = null).timeLabel(4 * m + 30_000))
        assertEquals("30s", CardStage("a", CheckState.RUNNING, startedMs = m).timeLabel(m + 30_000))
        assertEquals("9m 12s", CardStage("a", CheckState.PASS, startedMs = m, endedMs = 10 * m + 12_000).timeLabel(0))
        // Finished without an end: nothing to say.
        assertEquals("", CardStage("a", CheckState.PASS, startedMs = m).timeLabel(5 * m))
    }

    @Test fun durationsReadAsTheComputerSaysThem() {
        assertEquals("45s", CardWords.duration(45_000))
        assertEquals("3m 02s", CardWords.duration(3 * m + 2_000))
        assertEquals("1h 4m", CardWords.duration(64 * m))
        assertEquals("0s", CardWords.duration(-5))
    }

    @Test fun agoCountsUpFromJustNow() {
        assertEquals("just now", CardWords.ago(0, 30_000))
        assertEquals("2m ago", CardWords.ago(0, 2 * m))
        assertEquals("3h ago", CardWords.ago(0, 3 * 60 * m))
        assertEquals("2d ago", CardWords.ago(0, 48 * 60 * m))
        assertEquals("25m", CardWords.shortAgo(0, 25 * m))
        assertEquals("now", CardWords.shortAgo(0, 1_000))
    }

    @Test fun listsJoinWithAnd() {
        assertEquals("", CardWords.andList(emptyList()))
        assertEquals("a", CardWords.andList(listOf("a")))
        assertEquals("a and b", CardWords.andList(listOf("a", "b")))
        assertEquals("a, b and c", CardWords.andList(listOf("a", "b", "c")))
        assertEquals("", CardWords.jobs(0))
        assertEquals("1 job", CardWords.jobs(1))
        assertEquals("2 jobs", CardWords.jobs(2))
        assertEquals("Conflicts", CardWords.conflictsLabel(0))
    }

    @Test fun theChipFollowsTheNewestCardUntilItsDone() {
        val first = Item("i1", kind = "card", card = pr(CardPhase.READY))
        val second = Item("i2", kind = "card", card = run(CardPhase.CHECKING))
        assertEquals("i2", CardWords.chipCard(listOf(first, second), 0)?.id)
        assertNull(CardWords.chipCard(listOf(Item("u", kind = "user", text = "hi")), 0))
        val merged = Item("i3", kind = "card", card = pr(CardPhase.MERGED).copy(phaseAtMs = 1_000))
        assertEquals("i3", CardWords.chipCard(listOf(merged), 4_999)?.id)
        assertNull(CardWords.chipCard(listOf(merged), 5_000))
    }

    @Test fun aFailedCardsChipGoesOnceAMessageIsSent() {
        val failed = Item("i1", kind = "card", card = run(CardPhase.FAILED))
        assertEquals("i1", CardWords.chipCard(listOf(failed), 0)?.id)
        assertNull(CardWords.chipCard(listOf(failed, Item("u", kind = "user", text = "Fix it")), 0))
        // A note Trek wrote, or an aside, isn't a message from the user.
        assertEquals("i1", CardWords.chipCard(listOf(failed, Item("u", kind = "user", text = "[Trek] Thread done")), 0)?.id)
        assertEquals("i1", CardWords.chipCard(listOf(failed, Item("u", kind = "user", text = "/cost", aside = true)), 0)?.id)
    }

    private fun branchy(git: GitSummary?, branch: String? = "feat/x", state: String = "idle") =
        ThreadSummary("t", branch = branch, run_state = state, git = git)

    @Test fun createPrIsOfferedForABranchWithWork() {
        assertTrue(CardWords.createPrOffered(branchy(GitSummary(changed = 2)), emptyList()))
        assertTrue(CardWords.createPrOffered(branchy(GitSummary(ahead = 1)), emptyList()))
    }

    @Test fun createPrWaitsForWorkAndAnIdleAgent() {
        assertFalse(CardWords.createPrOffered(branchy(GitSummary()), emptyList()))
        assertFalse(CardWords.createPrOffered(branchy(null), emptyList()))
        assertFalse(CardWords.createPrOffered(branchy(GitSummary(changed = 2), branch = null), emptyList()))
        assertFalse(CardWords.createPrOffered(branchy(GitSummary(changed = 2), state = "working"), emptyList()))
    }

    @Test fun createPrIsntOfferedOnTheDefaultBranch() {
        assertFalse(CardWords.createPrOffered(branchy(GitSummary(changed = 2), branch = "main"), emptyList()))
        assertFalse(CardWords.createPrOffered(branchy(GitSummary(changed = 2, default_branch = "trunk"), branch = "trunk"), emptyList()))
        assertTrue(CardWords.createPrOffered(branchy(GitSummary(changed = 2, default_branch = "trunk"), branch = "main"), emptyList()))
    }

    @Test fun createPrIsntOfferedOnceAPullRequestCardIsOut() {
        val git = branchy(GitSummary(changed = 2))
        assertFalse(CardWords.createPrOffered(git, listOf(Item("i", kind = "card", card = pr(CardPhase.MERGED)))))
        assertTrue(CardWords.createPrOffered(git, listOf(Item("i", kind = "card", card = run(CardPhase.PASSED)))))
    }

    @Test fun aPullRequestWithNoNumberYetIsCreating() {
        assertTrue(CardWords.creatingPr(RemoteCard()))
        assertFalse(CardWords.creatingPr(pr(CardPhase.CREATING).copy(number = 128)))
    }

    @Test fun theHeaderReadsAsOneLine() {
        val h = HeaderSpec(
            0, null, "Refresh sessions", "#128", badge = Badge("Open"),
            meta = listOf(Meta.Pill("feat/x"), Meta.Arrow, Meta.Pill("main"), Meta.Words("3 commits"), Meta.Lines(128, 36)),
        )
        assertEquals("Refresh sessions #128, Open, feat/x into main 3 commits 128 added, 36 removed", h.spoken)
    }
}

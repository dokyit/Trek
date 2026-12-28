package dev.trek.mobile

import android.os.Looper
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.CloneRun
import dev.trek.mobile.model.CloneSource
import dev.trek.mobile.model.Clones
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Cloning a repository onto a computer: what was typed, the messages, and how it ends. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class CloneTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    @Test fun aRepositoryIsReadFromWhatIsTyped() {
        for ((typed, url) in listOf(
            "octo/trail" to "https://github.com/octo/trail.git",
            " octo/trail.git/ " to "https://github.com/octo/trail.git",
            "github.com/octo/trail" to "https://github.com/octo/trail.git",
            "https://github.com/octo/trail/tree/main/docs" to "https://github.com/octo/trail.git",
            "https://github.com/octo/trail?tab=readme" to "https://github.com/octo/trail.git",
            "https://git.example.com/team/deep/trail.git" to "https://git.example.com/team/deep/trail.git",
            "git@example.com:octo/trail.git" to "git@example.com:octo/trail.git",
            "ssh://git@example.com:22/octo/trail" to "ssh://git@example.com:22/octo/trail",
        )) {
            assertEquals(typed, CloneSource(url, "trail"), CloneSource.of(typed))
            assertEquals(typed, "~/trail", CloneSource.of(typed)!!.folder)
        }
        // Nothing the computer would refuse, or git would read as something else.
        for (typed in listOf(
            "", "trail", "../trail", "octo/", "/Users/sam/trail", "~/trail", "file:///trail", "ext::sh -c x", "C:/trail",
            "-u/trail", "octo/tr ail", "https://", "octo/trail\nmore",
        )) assertNull(typed, CloneSource.of(typed))
    }

    @Test fun aFolderIsUnderTheHomeFolderUnlessItSaysWhere() {
        for ((typed, folder) in listOf(
            "code/trail" to "~/code/trail", "~/trail" to "~/trail", "/srv/trail" to "/srv/trail", "C:\\code\\trail" to "C:\\code\\trail", " " to "",
        )) assertEquals(folder, CloneSource.folder(typed))
    }

    @Test fun theFolderOfferedIsNeverAHiddenOne() {
        for ((typed, folder) in listOf(
            "octo/trail" to "~/trail", "octo/.github" to "~/github", "octo/..config.d" to "~/config.d", "octo/..." to "~/repo",
        )) assertEquals(folder, CloneSource.of(typed)?.folder)
    }

    @Test fun gitsPercentIsHowFarItIs() {
        fun fraction(line: String) = CloneRun("trail", "~/trail", line).fraction
        assertEquals(0.42f, fraction("Receiving objects:  42% (10/24), 3.1 MiB")!!, 0.0001f)
        assertEquals(1f, fraction("Resolving deltas: 100% (9/9), done.")!!, 0f)
        assertNull(fraction("Cloning into 'trail'..."))
        assertNull(fraction("%"))
    }

    @Test fun theMessagesAreTheComputers() {
        assertEquals(
            Json.parseToJsonElement("""{"type":"clone_project","id":"4","url":"https://github.com/octo/trail.git","folder":"~/trail","name":"trail"}"""),
            Json.parseToJsonElement(HomeMessage.CloneProject("https://github.com/octo/trail.git", "~/trail", "trail").encode("4")),
        )
        assertEquals(
            ServerMessage.CloneProgress("~/trail", "Receiving objects:  42%"),
            ServerMessage.decode("""{"type":"clone_progress","folder":"~/trail","line":"Receiving objects:  42%"}"""),
        )
        assertEquals("p9", (ServerMessage.decode("""{"type":"ack","re":"4","project_id":"p9"}""") as ServerMessage.Ack).projectId)
        assertNull((ServerMessage.decode("""{"type":"ack","re":"5","thread_id":"t1"}""") as ServerMessage.Ack).projectId)
        assertEquals(
            ServerMessage.Error("4", "clone_failed", "Repository not found."),
            ServerMessage.decode("""{"type":"error","re":"4","code":"clone_failed","message":"Repository not found."}"""),
        )
    }

    // How it goes.

    private val trail = CloneSource.of("octo/trail")!!
    private val waiting = mutableListOf<suspend () -> Unit>()
    private val said = mutableListOf<Pair<String, Boolean>>()
    private var answer: () -> ServerMessage = { ServerMessage.decode("""{"type":"ack","re":"1","project_id":"p9"}""")!! }

    /** Each asking waits in [waiting] until the test lets the computer answer. */
    private fun clones() = Clones({ _, _ -> answer() }, { "Studio" }, { waiting += it }, { text, error -> said += text to error })

    private fun answerNext() = runBlocking { waiting.removeAt(0)() }

    @Test fun aCloneBecomesAProjectThere() {
        val clones = clones()
        clones.start("studio", trail, trail.folder)
        assertTrue(clones.runs.value["studio"]!!.running)
        // One at a time.
        clones.start("studio", CloneSource.of("octo/other")!!, "~/other")
        assertEquals("trail", clones.runs.value["studio"]!!.name)
        assertEquals(1, waiting.size)
        clones.progress("studio", "~/trail", "Receiving objects:  42%")
        clones.progress("studio", "~/other", "Not this one")
        assertEquals("Receiving objects:  42%", clones.runs.value["studio"]!!.line)
        answerNext()
        assertEquals("p9", clones.runs.value["studio"]!!.project)
        assertFalse(clones.runs.value["studio"]!!.running)
        // Its sheet was closed: said in a toast.
        assertEquals(listOf("Cloned trail on Studio" to false), said)
    }

    @Test fun aCloneThatFailsSaysWhatGitSaid() {
        val clones = clones()
        clones.shown("studio", true)
        answer = { throw RequestFailed("Repository not found.", "clone_failed") }
        clones.start("studio", trail, trail.folder)
        answerNext()
        assertEquals("Repository not found.", clones.runs.value["studio"]!!.error)
        // The sheet says it.
        assertTrue(said.isEmpty())
        // Tried again, and the connection went: the computer goes on, so it isn't called a failure.
        answer = { throw RequestFailed("Studio's connection dropped.", RequestFailed.UNSURE) }
        clones.start("studio", trail, trail.folder)
        assertTrue(clones.runs.value["studio"]!!.running)
        answerNext()
        assertTrue(clones.runs.value["studio"]!!.error!!.contains("turns up among its projects"))
    }

    @Test fun anAnswerForAComputerUnpairedSinceChangesNothing() {
        val clones = clones()
        clones.start("studio", trail, trail.folder)
        clones.forget("studio")
        answerNext()
        assertNull(clones.runs.value["studio"])
        assertTrue(said.isEmpty())
        // Paired and asked again: the first one's answer doesn't end the second. (It didn't before the
        // two shared a lock either: an answer landing between the check and the change isn't tested.)
        clones.start("studio", trail, trail.folder)
        clones.forget("studio")
        clones.start("studio", trail, "~/other")
        answerNext()
        assertTrue(clones.runs.value["studio"]!!.running)
        assertTrue(said.isEmpty())
    }

    @Test fun theDemoComputersCloneIsInItsList() {
        val model = AppModel(PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "tests", { "Phone" })
        model.startDemo()
        until { model.ui.value.projects[DemoHost.ID].orEmpty().isNotEmpty() }
        model.clones.start(DemoHost.ID, trail, trail.folder)
        until { model.clones.runs.value[DemoHost.ID]?.line.orEmpty().isNotEmpty() }
        until { model.clones.runs.value[DemoHost.ID]?.project != null }
        until { model.ui.value.projects[DemoHost.ID].orEmpty().any { it.id == model.clones.runs.value[DemoHost.ID]?.project && it.name == "trail" } }
    }

    private fun until(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "It took too long" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
    }
}

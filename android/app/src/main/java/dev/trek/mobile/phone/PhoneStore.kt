package dev.trek.mobile.phone

import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.wireJson
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.UUID
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

/**
 * One thread on this phone: its row, its transcript, and what the provider needs to carry the
 * conversation on. A thread saved by an older build (without the later fields) still reads.
 */
@Serializable
data class PhoneThread(
    val summary: ThreadSummary,
    val items: List<Item> = emptyList(),
    /** The newest item's seq. */
    val seq: Long = 0,
    /** Items made so far (for ids: `i<n>`). */
    val counter: Int = 0,
    /** Each answer's content as the provider sent it, by its round, as JSON: sent back unchanged on the next turn. */
    val raw: Map<String, String> = emptyMap(),
    /** The pictures sent with each message, by item id: file names in the thread's folder. */
    val pictures: Map<String, List<String>> = emptyMap(),
    /** The seq at which the transcript was last cut (undo, retry, rewind): a subscribe from before it gets the whole transcript again. */
    val rewritten: Long = 0,
    /** The tool each tool row stands for (its id, name and input), by item id. */
    val calls: Map<String, PhoneToolCall> = emptyMap(),
    /**
     * Which round of a turn (one answer from the provider) each item came from, by item id: the
     * answer's words, thinking and calls go back together, its `raw` under the round's id.
     */
    val rounds: Map<String, String> = emptyMap(),
    /**
     * The notices that say an answer was stopped by the provider's safety check, by item id: the model
     * is told so in their place.
     */
    val declined: List<String> = emptyList(),
    /** Items the model no longer gets: a stopped turn that had the next one stopped too. */
    val leftOut: List<String> = emptyList(),
)

/**
 * The phone's threads on disk: a folder each, holding `thread.json` and the pictures sent in it.
 * Written whole after each change (they're small).
 */
class PhoneStore(private val root: File) {
    /** Only a plain name is a thread's folder. */
    private fun folder(tid: String) = File(root, tid.also { require(it.isNotEmpty() && it.all { c -> c.isLetterOrDigit() || c == '-' }) })

    fun loadAll(): List<PhoneThread> = root.listFiles().orEmpty().mapNotNull { dir ->
        runCatching { wireJson.decodeFromString<PhoneThread>(File(dir, FILE).readText()) }.getOrNull()
    }

    /** False when it couldn't be written. */
    fun save(thread: PhoneThread): Boolean = write(File(folder(thread.summary.id), FILE), wireJson.encodeToString(thread).toByteArray())

    /** Keeps a picture sent in `tid`, returning its file name. */
    fun keepPicture(p: Picture, tid: String): String? {
        val name = "${UUID.randomUUID()}.${EXTENSIONS[p.mime] ?: "jpg"}"
        return name.takeIf { write(File(folder(tid), name), p.data) }
    }

    fun picture(name: String, tid: String): Picture? = try {
        Picture(File(folder(tid), name).readBytes(), EXTENSIONS.entries.firstOrNull { it.value == name.substringAfterLast('.') }?.key ?: "image/jpeg")
    } catch (_: IOException) { null }

    /** The phone's notes, all in one file beside the threads' folders. */
    private val notesFile = File(root.absoluteFile.parentFile, "PhoneNotes.json")

    fun loadNotes(): List<Note> = runCatching { wireJson.decodeFromString<List<Note>>(notesFile.readText()) }.getOrDefault(emptyList())
    fun saveNotes(notes: List<Note>): Boolean = write(notesFile, wireJson.encodeToString(notes).toByteArray())

    fun delete(tid: String) { folder(tid).deleteRecursively() }

    /** Whole or not at all: a write that's cut short leaves what was there. */
    private fun write(to: File, data: ByteArray): Boolean = try {
        to.parentFile?.mkdirs()
        val tmp = File(to.parentFile, to.name + ".tmp")
        FileOutputStream(tmp).use { it.write(data); it.fd.sync() }
        tmp.renameTo(to)
    } catch (_: IOException) { false }

    private companion object {
        const val FILE = "thread.json"
        val EXTENSIONS = mapOf("image/png" to "png", "image/gif" to "gif", "image/webp" to "webp", "image/jpeg" to "jpg")
    }
}

package dev.trek.mobile.phone

import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Sealer
import java.io.File
import java.io.FileOutputStream
import kotlinx.serialization.encodeToString

/**
 * The phone's own secrets, the counterpart of the iPhone's Keychain items: keys for providers, and
 * the records of sign-ins. One file, sealed with a key that never leaves the Android Keystore, in
 * the folder Android leaves out of backups.
 */
class SealedBox(private val file: File, private val sealer: Sealer, private val now: () -> Long = System::currentTimeMillis) {
    private var held: Map<String, String>? = null
    /** The file is there and can't be opened: set aside before anything is written over it. */
    private var unreadable = false
    /** When it last couldn't be: it isn't tried again for a few seconds, as each try takes a while. */
    private var failedAt: Long? = null

    @Synchronized
    private fun load(): Map<String, String> {
        held?.let { return it }
        if (!file.exists()) return emptyMap<String, String>().also { held = it }
        failedAt?.let { if (now() - it in 0 until RETRY_AFTER) return emptyMap() }
        // The Keystore can stumble: a moment later it opens.
        for (attempt in 0 until 3) {
            runCatching { wireJson.decodeFromString<Map<String, String>>(sealer.open(file.readBytes()).decodeToString()) }
                .onSuccess { held = it; unreadable = false; failedAt = null; return it }
            if (attempt < 2) Thread.sleep(50L * (attempt + 1))
        }
        unreadable = true
        failedAt = now()
        return emptyMap()
    }

    fun read(name: String): String? = load()[name]

    fun names(prefix: String): List<String> = load().keys.filter { it.startsWith(prefix) }.sorted()

    /** Keeps `value` under `name` (null: takes it away). False when it couldn't, and what was there stays. */
    @Synchronized
    fun write(name: String, value: String?): Boolean =
        if (value == null) remove(name) else put(load() + (name to value))

    /** Takes all of `names` away, or, when it can't, none. */
    @Synchronized
    fun remove(vararg names: String): Boolean {
        val now = load()
        return if (names.none { it in now }) !unreadable else put(now - names.toSet())
    }

    private fun put(next: Map<String, String>): Boolean =
        runCatching {
            val tmp = File(file.parentFile, file.name + ".tmp")
            FileOutputStream(tmp).use { out ->
                out.write(sealer.seal(wireJson.encodeToString(next).encodeToByteArray()))
                out.fd.sync()
            }
            if (unreadable) file.renameTo(File(file.parentFile, file.name + ".unreadable"))
            check(tmp.renameTo(file))
            unreadable = false
            failedAt = null
            held = next
        }.isSuccess

    internal inline fun <reified T> readAs(name: String): T? = read(name)?.let { runCatching { wireJson.decodeFromString<T>(it) }.getOrNull() }
    internal inline fun <reified T> writeAs(name: String, value: T): Boolean = write(name, wireJson.encodeToString(value))

    private companion object { const val RETRY_AFTER = 5_000L }
}

/** The user's keys for the providers this phone calls itself. They stay on it: never sent to a paired computer, to Trek, or into a log. */
class PhoneKeys(private val box: SealedBox, private val changed: (String) -> Unit) {
    fun key(provider: String): String? = box.read(PREFIX + provider)?.ifEmpty { null }
    fun has(provider: String): Boolean = key(provider) != null

    /** Saves `key` (trimmed), replacing any; an empty one removes it. False when the phone didn't take it, or it can't be a key. */
    fun save(key: String, provider: String): Boolean {
        if (!sendable(key.trim())) return false
        val done = box.write(PREFIX + provider, key.trim().ifEmpty { null })
        if (done) changed(provider)
        return done
    }

    fun remove(provider: String): Boolean = save("", provider)

    /** Takes the key away, and what the box keeps under `with`, together or not at all. */
    fun remove(provider: String, with: String): Boolean = box.remove(PREFIX + provider, with).also { if (it) changed(provider) }

    /** A renewed token in the place of the one under `name`, telling nobody: it's the same account. */
    fun renew(key: String, name: String): Boolean = sendable(key) && key.isNotEmpty() && box.write(PREFIX + name, key)

    /** The accounts, and servers of the user's own, that have a key. */
    fun names(): Set<String> = box.names(PREFIX).map { it.removePrefix(PREFIX) }.filterTo(mutableSetOf()) { has(it) }

    companion object {
        private const val PREFIX = "key:"

        /** Only plain letters, digits and signs can go in a request: one cut short with "…" or copied over two lines can't. */
        fun sendable(key: String): Boolean = key.all { it in '!'..'~' }
        fun notWhole(noun: String) = "That isn't a whole $noun: it has a character in it that no $noun has. Copy it again."
    }
}

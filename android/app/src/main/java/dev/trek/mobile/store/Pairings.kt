package dev.trek.mobile.store

import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.wireJson
import java.io.File
import java.io.FileOutputStream
import java.util.UUID
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

/** A computer this phone is paired with: where it answers, how it's trusted, and the token. */
@Serializable
data class Pairing(
    val hostId: String,
    val name: String,
    /** Where it answered last: dialled first. */
    val address: String,
    /** Every `host:port` it said it answers on (`routes`), or the code's `alt`. */
    val routes: List<String> = emptyList(),
    /** Addresses it answered at before, newest first, at most [MAX_KNOWN]. */
    val known: List<String> = emptyList(),
    val transport: Transport,
    val token: String,
    val pairedAt: Long = System.currentTimeMillis(),
    /** What it runs ("macos"), once it said. */
    val platform: String? = null,
    /** What its sleep does to Trek there, as it last said: asleep, it can't. */
    val power: dev.trek.mobile.model.HostPower? = null,
) {
    /** Every address to dial, each once: where it answered last first. */
    val candidates: List<String> get() = (listOf(address) + routes + known).distinct()

    companion object {
        const val MAX_KNOWN = 6
    }
}

@Serializable
private data class Stored(val deviceId: String, val pairings: List<Pairing> = emptyList())

/** Seals and opens bytes with a key that never leaves this device. */
interface Sealer {
    fun seal(plain: ByteArray): ByteArray
    fun open(sealed: ByteArray): ByteArray
}

/**
 * The phone's pairings and its device id, as one sealed file in the app's own storage. The file is
 * left out of backups and device transfers (`data_extraction_rules.xml`), and its key lives in the
 * Android Keystore, so a copy of it elsewhere can't be read: the counterpart of the iPhone's
 * `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly` Keychain item.
 */
class PairingStore(private val file: File, private val sealer: Sealer) {
    @Volatile private var cached: Stored? = null

    @Synchronized
    private fun load(): Stored {
        cached?.let { return it }
        // Writing can fail (the Keystore refuses to seal): what's held in memory serves until a later
        // save manages it, rather than the app failing to start.
        if (!file.exists()) return Stored(deviceId = UUID.randomUUID().toString().uppercase()).also { runCatching { write(it) }; cached = it }
        // A Keystore hiccup mustn't cost every pairing: try again before giving up on the file.
        var read: Stored? = null
        for (attempt in 0 until 3) {
            read = runCatching {
                wireJson.decodeFromString<Stored>(sealer.open(file.readBytes()).decodeToString())
            }.getOrNull()
            if (read != null) break
            Thread.sleep(50L * (attempt + 1))
        }
        if (read == null) {
            // Still unreadable (its key is gone): set it aside rather than write over it, and start afresh.
            file.renameTo(File(file.parentFile, file.name + ".unreadable"))
            read = Stored(deviceId = UUID.randomUUID().toString().uppercase())
            runCatching { write(read) }
        }
        cached = read
        return read
    }

    @Synchronized
    private fun write(s: Stored) {
        val tmp = File(file.parentFile, file.name + ".tmp")
        FileOutputStream(tmp).use { out ->
            out.write(sealer.seal(wireJson.encodeToString(s).encodeToByteArray()))
            out.fd.sync()
        }
        if (!tmp.renameTo(file)) {
            file.delete()
            tmp.renameTo(file)
        }
        cached = s
    }

    /** A UUID made once for this install; the Mac knows the phone by it. */
    val deviceId: String get() = load().deviceId

    fun all(): List<Pairing> = load().pairings

    /** Adds a pairing, or replaces the one with the same host id. */
    @Synchronized
    fun save(p: Pairing) {
        val s = load()
        write(s.copy(pairings = s.pairings.filter { it.hostId != p.hostId } + p))
    }

    @Synchronized
    fun update(hostId: String, change: (Pairing) -> Pairing) {
        val s = load()
        write(s.copy(pairings = s.pairings.map { if (it.hostId == hostId) change(it) else it }))
    }

    @Synchronized
    fun remove(hostId: String) {
        val s = load()
        write(s.copy(pairings = s.pairings.filter { it.hostId != hostId }))
    }
}

/** Where it answered (`address`) becomes the one dialled first; the one before it is remembered. */
fun Pairing.answeredAt(at: String, routes: List<String>): Pairing {
    val known = if (at != address) (listOf(address) + known).filter { it != at }.distinct().take(Pairing.MAX_KNOWN) else known
    return copy(address = at, routes = routes.ifEmpty { this.routes }, known = known)
}

// The last rooms list control gave (`GET /api/chat`, Arugula #2120), as it
// came, as the iPhone's RoomsCache.swift: Chat shows it at once and reads
// again behind it, instead of a spinner until control answers. Home and Chat
// each read the list, and each keeps what it got here. It's kept in memory
// and in the app's cache dir, so a launch has it too; signing out forgets it.

package io.arugula.app

import java.io.File

class RoomsCache(private val file: File?) {
    private var text: String? = null

    /** When the list kept was asked for: an answer to an older ask, come in late, doesn't replace a newer one. */
    private var asked: Long? = null
    private var read = false

    /** Keep what an ask made at [asked] was answered. */
    @Synchronized
    fun keep(json: String, asked: Long) {
        this.asked?.let { if (asked < it) return }
        this.asked = asked
        text = json
        read = true
        file?.let { f -> runCatching { File(f.path + ".tmp").also { it.writeText(json) }.renameTo(f) } }
    }

    /** The last list kept, from memory, else from the last launch's. */
    @Synchronized
    fun last(): String? {
        if (!read) {
            read = true
            text = file?.let { runCatching { it.readText() }.getOrNull() }
        }
        return text
    }

    @Synchronized
    fun forget() {
        text = null
        asked = null
        read = true
        file?.delete()
    }

    companion object {
        /** The app's: App points it at its cache dir. */
        var shared = RoomsCache(null)
    }
}

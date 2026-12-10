// The last rooms list control gave (`GET /api/chat`, Arugula #2120), as it
// came, as the iPhone's RoomsCache.swift: Chat shows it at once and reads
// again behind it, instead of a spinner until control answers. Home and Chat
// each read the list, and each keeps what it got here. It's kept by control,
// account and project ([Key]): a list read for one is never shown for
// another, which gets the skeleton until its own is read. It's kept in memory
// and in the app's cache dir, which is never backed up, so a launch has it
// too; signing out forgets it.

package io.arugula.app

import java.io.File

class RoomsCache(private val folder: File?) {
    /** Whose list: the control it came from, the account signed in, and the project open when it was asked for. */
    data class Key(val control: String, val account: String, val project: String) {
        /** Its file's name: the key's bytes in hex, so no id can reach outside the folder. */
        val file: String get() = "$control\n$account\n$project".toByteArray().joinToString("") { "%02x".format(it) } + ".json"
    }

    private val text = mutableMapOf<Key, String?>()

    /** When each list kept was asked for: an answer to an older ask, come in late, doesn't replace a newer one. */
    private val asked = mutableMapOf<Key, Long>()

    /** Keep what an ask for [key] made at [asked] was answered. */
    @Synchronized
    fun keep(json: String, key: Key, asked: Long) {
        this.asked[key]?.let { if (asked < it) return }
        this.asked[key] = asked
        text[key] = json
        folder?.let { dir ->
            runCatching {
                dir.mkdirs()
                val f = File(dir, key.file)
                File(dir, key.file + ".tmp").also { it.writeText(json) }.renameTo(f)
            }
        }
    }

    /** The last list kept for [key], from memory, else from the last launch's; never another key's. */
    @Synchronized
    fun last(key: Key): String? = text.getOrPut(key) { folder?.let { runCatching { File(it, key.file).readText() }.getOrNull() } }

    /** Every account's and project's, at sign out. */
    @Synchronized
    fun forget() {
        text.clear()
        asked.clear()
        folder?.deleteRecursively()
    }

    companion object {
        /** The app's: App points it at its cache dir. */
        var shared = RoomsCache(null)
    }
}

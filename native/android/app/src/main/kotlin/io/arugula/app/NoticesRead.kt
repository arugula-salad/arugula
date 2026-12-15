// The third-party notices the app carries (Arugula #2193), read from the
// files scripts/native-notices writes into assets/notices: the Rust core's
// crates, the Gradle dependencies and the fonts. Notices.kt shows them; the
// iPhone's NoticesRead.swift reads the same files.

package io.arugula.app

/** One package the app links or bundles, and its licence's text. */
data class Notice(val name: String, val version: String, val url: String, val licence: String, val text: String)

object NoticesRead {
    /** The files, in assets/notices. */
    val files = listOf("notices-core.txt", "notices-gradle.txt", "notices-fonts.txt")

    /** Every file's notices, by name; [open] reads one, or null when it's missing. */
    fun load(open: (String) -> String?): List<Notice> =
        files.flatMap { f -> open(f)?.let(::parse).orEmpty() }
            .sortedWith(compareBy({ it.name.lowercase() }, { it.version }))

    /** A file's notices: `## licence`, its packages (`- name\tversion\turl`) and the text they share, each line indented four spaces. */
    fun parse(file: String): List<Notice> {
        val out = mutableListOf<Notice>()
        var licence: String? = null
        val packages = mutableListOf<List<String>>()
        val text = mutableListOf<String>()
        fun flush() {
            val l = licence ?: return
            while (text.lastOrNull() == "") text.removeAt(text.lastIndex)
            val body = text.joinToString("\n")
            for (p in packages) out += Notice(p[0], p.getOrElse(1) { "" }, p.getOrElse(2) { "" }, l, body)
        }
        for (line in file.split("\n")) {
            when {
                line.startsWith("## ") -> {
                    flush()
                    licence = line.removePrefix("## ")
                    packages.clear()
                    text.clear()
                }
                licence == null -> {}
                line.startsWith("- ") && text.isEmpty() -> packages += line.removePrefix("- ").split("\t")
                line.startsWith("    ") -> text += line.substring(4)
                line.isEmpty() && text.isNotEmpty() -> text += ""
            }
        }
        flush()
        return out
    }
}

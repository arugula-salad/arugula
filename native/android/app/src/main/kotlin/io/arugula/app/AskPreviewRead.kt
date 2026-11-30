// An ask's link in a chat message, unfurled (Arugula #1633, the iPhone's
// #1583 and the web's #1581): control reads `/p/{project}/boards/{board}/asks/{ask_…}`
// in a message as an `ask` preview (`GET /api/chat/rooms/{room}/previews?seqs=…`),
// the row's ask as the reader sees it on the board, and once answered its
// receipt. It's answered through the board (`POST /api/boards/{board}/asks/{ask}/answer`),
// as the row and Needs you answer it. No UI and nothing of Android's but
// org.json, so the JVM unit test (src/test/.../AskPreviewReadTest.kt) runs it,
// as the iPhone's AskPreviewRead.swift. The card that draws it is AskCard.kt.

package io.arugula.app

import org.json.JSONObject

/** An ask's link: `…/p/{project}/boards/{board}/asks/{ask_…}`, the web's (web/src/platform/paths.ts), slugs and all. */
data class AskLink(val project: String, val board: String, val ask: String) {
    companion object {
        private val re = Regex("""^https?://[^/?#]+/p/([^/?#]+)/boards/([^/?#]+)/asks/(ask_[^/?#]+)/?(?:[?#].*)?$""")

        /** The id before a slug: `prj_1-arugula` is `prj_1`. */
        private fun id(s: String) = s.substringBefore('-')

        fun of(url: String): AskLink? {
            val m = re.find(url) ?: return null
            val project = id(m.groupValues[1])
            val board = id(m.groupValues[2])
            if (!(project.startsWith("prj_") || project == "personal") || !board.startsWith("brd_")) return null
            return AskLink(project, board, m.groupValues[3])
        }

        /** Whether a message's text may hold one: only those are asked about. */
        fun mayBeIn(text: String) = text.contains("/asks/ask_")
    }
}

/** One `ask` card of `GET /api/chat/rooms/{room}/previews`. */
data class AskPreview(
    val url: String, val board: String, val boardTitle: String, val issue: Int?, val ask: Ask, val answered: Answered?,
) {
    data class Ask(
        val id: String, val question: String, val options: List<String>, val recommend: String?, val why: String?,
        val whoName: String?, val mine: Boolean, val canAnswer: Boolean, val askedBy: String?,
    )

    data class Answered(val answer: String, val answeredBy: String, val answeredAt: Long)

    /** Its options, the recommended one first (the web's `askNeed`). */
    val options: List<String>
        get() {
            val r = ask.recommend ?: return ask.options
            return if (r in ask.options) listOf(r) + ask.options.filter { it != r } else ask.options
        }

    /** Who it's for, as Needs you says it. */
    val forWhom: String get() = if (ask.mine) "you" else ask.whoName?.takeIf { it.isNotEmpty() } ?: "someone"

    /** The reader can answer it here: it's open and theirs to answer. */
    val answerable: Boolean get() = answered == null && ask.canAnswer

    /** The line under the question: who it's for, its row's issue, who asked. */
    val line: String
        get() = listOfNotNull("for $forWhom", issue?.let { "#$it" }, ask.askedBy?.takeIf { it.isNotEmpty() }?.let { "asked by $it" }).joinToString(" · ")

    /** Answered: what and by whom, as the web's receipt says it. */
    val receipt: String? get() = answered?.let { "${it.answer} by ${it.answeredBy}" }

    /** The board's answer call for a pick ([option]) or the reader's own words ([text]), the body the row and Needs you send. */
    fun answer(option: String? = null, text: String? = null): Pair<String, JSONObject> {
        val body = if (option != null) JSONObject().put("option", option) else JSONObject().put("text", text.orEmpty())
        return "/api/boards/$board/asks/${ask.id}/answer" to body
    }

    companion object {
        private fun JSONObject.text(key: String): String? = if (!has(key) || isNull(key)) null else getString(key)

        /** One preview card: null unless it's an ask's. */
        fun of(o: JSONObject): AskPreview? {
            if (o.optString("kind") != "ask") return null
            val a = o.getJSONObject("ask")
            return AskPreview(
                o.getString("url"), o.getString("board"), o.optString("board_title"), o.int("issue"),
                Ask(
                    a.getString("id"), a.getString("question"), a.optJSONArray("options").strings(), a.text("recommend"), a.text("why"),
                    a.text("who_name"), a.optBoolean("mine"), a.optBoolean("can_answer"), a.text("asked_by"),
                ),
                o.obj("answered")?.let { Answered(it.getString("answer"), it.getString("answered_by"), it.getLong("answered_at")) },
            )
        }
    }
}

/** `GET /api/chat/rooms/{room}/previews?seqs=…`'s `ask` cards, by message: a card of another kind, or one that doesn't read, is skipped, never a failure. */
fun askPreviews(page: JSONObject): Map<Long, List<AskPreview>> {
    val previews = page.optJSONObject("previews") ?: return emptyMap()
    val out = mutableMapOf<Long, List<AskPreview>>()
    for (seq in previews.keys()) {
        val n = seq.toLongOrNull() ?: continue
        val asks = previews.optJSONArray(seq).objects().mapNotNull { runCatching { AskPreview.of(it) }.getOrNull() }
        if (asks.isNotEmpty()) out[n] = asks
    }
    return out
}

/** The previews to ask for: messages that may hold an ask's link, 50 to a call as the web asks. */
fun askPreviewPaths(room: String, seqs: List<Long>): List<String> =
    seqs.chunked(50).map { "/api/chat/rooms/$room/previews?seqs=" + it.joinToString(",") }

/** The row an ask is on, in `GET /api/boards/{board}`: open on it, or kept in its history (`asked`) once answered. */
fun askRow(board: JSONObject, ask: String): String? =
    board.optJSONArray("zones").objects().flatMap { it.optJSONArray("rows").objects() }.firstOrNull { r ->
        r.obj("ask")?.str("id") == ask || r.optJSONArray("asked").objects().any { it.str("id") == ask }
    }?.str("id")

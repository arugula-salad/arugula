// What an approval card reads from control (`GET /api/chat/rooms/{room}/asks/{seq}`,
// Arugula #1599) and how it says its state, as the iPhone's ProposalRead.swift:
// no UI and nothing of Android's but org.json, so the JVM unit test
// (src/test/.../ProposalReadTest.kt) runs it. The card that draws it is
// ProposalCard.kt.

package io.arugula.app

import org.json.JSONObject

/** `GET /api/chat/rooms/{room}/asks/{seq}`, as much of it as the card draws. */
data class ProposalRead(
    val room: String, val seq: Long, val askerName: String?, val open: Boolean, val mine: Boolean, val proposal: Proposal?,
) {
    data class Issue(val number: Int, val title: String)

    data class Proposal(
        val id: String, val action: String, val issue: Issue?, val repo: String?, val why: String?, val state: String,
        val answeredByName: String?, val outcome: String?,
    ) {
        /** Its state in one word: waiting, approved, denied, failed or withdrawn (control's `cancelled`). */
        val word: String
            get() = when (state) {
                "open" -> "waiting"
                "cancelled", "withdrawn", "superseded" -> "withdrawn"
                else -> state
            }

        /** What answering it did, in a line, as the web says it. */
        val line: String
            get() {
                val who = answeredByName ?: "Someone"
                return when (word) {
                    "denied" -> "$who denied it."
                    "failed" -> "$who approved it, and it failed: ${outcome ?: "no reason given"}"
                    "withdrawn" -> "Its agent withdrew it."
                    "waiting" -> "Waiting for an answer."
                    else -> "$who approved: ${outcome ?: "done"}"
                }
            }

        /** What it asks for, as its heading says it. */
        val what: String
            get() = when (action) {
                "close" -> "stop sessions"
                "run_board" -> "lead a board"
                "todo" -> "to do"
                "dismiss_asks" -> "dismiss asks"
                else -> "start an agent"
            }
    }

    companion object {
        private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)

        fun of(o: JSONObject) = ProposalRead(
            o.getString("room"), o.getLong("seq"), o.text("asker_name"), o.getBoolean("open"), o.getBoolean("mine"),
            if (o.isNull("proposal")) null else proposal(o.getJSONObject("proposal")),
        )

        fun proposal(p: JSONObject) = Proposal(
            p.getString("id"), p.getString("action"),
            if (p.isNull("issue")) null else p.getJSONObject("issue").let { Issue(it.getInt("number"), it.getString("title")) },
            p.text("repo"), p.text("why"), p.getString("state"), p.text("answered_by_name"), p.text("outcome"),
        )
    }
}

/** An agent's approval card in a chat room: the platform's message `ask:prp_…`, no author. */
val ChatMessage.isProposal get() = author == null && via.orEmpty().startsWith("ask:prp_")

/** The page where a card can be answered, on the web: the room at its message. Null where control's address or the project isn't known. */
fun cardPage(base: String?, room: String, seq: Long, project: String?): String? {
    if (base.isNullOrEmpty() || project.isNullOrEmpty()) return null
    return "${base.trimEnd('/')}/p/$project/chat/$room?msg=$seq"
}

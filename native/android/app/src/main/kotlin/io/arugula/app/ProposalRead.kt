// What an approval card reads from control (`GET /api/chat/rooms/{room}/asks/{seq}`,
// Arugula #1599) and how it says its state, as the iPhone's ProposalRead.swift:
// no UI and nothing of Android's but org.json, so the JVM unit test
// (src/test/.../ProposalReadTest.kt) runs it. The card that draws it is
// ProposalCard.kt.

package io.arugula.app

import org.json.JSONArray
import org.json.JSONObject

/** `GET /api/chat/rooms/{room}/asks/{seq}`, as much of it as the card draws. */
data class ProposalRead(
    val room: String, val seq: Long, val askerName: String?, val open: Boolean, val mine: Boolean, val proposal: Proposal?,
) {
    data class Issue(val number: Int, val title: String)

    data class Machine(val id: String, val name: String)

    /** One line of a run_board card: dim or bad as the web's `session-card-line` is. */
    data class RunLine(val text: String, val tone: Tone = Tone.Plain) {
        enum class Tone { Plain, Dim, Bad }
    }

    /** A run_board card's grant (Arugula #1862): the board, its lead and where it runs. */
    data class Run(
        val board: String, val boardTitle: String, val leadMachine: Machine, val session: String?, val replaces: String?,
        val machines: List<Machine>, val cap: Int, val lapseDays: Int?, val repo: String?,
        /** What each machine said: its clone, or null for none. A machine not here couldn't be asked. */
        val checkouts: Map<String, String?>,
    ) {
        /** What it asks for, a line each, as the web's `RunLines` and the iPhone's ProposalRead.swift say it. */
        val lines: List<RunLine>
            get() {
                val lead = leadMachine
                val without = if (repo != null) machines.filter { it.id != lead.id && checkouts.containsKey(it.id) && checkouts[it.id] == null } else emptyList()
                val unasked = if (repo != null) machines.filter { !checkouts.containsKey(it.id) } else emptyList()
                val out = mutableListOf(RunLine("Lead ${boardTitle.ifEmpty { board }}"))
                out += when {
                    session != null -> RunLine("Lead: $session on ${lead.name}")
                    repo == null || !checkouts.containsKey(lead.id) -> RunLine("Lead: a new session on ${lead.name}")
                    checkouts[lead.id] == null -> RunLine("Lead: a new session on ${lead.name} · no clone of $repo there, so it won't start", RunLine.Tone.Bad)
                    else -> RunLine("Lead: a new session on ${lead.name} · in ${checkouts[lead.id]}")
                }
                replaces?.let { out += RunLine("Instead of $it, whose schedules move over", RunLine.Tone.Dim) }
                out += RunLine("Issue agents on ${machines.joinToString(", ") { it.name }} · up to $cap at once")
                if (without.isNotEmpty()) out += RunLine("No clone of $repo on ${without.joinToString(", ") { it.name }}: no issue agent starts there", RunLine.Tone.Bad)
                if (unasked.isNotEmpty()) out += RunLine("Couldn't ask ${unasked.joinToString(", ") { it.name }} for a clone of $repo")
                val days = lapseDays ?: 0
                out += RunLine(if (days == 0) "Until the board closes" else if (days == 1) "For 1 day, or until the board closes" else "For $days days, or until the board closes")
                return out
            }
    }

    data class Proposal(
        val id: String, val action: String, val issue: Issue?, val repo: String?, val why: String?, val state: String,
        val answeredByName: String?, val outcome: String?, val run: Run? = null,
        /** A start's prompt, Markdown: what the new session is told (Arugula #1885). */
        val prompt: String? = null,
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

        /** An open start's word that its agent has no browser (Arugula #2354: no Claude in Chrome, #1854), as the web's card says it. */
        val noBrowser: String?
            get() = if (word == "waiting" && action !in listOf("close", "run_board", "todo", "dismiss_asks", "guided_findings")) ProposalRead.NO_BROWSER else null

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
        const val NO_BROWSER = "No browser: it can't use your Chrome, so it hands any browser steps to you."

        private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)

        fun of(o: JSONObject) = ProposalRead(
            o.getString("room"), o.getLong("seq"), o.text("asker_name"), o.getBoolean("open"), o.getBoolean("mine"),
            if (o.isNull("proposal")) null else proposal(o.getJSONObject("proposal")),
        )

        fun proposal(p: JSONObject) = Proposal(
            p.getString("id"), p.getString("action"),
            if (p.isNull("issue")) null else p.getJSONObject("issue").let { Issue(it.getInt("number"), it.getString("title")) },
            p.text("repo"), p.text("why"), p.getString("state"), p.text("answered_by_name"), p.text("outcome"),
            p.optJSONObject("run")?.let(::runOf), p.optText("prompt")?.takeIf { it.isNotBlank() },
        )

        private fun machine(m: JSONObject) = Machine(m.getString("id"), m.getString("name"))

        private fun <T> JSONArray?.each(f: (JSONObject) -> T): List<T> = if (this == null) emptyList() else (0 until length()).map { f(getJSONObject(it)) }

        fun runOf(r: JSONObject) = Run(
            r.getString("board"), r.optString("board_title"), machine(r.getJSONObject("lead_machine")),
            r.optText("session"), r.optText("replaces"), r.optJSONArray("machines").each(::machine), r.getInt("cap"),
            if (r.isNull("lapse_days")) null else r.getInt("lapse_days"), r.optText("repo"),
            r.optJSONArray("checkouts").each { it.getString("machine") to it.optText("repo") }.toMap(),
        )

        /** A key control may leave out, or send as null. */
        private fun JSONObject.optText(key: String): String? = if (has(key) && !isNull(key)) getString(key) else null
    }
}

/**
 * How a start's prompt shows on a phone (Arugula #1885), as the iPhone's
 * PromptFold: folded under its Why at first; opened, in a box of about
 * [LINES] lines that scrolls when it's longer, with Show all; then all of it.
 */
enum class PromptFold {
    Folded, Capped, All;

    /** Its button's words. */
    val label: String
        get() = when (this) {
            Folded -> "Show prompt"
            Capped -> "Show all"
            All -> "Hide prompt"
        }

    /** What its button makes it, for [text]. */
    fun next(text: String): PromptFold = when (this) {
        Folded -> if (lines(text) > LINES) Capped else All
        Capped -> All
        All -> Folded
    }

    companion object {
        /** The box's height, in lines. */
        const val LINES = 12

        /** [text]'s lines as a phone's card wraps them, at about [width] characters. */
        fun lines(text: String, width: Int = 40): Int = text.split('\n').sumOf { maxOf(1, (it.length + width - 1) / width) }
    }
}

/** An agent's approval card in a chat room: the platform's message `ask:prp_…`, no author. */
val ChatMessage.isProposal get() = author == null && via.orEmpty().startsWith("ask:prp_")

/** The page where a card can be answered, on the web: the room at its message. Null where control's address or the project isn't known. */
fun cardPage(base: String?, room: String, seq: Long, project: String?): String? {
    if (base.isNullOrEmpty() || project.isNullOrEmpty()) return null
    return "${base.trimEnd('/')}/p/$project/chat/$room?msg=$seq"
}

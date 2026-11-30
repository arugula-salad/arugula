package io.arugula.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** A ticket on the Board level (Arugula #1636): its word and its PR line, as the iPhone's TicketCard says them. */
class BoardLevelTest {
    private fun row(
        lane: String = "lane_next", ask: BoardDetail.Ask? = null, live: BoardDetail.Live? = null,
        attachments: List<BoardDetail.Attachment> = emptyList(),
    ) = BoardDetail.Row("row_1", null, null, lane, live, null, ask, attachments, emptyList(), null)

    private fun ask(mine: Boolean, who: String? = null, whoName: String? = null) =
        BoardDetail.Ask("ask_1", "Which?", emptyList(), mine, true, null, null, who, whoName)

    private fun pr(state: String?, number: Int? = 12) = BoardDetail.Live("pr", number, "Fix it", state, "acme/app")

    @Test
    fun aTicketsWordFollowsItsAskThenItsLane() {
        assertEquals("asks you" to Tone.ACCENT, row(ask = ask(mine = true)).word(emptyList()))
        assertEquals("asks Sam" to Tone.INFO, row(ask = ask(mine = false, who = "acc_1", whoName = "Sam")).word(emptyList()))
        assertEquals("working" to Tone.WARN, row("lane_doing").word(emptyList()))
        assertEquals("in review" to Tone.INFO, row("lane_review").word(emptyList()))
        assertEquals("next" to Tone.MUTED, row().word(emptyList()))
    }

    @Test
    fun itsPrLineIsItsOwnElseTheFirstAttachedAsWork() {
        assertEquals("PR #12 · checks failing", row(live = pr("checks_failed")).prLine)
        assertEquals("PR #12 · merged", row(live = pr("merged")).prLine)
        val issue = BoardDetail.Live("native", 4, "An issue", "open", null)
        val work = BoardDetail.Attachment("work", BoardDetail.Pointer("pr", null, null, null, null), false, pr("checks_running", 30))
        assertEquals("PR #30 · checks running", row(live = issue, attachments = listOf(work)).prLine)
        assertNull(row(live = issue, attachments = listOf(work.copy(released = true))).prLine)
        assertEquals("A PR", row(live = pr(null, null)).prLine)
    }
}

package io.arugula.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * An ask's link unfurled in chat (Arugula #1633): control's `ask` preview read
 * as the card draws it, the board's answer call it sends, and the link's row.
 * The recorded previews are the iPhone's (PushTests/ask.swift, #1583), as
 * cloud's chat_previews_tests and the web's e2e (#1581) have them.
 */
class AskPreviewReadTest {
    private val openPreviews = """
        {"previews":{"7":[
          {"kind":"web","url":"https://example.com","site":"example.com","title":"x","description":"","image":null},
          {"kind":"ask","url":"https://app.arugula.io/p/prj_1-arugula/boards/brd_9-launch/asks/ask_1","board":"brd_9","board_title":"Launch","issue":1448,
           "ask":{"id":"ask_1","who":"acc_sam","who_name":"Sam","question":"Ship it?","options":["No","Yes"],"recommend":"Yes","why":"it's green",
                  "asked_by":"claude@dust","created_at":1795845007949,"mine":true,"can_answer":true,"raised":false,
                  "link":"https://app.arugula.io/p/prj_1-arugula/boards/brd_9-launch/asks/ask_1"},
           "answered":null}],
         "8":[{"kind":"board","url":"https://app.arugula.io/p/prj_1/boards/brd_9","board":"brd_9","title":"Launch"}]},
         "web":true}
    """

    private val answeredPreviews = """
        {"previews":{"7":[
          {"kind":"ask","url":"https://app.arugula.io/p/prj_1/boards/brd_9/asks/ask_1","board":"brd_9","board_title":"Launch","issue":null,
           "ask":{"id":"ask_1","who":"acc_sam","who_name":"Sam","question":"Ship it?","options":["No","Yes"],"recommend":"Yes","why":null,
                  "asked_by":"claude@dust","created_at":1795845007949,"mine":false,"can_answer":false},
           "answered":{"id":"ask_1","question":"Ship it?","answer":"Yes","asked_by":"claude@dust","answered_by":"sam","answered_at":1795846000000}}]},
         "web":true}
    """

    private fun open() = askPreviews(JSONObject(openPreviews))
    private fun answered() = askPreviews(JSONObject(answeredPreviews))[7L]!!.single()

    @Test
    fun onlyTheAskCardsAreKeptByMessage() {
        val got = open()
        assertEquals(setOf(7L), got.keys)
        assertEquals(1, got[7L]?.size)
    }

    @Test
    fun anAskPreviewDecodesAsControlSendsIt() {
        val a = open()[7L]!!.single()
        assertEquals("brd_9", a.board)
        assertEquals("Launch", a.boardTitle)
        assertEquals(1448, a.issue)
        assertEquals("it's green", a.ask.why)
        assertEquals("Ship it?", a.ask.question)
    }

    @Test
    fun theRecommendedOptionComesFirst() {
        assertEquals(listOf("Yes", "No"), open()[7L]!!.single().options)
    }

    @Test
    fun openAndTheReadersIsAnswerable() {
        val a = open()[7L]!!.single()
        assertTrue(a.answerable)
        assertNull(a.receipt)
        assertEquals("for you · #1448 · asked by claude@dust", a.line)
    }

    @Test
    fun aPickAnswersThroughTheBoardAsOption() {
        val (path, body) = open()[7L]!!.single().answer(option = "Yes")
        assertEquals("/api/boards/brd_9/asks/ask_1/answer", path)
        assertEquals("Yes", body.getString("option"))
        assertFalse(body.has("text"))
    }

    @Test
    fun wordsAnswerAsText() {
        val (path, body) = open()[7L]!!.single().answer(text = "Later")
        assertEquals("/api/boards/brd_9/asks/ask_1/answer", path)
        assertEquals("Later", body.getString("text"))
        assertFalse(body.has("option"))
    }

    @Test
    fun answeredHasTheReceiptWhenAndNoButtons() {
        val a = answered()
        assertFalse(a.answerable)
        assertEquals("Yes by sam", a.receipt)
        assertEquals(1795846000000L, a.answered?.answeredAt)
        assertNull(a.ask.why)
    }

    @Test
    fun forSomeoneElseWithNoIssue() {
        assertEquals("for Sam · asked by claude@dust", answered().line)
    }

    @Test
    fun noPreviewsIsNone() {
        assertTrue(askPreviews(JSONObject("""{"previews":{},"web":false}""")).isEmpty())
        assertTrue(askPreviews(JSONObject("{}")).isEmpty())
    }

    @Test
    fun anAskThatDoesntReadIsSkippedNotAFailure() {
        val page = JSONObject("""{"previews":{"3":[{"kind":"ask","url":"u","board":"brd_9"}]}}""")
        assertTrue(askPreviews(page).isEmpty())
    }

    @Test
    fun anAsksLinkReadsSlugsAndAll() {
        val slugged = AskLink.of("https://app.arugula.io/p/prj_1-arugula/boards/brd_9-launch/asks/ask_1")
        assertEquals(AskLink("prj_1", "brd_9", "ask_1"), slugged)
        assertEquals(slugged, AskLink.of("https://app.arugula.io/p/prj_1/boards/brd_9/asks/ask_1"))
        assertEquals(AskLink("personal", "brd_9", "ask_1"), AskLink.of("http://localhost:7683/p/personal/boards/brd_9/asks/ask_1?x=1"))
    }

    @Test
    fun aBoardsLinkIsntAnAsks() {
        assertNull(AskLink.of("https://app.arugula.io/p/prj_1/boards/brd_9"))
        assertNull(AskLink.of("https://app.arugula.io/p/prj_1/boards/xyz/asks/ask_1"))
        assertNull(AskLink.of("arugula://p/prj_1/boards/brd_9/asks/ask_1"))
    }

    @Test
    fun onlyMessagesThatMayHoldOneAreAskedAbout() {
        assertTrue(AskLink.mayBeIn("Sam, this one's yours: https://app.arugula.io/p/prj_1/boards/brd_9/asks/ask_1"))
        assertFalse(AskLink.mayBeIn("see https://example.com"))
    }

    @Test
    fun previewsAreAskedFor50MessagesAtATime() {
        val paths = askPreviewPaths("ob_1", (1L..51L).toList())
        assertEquals(2, paths.size)
        assertEquals("/api/chat/rooms/ob_1/previews?seqs=" + (1..50).joinToString(","), paths[0])
        assertEquals("/api/chat/rooms/ob_1/previews?seqs=51", paths[1])
        assertTrue(askPreviewPaths("ob_1", emptyList()).isEmpty())
    }

    @Test
    fun itsRowIsOpenOnItOrInItsHistoryOnceAnswered() {
        val board = JSONObject(
            """{"board":{"title":"Launch"},"zones":[{"id":"next","title":"Next","rows":[{"id":"row_1","ask":{"id":"ask_2","question":"?"}}]},
             {"id":"done","title":"Done","rows":[{"id":"row_2","asked":[{"id":"ask_1","question":"Ship it?","answer":"Yes"}]}]}]}""",
        )
        assertEquals("row_1", askRow(board, "ask_2"))
        assertEquals("row_2", askRow(board, "ask_1"))
        assertNull(askRow(board, "ask_3"))
    }
}

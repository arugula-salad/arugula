package io.arugula.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** An approval card's state in a word and a line (Arugula #1599), as the web says it, and the page it links to: the iPhone's PushTests/proposal.swift. */
class ProposalReadTest {
    private fun proposal(state: String, by: String? = "Sam", outcome: String? = null) = ProposalRead.proposal(
        JSONObject().put("id", "prp_1").put("action", "start").put("state", state).put("why", "x")
            .put("answered_by_name", by ?: JSONObject.NULL).put("outcome", outcome ?: JSONObject.NULL),
    )

    @Test
    fun aCardAsControlSendsItDecodes() {
        val read = ProposalRead.of(
            JSONObject(
                """{"room":"dm_cos","seq":2,"parent":null,"kind":"proposal","asker":"a","asker_name":"Sam","question":"","choices":["Approve","Deny"],
                 "open":true,"mine":true,"session":null,"proposal":{"id":"prp_1","action":"start","by_session":"ses_1","issue":{"id":"iss_1","number":12,"title":"Fix it"},
                 "repo":"acme/app","prompt":null,"sessions":[],"why":"w","state":"open","answered_by_name":null,"outcome":null,"started":null}}""",
            ),
        )
        assertTrue(read.open && read.mine)
        assertEquals(2L, read.seq)
        assertEquals(12, read.proposal?.issue?.number)
        assertEquals("acme/app", read.proposal?.repo)
        assertNull(read.proposal?.outcome)
        assertEquals("waiting", read.proposal?.word)
    }

    @Test
    fun aCardWithNoProposalDecodesToNone() {
        val read = ProposalRead.of(JSONObject("""{"room":"r","seq":1,"asker_name":null,"open":false,"mine":false,"proposal":null}"""))
        assertNull(read.proposal)
    }

    @Test
    fun approvedReadsApprovedWithWhoAndWhatItDid() {
        val p = proposal("approved", outcome = "Started a session on #12.")
        assertEquals("approved", p.word)
        assertEquals("Sam approved: Started a session on #12.", p.line)
    }

    @Test
    fun deniedReadsDenied() {
        assertEquals("denied", proposal("denied").word)
        assertEquals("Sam denied it.", proposal("denied").line)
    }

    @Test
    fun failedSaysWhy() {
        assertEquals("failed", proposal("failed", outcome = "no box").word)
        assertEquals("Sam approved it, and it failed: no box", proposal("failed", outcome = "no box").line)
    }

    @Test
    fun aCancelledCardReadsWithdrawnNeverApproved() {
        for (gone in listOf("cancelled", "withdrawn", "superseded")) {
            val p = proposal(gone, by = null)
            assertEquals("$gone is withdrawn", "withdrawn", p.word)
            assertEquals("Its agent withdrew it.", p.line)
        }
    }

    @Test
    fun anOpenCardWaits() {
        assertEquals("Waiting for an answer.", proposal("open").line)
    }

    @Test
    fun aCardLinksToItsPageOnTheWeb() {
        assertEquals("https://c.example/p/t/chat/dm_cos?msg=2", cardPage("https://c.example", "dm_cos", 2, "t"))
        assertEquals("https://c.example/p/t/chat/dm_cos?msg=2", cardPage("https://c.example/", "dm_cos", 2, "t"))
        assertNull(cardPage(null, "dm_cos", 2, "t"))
        assertNull(cardPage("https://c.example", "dm_cos", 2, null))
    }

    @Test
    fun aRunBoardCardNamesTheBoardTheLeadAndItsMachine() {
        val read = ProposalRead.of(
            JSONObject(
                """{"room":"dm_cos","seq":3,"asker_name":"Sam","open":true,"mine":true,"proposal":{"id":"prp_2","action":"run_board","why":"w","state":"open",
                 "answered_by_name":null,"outcome":null,"run":{"board":"brd_1","board_title":"Launch","lead_machine":{"id":"m1","name":"dust"},
                 "machines":[{"id":"m1","name":"dust"},{"id":"m2","name":"ash"},{"id":"m3","name":"oak"}],"cap":3,"repo":"acme/app",
                 "checkouts":[{"machine":"m1","repo":"acme/app"},{"machine":"m2"}]}}}""",
            ),
        )
        val lines = read.proposal!!.run!!.lines
        assertEquals(
            listOf(
                "Lead Launch",
                "Lead: a new session on dust · in acme/app",
                "Issue agents on dust, ash, oak · up to 3 at once",
                "No clone of acme/app on ash: no issue agent starts there",
                "Couldn't ask oak for a clone of acme/app",
                "Until the board closes",
            ),
            lines.map { it.text },
        )
        assertEquals(ProposalRead.RunLine.Tone.Bad, lines[3].tone)
    }

    @Test
    fun aRunningSessionLeadsReplacingTheOldLead() {
        val run = ProposalRead.runOf(
            JSONObject(
                """{"board":"brd_1","board_title":"","lead_machine":{"id":"m1","name":"dust"},"session":"cos","replaces":"old on ash",
                 "machines":[{"id":"m1","name":"dust"}],"cap":1,"lapse_days":7,"checkouts":[]}""",
            ),
        )
        assertEquals(
            listOf("Lead brd_1", "Lead: cos on dust", "Instead of old on ash, whose schedules move over", "Issue agents on dust · up to 1 at once", "For 7 days, or until the board closes"),
            run.lines.map { it.text },
        )
    }

    @Test
    fun noCloneOnTheLeadsMachineSaysItWontStart() {
        val run = ProposalRead.runOf(
            JSONObject(
                """{"board":"b","board_title":"B","lead_machine":{"id":"m1","name":"dust"},"machines":[{"id":"m1","name":"dust"}],"cap":2,"lapse_days":1,
                 "repo":"acme/app","checkouts":[{"machine":"m1","repo":null}]}""",
            ),
        )
        assertEquals(ProposalRead.RunLine("Lead: a new session on dust · no clone of acme/app there, so it won't start", ProposalRead.RunLine.Tone.Bad), run.lines[1])
        assertEquals("For 1 day, or until the board closes", run.lines.last().text)
    }

    @Test
    fun aStartCardHasNoRunLines() {
        assertNull(proposal("open").run)
    }

    private fun message(author: String?, via: String?) = ChatMessage(1, 0, author, "", "", null, false, false, null, via, emptyList(), emptyList())

    @Test
    fun onlyThePlatformsAskMessageIsACard() {
        assertTrue(message(null, "ask:prp_1").isProposal)
        assertFalse(message("acct", "ask:prp_1").isProposal)
        assertFalse(message(null, "ask:ses_1").isProposal)
        assertFalse(message(null, null).isProposal)
    }

    /** A ~2k-character Markdown prompt, as the chief of staff writes one. */
    private val longPrompt = "**Goal:** fix the installer.\n\n" + (1..20).joinToString("\n") { "$it. Read `crates/mux/src/pane.rs` and say what the **${it}th** check covers, then move on." }

    @Test
    fun aStartsPromptDecodesAndAnEmptyOneIsNone() {
        fun start(prompt: Any) = ProposalRead.proposal(JSONObject().put("id", "prp_1").put("action", "start").put("state", "open").put("why", "w").put("prompt", prompt))
        assertEquals(longPrompt, start(longPrompt).prompt)
        assertNull(start(JSONObject.NULL).prompt)
        assertNull(start(" ").prompt)
        assertNull(proposal("open").prompt)
    }

    @Test
    fun aLongPromptIsFoldedThenCappedThenAll() {
        assertTrue(longPrompt.length > 1500)
        assertTrue(PromptFold.lines(longPrompt) > PromptFold.LINES)
        assertEquals("Show prompt", PromptFold.Folded.label)
        val opened = PromptFold.Folded.next(longPrompt)
        assertEquals(PromptFold.Capped, opened)
        assertEquals("Show all", opened.label)
        val all = opened.next(longPrompt)
        assertEquals(PromptFold.All, all)
        assertEquals("Hide prompt", all.label)
        assertEquals(PromptFold.Folded, all.next(longPrompt))
    }

    @Test
    fun aShortPromptOpensWhole() {
        assertEquals(PromptFold.All, PromptFold.Folded.next("Fix it with `just fix`."))
        // A long line counts the lines it wraps to.
        assertEquals(3, PromptFold.lines("x".repeat(81)))
    }

    @Test
    fun anOpenStartSaysItsAgentHasNoBrowser() {
        assertEquals(ProposalRead.NO_BROWSER, proposal("open").noBrowser)
        assertNull(proposal("approved").noBrowser)
        val close = ProposalRead.proposal(JSONObject().put("id", "prp_2").put("action", "close").put("state", "open"))
        assertNull(close.noBrowser)
    }
}

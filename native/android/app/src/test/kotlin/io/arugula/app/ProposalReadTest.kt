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

    private fun message(author: String?, via: String?) = ChatMessage(1, 0, author, "", "", null, false, false, null, via, emptyList(), emptyList())

    @Test
    fun onlyThePlatformsAskMessageIsACard() {
        assertTrue(message(null, "ask:prp_1").isProposal)
        assertFalse(message("acct", "ask:prp_1").isProposal)
        assertFalse(message(null, "ask:ses_1").isProposal)
        assertFalse(message(null, null).isProposal)
    }
}

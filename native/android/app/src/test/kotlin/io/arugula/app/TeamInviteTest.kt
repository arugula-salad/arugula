package io.arugula.app

import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Invites to a team in Needs you (Arugula #2100): `GET /api/teams`' `invited` read, the web's words and expiry, and where Join and Decline go. */
class TeamInviteTest {
    private val teams = JSONObject(
        """{"teams":[{"team":"tm_1","name":"Mine"}],"asked":[],
           "invited":[
             {"id":"tpi_1","team":"tm_2","name":"Acme","role":"editor","by_name":"Sam","expires":1700604800000,"new":true},
             {"id":"tpi_2","team":"tm_3","name":"Labs","role":"viewer","by_name":"","expires":1700000000000},
             {"id":"tpi_3","name":"No team"}
           ]}""",
    )
    private val now = 1_700_000_000_000L

    @Test
    fun invitedIsReadAndOneItCantReadIsLeftOut() {
        val read = TeamInvite.read(teams)
        assertEquals(listOf("tpi_1", "tpi_2"), read.map { it.id })
        assertEquals(TeamInvite("tpi_1", "tm_2", "Acme", "editor", "Sam", 1700604800000), read[0])
        assertTrue(TeamInvite.read(JSONObject("""{"teams":[]}""")).isEmpty())
    }

    @Test
    fun itSaysWhatTheWebSays() {
        val (acme, labs) = TeamInvite.read(teams)
        assertEquals("Join Acme", acme.title)
        assertEquals("Sam invited you to Acme as an editor.", acme.line)
        assertEquals("An owner invited you to Labs as a viewer.", labs.line)
        assertEquals("expires in 7 days", acme.expiresIn(now))
        assertEquals("expires in 1 min", labs.expiresIn(now))
        assertEquals("expires in 5 h", labs.copy(expires = now + 5 * 3_600_000).expiresIn(now))
    }

    @Test
    fun joinAcceptsAndDeclineDeclines() = runBlocking {
        val (acme, labs) = TeamInvite.read(teams)
        val posted = mutableListOf<String>()
        assertEquals("Joined Acme", acme.answer(true) { posted += it })
        assertEquals("Declined", labs.answer(false) { posted += it })
        assertEquals(listOf("/api/me/team-invites/tpi_1/accept", "/api/me/team-invites/tpi_2/decline"), posted)
        assertEquals("/api/me/team-invites/a%2Fb/accept", TeamInvite.path("a/b", true))
    }

    @Test
    fun aRefusalIsThrownForTheRowToShow() = runBlocking {
        val (acme) = TeamInvite.read(teams)
        val got = runCatching { acme.answer(true) { throw IllegalStateException("This invite has expired.") } }
        assertEquals("This invite has expired.", got.exceptionOrNull()?.message)
    }

    @Test
    fun needsYouListsThemFirst() {
        val (acme) = TeamInvite.read(teams)
        val n = inviteNeed(acme, now)
        assertEquals("invite:tpi_1", n.id)
        assertEquals(0, n.rank)
        assertEquals("Join Acme", n.who)
        assertEquals("expires in 7 days", n.on)
        assertEquals("Sam invited you to Acme as an editor.", n.text)
        assertEquals(Need.Target.Invite(acme), n.target)
    }
}

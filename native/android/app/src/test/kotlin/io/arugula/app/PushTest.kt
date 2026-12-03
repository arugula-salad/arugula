package io.arugula.app

import java.util.Base64
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.json.JSONObject

/** Push (Arugula #1436): RFC 8291's decrypting, and what a push from control says to do. */
class PushTest {
    // RFC 8291 Appendix A: the receiver's keys, and what the sender sent, as
    // the daemon's (crates/daemon/src/push.rs) and the iPhone's tests have them.
    private val keys = PushKeys.raw(
        fromBase64Url("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94"),
        fromBase64Url("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"),
        fromBase64Url("BTBZMqHH6r4Tts7J_aSIgg"),
    )
    private val body = fromBase64Url(
        "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
    )

    @Test
    fun rfc8291sExampleDecrypts() {
        assertEquals("When I grow up, I want to be a watermelon", String(WebPush.decrypt(body, keys), Charsets.UTF_8))
        assertEquals("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4", keys.p256dh)
        assertEquals("BTBZMqHH6r4Tts7J_aSIgg", keys.authText)
    }

    @Test(expected = Exception::class)
    fun aChangedByteDoesNot() {
        val bad = body.copyOf().also { it[it.size - 1] = (it[it.size - 1].toInt() xor 1).toByte() }
        WebPush.decrypt(bad, keys)
    }

    @Test
    fun keysAreKeptAndReadBack() {
        val made = PushKeys.make()
        assertEquals(65, made.public.size)
        assertEquals(16, made.auth.size)
        val back = PushKeys.of(made.json())!!
        assertArrayEquals(made.public, back.public)
        assertArrayEquals(made.auth, back.auth)
        assertArrayEquals(made.private.encoded, back.private.encoded)
    }

    @Test
    fun anEndpointIsFcmsSendAddressForTheToken() {
        assertEquals("https://fcm.googleapis.com/v1/projects/arugula-2bd0f/devices/tok:en", pushEndpoint("tok:en"))
    }

    /** A push whose `e` decrypts to [said]. */
    private fun read(said: JSONObject?, vararg more: Pair<String, String>): PushRead {
        val data = mapOf("e" to Base64.getEncoder().encodeToString(byteArrayOf(1, 2, 3))) + more
        return PushRead.of(data) { said?.toString()?.toByteArray() }
    }

    @Test
    fun anInboxItemsPushIsTaggedWithItAndOpensIt() {
        val said = JSONObject().put("title", "Jo asks").put("body", "Merge?").put("tag", "pane:m_1:7")
            .put("inbox", JSONObject().put("item", "pane:m_1:7"))
        val r = read(said, "badge" to "3") as PushRead.Show
        assertEquals("pane:m_1:7", r.tag)
        assertEquals("Jo asks", r.title)
        assertEquals("Merge?", r.body)
        assertFalse(r.light)
        assertEquals(3, r.badge)
        assertEquals("arugula://inbox/pane%3Am_1%3A7", r.link)
        assertEquals(listOf("pane:m_1:7"), r.names)
        assertEquals(said.toString(), r.said)
    }

    @Test
    fun aDaemonsTagIsUnderItsDaemonAndATurnThatFinishedIsLight() {
        val said = JSONObject().put("title", "Turn finished").put("body", "b").put("tag", "7").put("daemon", "m_1").put("pane", 7)
        val r = read(said, "sound" to "0") as PushRead.Show
        assertEquals("m_1/7", r.tag)
        assertTrue(r.light)
        assertNull(r.badge)
        assertEquals("arugula://pane/m_1/7", r.link)
    }

    @Test
    fun aRoomADeployAndAnIssueGoWhereTheAppsLinksCan() {
        assertEquals("arugula://chat", PushRead.link(JSONObject().put("chat", JSONObject().put("room", "r_1"))))
        assertEquals("arugula://inbox", PushRead.link(JSONObject().put("deploy", "dep_1")))
        assertEquals("arugula://inbox/iss_1", PushRead.link(JSONObject().put("inbox", JSONObject().put("item", "iss_1").put("room", "r_1"))))
        assertEquals("arugula://inbox/a", PushRead.link(JSONObject().put("inbox", JSONObject().put("ids", org.json.JSONArray(listOf("a", "b"))))))
        assertNull(PushRead.link(JSONObject().put("title", "t")))
    }

    @Test
    fun whatDoesntDecryptSaysOnlyThatSomethingCame() {
        for (r in listOf(read(null), PushRead.of(mapOf("badge" to "2")) { null })) {
            r as PushRead.Show
            assertEquals(PushRead.TITLE, r.title)
            assertEquals("Open Arugula to see what's new.", r.body)
            assertNull(r.tag)
            assertNull(r.link)
        }
    }

    @Test
    fun aQuietUpdateNamesWhatCleared() {
        val said = JSONObject().put("tag", "inbox-clear").put("clear", org.json.JSONArray(listOf("a", "b")))
        assertEquals(PushRead.Clear(listOf("a", "b"), 1), read(said, "quiet" to "1", "badge" to "1"))
        assertEquals(PushRead.Clear(emptyList(), null), read(JSONObject().put("tag", "x"), "quiet" to "1"))
        assertEquals(PushRead.Clear(emptyList(), 0), PushRead.of(mapOf("quiet" to "1", "badge" to "0")) { null })
    }

    @Test
    fun aNotificationIsAClearedItemsByItsTagOrWhatItNames() {
        val gone = listOf("a", "b")
        assertTrue(PushRead.belongs(gone, "a", emptyList()))
        assertTrue(PushRead.belongs(gone, "m_1/7", listOf("7", "b")))
        assertFalse(PushRead.belongs(gone, "m_1/a", listOf("c")))
        assertFalse(PushRead.belongs(gone, null, emptyList()))
        val said = JSONObject().put("tag", "t").put("inbox", JSONObject().put("item", "i").put("ids", org.json.JSONArray(listOf("j"))))
        assertEquals(listOf("t", "i", "j"), PushRead.names(said))
    }
}

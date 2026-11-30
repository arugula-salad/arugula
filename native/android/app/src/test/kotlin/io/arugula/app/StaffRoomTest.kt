package io.arugula.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A staff room as `/api/chat` and `POST /api/chat/projects/{project}/staff` send it (Arugula #1275, #1367), as the iPhone's ChatRoom reads it. */
class StaffRoomTest {
    @Test
    fun aStaffRoomIsTheChiefOfStaffsWithItsLead() {
        val room = ChatRoom.of(
            JSONObject(
                """{"id":"dm_1","kind":"dm","name":"","last":5,"unread":2,"mentions":0,"archived":false,"writable":true,"team":"tm_1",
                 "others":[],"project":"prj_1","staff":true,"lead":{"machine":"m_1","machine_name":"box","session":"cos"}}""",
            ),
        )
        assertTrue(room.staff)
        assertEquals("prj_1", room.project)
        assertEquals("Chief of staff", room.title)
        assertEquals(Lead("m_1", "box", "cos"), room.lead)
    }

    @Test
    fun aDmIsNoStaffRoomAndNamedByItsPeople() {
        val room = ChatRoom.of(
            JSONObject("""{"id":"dm_2","kind":"dm","name":"","last":5,"unread":0,"mentions":0,"archived":false,"writable":true,"others":[{"name":"Sam"}]}"""),
        )
        assertFalse(room.staff)
        assertNull(room.lead)
        assertEquals("Sam", room.title)
    }
}

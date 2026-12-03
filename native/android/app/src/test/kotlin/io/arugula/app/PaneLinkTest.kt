package io.arugula.app

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** A pane's link (Arugula #1693): what a push about a pane opens, and where it zooms, as the iPhone's HomeView.route. */
class PaneLinkTest {
    @Test
    fun aLinkGoesAndComesBack() {
        assertEquals("arugula://pane/m_1/7", PaneLink("m_1", 7).url)
        assertEquals(PaneLink("m_1", 7), PaneLink.parse("arugula://pane/m_1/7"))
        assertEquals(PaneLink("a b", 3), PaneLink.parse(PaneLink("a b", 3).url))
    }

    @Test
    fun anythingElseIsNoPanesLink() {
        assertNull(PaneLink.parse("arugula://pane/m_1"))
        assertNull(PaneLink.parse("arugula://pane/m_1/0"))
        assertNull(PaneLink.parse("arugula://pane/m_1/x"))
        assertNull(PaneLink.parse("arugula://pane/m_1/7/8"))
        assertNull(PaneLink.parse("arugula://machines"))
        assertNull(PaneLink.parse("https://app.arugula.io/pane/m_1/7"))
    }

    @Test
    fun aPaneZoomsToItsOwnWorkLevelInItsSessionsProject() {
        val row = PaneRow.of(JSONObject().put("id", 7).put("session_project", JSONObject().put("id", "prj_t")))
        assertEquals(ZoomRoute("prj_t", Zoom.Work("pane:m_1:7")), PaneLink("m_1", 7).route(row, "prj_me"))
    }

    @Test
    fun aPaneInNoProjectIsThePersonalOnes() {
        val row = PaneRow.of(JSONObject().put("id", 7))
        assertEquals(ZoomRoute("prj_me", Zoom.Work("pane:m_1:7")), PaneLink("m_1", 7).route(row, "prj_me"))
        assertNull(PaneLink("m_1", 7).route(row, null))
    }

    @Test
    fun aPaneOnACardZoomsToTheCard() {
        val on = JSONObject().put("issue", "iss_1").put("project", "prj_t")
            .put("boards", JSONArray().put(JSONObject().put("board", "brd_2").put("row", "row_3")))
        val row = PaneRow.of(JSONObject().put("id", 7).put("on_issue", on))
        assertEquals(ZoomRoute("prj_t", Zoom.Card("brd_2", "row_3")), PaneLink("m_1", 7).route(row, "prj_me"))
    }
}

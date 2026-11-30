package io.arugula.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The Overview's addresses (Arugula #1634), as the iPhone's ZoomRoute reads them: the web's paths under `arugula://`. */
class ZoomRouteTest {
    @Test
    fun eachLevelReadsItsAddress() {
        assertEquals(ZoomRoute("prj_1", null), ZoomRoute.parse("arugula://p/prj_1"))
        assertEquals(ZoomRoute("prj_1", Zoom.Board("brd_2")), ZoomRoute.parse("arugula://p/prj_1/board/brd_2"))
        assertEquals(ZoomRoute("prj_1", Zoom.Card("brd_2", "row_3")), ZoomRoute.parse("arugula://p/prj_1/board/brd_2/card/row_3"))
        assertEquals(ZoomRoute("prj_1", Zoom.Work("pane:m_1:7")), ZoomRoute.parse("arugula://p/prj_1/work/pane%3Am_1%3A7"))
        assertEquals(ZoomRoute("prj_1", Zoom.Work("m_1#4")), ZoomRoute.parse("arugula://p/prj_1/work/m_1%234"))
    }

    @Test
    fun aWebSlugIsDropped() {
        assertEquals(ZoomRoute("prj_8f2k", Zoom.Board("brd_9")), ZoomRoute.parse("arugula://p/prj_8f2k-arugula/board/brd_9-launch"))
    }

    @Test
    fun anAddressGoesAndComesBack() {
        for (
            r in listOf(
                ZoomRoute("prj_1", null), ZoomRoute("prj_1", Zoom.Board("brd_2")), ZoomRoute("prj_1", Zoom.Card("brd_2", "row_3")),
                ZoomRoute("prj_1", Zoom.Work("pane:m_1:7")), ZoomRoute("prj_1", Zoom.Work("m_1#4")), ZoomRoute("prj_1", Zoom.Work("hosted:ses_1")),
            )
        ) assertEquals(r, ZoomRoute.parse(r.url))
    }

    @Test
    fun theWebsLinksOnControlReadTheSame() {
        val control = "https://app.arugula.io"
        assertEquals(ZoomRoute("prj_1", Zoom.Card("brd_2", "row_3")), ZoomRoute.parse("https://app.arugula.io/p/prj_1/board/brd_2/card/row_3", control))
        assertNull(ZoomRoute.parse("https://example.com/p/prj_1", control))
        assertNull(ZoomRoute.parse("https://app.arugula.io/p/prj_1"))
        assertNull(ZoomRoute.parse("https://app.arugula.io/runs/run_1", control))
    }

    @Test
    fun anythingElseIsNoAddress() {
        assertNull(ZoomRoute.parse("arugula://inbox/x"))
        assertNull(ZoomRoute.parse("arugula://p/brd_1"))
        assertNull(ZoomRoute.parse("arugula://p/prj_1/board/prj_2"))
        assertNull(ZoomRoute.parse("arugula://p/prj_1/board/brd_2/card/x"))
        assertNull(ZoomRoute.parse("arugula://p/prj_1/work/"))
        assertNull(ZoomRoute.parse("arugula://p/prj_"))
        assertNull(ZoomRoute.parse("mailto:a@b.c"))
    }
}

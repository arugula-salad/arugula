package io.arugula.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A phone's places (navigation option B, Arugula #1814), as the web's phone bar and More (#3252, #3253). */
class PlacesTest {
    @Test
    fun theBarIsHomeBoardsNewChatMore() {
        assertEquals(listOf("Home", "Boards", "New", "Chat", "More"), BarItem.entries.map { it.label })
        assertEquals(listOf(AppTab.OVERVIEW, AppTab.BOARDS, null, AppTab.CHAT, null), BarItem.entries.map { it.tab })
    }

    @Test
    fun moreHoldsDocsMachinesRunningAndSettings() {
        assertEquals(listOf("Docs", "Machines", "Running", "Settings"), MoreItem.entries.map { it.label })
        assertEquals(AppTab.DOCS, MoreItem.DOCS.tab)
        assertEquals(AppTab.MACHINES, MoreItem.MACHINES.tab)
        assertNull(MoreItem.RUNNING.tab)
        assertEquals("What runs in the project", MoreItem.RUNNING.detail)
    }

    @Test
    fun everyPlaceLightsItsBarItemAndMoreLightsForItsOwn() {
        assertEquals(BarItem.HOME, AppTab.OVERVIEW.lit)
        assertEquals(BarItem.BOARDS, AppTab.BOARDS.lit)
        assertEquals(BarItem.CHAT, AppTab.CHAT.lit)
        assertEquals(BarItem.MORE, AppTab.DOCS.lit)
        assertEquals(BarItem.MORE, AppTab.MACHINES.lit)
        // Every place is reachable from the bar or More.
        val reached = BarItem.entries.mapNotNull { it.tab } + MoreItem.entries.mapNotNull { it.tab }
        assertEquals(AppTab.entries.toSet(), reached.toSet())
    }

    @Test
    fun theOverviewIsHomeOnAPhone() {
        assertEquals("Home", AppTab.OVERVIEW.phoneLabel)
        assertEquals("Overview", AppTab.OVERVIEW.label)
        assertEquals("Boards", AppTab.BOARDS.phoneLabel)
    }

    @Test
    fun aLinkToHomeOrAPlaceOpensIt() {
        assertEquals(AppTab.OVERVIEW, AppTab.ofLink("home"))
        assertEquals(AppTab.OVERVIEW, AppTab.ofLink("overview"))
        assertEquals(AppTab.DOCS, AppTab.ofLink("Docs"))
        assertEquals(AppTab.MACHINES, AppTab.ofLink("machines"))
        assertNull(AppTab.ofLink("inbox"))
        assertNull(AppTab.ofLink("more"))
    }

    @Test
    fun aPhoneOnItsSideIsStillAPhone() {
        assertTrue(isPhone(390f, 844f))
        assertTrue(isPhone(844f, 390f))
        assertFalse(isPhone(800f, 1280f))
        assertFalse(isPhone(1280f, 800f))
    }

    @Test
    fun runningIsTheProjectsRunsAddressHandedOver() {
        assertEquals("/p/prj_1/runs", runningPath("prj_1"))
        assertEquals("code=ab12&to=%2Fsettings", handoffBody("ab12", "/settings"))
        assertEquals("code=ab12&to=%2Fp%2Fprj_1%2Fruns", handoffBody("ab12", runningPath("prj_1")))
    }
}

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

    @Test
    fun theWarmWebViewStaysOnItsHostsAndHandsOverAgainAtControlsSignIn() {
        // Arugula #2121, as the iPhone's.
        val hosts = setOf("control.arugula.io", "app.arugula.io")
        fun nav(s: String) = webNav(s, "control.arugula.io", hosts)
        assertEquals(WebNav.STAY, nav("https://app.arugula.io/settings"))
        assertEquals(WebNav.STAY, nav("https://control.arugula.io/signin/platform?return=x"))
        assertEquals(WebNav.HAND_OVER_AGAIN, nav("https://control.arugula.io/#platform-signin=abc"))
        assertEquals(WebNav.STAY, nav("https://app.arugula.io/#platform-signin=abc"))
        assertEquals(WebNav.BROWSER, nav("https://github.com/arugula-salad"))
        assertEquals(WebNav.STAY, nav("about:blank"))
        assertEquals(WebNav.STAY, nav("blob:https://app.arugula.io/1"))
        assertEquals("https://app.arugula.io/settings", webPageUrl("/settings", "https://app.arugula.io/", "https://control.arugula.io"))
        assertEquals("https://control.arugula.io/p/prj_1/runs", webPageUrl("/p/prj_1/runs", null, "https://control.arugula.io/"))
        assertTrue(WEB_PAINTED.contains("[data-settings-page]") && WEB_PAINTED.contains("[data-platform-machines]"))
    }

    @Test
    fun theWarmWebViewIsDroppedOnSignOutAndForAnotherAccount() {
        class Session
        var drops = 0
        val keep = WebKeep<Session> { drops++ }
        val ada = Session()
        val bea = Session()
        keep.use(ada)
        val first = drops
        keep.use(ada)
        assertEquals("the same session keeps it", first, drops)
        assertTrue(keep.owner === ada)
        keep.use(bea)
        assertEquals("another account's sign-in drops it first", first + 1, drops)
        assertTrue(keep.owner === bea)
        keep.end()
        assertEquals("signing out drops it", first + 2, drops)
        assertNull(keep.owner)
    }

    @Test
    fun homeFoldsNeedsYouToThreeNewIdeasToTwoBoardsToThree() {
        // In Home's order, as the web's phone and the iPhone's (Arugula #2115).
        assertEquals(listOf(HomeFold.NEEDS, HomeFold.IDEAS, HomeFold.BOARDS), HomeFold.entries)
        assertEquals(listOf(3, 2, 3), HomeFold.entries.map { it.limit })
        assertEquals("Show all", HomeFold.SHOW_ALL)
    }

    @Test
    fun showAllFollowsOnlyWhenThereAreMore() {
        assertEquals(listOf(1, 2, 3) to true, HomeFold.BOARDS.top(listOf(1, 2, 3, 4, 5)))
        assertEquals(listOf(1, 2, 3) to false, HomeFold.BOARDS.top(listOf(1, 2, 3)))
        assertEquals(listOf(7, 8) to true, HomeFold.IDEAS.top(listOf(7, 8, 9)))
        assertEquals(emptyList<Int>() to false, HomeFold.IDEAS.top(emptyList<Int>()))
        val (rows, more) = HomeFold.NEEDS.top(listOf("a", "b"))
        assertEquals(listOf("a", "b"), rows)
        assertFalse(more)
        assertTrue(HomeFold.NEEDS.top(listOf("a", "b", "c", "d")).second)
    }
}

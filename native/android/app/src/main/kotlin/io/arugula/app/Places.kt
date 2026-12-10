// The app's places, and a phone's bar of them (navigation option B, Arugula
// #1814), as the web's phone (#1813) and the iPhone's: Home · Boards · ＋ ·
// Chat · More. Home is the Overview's place; ＋ is New; More is a sheet of
// the places off the bar (Docs, Machines, Running, Settings), and lights
// while one of them is open. A tablet keeps the five places in its rail.
// Nothing here draws, so the JVM's tests read it.

package io.arugula.app

import java.net.URLEncoder

/**
 * The app's places, each with its own back stack (Shell.kt), as the web's
 * rail has them (Arugula #1362): the Overview, Boards and Docs lead, then
 * Machines and Chat. A phone's bar shows only some of them ([BarItem]).
 */
enum class AppTab(val label: String) {
    OVERVIEW("Overview"),
    BOARDS("Boards"),
    DOCS("Docs"),
    MACHINES("Machines"),
    CHAT("Chat"),
    ;

    /** What it's called on a phone's bar and heading: the Overview is Home there. */
    val phoneLabel get() = if (this == OVERVIEW) BarItem.HOME.label else label

    /** The bar's item lit while it's open: Docs and Machines are More's. */
    val lit
        get() = when (this) {
            OVERVIEW -> BarItem.HOME
            BOARDS -> BarItem.BOARDS
            CHAT -> BarItem.CHAT
            DOCS, MACHINES -> BarItem.MORE
        }

    companion object {
        /** A link's place (`arugula://home`, `arugula://docs`…, Arugula #1365): Home is the Overview's. */
        fun ofLink(host: String): AppTab? =
            if (host.equals("home", ignoreCase = true)) OVERVIEW else entries.firstOrNull { it.name.equals(host, ignoreCase = true) }
    }
}

/** A phone's bar, in its order. */
enum class BarItem(val label: String) {
    HOME("Home"),
    BOARDS("Boards"),
    NEW("New"),
    CHAT("Chat"),
    MORE("More"),
    ;

    /** The place it goes to; New and More open a sheet instead. */
    val tab
        get() = when (this) {
            HOME -> AppTab.OVERVIEW
            BOARDS -> AppTab.BOARDS
            CHAT -> AppTab.CHAT
            NEW, MORE -> null
        }
}

/**
 * More's sheet, as the web's (#3252): the places off the bar, then Running
 * and Settings. The web's More also has Look, this device's theme
 * (web/src/platform/rail.tsx, `data-more-look`); the app has one look, so
 * there's nothing to choose here until it has more. Running is the web's
 * page, signed in through `/auth/handoff`, whose `to` takes any path on
 * the site (control's `safe_next`).
 */
enum class MoreItem(val label: String, val detail: String? = null) {
    DOCS("Docs"),
    MACHINES("Machines"),
    RUNNING("Running", "What runs in the project"),
    SETTINGS("Settings"),
    ;

    /** The place it opens, when it's one of the app's own. */
    val tab
        get() = when (this) {
            DOCS -> AppTab.DOCS
            MACHINES -> AppTab.MACHINES
            RUNNING, SETTINGS -> null
        }
}

/** A phone, upright or on its side: its short side under a tablet's. It gets the bar's places, in a rail on its side. */
fun isPhone(widthDp: Float, heightDp: Float) = minOf(widthDp, heightDp) < 600f

/** The web's Running, a project's: its Runs address, which the web moves there (Arugula #1483). */
fun runningPath(project: String) = "/p/$project/runs"

/** What the web view posts to `/auth/handoff`: the code (hex) and the page to land on. */
fun handoffBody(code: String, to: String) = "code=$code&to=${URLEncoder.encode(to, "UTF-8")}"

/**
 * Home's long lists, folded to their top few rows (Arugula #2115, Aaron's
 * pick 12-10), as the web's phone and the iPhone's: Needs you 3, New ideas 2,
 * Boards 3, in that order. A heading keeps its whole count; with more than
 * its limit, a Show all row follows, to the whole list (Boards' is the
 * Boards place). People isn't on Home (Arugula #2116): Chat lists the DMs.
 */
enum class HomeFold(val limit: Int) {
    NEEDS(3),
    IDEAS(2),
    BOARDS(3),
    ;

    /** The rows Home shows, and whether a Show all follows them. */
    fun <T> top(all: List<T>): Pair<List<T>, Boolean> = all.take(limit) to (all.size > limit)

    companion object {
        const val SHOW_ALL = "Show all"
    }
}

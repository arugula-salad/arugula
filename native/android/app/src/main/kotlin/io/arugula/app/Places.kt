// The app's places, and a phone's bar of them (navigation option B, Arugula
// #1814), as the web's phone (#1813) and the iPhone's: Home · Boards · ＋ ·
// Chat · More. Home is the Overview's place; ＋ is New; More is a sheet of
// the places off the bar (Docs, Machines, Running, Settings), and lights
// while one of them is open. A tablet keeps the five places in its rail.
// Nothing here draws, so the JVM's tests read it.

package io.arugula.app

import java.net.URI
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

/**
 * What marks a web page drawn (Arugula #2121): Settings' list, Running's
 * machines, or the page saying it can't (signed out, an error). The app's
 * skeleton stays over the web view until one is there, not until the first
 * load ends: that comes before the platform page's sign-in hop.
 */
const val WEB_PAINTED = "[data-settings-page], [data-platform-machines], [data-platform-signed-out], .control-error"

/**
 * Whose sign-in the warm web view holds (Arugula #2121): only ever the app's
 * session in use. Using it for another session drops what was kept (its
 * view, the web view's cookies and the web session in them) first, and so
 * does signing out: no account inherits another's.
 */
class WebKeep<T : Any>(private val drop: () -> Unit) {
    var owner: T? = null
        private set

    /** [owner] is about to use it: anything kept for another goes first. */
    fun use(owner: T) {
        if (owner !== this.owner) end()
        this.owner = owner
    }

    /** Signed out: nothing is kept. */
    fun end() {
        drop()
        owner = null
    }
}

/** Where the web's pages' web view is in signing in. */
enum class WebSign {
    OUT,

    /** Asking control for a code. */
    HANDING,

    /** The code is posted, and the platform page is on its sign-in hop: no other load until a page is drawn. */
    LANDING,
    SIGNED_IN,
}

/** What a main-frame load in the web's pages' web view does. */
enum class WebNav {
    /** Control's or the platform's own: it loads in place. */
    STAY,

    /** Another site's: the browser. */
    BROWSER,

    /** The platform page's hop found no web session at control (it ended, or the web view's cookie went): a fresh hand-over instead of control's sign-in page. */
    HAND_OVER_AGAIN,
}

fun webNav(to: String, control: String, hosts: Set<String>): WebNav {
    val u = runCatching { URI(to) }.getOrNull() ?: return WebNav.BROWSER
    if (u.scheme in listOf("about", "blob", "data")) return WebNav.STAY
    val host = u.host ?: return WebNav.BROWSER
    if (host !in hosts) return WebNav.BROWSER
    if (host == control && u.rawFragment?.startsWith("platform-signin=") == true) return WebNav.HAND_OVER_AGAIN
    return WebNav.STAY
}

/** A page's address once the web view is signed in: on the platform page, where the hand-over lands, else control's own site. */
fun webPageUrl(path: String, platform: String?, control: String) = (platform ?: control).trimEnd('/') + path

/** What the web view posts to `/auth/handoff`: the code (hex) and the page to land on. */
fun handoffBody(code: String, to: String) = "code=$code&to=${URLEncoder.encode(to, "UTF-8")}"

/**
 * Home's long lists, folded to their top few rows (Arugula #2115, Aaron's
 * pick 12-10), as the web's phone and the iPhone's: New ideas 2, Boards 3,
 * in that order. A heading keeps its whole count; with more than its limit,
 * a Show all row follows, to the whole list (Boards' is the Boards place).
 * Needs you is Home's card instead ([NeedsCard], Arugula #2113). People
 * isn't on Home (Arugula #2116): Chat lists the DMs.
 */
enum class HomeFold(val limit: Int) {
    IDEAS(2),
    BOARDS(3),
    ;

    /** The rows Home shows, and whether a Show all follows them. */
    fun <T> top(all: List<T>): Pair<List<T>, Boolean> = all.take(limit) to (all.size > limit)

    companion object {
        const val SHOW_ALL = "Show all"
    }
}

/**
 * A kind of what needs you, as Home's card counts it (Arugula #2113, H1,
 * Aaron's pick 12-14): asks (a pane's, a board's, a hosted session's, an
 * invite), approvals (a deploy, an approval card), reviews, failed (a pane,
 * a row's checks) and to-dos, in the card's order, as the web's phone and
 * the iPhone's.
 */
enum class NeedKind(val one: String, val many: String) {
    ASKS("ask", "asks"),
    APPROVALS("approval", "approvals"),
    REVIEWS("review", "reviews"),
    FAILED("failed", "failed"),
    TODOS("to-do", "to-dos"),
    ;

    /** "1 ask", "3 asks". */
    fun chip(n: Int) = "$n ${if (n == 1) one else many}"

    /** Only these, as Needs you says it when a chip opened it. */
    val only get() = "Only $many"
}

/**
 * Home's card (Arugula #2113, H1): "N need you", a chip a kind (none at
 * zero) and one for the boards with a row blocked, then Next, the first of
 * Needs you in its order.
 */
object NeedsCard {
    /** "6 need you", "1 needs you", or "All clear". */
    fun headline(n: Int) = if (n == 0) "All clear" else "$n ${if (n == 1) "needs" else "need"} you"

    /** Each kind with its count, in the card's order, leaving out a kind with none. */
    fun counts(kinds: List<NeedKind>): List<Pair<NeedKind, Int>> =
        NeedKind.entries.map { k -> k to kinds.count { it == k } }.filter { it.second > 0 }

    /** The blocked boards' chip: "1 board blocked", "2 boards blocked". */
    fun blocked(n: Int) = "$n ${if (n == 1) "board" else "boards"} blocked"

    /** Needs you's order (Arugula #451): by rank (an invite, a gate, then asks, failures, reviews), then oldest first, then id. */
    fun <T> ranked(all: List<T>, rank: (T) -> Int, since: (T) -> Long, id: (T) -> String): List<T> =
        all.sortedWith(compareBy({ rank(it) }, { since(it) }, { id(it) }))

    /** How many open boards have a row not done that something blocks (a `blocked_by` mark): each board's rows as their lane and marks. */
    fun blockedBoards(boards: List<List<Pair<String?, List<String>>>>): Int =
        boards.count { rows -> rows.any { (lane, marks) -> !(lane ?: "").endsWith("done") && "blocked_by" in marks } }
}

/**
 * A phone's Boards tab, initiatives first (Arugula #2117, B1), as the web's
 * phone (#3601) and the iPhone's: Arugula has no level above a board, so an
 * initiative is an open board with a goal, or one that follows a Plane
 * epic. Each says how many of its rows need you and how many are blocked,
 * and the first that needs you, and folds open to its urgent rows. The open
 * boards with neither are Other boards, one folded line, and the closed
 * ones Done, another. With no initiative, the open boards take their place,
 * headed Boards.
 */
object BoardsTab {
    /** Why a row not done is urgent, the most urgent first: it needs you (as Home's Needs you counts it), it's in review, something blocks it, or it's being done. Its word is what the row says of itself. */
    enum class Need(val word: String) {
        NEEDS("needs you"),
        REVIEW("in review"),
        BLOCKED("blocked"),
        DOING("doing"),
    }

    /** A board's row, as the tab reads it: its lane, whether it needs you and whether something blocks it, when it last changed, its words (`#983 · Its title`) and its native issue's id, when it points at one. */
    data class Row(
        val id: String, val lane: String?, val needsYou: Boolean = false, val blocked: Boolean = false,
        val updated: Long = 0, val words: String = "", val issue: String? = null,
    )

    /** A board on the tab: its goal, whether it follows a Plane epic, when it closed and last changed, and its rows, null while they aren't read. */
    data class Entry(
        val id: String, val title: String, val goal: String? = null, val plane: Boolean = false,
        val closedAt: Long? = null, val updated: Long = 0, val rows: List<Row>? = null,
    )

    /** A row that's urgent, and why. */
    data class Urgent(val row: Row, val need: Need)

    /**
     * An open board as the tab shows it: how many of its rows need you and
     * how many are blocked, its urgent rows (most urgent first, then the one
     * that changed last), the first that needs you, and when it or a row
     * last changed. [read] is false while its rows aren't known: it counts
     * nothing yet.
     */
    data class Line(
        val entry: Entry, val needs: Int, val blocked: Int, val urgent: List<Urgent>, val top: Row?, val last: Long, val read: Boolean,
    ) {
        /** `2 need you · 1 blocked`, or `quiet`. */
        val says get() = BoardsTab.says(needs, blocked)
    }

    /** The tab: its first group (Initiatives, or Boards when there are none), Other boards (none when the first is Boards), and Done. */
    data class Groups(val heading: String, val first: List<Line>, val others: List<Line>, val done: List<Entry>) {
        /** How many of Other boards have something that needs you. */
        val othersNeeding get() = others.count { it.needs > 0 }
    }

    /** An initiative has a goal, or follows a Plane epic. */
    fun isInitiative(e: Entry) = !e.goal.isNullOrBlank() || e.plane

    /** A lane is Done by its id's end: `lane_done` or `done`. */
    fun done(lane: String?) = (lane ?: "").endsWith("done")

    /** How a row stands, as [Need]; null when it's done or nothing urgent. */
    fun need(r: Row): Need? {
        val lane = r.lane ?: ""
        return when {
            done(lane) -> null
            r.needsYou -> Need.NEEDS
            lane.endsWith("review") -> Need.REVIEW
            r.blocked -> Need.BLOCKED
            lane.endsWith("doing") -> Need.DOING
            else -> null
        }
    }

    /** [e] as the tab shows it, from its rows when they're read. */
    fun line(e: Entry): Line {
        val rows = e.rows.orEmpty()
        val urgent = rows.mapNotNull { r -> need(r)?.let { Urgent(r, it) } }
            .sortedWith(compareBy<Urgent>({ it.need.ordinal }, { -it.row.updated }, { it.row.id }))
        val needs = urgent.filter { it.need == Need.NEEDS }
        return Line(
            e, needs.size, rows.count { !done(it.lane) && it.blocked }, urgent, needs.firstOrNull()?.row,
            maxOf(e.updated, rows.maxOfOrNull { it.updated } ?: e.updated), e.rows != null,
        )
    }

    /** What needs you first, then the latest activity, then by title. */
    val byNeed: Comparator<Line> = compareBy<Line>({ if (it.needs > 0) 0 else 1 }, { -it.last }, { it.entry.title.lowercase() })

    /**
     * The tab's groups: the open initiatives and the other open boards, each
     * in [byNeed]'s order, and the closed boards, the last closed first.
     * With no initiative, the open boards are the first group, headed
     * Boards, and there's no Other boards.
     */
    fun groups(all: List<Entry>): Groups {
        val open = all.filter { it.closedAt == null }.map { line(it) }
        val initiatives = open.filter { isInitiative(it.entry) }.sortedWith(byNeed)
        val others = open.filterNot { isInitiative(it.entry) }.sortedWith(byNeed)
        val closed = all.filter { it.closedAt != null }.sortedByDescending { it.closedAt }
        return if (initiatives.isEmpty()) Groups("Boards", others, emptyList(), closed) else Groups("Initiatives", initiatives, others, closed)
    }

    /** What a board's line says: `1 needs you`, `2 need you`, then how many are blocked; `quiet` for none. */
    fun says(needs: Int, blocked: Int): String {
        val out = listOfNotNull(
            if (needs > 0) "$needs ${if (needs == 1) "needs" else "need"} you" else null,
            if (blocked > 0) "$blocked blocked" else null,
        )
        return if (out.isEmpty()) "quiet" else out.joinToString(" · ")
    }
}

// The Overview (#1255; Home until Arugula #1362): the project's
// conversations, sorted by what needs you, as the iPhone's Home.swift and the
// desktop's Overview read them. In a team's project the chief of staff comes
// first (Arugula #1279, #1367): the reader's staff room and who leads it,
// with a peek at its session. Then Needs you,
// merged from every machine's panes, the boards' rows, the hosted
// sessions and the deploys waiting for you (the Inbox's), worst first, each answered where it is (Answer.kt); then the New
// ideas; then one row per open board, with its lane bar, its count, its lead
// and what's going on in words. Each folds to its top few rows, with Show
// all to the whole list (Arugula #2115); the people are in Chat, not here
// (Arugula #2116). The Overview is the zoom's Project level (Arugula #1634): a board's row zooms to
// its Board level and a ticket there to its Work level (Zoom.kt, WorkLevel.kt), each at an
// address a link opens.
// New, in every place's heading, tells a board or starts a New idea (New.kt).
// On a phone in a team's project, Home is the first of two pages, and the
// chief of staff's room one swipe right (Arugula #1814, Aaron's pick).

package io.arugula.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.SupervisorAccount
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** The label for what needs you, as the web's (web/src/shared/needs-you.ts). */
const val NEEDS_YOU = "Needs you"

// ---- what home reads from control

class HomeModel(private val api: Api) {
    /** The project's open boards, as its list orders them. */
    var boards by mutableStateOf<List<Board>>(emptyList())
        private set

    /** Each open board's rows, by its id. */
    var views by mutableStateOf<Map<String, BoardDetail>>(emptyMap())
        private set
    var rooms by mutableStateOf<List<ChatRoom>>(emptyList())
        private set
    var hosted by mutableStateOf<List<SessionRow>>(emptyList())
        private set

    /** What each hosted session that waits on you asks, and whether you may answer. */
    var opened by mutableStateOf<Map<String, SessionView>>(emptyMap())
        private set
    var problem by mutableStateOf<String?>(null)
        private set
    var loaded by mutableStateOf(false)
        private set

    /** The project's open New ideas: its issues titled "Idea: …". */
    var ideas by mutableStateOf<List<Issue>>(emptyList())
        private set

    /** What was answered on Home or its whole Needs you, by need and ask: folded away. */
    val folded = mutableStateMapOf<String, Boolean>()

    /** Invites to a team for the reader (Arugula #2100): the account's, so Needs you lists them in every project. */
    var invites by mutableStateOf<List<TeamInvite>>(emptyList())
        private set

    /** A board as a write answered it (its grant revoked, Arugula #1456). */
    fun put(id: String, view: BoardDetail) {
        views = views + (id to view)
    }

    /** Each open board's thread, by the board's id: its changes come on it. */
    val threads = mutableStateMapOf<String, ChatRoom>()
    /** The project it reads. */
    var project: String? = null
        private set
    private var loadedAt = 0L
    private var pending = false

    suspend fun load(project: String) = coroutineScope {
        loadedAt = System.currentTimeMillis()
        if (project != this@HomeModel.project) {
            this@HomeModel.project = project
            boards = emptyList()
            views = emptyMap()
            hosted = emptyList()
            loaded = false
        }
        val r = async { runCatching { api.rooms(project) }.getOrNull() }
        // A hub or an account without hosted sessions has none to wait on.
        val s = async { runCatching { api.get("/api/projects/$project/sessions").list("sessions", SessionRow::of) }.getOrDefault(emptyList()) }
        val i = async { runCatching { api.get("/api/projects/$project/issues").list("issues", Issue::of) }.getOrDefault(emptyList()) }
        val t = async { runCatching { TeamInvite.read(api.get("/api/teams")) }.getOrNull() }
        try {
            val open = api.get("/api/projects/$project/boards").list("boards", Board::of).filter { it.closedAt == null }
            val read = open.map { b -> async { b.id to runCatching { BoardDetail.of(api.get("/api/boards/${b.id}")) }.getOrNull() } }.awaitAll()
            if (this@HomeModel.project != project) return@coroutineScope
            boards = open
            views = read.mapNotNull { (id, v) -> v?.let { id to it } }.toMap()
            problem = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (this@HomeModel.project != project) return@coroutineScope
            problem = describe(e)
        }
        // Everything else is read first and written at once, and only while
        // the project is still this one (Arugula #1354): a project picked
        // meanwhile gets nothing of this one.
        val rooms = r.await()
        val hosted = s.await()
        val asks = hosted.filter { it.waiting != null }.mapNotNull { w ->
            runCatching { w.session to SessionView.of(api.get("/api/sessions/${w.session}")) }.getOrNull()
        }.toMap()
        val ideas = i.await().filter { it.title.startsWith("Idea: ") }
        val invites = t.await()
        if (this@HomeModel.project != project) return@coroutineScope
        invites?.let { this@HomeModel.invites = it }
        rooms?.let { this@HomeModel.rooms = it }
        this@HomeModel.hosted = hosted
        opened = asks
        this@HomeModel.ideas = ideas
        loaded = true
        // Each board's thread, once, as the web's Overview opens them: a board's change comes as a change on its thread.
        for (b in boards) if (b.id !in threads) runCatching { thread(b) }
    }

    /** Load again, but no sooner than five seconds after the last: what the stream sets off in a burst comes to one load. */
    suspend fun soon(project: String) {
        if (pending) return
        pending = true
        try {
            val wait = 5_000 - (System.currentTimeMillis() - loadedAt)
            if (wait > 0) delay(wait)
        } finally {
            pending = false
        }
        load(project)
    }

    /** The reader's staff room in a project, as the rooms list has it: its lead and unread count. None until it's first opened. */
    fun staffListed(project: String) = rooms.firstOrNull { it.staff && it.project == project }

    /** The reader's staff room in a team's project (Arugula #1275), made the first time it's opened. */
    suspend fun staff(project: String): ChatRoom {
        val room = ChatRoom.of(api.post("/api/chat/projects/$project/staff"))
        if (rooms.none { it.id == room.id }) rooms = rooms + room
        return room
    }

    /** The board's thread, made the first time someone opens it. */
    suspend fun thread(board: Board): ChatRoom = threads[board.id] ?: api.threadOf(board.id).also { threads[board.id] = it }

    /** The board whose thread this room is. */
    fun boardOfThread(room: String) = threads.entries.firstOrNull { it.value.id == room }?.key?.let { id -> boards.firstOrNull { it.id == id } }
}

// ---- how things stand

/** What a row says of itself, besides its sessions. */
fun BoardDetail.Row.says(): List<Standing> {
    val out = mutableListOf<Standing>()
    ask?.let { if (it.mine) out += Standing.ASKS else if (!it.who.isNullOrEmpty()) out += Standing.WAITS }
    if ("stalled" in marks) out += Standing.QUIET
    val work = attachments.filter { it.role == "work" && !it.released }.mapNotNull { it.live }
    for (l in listOfNotNull(live) + work) if (l.kind == "pr") {
        when (l.state) {
            "checks_failed" -> out += Standing.CHECKS_FAILING
            "checks_running" -> out += Standing.CHECKS_RUNNING
            "open" -> out += Standing.REVIEW
        }
    }
    if (lane == "lane_review" || lane == "review") out += Standing.REVIEW
    return out
}

val BoardDetail.Row.inFlight get() = lane in listOf("doing", "review", "lane_doing", "lane_review")

/** `#983 · Its title`, or its note's first line. */
val BoardDetail.Row.words: String
    get() {
        val label = live?.let { l -> l.number?.takeIf { it > 0 }?.let { n -> if (l.kind == "native") "#$n" else "${l.repo ?: ""}#$n" } }
        val title = live?.title ?: note?.lineSequence()?.firstOrNull() ?: ""
        return listOfNotNull(label, title).filter { it.isNotEmpty() }.joinToString(" · ").ifEmpty { "A card" }
    }

/** A session to peek at: a pane on a machine, or a hosted session. */
sealed interface Peeked {
    val id: String

    data class Pane(val m: MachineSession, val p: PaneRow) : Peeked {
        override val id get() = "pane:${m.machine.id}:${p.id}"
    }

    data class Hosted(val s: SessionRow) : Peeked {
        override val id get() = "hosted:${s.session}"
    }
}

/** One thing that needs you, as a row of home's first section. */
data class Need(
    val id: String,
    /** What it asks, exactly: answered, the row folds away until it asks something else. */
    val ask: String,
    val rank: Int,
    val since: Long,
    /** Who or what: an agent, a board's asker, a PR. */
    val who: String,
    val standing: Standing,
    /** Where: its machine or board, and its card. */
    val on: String,
    val text: String,
    val mono: Boolean,
    val target: Target,
    /** An approval card's decision lines, as its staff card says them: a Lead this board card's lead, machines, cap, lapse and why (#1459). */
    val lines: List<String> = emptyList(),
) {
    sealed interface Target {
        data class Pane(val m: MachineSession, val p: PaneRow) : Target
        data class OnBoard(val board: Board, val row: BoardDetail.Row?) : Target
        data class Session(val s: SessionRow) : Target
        /** A deploy waiting for your approval (Arugula #1435): approved on the platform's page, where it opens. */
        data class Deploy(val item: InboxItem) : Target
        /** An agent's to-do for you (Arugula #1470): it opens in its row, answered Done or Can't with a note. */
        data class Todo(val item: InboxItem) : Target
        /** An agent's approval card for you (Arugula #1599): answered Approve or Deny in its row. */
        data class Card(val item: InboxItem) : Target
        /** An invite to a team for you (Arugula #2100): answered Join or Decline in its row. */
        data class Invite(val invite: TeamInvite) : Target
    }

    /** The kind Home's card counts it as (Arugula #2113). */
    val kind: NeedKind
        get() = when (target) {
            is Target.Todo -> NeedKind.TODOS
            is Target.Card, is Target.Deploy -> NeedKind.APPROVALS
            is Target.Invite, is Target.Session -> NeedKind.ASKS
            is Target.Pane -> if (standing == Standing.FAILED) NeedKind.FAILED else NeedKind.ASKS
            is Target.OnBoard -> when (standing) {
                Standing.CHECKS_FAILING -> NeedKind.FAILED
                Standing.REVIEW -> NeedKind.REVIEWS
                else -> NeedKind.ASKS
            }
        }
}

/** What a pane that needs you asks, as Needs you lists it and answers it in the row (and Machines, in the pane). */
fun paneNeed(m: MachineSession, p: PaneRow) = Need(
    "pane:${m.machine.id}:${p.id}", p.asking?.id ?: "${p.reasonKind}:${p.sinceMs}", p.needsYouRank,
    p.sinceMs ?: p.askAt ?: 0, m.conversations[p.id] ?: p.name, p.standing, m.machine.name + (p.onIssue?.let { " · $it" } ?: ""),
    p.headline?.takeIf { it.isNotEmpty() } ?: p.askMessage ?: "", p.asking?.approve == true || p.failed,
    Need.Target.Pane(m, p),
)

/** What a hosted session waits on, as Needs you lists it and answers it in the row (and the Work level, over its pane). */
fun hostedNeed(s: SessionRow, model: HomeModel): Need? {
    val waiting = s.waiting ?: return null
    val asks = "question" in waiting || "permission" in waiting
    return Need(
        "hosted:${s.session}", model.opened[s.session]?.request ?: waiting, if (asks) 1 else 2, s.updatedAt,
        s.issueNumber?.let { "#$it ${s.issueTitle}" } ?: "A session", Standing.NEEDS, "Arugula cloud",
        s.question ?: waiting, false, Need.Target.Session(s),
    )
}

/** An invite to a team, as Needs you lists it first and answers it in the row (Arugula #2100): the web's words. */
fun inviteNeed(i: TeamInvite, now: Long = System.currentTimeMillis()) = Need(
    "invite:${i.id}", i.id, 0, 0, i.title, Standing.ASKS, i.expiresIn(now), i.line, false, Need.Target.Invite(i),
)

/** A session working on one of a board's cards, as its thread lists it. */
/** [asks]: whom it waits on, when that's someone else ([Standing.WAITS]). */
data class BoardSession(val peeked: Peeked, val name: String, val card: String, val standing: Standing, val asks: String? = null) {
    val word get() = if (standing == Standing.IDLE) "quiet" else standing.word(asks)
}

/** How a pane stands for the reader: one on someone else's machine that needs them waits on them, not on you (Arugula #1392). */
fun MachineSession.standing(p: PaneRow): Standing = if (p.standing == Standing.NEEDS && machine.ownerName != null) Standing.WAITS else p.standing

/**
 * A lead, a board's (#414) or a staff room's (Arugula #1275), as its chip
 * reads it, as the web's (web/src/shell/swarm/overview.ts `boardLead`) and
 * the iPhone's: how its session stands from its panes on its machine (none
 * when no machine here tells), its name, a teammate's with theirs, and its
 * machine. Its session's agent pane, else its worst pane, is what a peek opens.
 * [project] is the board's: a session of another, of the same name, isn't its
 * lead's (Arugula #1353).
 */
class LeadLine(val lead: Lead, fleet: HomeFleet, project: Project?) {
    /** Its session's name as people read it: a chief of staff's by its project's (Arugula #1457). */
    val label = sessionLabel(lead.session, project)

    /** A teammate's name, when the lead runs on their machine. */
    val who: String?
    val machine: String
    val standing: Standing?
    val peeked: Peeked?

    val name get() = who?.let { "$it's $label" } ?: label

    init {
        val listed = fleet.directory.firstOrNull { it.id == lead.machine }
        // A team's own box has no one to name.
        who = listed?.takeIf { !it.teamBox }?.ownerName
        machine = lead.machineName?.takeIf { it.isNotEmpty() } ?: listed?.name.orEmpty()
        val m = fleet.find(lead.machine)
        if (m == null) {
            standing = null
            peeked = null
        } else {
            // The daemon names a lead by its Claude Code conversation's title (an
            // agent block's own title), else as the web does, by its session's. A
            // chief of staff's block is titled by its project's name, its session
            // by the project's id (Arugula #1457).
            val shown = project?.shown
            val yours = m.machine.yours
            val tabs = m.sessions.filter { it.name == lead.session }.flatMap { it.tabs }.toSet()
            val all = (m.agents + m.panes.filter { p -> m.agents.none { it.id == p.id } })
                .filter { shown.shows(it.sessionProject, it.onIssueProject, yours) }
            val panes = all.filter { p ->
                m.conversations[p.id] == lead.session ||
                    (p.type == "agent" && p.title?.trim() in listOf(lead.session, label)) ||
                    p.tab in tabs
            }
            standing = panes.map { m.standing(it) }.minOrNull()
            peeked = panes.minWithOrNull(compareBy({ if (it.isAgent) 0 else 1 }, { it.standing }))?.let { Peeked.Pane(m, it) }
        }
    }
}

/** One open board as home's row reads it. */
data class BoardLine(
    val board: Board, val lead: LeadLine?, val done: Int, val review: Int, val doing: Int, val total: Int, val standing: Standing,
    /** What's going on, the worst first: `1 needs you · 2 working`. */
    val says: List<Pair<Standing, String>>,
    val still: Boolean,
)

/** What home shows, from what the machines, the boards and the hosted sessions say: worked out each time any of them moves. */
class HomeState(project: Project?, fleet: HomeFleet, model: HomeModel, inbox: List<InboxItem> = emptyList(), me: String? = null) {
    val needs = mutableListOf<Need>()

    /** How many open boards have a row blocked (Arugula #2113): Home's card's chip. */
    var blocked = 0
        private set
    val boards = mutableListOf<BoardLine>()
    val sessions = mutableMapOf<String, List<BoardSession>>()

    /** The sessions on each open card, by `BOARD/ROW` (Arugula #1634): its Work level. */
    val cards = mutableMapOf<String, List<BoardSession>>()

    init {
        if (project != null) build(project, fleet, model, inbox, me)
    }

    private fun build(project: Project, fleet: HomeFleet, model: HomeModel, inbox: List<InboxItem>, me: String?) {
        // The project's panes: its sessions', its cards', or, in the personal
        // project, those placed nowhere on your own machines (the core's rule).
        val shown = project.shown
        val panes = fleet.machines.flatMap { m ->
            (m.panes + m.agents + m.blocks).filter { p -> shown.shows(p.sessionProject, p.onIssueProject, m.machine.yours) }.map { m to it }
        }

        for ((m, p) in panes) if (p.needsYou) needs += paneNeed(m, p)

        for (b in model.boards) {
            val v = model.views[b.id] ?: continue
            for (r in v.lanes.flatMap { it.rows }) {
                if ((r.lane ?: "").endsWith("done")) continue
                val where = "${b.title} · ${r.words}"
                val a = r.ask
                if (a != null && a.mine) {
                    needs += Need(
                        "ask:${b.id}:${r.id}", a.id, 1, a.createdAt ?: 0, a.askedBy?.takeIf { it.isNotEmpty() } ?: "The board",
                        Standing.ASKS, where, a.question, false, Need.Target.OnBoard(b, r),
                    )
                } else {
                    val worst = r.says().minOrNull()
                    if (worst == Standing.CHECKS_FAILING || worst == Standing.REVIEW) {
                        needs += Need(
                            "row:${b.id}:${r.id}", worst.name, if (worst == Standing.CHECKS_FAILING) 2 else 3, r.updatedAt ?: 0, r.words, worst,
                            b.title, if (worst == Standing.CHECKS_FAILING) "Its checks fail." else "It's ready for review.", false, Need.Target.OnBoard(b, r),
                        )
                    }
                }
            }
        }

        for (s in model.hosted) hostedNeed(s, model)?.let { needs += it }
        // The project's deploys waiting for your approval, as the Inbox lists them (as the iPhone's Needs you).
        for (i in inbox) {
            if (i.kind != "deploy_approval" || i.subject.project != project.id || !i.counted(me)) continue
            needs += Need(
                "deploy:${i.subject.id}", i.id, 1, i.since, i.title, Standing.NEEDS,
                listOfNotNull("Waits for your approval", i.from.name?.let { "planned by $it" }).joinToString(" · "), "", false, Need.Target.Deploy(i),
            )
        }
        // Your to-dos from the project's agents, as the Inbox lists them.
        for (i in inbox) {
            if (!i.isTodo || (i.subject.project ?: project.id) != project.id || i.doneAt != null || i.forTeammate(me)) continue
            needs += Need("todo:${i.id}", i.id, 1, i.since, i.from.name ?: "Your agent", Standing.ASKS, "A to-do for you", i.title, false, Need.Target.Todo(i))
        }
        // Your agents' approval cards, as the Inbox lists them (Arugula #1599).
        for (i in inbox) {
            if (!i.isCard || (i.subject.project ?: project.id) != project.id || i.doneAt != null || i.forTeammate(me)) continue
            needs += Need("card:${i.id}", i.id, 1, i.since, i.from.name ?: "Your agent", Standing.ASKS, "An approval card", i.title, false, Need.Target.Card(i), i.lines)
        }
        // Invites to a team, first (Arugula #2100), as the web's Needs you: the account's, so every project lists them.
        for (i in model.invites) needs += inviteNeed(i)
        val ranked = NeedsCard.ranked(needs, { it.rank }, { it.since }, { it.id })
        needs.clear()
        needs += ranked
        blocked = NeedsCard.blockedBoards(model.boards.mapNotNull { b -> model.views[b.id]?.lanes?.flatMap { it.rows }?.map { it.lane to it.marks } })

        for (b in model.boards) {
            val rows = model.views[b.id]?.lanes?.flatMap { it.rows } ?: emptyList()
            val on = mutableListOf<BoardSession>()
            val flight = rows.filter { it.inFlight }.map { r ->
                val all = r.says().toMutableList()
                for ((m, p) in panes) if (works(r, b.id, m.machine.id, p)) {
                    all += m.standing(p)
                    on += BoardSession(Peeked.Pane(m, p), m.conversations[p.id] ?: p.name, r.words, m.standing(p), m.machine.ownerName)
                }
                for (s in model.hosted) if (r.pointer?.kind == "issue" && s.issueId == r.pointer.id) {
                    all += s.standing
                    on += BoardSession(Peeked.Hosted(s), "Arugula cloud", r.words, s.standing)
                }
                all.minOrNull() ?: Standing.IDLE
            }
            sessions[b.id] = on.sortedWith(compareBy({ it.standing }, { it.name }))
            // Every open card's sessions, for its Work level.
            for (r in rows) {
                if ((r.lane ?: "").endsWith("done")) continue
                val mine = mutableListOf<BoardSession>()
                for ((m, p) in panes) if (works(r, b.id, m.machine.id, p)) mine += BoardSession(Peeked.Pane(m, p), m.conversations[p.id] ?: p.name, r.words, m.standing(p))
                for (s in model.hosted) if (r.pointer?.kind == "issue" && s.issueId == r.pointer.id) mine += BoardSession(Peeked.Hosted(s), "Arugula cloud", r.words, s.standing)
                cards["${b.id}/${r.id}"] = mine.sortedWith(compareBy({ it.standing }, { it.name }))
            }
            var says = listOf(Standing.NEEDS, Standing.ASKS, Standing.FAILED, Standing.CHECKS_FAILING, Standing.WAITS, Standing.QUIET, Standing.WORKING, Standing.CHECKS_RUNNING, Standing.REVIEW)
                .map { st -> st to flight.count { it == st } }.filter { it.second > 0 }.map { (st, n) -> st to "$n ${st.word}" }
            val idle = flight.count { it == Standing.IDLE }
            if (flight.isEmpty()) {
                says = listOf(Standing.IDLE to "nothing in flight")
            } else if (idle > 0) {
                says = says + (Standing.IDLE to if (says.isEmpty()) "$idle in flight" else "$idle more in flight")
            }
            val p = b.progress
            boards += BoardLine(b, b.lead?.let { LeadLine(it, fleet, project) }, p?.done ?: 0, p?.review ?: 0, p?.doing ?: 0, p?.total ?: 0, flight.minOrNull() ?: Standing.IDLE, says, flight.isEmpty())
        }
        boards.sortWith(compareBy({ if (it.still) 1 else 0 }, { it.standing }, { it.board.title.lowercase() }))
    }

    /** Whether a pane works on a row: its agent's card, or the row's attachment of its block. */
    private fun works(r: BoardDetail.Row, board: String, machine: String, p: PaneRow): Boolean {
        p.onIssue?.let { issue ->
            if (p.onBoards.any { it.first == board && it.second == r.id }) return true
            if (r.pointer?.kind == "issue" && issue == r.pointer.id) return true
            if (r.live?.kind == "native" && r.live.number != null && issue.trim() == "#${r.live.number}") return true
        }
        return r.attachments.any { a ->
            a.role == "work" && !a.released && a.pointer.kind == "block" && a.pointer.machine == machine && a.pointer.pane?.trim('%') == p.id.toString()
        }
    }
}

// ---- home

@Composable
fun HomeScreen(api: Api, model: HomeModel, fleet: HomeFleet, live: LiveChat) {
    val project = LocalScope.current.current
    val nav = LocalNav.current
    // A tablet, or a project with no team (no staff room): the list alone; its row opens the chief of staff.
    if (!LocalPhone.current || project?.team == null) {
        return HomeList(api, model, fleet, live) { nav.push(Dest.Staff(it)) }
    }
    // A phone (Arugula #1814): Home, then the chief of staff one swipe right. Back swipes back.
    val pager = rememberPagerState(pageCount = { 2 })
    val coroutines = rememberCoroutineScope()
    BackHandler(enabled = pager.currentPage == 1) { coroutines.launch { pager.animateScrollToPage(0) } }
    HorizontalPager(pager, Modifier.fillMaxSize().testTag("home-pager"), key = { it }) { page ->
        if (page == 0) {
            HomeList(api, model, fleet, live) { coroutines.launch { pager.animateScrollToPage(1) } }
        } else {
            StaffRoomScreen(api, project.id, model, fleet, live, back = false)
        }
    }
}

/** Home's list: [staff] opens the chief of staff of the project it's given. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HomeList(api: Api, model: HomeModel, fleet: HomeFleet, live: LiveChat, staff: (String) -> Unit) {
    val scope = LocalScope.current
    val nav = LocalNav.current
    val coroutines = rememberCoroutineScope()
    val snack = remember { SnackbarHostState() }
    var peek by remember { mutableStateOf<Peeked?>(null) }
    var refreshing by remember { mutableStateOf(false) }
    val project = scope.current

    suspend fun refresh(soon: Boolean = false) {
        val p = scope.current ?: return
        if (soon) model.soon(p.id) else model.load(p.id)
    }
    val toast: (String) -> Unit = { text -> coroutines.launch { snack.showSnackbar(text) } }

    LaunchedEffect(api) { fleet.load() }
    // Control's word, again every half minute; the stream says sooner.
    LaunchedEffect(project?.id) {
        while (isActive) {
            refresh()
            delay(30_000)
        }
    }
    // A message anywhere moves the staff room's count; a board's thread changing is the board changing.
    LaunchedEffect(Unit) {
        snapshotFlow { live.rooms }.collectLatest { if (it > 0) refresh(soon = true) }
    }
    LaunchedEffect(Unit) {
        var was = live.changed.toMap()
        snapshotFlow { live.changed.toMap() }.collectLatest { now ->
            if (now.keys.any { now[it] != was[it] && model.boardOfThread(it) != null }) refresh(soon = true)
            was = now
        }
    }

    val state = HomeState(project, fleet, model, LocalHeading.current?.inbox?.items.orEmpty(), scope.me?.account)
    val needs = state.unfolded(model)
    val ideas = ideaLines(model)
    val boards = state.boards
    // Each list folds to its top few, with Show all past them (Arugula #2115).
    val (ideasTop, ideasMore) = HomeFold.IDEAS.top(ideas)
    val (boardsTop, boardsMore) = HomeFold.BOARDS.top(boards)

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            TabHeading(if (LocalPhone.current) AppTab.OVERVIEW.phoneLabel else AppTab.OVERVIEW.label)
            model.problem?.let { Text(it, Modifier.padding(horizontal = 16.dp), style = Face.mono(11.sp), color = Palette.danger, maxLines = 2) }
            PullToRefreshBox(
                refreshing,
                {
                    coroutines.launch {
                        refreshing = true
                        fleet.load()
                        refresh()
                        refreshing = false
                    }
                },
                Modifier.fillMaxSize(),
            ) {
                LazyColumn(Modifier.fillMaxSize().testTag("home-list")) {
                    // What needs you, first, as one card (Arugula #2113, H1): how
                    // many, a chip a kind, and Next, answered in its row.
                    item { SectionHead(NEEDS_YOU) }
                    item(key = "needs-card") {
                        NeedsCardHead(
                            needs.size, NeedsCard.counts(needs.map { it.kind }), state.blocked, model.loaded,
                            pick = { nav.push(Dest.Needs(it)) }, boards = { nav.select(AppTab.BOARDS) },
                        )
                    }
                    needs.firstOrNull()?.let { n ->
                        item(key = "next-${n.id}|${n.ask}") {
                            NeedItem(n, api, model, peek = { peek = it }, toast = toast, refresh = { soon -> refresh(soon) }) { nav.zoom(it) }
                        }
                    }
                    // The chief of staff (Arugula #1279): the reader's staff
                    // room in the project, a team's only, as chat is a team's.
                    if (project != null && project.team != null) {
                        item { SectionHead("Chief of staff") }
                        item(key = "staff") {
                            val room = model.staffListed(project.id)
                            StaffRow(room, room?.lead?.let { LeadLine(it, fleet, project) }, Modifier.testTag("home-staff").clickable { staff(project.id) })
                            HorizontalDivider(color = Palette.raised)
                        }
                    }
                    if (ideas.isNotEmpty()) {
                        item { SectionHead("New ideas") }
                        items(ideasTop, key = { "idea-${it.issue.id}" }) { line -> IdeaItem(line) }
                        if (ideasMore) item(key = "ideas-all") { ShowAllRow("ideas") { nav.push(Dest.Ideas) } }
                    }
                    item { SectionHead("Boards") }
                    if (model.loaded && boards.isEmpty()) {
                        item { Text("No open boards", Modifier.padding(horizontal = 16.dp, vertical = 6.dp), style = Face.ui(14.sp), color = Palette.dim) }
                    }
                    items(boardsTop, key = { "board-${it.board.id}" }) { b ->
                        // The row zooms to the board; its lead's name opens that agent,
                        // and the board's thread is a button of its own (Arugula #1635).
                        BoardLineRow(
                            b, zoom = { nav.push(Dest.BoardLevel(b.board)) },
                            talk = b.lead?.let { l -> { nav.zoom(listOf(Dest.Work(session = l.opening))) } },
                            thread = { nav.push(Dest.BoardThread(b.board)) },
                        )
                        HorizontalDivider(color = Palette.raised)
                    }
                    // The whole list is the Boards place.
                    if (boardsMore) item(key = "boards-all") { ShowAllRow("boards") { nav.select(AppTab.BOARDS) } }
                    item { Spacer(Modifier.height(24.dp)) }
                }
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }

    peek?.let { p -> SessionPeek(api, p, onDismiss = { peek = null }, toast = toast) }
}

/** Needs you's rows waiting, with what was answered on Home or its whole list folded away. */
private fun HomeState.unfolded(model: HomeModel) = needs.filter { model.folded["${it.id}|${it.ask}"] != true }

/** The New ideas, newest first, each with its session if it has one. */
private fun ideaLines(model: HomeModel) =
    model.ideas.sortedByDescending { it.number }.map { i -> IdeaLine(i, model.hosted.firstOrNull { it.issueId == i.id }) }

@Composable
private fun NeedsNone(loaded: Boolean) =
    Text(if (loaded) "Nothing needs you." else "Looking…", Modifier.padding(horizontal = 16.dp, vertical = 6.dp).testTag("needs-none"), style = Face.ui(14.sp), color = Palette.dim)

/**
 * A row of Needs you, on Home or its whole list: tapped, a session's peek,
 * a board's card ([zoom] to its levels) or the deploy; its answer under it.
 */
@Composable
private fun NeedItem(n: Need, api: Api, model: HomeModel, peek: (Peeked) -> Unit, toast: (String) -> Unit, refresh: suspend (Boolean) -> Unit, zoom: (List<Dest>) -> Unit) {
    val scope = LocalScope.current
    val heading = LocalHeading.current
    val context = LocalContext.current
    val coroutines = rememberCoroutineScope()
    /** A to-do open in its row (Todo.kt). */
    var expanded by remember(n.id) { mutableStateOf(false) }
    val fold = { model.folded["${n.id}|${n.ask}"] = true }
    Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        NeedRow(n, Modifier.testTag("need-${n.id}").clickable {
            when (val t = n.target) {
                is Need.Target.Pane -> peek(Peeked.Pane(t.m, t.p))
                // A board's row zooms to its card's work (Arugula #1634).
                is Need.Target.OnBoard -> zoom(model.levels(t.row?.let { Zoom.Card(t.board.id, it.id) } ?: Zoom.Board(t.board.id)))
                is Need.Target.Session -> peek(Peeked.Hosted(t.s))
                is Need.Target.Deploy -> heading?.let { h -> h.inbox.later { openOnPlatform(context, h.model.url, t.item.subject.url) } }
                is Need.Target.Card -> if (!t.item.seen) heading?.inbox?.later { mark(t.item, seen = true) }
                // Answered by its buttons.
                is Need.Target.Invite -> {}
                is Need.Target.Todo -> {
                    expanded = !expanded
                    if (!t.item.seen) heading?.inbox?.later { mark(t.item, seen = true) }
                }
            }
        })
        val t = n.target
        if (t is Need.Target.Todo) {
            if (expanded && heading != null) {
                TodoAnswer(t.item, heading.inbox) { said ->
                    fold()
                    toast("${n.who}: $said")
                }
            }
        } else {
            NeedAnswer(n, api, model, heading?.inbox) { said ->
                fold()
                if (t is Need.Target.Invite) {
                    toast(said)
                    // Joined, the team's projects come with it.
                    coroutines.launch {
                        scope.load(api)
                        refresh(false)
                    }
                } else {
                    toast("${n.who}: $said")
                    coroutines.launch { refresh(true) }
                }
            }
        }
    }
    HorizontalDivider(color = Palette.raised)
}

/** A New idea: its session's thread, or the issue's when it has none. */
@Composable
private fun IdeaItem(line: IdeaLine) {
    val nav = LocalNav.current
    IdeaRow(line, Modifier.testTag("home-idea-${line.issue.number}").clickable {
        val s = line.session
        if (s != null) nav.push(Dest.Room(ChatRoom.thread(s.room, line.issue.title), thread = s.parent, title = line.issue.title))
        else nav.push(Dest.ObjectThread(line.issue.id, line.issue.title))
    })
    HorizontalDivider(color = Palette.raised)
}

/** Show all, under a list Home folds (Arugula #2115): to the whole list. */
@Composable
private fun ShowAllRow(id: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 11.dp).testTag("home-show-all-$id"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(HomeFold.SHOW_ALL, style = Face.ui(14.sp, FontWeight.Medium), color = Palette.accent)
        Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(16.dp), tint = Palette.accent)
    }
    HorizontalDivider(color = Palette.raised)
}

/**
 * Home's card's head (Arugula #2113, H1): "6 need you" in the display face,
 * then a chip a kind, each opening Needs you at it, and the blocked boards'
 * chip, opening Boards.
 */
@Composable
private fun NeedsCardHead(count: Int, kinds: List<Pair<NeedKind, Int>>, blocked: Int, loaded: Boolean, pick: (NeedKind) -> Unit, boards: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        when {
            count > 0 -> Row(Modifier.testTag("home-needs-count"), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("$count", style = Face.display(44.sp), color = Palette.accent)
                Text(if (count == 1) "needs you" else "need you", Modifier.padding(bottom = 6.dp), style = Face.ui(15.sp, FontWeight.Medium), color = Palette.fg)
            }
            loaded -> Text(NeedsCard.headline(0), Modifier.testTag("home-needs-count"), style = Face.display(36.sp), color = Palette.ok)
            else -> NeedsNone(false)
        }
        if (kinds.isNotEmpty() || blocked > 0) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for ((k, n) in kinds) KindChip(k.chip(n), k.tone, "home-kind-${k.name.lowercase()}") { pick(k) }
                if (blocked > 0) KindChip(NeedsCard.blocked(blocked), Palette.warn, "home-kind-blocked", boards)
            }
        }
    }
}

/** Its chip's edge, as the prototype's: asks accent, approvals peach, reviews info, failed danger, to-dos warn. */
private val NeedKind.tone
    get() = when (this) {
        NeedKind.ASKS -> Palette.accent
        NeedKind.APPROVALS -> Palette.peach
        NeedKind.REVIEWS -> Palette.info
        NeedKind.FAILED -> Palette.danger
        NeedKind.TODOS -> Palette.warn
    }

@Composable
private fun KindChip(text: String, tone: Color, tag: String, onClick: () -> Unit) =
    Text(
        text,
        Modifier.testTag(tag).clip(CircleShape).background(Palette.surface).border(1.dp, tone.copy(alpha = 0.5f), CircleShape)
            .clickable(onClick = onClick).padding(horizontal = 10.dp, vertical = 6.dp),
        style = Face.ui(13.sp, FontWeight.Medium), color = Palette.fg,
    )

/**
 * Needs you, whole, or at the kind a chip on Home's card picked (Arugula
 * #2113). What a row opens goes over it, so Back comes back here.
 */
@Composable
fun NeedsScreen(api: Api, model: HomeModel, fleet: HomeFleet, only: NeedKind? = null) {
    val scope = LocalScope.current
    val nav = LocalNav.current
    val coroutines = rememberCoroutineScope()
    val snack = remember { SnackbarHostState() }
    var peek by remember { mutableStateOf<Peeked?>(null) }
    val toast: (String) -> Unit = { text -> coroutines.launch { snack.showSnackbar(text) } }
    var kind by remember(only) { mutableStateOf(only) }
    val needs = HomeState(scope.current, fleet, model, LocalHeading.current?.inbox?.items.orEmpty(), scope.me?.account).unfolded(model)
        .filter { kind == null || it.kind == kind }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            DetailBar(NEEDS_YOU)
            LazyColumn(Modifier.fillMaxSize().testTag("home-needs-page")) {
                kind?.let { k ->
                    item(key = "only") {
                        Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(k.only, style = Face.ui(13.sp), color = Palette.dim)
                            Text(HomeFold.SHOW_ALL, Modifier.testTag("needs-only-clear").clickable { kind = null }, style = Face.ui(13.sp, FontWeight.Medium), color = Palette.accent)
                        }
                    }
                }
                if (needs.isEmpty()) item { NeedsNone(model.loaded) }
                items(needs, key = { "${it.id}|${it.ask}" }) { n ->
                    NeedItem(n, api, model, peek = { peek = it }, toast = toast, refresh = { soon ->
                        scope.current?.let { if (soon) model.soon(it.id) else model.load(it.id) }
                    }) { levels -> levels.forEach { nav.push(it) } }
                }
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
    peek?.let { p -> SessionPeek(api, p, onDismiss = { peek = null }, toast = toast) }
}

/** The New ideas, whole: their Show all on Home. */
@Composable
fun IdeasScreen(model: HomeModel) {
    Column(Modifier.fillMaxSize()) {
        DetailBar("New ideas")
        LazyColumn(Modifier.fillMaxSize().testTag("home-ideas-page")) {
            items(ideaLines(model), key = { "idea-${it.issue.id}" }) { line -> IdeaItem(line) }
        }
    }
}

/** A row of Needs you: a dot, who, how it stands, where, and what it asks. */
@Composable
internal fun NeedRow(n: Need, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Dot(n.standing.tone)
            Text(n.who, Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(n.standing.word, style = Face.mono(11.sp, FontWeight.Bold), color = n.standing.tone.color)
        }
        Text(n.on, style = Face.mono(11.sp), color = Palette.dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (n.text.isNotEmpty()) Text(n.text, style = if (n.mono) Face.mono(12.sp) else Face.ui(14.sp), color = Palette.subtle, maxLines = 3, overflow = TextOverflow.Ellipsis)
        for (l in n.lines) Text(l, style = Face.mono(11.sp), color = Palette.subtle, maxLines = 4, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun Dot(tone: Tone, size: Int = 7) = Box(Modifier.size(size.dp).clip(CircleShape).background(tone.color))

/**
 * A board on the Overview: its title and count, its lane bar and what's going
 * on, which zoom to the board; under them who leads it, which opens that
 * agent, and the board's thread (Arugula #1635).
 */
@Composable
private fun BoardLineRow(line: BoardLine, zoom: () -> Unit, talk: (() -> Unit)?, thread: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(bottom = 10.dp)) {
        Column(Modifier.fillMaxWidth().clickable(onClick = zoom).testTag("home-board-${line.board.title}").padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 5.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(line.board.title, Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(if (line.total > 0) "${line.done}/${line.total}" else "–", Modifier.testTag("board-count"), style = Face.mono(12.sp, FontWeight.Bold), color = Palette.dim)
            }
            LaneBar(line.done, line.review, line.doing, line.total.coerceAtLeast(1))
            Text(
                buildAnnotatedString {
                    line.says.forEachIndexed { i, (st, words) ->
                        if (i > 0) withStyle(SpanStyle(color = Palette.dim)) { append(" · ") }
                        withStyle(SpanStyle(color = if (st == Standing.IDLE) Palette.dim else st.tone.color)) { append(words) }
                    }
                },
                style = Face.ui(13.sp), maxLines = 2,
            )
        }
        Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val chip = if (talk != null) Modifier.clickable(onClick = talk).testTag("home-lead-${line.board.title}") else Modifier
            LeadChip(line.lead, Modifier.weight(1f, fill = false).then(chip).padding(vertical = 4.dp))
            Spacer(Modifier.weight(1f))
            ThreadButton(thread, Modifier.testTag("home-thread-${line.board.title}"))
        }
    }
}

/** A board's thread, as a button of its own: where a post reaches its lead and anyone mentioned, not the lead alone (Arugula #1635). */
@Composable
fun ThreadButton(onClick: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.clickable(onClick = onClick, onClickLabel = "Its lead and anyone mentioned read it").padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(Icons.AutoMirrored.Outlined.Chat, null, Modifier.size(13.dp), tint = Palette.accent)
        Text("BOARD THREAD", style = Face.mono(11.sp, FontWeight.Bold), color = Palette.accent)
    }
}

/** Under a conversation's heading: who you're talking to, and where what you post goes (Arugula #1635). */
@Composable
fun WhoLine(text: String) = Text(text, Modifier.testTag("who-line"), style = Face.ui(12.sp), color = Palette.dim)

/**
 * Who leads a board or a staff room, on one line: a dot for how its session
 * stands (hollow where nothing here tells), its name, a teammate's with
 * theirs, and its machine; or nobody.
 */
@Composable
fun LeadChip(lead: LeadLine?, modifier: Modifier = Modifier, none: String = "No lead") {
    if (lead == null) {
        Text(none, modifier, style = Face.mono(11.sp), color = Palette.dim, maxLines = 1)
        return
    }
    val tone = lead.standing?.tone?.color ?: Palette.dim
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = tone)) { append(if (lead.standing == null) "○ " else "● ") }
            withStyle(SpanStyle(color = Palette.dim)) { append("Led by ") }
            withStyle(SpanStyle(color = Palette.fg, fontWeight = FontWeight.Bold)) { append(lead.name) }
            withStyle(SpanStyle(color = Palette.dim)) { append(if (lead.machine.isEmpty()) "" else " on ${lead.machine}") }
            lead.standing?.takeIf { it != Standing.IDLE }?.let { st -> withStyle(SpanStyle(color = tone)) { append(" · ${st.word(lead.who)}") } }
        },
        modifier, style = Face.mono(11.sp), maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

/**
 * A lead over its conversation: its chip, whose name opens that agent over
 * the conversation, so Back comes back to it (Arugula #1635), and Peek at its
 * session when a machine here has it.
 */
@Composable
fun LeadHeading(lead: LeadLine?, tag: String, none: String = "No lead", peek: (Peeked) -> Unit) {
    val nav = LocalNav.current
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val talk = if (lead != null) Modifier.clickable(onClickLabel = "Opens the lead") { nav.push(Dest.Work(session = lead.opening)) } else Modifier
        LeadChip(lead, Modifier.weight(1f).then(talk).testTag(tag), none)
        lead?.peeked?.let { p ->
            Text("PEEK", Modifier.clickable { peek(p) }.padding(vertical = 4.dp, horizontal = 2.dp).testTag("lead-peek"), style = Face.mono(11.sp, FontWeight.Bold), color = Palette.accent)
        }
    }
}

/** The staff room on the Overview: ask the chief of staff, who leads it, and how many messages wait there. */
@Composable
private fun StaffRow(room: ChatRoom?, lead: LeadLine?, modifier: Modifier) {
    Column(modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(Icons.Outlined.SupervisorAccount, null, Modifier.size(18.dp), tint = Palette.accent)
            Text("Ask your chief of staff", Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (room != null && room.unread > 0) {
                Text(
                    "${room.unread}", Modifier.clip(CircleShape).background(Palette.accent).padding(horizontal = 6.dp, vertical = 1.dp),
                    style = Face.mono(11.sp, FontWeight.Bold), color = Palette.void,
                )
            }
        }
        LeadChip(lead, none = "Nobody leads it yet")
    }
}

// ---- the staff room

/**
 * The reader's staff room in a project (Arugula #1275, #1279): them and
 * their own agents, where they talk to the chief of staff, the session that
 * leads it. Its lead over it, with a peek at its session.
 */
@Composable
fun StaffRoomScreen(api: Api, project: String, model: HomeModel, fleet: HomeFleet, live: LiveChat, back: Boolean = true) {
    var peek by remember { mutableStateOf<Peeked?>(null) }
    val snack = remember { SnackbarHostState() }
    val coroutines = rememberCoroutineScope()
    val toast: (String) -> Unit = { t -> coroutines.launch { snack.showSnackbar(t) } }
    val shown = LocalScope.current.projects.firstOrNull { it.id == project }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            DetailBar("Chief of staff", back = back)
            Loaded(key = project, load = { model.staff(project) }) { room, _ ->
                ChatRoomScreen(api, room, live, title = "Chief of staff", bar = false, heading = {
                    // The rooms list is the newer word on who leads it.
                    val lead = (model.staffListed(project) ?: room).lead
                    Column(Modifier.fillMaxWidth().background(Palette.void).padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        LeadHeading(lead?.let { LeadLine(it, fleet, shown) }, "staff-lead", "Nobody leads it yet") { peek = it }
                        Text(
                            if (lead == null) "Only you and your own agents are here. What you post waits until one of your sessions takes the lead."
                            else "Only you and your own agents are here. What you post reaches the session that leads it.",
                            style = Face.ui(12.sp), color = Palette.dim,
                        )
                    }
                })
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
    peek?.let { p -> SessionPeek(api, p, onDismiss = { peek = null }, toast = toast) }
}

/** Who leads it: a session on a machine, or nobody. A chief of staff's
 * session reads by [project]'s name, when it's that project's (Arugula #1457). */
fun leadWords(l: Lead?, project: Project? = null): String {
    l ?: return "No lead"
    val on = l.machineName?.takeIf { it.isNotEmpty() }?.let { " on $it" } ?: ""
    return "Led by ${sessionLabel(l.session, project)}$on"
}

// ---- a board's thread

/**
 * A board's thread: its lane bar, who leads it and its grant (with Revoke,
 * or Run this board) over the conversation, which reaches the session that
 * leads it, and the sessions on its cards, each opening its peek. Board
 * opens its lanes.
 */
@Composable
fun BoardThreadScreen(api: Api, board: Board, model: HomeModel, fleet: HomeFleet, live: LiveChat) {
    val nav = LocalNav.current
    var peek by remember { mutableStateOf<Peeked?>(null) }
    val snack = remember { SnackbarHostState() }
    val coroutines = rememberCoroutineScope()
    val sessions = HomeState(LocalScope.current.current, fleet, model).sessions[board.id] ?: emptyList()
    val toast: (String) -> Unit = { t -> coroutines.launch { snack.showSnackbar(t) } }
    val boardButton: @Composable () -> Unit = {
        Text("BOARD", Modifier.clickable { nav.push(Dest.Lanes(board)) }.padding(6.dp).testTag("open-board"), style = Face.mono(12.sp, FontWeight.Bold), color = Palette.accent)
    }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            DetailBar(board.title, trailing = boardButton)
            Loaded(key = board.id, load = { model.thread(board) }) { room, _ ->
                ChatRoomScreen(api, room, live, title = board.title, bar = false, heading = { BoardThreadHeading(api, board, model, fleet, sessions, toast) { peek = it } })
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
    peek?.let { p -> SessionPeek(api, p, onDismiss = { peek = null }, toast = toast) }
}

@Composable
private fun BoardThreadHeading(api: Api, board: Board, model: HomeModel, fleet: HomeFleet, sessions: List<BoardSession>, toast: (String) -> Unit, peek: (Peeked) -> Unit) {
    val line = model.boards.firstOrNull { it.id == board.id } ?: board
    val p = line.progress
    val total = p?.total ?: 0
    val done = p?.done ?: 0
    val review = p?.review ?: 0
    val doing = p?.doing ?: 0
    Column(Modifier.fillMaxWidth().background(Palette.void).padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        LaneBar(done, review, doing, total.coerceAtLeast(1))
        Text("$done done · $review review · $doing doing · ${(total - done - review - doing).coerceAtLeast(0)} next", style = Face.mono(11.sp), color = Palette.dim)
        LeadHeading(line.lead?.let { LeadLine(it, fleet, LocalScope.current.current) }, "board-lead", peek = peek)
        WhoLine("Talking in ${line.title}'s thread: a post goes to the board's thread, where its lead and anyone mentioned read it.")
        BoardGrantLine(api, line, model, toast)
        if (sessions.isNotEmpty()) {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (s in sessions) {
                    ToneCard(s.standing.tone, Modifier.widthIn(max = 240.dp).clickable { peek(s.peeked) }) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Dot(s.standing.tone, 6)
                            Text(s.name, style = Face.ui(13.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Text("${s.card} · ${s.word}", style = Face.mono(10.sp), color = Palette.dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

/** What Lead this board says once its card is asked for: the web's words (Arugula #1416, #1829). The card is in Needs you here too, with its lines and Approve and Deny (#1459). */
const val RUN_BOARD_ASKED = "Lead this board: approve its card in Needs you."
const val RUN_BOARD_AGAIN = "Its Lead this board card is waiting in Needs you."

/**
 * The board's grant to start agents, under who leads it (Arugula #1456, the
 * web's #1416): where its lead runs, which machines its issue agents may use,
 * how many at once and until when, with Revoke for the person who gave it.
 * A board with no lead and no grant, in a team's project (a staff room is a
 * team's), offers Lead this board, whose card goes in the reader's Needs you (#1459).
 */
@Composable
fun BoardGrantLine(api: Api, board: Board, model: HomeModel, toast: (String) -> Unit) {
    val team = LocalScope.current.current?.team != null
    val coroutines = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    val g = model.views[board.id]?.grant
    if (g == null) {
        if (board.lead != null || board.closedAt != null || !team) return
        AnswerButton("Lead this board", Modifier.testTag("board-run"), primary = true, enabled = !busy) {
            busy = true
            coroutines.launch {
                try {
                    val r = api.post("/api/boards/${board.id}/run")
                    toast(if (r.optBoolean("again")) RUN_BOARD_AGAIN else RUN_BOARD_ASKED)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    toast("Couldn't ask to run it: ${describe(e)}")
                } finally {
                    busy = false
                }
            }
        }
        return
    }
    Text(g.line, Modifier.testTag("board-grant-line"), style = Face.mono(11.sp), color = Palette.subtle)
    if (g.mine) {
        AnswerButton("Revoke", Modifier.testTag("board-grant-revoke"), enabled = !busy) {
            busy = true
            coroutines.launch {
                try {
                    model.put(board.id, BoardDetail.of(api.delete("/api/boards/${board.id}/grant")))
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    toast("Couldn't change it: ${describe(e)}")
                } finally {
                    busy = false
                }
            }
        }
    }
}

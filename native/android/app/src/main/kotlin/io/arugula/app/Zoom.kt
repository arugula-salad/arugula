// The Overview zoom (Arugula #1634, the iPhone's #1304, the web's #1287): the
// Overview is the Project level, a board's row zooms to its Board level and a
// ticket there to its Work level, and Back, or the path bar over each level,
// zooms out. The levels are the Overview's stack. Each has an address, the
// web's paths (web/src/platform/paths.ts) under `arugula://`, so a link opens
// any of them:
//
//   arugula://p/:project                        the Overview, in that project
//   arugula://p/:project/board/:board           a board's Board level
//   arugula://p/:project/board/:board/card/:row a card's Work level
//   arugula://p/:project/work/:session          a session on no card, by its
//                                               key: `pane:MACHINE:PANE`,
//                                               `hosted:SESSION` or the web's
//                                               `MACHINE#SESSION`
//
// The web's own `https://…/p/…` links on control read the same.

package io.arugula.app

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder

/** How far in the Overview is zoomed, below its Project level. */
sealed interface Zoom {
    data class Board(val board: String) : Zoom

    data class Card(val board: String, val row: String) : Zoom

    /** A session on no card, by its key. */
    data class Work(val key: String) : Zoom
}

/** An address: a project, and how far in. */
data class ZoomRoute(val project: String, val zoom: Zoom?) {
    /** Its address in the app. */
    val url: String
        get() = "arugula://p/$project" + when (val z = zoom) {
            is Zoom.Board -> "/board/${z.board}"
            is Zoom.Card -> "/board/${z.board}/card/${z.row}"
            is Zoom.Work -> "/work/${URLEncoder.encode(z.key, "UTF-8").replace("+", "%20")}"
            null -> ""
        }

    companion object {
        /**
         * `arugula://p/…`, or the web's `https://…/p/…` when it's on [control]'s
         * host (the web's pages elsewhere aren't Arugula's); null for any other link.
         */
        fun parse(link: String, control: String? = null): ZoomRoute? {
            val u = runCatching { URI(link) }.getOrNull() ?: return null
            var parts = (u.rawPath ?: "").split("/").filter { it.isNotEmpty() }
            when (u.scheme) {
                "arugula" -> if (u.host != "p") return null
                "https", "http" -> {
                    val home = control?.let { runCatching { URI(it) }.getOrNull() } ?: return null
                    if (u.host == null || !u.host.equals(home.host, ignoreCase = true) || u.port != home.port) return null
                    if (parts.firstOrNull() != "p") return null
                    parts = parts.drop(1)
                }
                else -> return null
            }
            val project = parts.firstOrNull()?.let { id(it, "prj_") } ?: return null
            val rest = parts.drop(1)
            val zoom: Zoom? = when {
                rest.isEmpty() -> null
                rest.size == 2 && rest[0] == "board" -> Zoom.Board(id(rest[1], "brd_") ?: return null)
                rest.size == 4 && rest[0] == "board" && rest[2] == "card" -> {
                    val board = id(rest[1], "brd_") ?: return null
                    if (!rest[3].startsWith("row_")) return null
                    Zoom.Card(board, rest[3])
                }
                rest.size == 2 && rest[0] == "work" -> {
                    val key = runCatching { URLDecoder.decode(rest[1].replace("+", "%2B"), "UTF-8") }.getOrNull()
                    if (key.isNullOrEmpty() || key.length > 200) return null
                    Zoom.Work(key)
                }
                else -> return null
            }
            return ZoomRoute(project, zoom)
        }

        /** An id from a path's segment, without the slug the web puts after it (`prj_8f2k…-arugula`). */
        private fun id(segment: String, prefix: String): String? {
            val s = runCatching { URLDecoder.decode(segment.replace("+", "%2B"), "UTF-8") }.getOrDefault(segment)
            if (!s.startsWith(prefix)) return null
            val id = s.substringBefore("-")
            return id.takeIf { it.length > prefix.length }
        }
    }
}

/** Open an address in the app: true when it was one (the Overview zooms to it), false for any other link. */
val LocalAddress = staticCompositionLocalOf<(String) -> Boolean> { { false } }

/** One of the project's boards, by its id; a closed one by its id alone. */
fun HomeModel.board(id: String) = boards.firstOrNull { it.id == id } ?: Board(id, "A board", null, null, null, null)

/** The Overview's stack for a level of the current project: nil is the Project level, the Overview itself. */
fun HomeModel.levels(z: Zoom?): List<Dest> = when (z) {
    null -> emptyList()
    is Zoom.Board -> listOf(Dest.BoardLevel(board(z.board)))
    is Zoom.Card -> board(z.board).let { listOf(Dest.BoardLevel(it), Dest.Work(it, z.row)) }
    is Zoom.Work -> listOf(Dest.Work(session = z.key))
}

/**
 * A session's key, back to what it names on the machines and in Arugula
 * cloud: a pane by its machine and number, a hosted session, or the web's
 * `MACHINE#SESSION` (a machine's session, by its agent pane, else its pane
 * that most wants you).
 */
fun peekedOf(key: String, fleet: HomeFleet, model: HomeModel): Peeked? {
    if (key.startsWith("hosted:")) {
        val id = key.removePrefix("hosted:")
        return model.hosted.firstOrNull { it.session == id }?.let { Peeked.Hosted(it) }
    }
    if (key.startsWith("pane:")) {
        val parts = key.split(":")
        val pane = parts.getOrNull(2)?.toIntOrNull() ?: return null
        if (parts.size != 3) return null
        val m = fleet.find(parts[1]) ?: return null
        val p = (m.agents + m.panes).firstOrNull { it.id == pane } ?: return null
        return Peeked.Pane(m, p)
    }
    val parts = key.split("#")
    val session = parts.getOrNull(1)?.toIntOrNull() ?: return null
    if (parts.size != 2) return null
    val m = fleet.find(parts[0]) ?: return null
    val tabs = m.sessions.firstOrNull { it.id == session }?.tabs ?: return null
    return (m.agents + m.panes).filter { it.tab in tabs }
        .minWithOrNull(compareBy({ if (it.isAgent) 0 else 1 }, { it.standing }))?.let { Peeked.Pane(m, it) }
}

/**
 * What a session was called where it was opened from (a lead's chip names its
 * session), by its key: until its machine names its conversation, the Work
 * level calls it that.
 */
object ZoomNames {
    val names = mutableMapOf<String, String>()
}

/** Its session's key: its pane's when a machine here tells of it, else `lead:MACHINE:SESSION`, which the Work level says it can't reach. */
val LeadLine.key: String get() = peeked?.id ?: "lead:${lead.machine}:${lead.session}"

/** Its key, with its name kept for the Work level to call it by. */
val LeadLine.opening: String
    get() = key.also { ZoomNames.names[it] = label }

/**
 * What a session is called: its conversation's title, an agent block's own,
 * else its session's name (a lead's, as its chip names it), else what the
 * pane shows; a hosted one by its card.
 */
val Peeked.name: String
    get() = when (this) {
        is Peeked.Pane -> m.conversations[p.id] ?: ZoomNames.names[id]
            ?: (if (p.isAgent) null else m.sessions.firstOrNull { p.tab in it.tabs }?.name) ?: p.name
        is Peeked.Hosted -> s.issueNumber?.let { "#$it ${s.issueTitle}" } ?: "Arugula cloud"
    }

/** Where it runs. */
val Peeked.place: String
    get() = when (this) {
        is Peeked.Pane -> m.machine.name
        is Peeked.Hosted -> "Arugula cloud"
    }

val Peeked.standing: Standing
    get() = when (this) {
        is Peeked.Pane -> m.standing((m.agents + m.panes).firstOrNull { it.id == p.id } ?: p)
        is Peeked.Hosted -> s.standing
    }

// ---- the path bar

/**
 * Over a Board or a Work level: where it is, each part zooming back out to its
 * level (Overview › Launch › #12 · Fix the installer). Its last part's state is
 * the level's address.
 */
@Composable
fun ZoomPath(project: String, here: Zoom, board: Board? = null, work: String? = null) {
    val nav = LocalNav.current
    Column(Modifier.fillMaxWidth().background(Palette.void)) {
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            val address = ZoomRoute(project, here).url
            PathPart("Overview", "zoom-path-overview") { nav.zoom(emptyList()) }
            if (board != null) {
                PathSep()
                if (work == null) PathLeaf(board.title, address) else PathPart(board.title, "zoom-path-board") { nav.zoom(listOf(Dest.BoardLevel(board))) }
            }
            if (work != null) {
                PathSep()
                PathLeaf(work, address)
            }
        }
        HorizontalDivider(color = Palette.raised)
    }
}

@Composable
private fun PathPart(text: String, tag: String, onClick: () -> Unit) =
    Text(text, Modifier.clickable(onClick = onClick).padding(vertical = 2.dp).testTag(tag), style = Face.mono(12.sp), color = Palette.accent, maxLines = 1)

@Composable
private fun PathLeaf(text: String, address: String) = Text(
    text, Modifier.widthIn(max = 280.dp).testTag("zoom-path").semantics { stateDescription = address },
    style = Face.mono(12.sp, FontWeight.Bold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis,
)

@Composable
private fun PathSep() = Text("›", style = Face.mono(12.sp), color = Palette.dim)

// ---- the Board level

/** A board, zoomed to from the Overview: its goal and progress and its open tickets, each zooming to its Work level. Its thread and its lanes are a tap away. */
@Composable
fun BoardLevelScreen(api: Api, board: Board, model: HomeModel) {
    val nav = LocalNav.current
    val project = LocalScope.current.current ?: return
    val line = model.boards.firstOrNull { it.id == board.id } ?: board
    val trailing: @Composable () -> Unit = {
        Row {
            Text("THREAD", Modifier.clickable { nav.push(Dest.BoardThread(line)) }.padding(6.dp).testTag("board-thread"), style = Face.mono(12.sp, FontWeight.Bold), color = Palette.accent)
            Text("LANES", Modifier.clickable { nav.push(Dest.Lanes(line)) }.padding(6.dp).testTag("open-board"), style = Face.mono(12.sp, FontWeight.Bold), color = Palette.accent)
        }
    }
    Column(Modifier.fillMaxSize().testTag("board-level")) {
        DetailBar(line.title, trailing = trailing)
        ZoomPath(project.id, Zoom.Board(board.id), board = line)
        val tickets: @Composable (BoardDetail) -> Unit = { v -> Tickets(line, v) { r -> nav.push(Dest.Work(line, r.id)) } }
        val view = model.views[board.id]
        LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(vertical = 16.dp)) {
            item { BoardHead(line) }
            item {
                if (view != null) {
                    tickets(view)
                } else {
                    Box(Modifier.fillMaxWidth().height(160.dp)) {
                        Loaded(key = board.id, load = { BoardDetail.of(api.get("/api/boards/${board.id}")) }) { v, _ -> tickets(v) }
                    }
                }
            }
        }
    }
}

@Composable
private fun BoardHead(b: Board) {
    val p = b.progress
    val total = p?.total ?: 0
    val done = p?.done ?: 0
    val review = p?.review ?: 0
    val doing = p?.doing ?: 0
    Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        b.goal?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Face.ui(14.sp), color = Palette.subtle, maxLines = 4, overflow = TextOverflow.Ellipsis) }
        LaneBar(done, review, doing, total.coerceAtLeast(1))
        Text("$done done · $review review · $doing doing · ${(total - done - review - doing).coerceAtLeast(0)} next", style = Face.mono(11.sp), color = Palette.dim)
    }
}

/** The board's open tickets by lane, each on a line. */
@Composable
private fun Tickets(board: Board, v: BoardDetail, open: (BoardDetail.Row) -> Unit) {
    val lanes = v.lanes.filter { !it.id.endsWith("done") }
    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        for (lane in lanes) {
            if (lane.rows.isEmpty()) continue
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Caps("${lane.title} · ${lane.rows.size}")
                for (r in lane.rows) {
                    TicketLine(r, laneTone(lane.id), Modifier.clickable { open(r) }.testTag("ticket-${r.live?.number ?: r.id}"))
                }
            }
        }
        if (lanes.all { it.rows.isEmpty() }) Text("No open tickets", style = Face.ui(14.sp), color = Palette.dim)
    }
}

/** A ticket on the Board level, on a line: its number and title, and what it says of itself. */
@Composable
private fun TicketLine(row: BoardDetail.Row, tone: Tone, modifier: Modifier) {
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(Palette.surface).padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Dot(tone)
        Text(row.words, Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.Medium), color = Palette.fg, maxLines = 2, overflow = TextOverflow.Ellipsis)
        row.says().minOrNull()?.let { Text(it.word, style = Face.mono(11.sp, FontWeight.Bold), color = it.tone.color) }
        Text("›", style = Face.mono(13.sp), color = Palette.muted)
    }
}

// ---- the Work level

/** A card's work, or one session's on no card: the sessions doing it, each opening its terminal (a pane's) or its peek. */
@Composable
fun WorkLevelScreen(api: Api, d: Dest.Work, model: HomeModel, fleet: HomeFleet) {
    val nav = LocalNav.current
    val project = LocalScope.current.current ?: return
    var peek by remember { mutableStateOf<Peeked?>(null) }
    val snack = remember { SnackbarHostState() }
    val coroutines = rememberCoroutineScope()
    val toast: (String) -> Unit = { t -> coroutines.launch { snack.showSnackbar(t) } }
    val board = d.board?.let { b -> model.boards.firstOrNull { it.id == b.id } ?: b }
    val card = board?.let { b -> d.row?.let { r -> model.views[b.id]?.lanes?.flatMap { it.rows }?.firstOrNull { it.id == r } } }
    val lone = d.session?.let { peekedOf(it, fleet, model) }
    val sessions = when {
        board != null && d.row != null -> HomeState(project, fleet, model).cards["${board.id}/${d.row}"].orEmpty()
        lone != null -> listOf(BoardSession(lone, lone.name, "", lone.standing))
        else -> emptyList()
    }
    // A lead whose machine isn't here: its name and machine, from its key.
    val away = d.session?.takeIf { it.startsWith("lead:") }?.removePrefix("lead:")?.split(":", limit = 2)
    val title = card?.words ?: lone?.name ?: away?.getOrNull(1) ?: if (d.session == null) "A card" else "A session"
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().testTag("work-level")) {
            DetailBar(title)
            ZoomPath(project.id, if (board != null) Zoom.Card(board.id, d.row.orEmpty()) else Zoom.Work(d.session.orEmpty()), board = board, work = title)
            LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (sessions.isEmpty()) {
                    item {
                        Text(
                            if (d.session == null) (if (model.loaded) "No agent works on this card yet." else "Looking…")
                            else if (away != null) {
                                val machine = fleet.directory.firstOrNull { it.id == away[0] }?.name ?: "its machine"
                                "${away.getOrNull(1) ?: "It"} runs on $machine, which this phone doesn't reach now."
                            } else "This session isn't on a machine this phone reaches.",
                            Modifier.testTag("work-none"), style = Face.ui(14.sp), color = Palette.dim,
                        )
                    }
                }
                items(sessions, key = { it.peeked.id }) { s ->
                    WorkSessionRow(s, peek = { peek = it }) { m, p -> nav.push(Dest.Terminal(m.machine.id, p.id, p.tab)) }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
    peek?.let { p -> SessionPeek(api, p, onDismiss = { peek = null }, toast = toast) }
}

/** One session at the Work level: how it stands, and its terminal or peek. */
@Composable
private fun WorkSessionRow(session: BoardSession, peek: (Peeked) -> Unit, terminal: (MachineSession, PaneRow) -> Unit) {
    ToneCard(session.standing.tone, Modifier.testTag("work-session-${session.peeked.id}")) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Dot(session.standing.tone, 8)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(session.name, style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    session.peeked.place + if (session.standing == Standing.IDLE) "" else " · ${session.standing.word}",
                    style = Face.mono(11.sp), color = Palette.dim, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            val p = session.peeked
            if (p is Peeked.Pane && !p.p.isAgent) {
                AnswerButton("Open terminal", Modifier.testTag("work-terminal-${p.p.id}"), primary = true) { terminal(p.m, p.p) }
            } else {
                AnswerButton("Peek", Modifier.testTag("work-peek-${p.id}")) { peek(p) }
            }
        }
    }
}

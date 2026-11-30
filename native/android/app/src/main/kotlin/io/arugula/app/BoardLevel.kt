// The Board level (Arugula #1636, the iPhone's #1306, the web's #1288): a
// board zoomed to from the Overview. Its goal and progress, with All lanes; a
// card for its lead, with Talk to the lead (that agent) and Board thread as
// two buttons, and its grant with Revoke or Run this board (Arugula #1456);
// and its open tickets as the board groups them, each with its PR or checks,
// a word for how it stands and the agents on it, whose names open them. A
// ticket zooms to its Work level. Done tickets fold into one line. On a
// tablet the groups sit in columns; on a phone they stack.

package io.arugula.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material.icons.outlined.ViewWeek
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

@Composable
fun BoardLevelScreen(api: Api, board: Board, model: HomeModel, fleet: HomeFleet) {
    val nav = LocalNav.current
    val project = LocalScope.current.current ?: return
    val snack = remember { SnackbarHostState() }
    val coroutines = rememberCoroutineScope()
    val toast: (String) -> Unit = { t -> coroutines.launch { snack.showSnackbar(t) } }
    var allDone by rememberSaveable(board.id) { mutableStateOf(false) }
    val line = model.boards.firstOrNull { it.id == board.id } ?: board
    val state = HomeState(project, fleet, model)
    val lead = line.lead?.let { LeadLine(it, fleet, project) }
    val leads = line.lead?.let { l -> model.boards.count { it.lead?.machine == l.machine && it.lead.session == l.session } } ?: 0
    val talk: (String) -> Unit = { key -> nav.push(Dest.Work(session = key)) }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().testTag("board-level")) {
            DetailBar(line.title)
            ZoomPath(project.id, Zoom.Board(board.id), board = line)
            BoxWithConstraints(Modifier.fillMaxSize()) {
                // As the iPad's adaptive grid: a column per 320dp or so.
                val columns = ((maxWidth - 32.dp) / 334.dp).toInt().coerceIn(1, 3)
                val tickets: @Composable (BoardDetail) -> Unit = { v ->
                    Tickets(v, state, board.id, columns, allDone, { allDone = !allDone }, open = { r -> nav.push(Dest.Work(line, r.id)) }, talk = talk)
                }
                val view = model.views[board.id]
                LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                    item { Head(line) { nav.push(Dest.Lanes(line)) } }
                    item {
                        LeadCard(lead, leads, talk = lead?.let { l -> { talk(l.opening) } }, thread = { nav.push(Dest.BoardThread(line)) }) {
                            BoardGrantLine(api, line, model, toast)
                        }
                    }
                    item {
                        if (view != null) {
                            tickets(view)
                        } else {
                            Box(Modifier.fillMaxWidth().height(160.dp)) {
                                Loaded(key = board.id, load = { BoardDetail.of(api.get("/api/boards/${board.id}")) }) { v, _ -> tickets(v) }
                            }
                        }
                    }
                    item { Spacer(Modifier.height(24.dp)) }
                }
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
}

/** Its goal, the counts with All lanes, and its lane bar. */
@Composable
private fun Head(b: Board, lanes: () -> Unit) {
    val p = b.progress
    val total = p?.total ?: 0
    val done = p?.done ?: 0
    val review = p?.review ?: 0
    val doing = p?.doing ?: 0
    Column(Modifier.widthIn(max = 760.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        b.goal?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Face.ui(14.sp), color = Palette.subtle, maxLines = 5, overflow = TextOverflow.Ellipsis) }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            Count(done, "done", Tone.OK, of = total)
            if (review > 0) Count(review, "review", Tone.ACCENT)
            if (doing > 0) Count(doing, "doing", Tone.WARN)
            Spacer(Modifier.weight(1f))
            Row(
                Modifier.clickable(onClick = lanes).padding(vertical = 4.dp).testTag("open-board"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(Icons.Outlined.ViewWeek, null, Modifier.size(14.dp), tint = Palette.accent)
                Text("ALL LANES", style = Face.mono(11.sp, FontWeight.Bold), color = Palette.accent)
            }
        }
        LaneBar(done, review, doing, total.coerceAtLeast(1), Modifier.height(10.dp))
    }
}

/**
 * Who leads a board, as a card: its name, how its session stands, its
 * machine and how many boards it leads, with Talk to the lead (that agent)
 * and Board thread (where its lead and anyone mentioned read a post) as two
 * buttons. With no lead, it says so. [grant] is the board's grant to start
 * agents, with Revoke for the person who gave it, or Run this board on a
 * board with neither (Arugula #1456).
 */
@Composable
private fun LeadCard(lead: LeadLine?, leads: Int, talk: (() -> Unit)?, thread: () -> Unit, grant: @Composable () -> Unit) {
    ToneCard(lead?.standing?.tone ?: Tone.MUTED, Modifier.widthIn(max = 760.dp).testTag("lead-card")) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Caps("Lead")
            if (lead != null) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(Modifier.size(8.dp).clip(CircleShape).background(lead.standing?.tone?.color ?: Palette.dim))
                    Text(lead.name, Modifier.testTag("lead-card-name"), style = Face.ui(17.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(facts(lead, leads), style = Face.mono(11.sp), color = Palette.dim, maxLines = 2, overflow = TextOverflow.Ellipsis)
            } else {
                Text("No lead", Modifier.testTag("lead-card-name"), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.subtle)
                Text("Nobody leads this board: a post in its thread waits for one.", style = Face.ui(12.sp), color = Palette.dim)
            }
            grant()
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (talk != null) AnswerButton("Talk to the lead", Modifier.testTag("lead-talk"), primary = true, onClick = talk)
                AnswerButton("Board thread", Modifier.testTag("board-thread"), onClick = thread)
            }
        }
    }
}

private fun facts(l: LeadLine, leads: Int): String {
    val bits = mutableListOf<String>()
    if (l.machine.isNotEmpty()) bits += "on ${l.machine}"
    bits += l.standing?.let { if (it == Standing.IDLE) "quiet" else it.word(l.who) } ?: "not reached from here"
    if (leads > 1) bits += "leads $leads boards"
    return bits.joinToString(" · ")
}

/** Doing, then Review, then Next. */
private fun rank(r: BoardDetail.Row) = when (r.lane ?: "") {
    "lane_doing", "doing" -> 0
    "lane_review", "review" -> 1
    else -> 2
}

/**
 * The open tickets, as the board groups them (its groups in its order, then
 * those in none), Doing, then Review, then Next in each; then Done, folded.
 */
@Composable
private fun Tickets(
    v: BoardDetail, state: HomeState, board: String, columns: Int, allDone: Boolean, fold: () -> Unit,
    open: (BoardDetail.Row) -> Unit, talk: (String) -> Unit,
) {
    val rows = v.lanes.flatMap { it.rows }
    val open0 = rows.filter { !(it.lane ?: "").endsWith("done") }.sortedBy { rank(it) }
    val done = rows.filter { (it.lane ?: "").endsWith("done") }.sortedByDescending { it.updatedAt ?: 0 }
    val groups = v.groups.entries.map { it.key as String? to it.value } + (null to "Not in a group")
    val shown = groups.mapNotNull { (id, title) ->
        val mine = open0.filter { r -> if (id == null) r.group !in v.groups else r.group == id }
        if (mine.isEmpty()) null else (if (id == null && v.groups.isEmpty()) "Open tickets" else title) to mine
    }
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        if (open0.isEmpty()) Text("No open tickets", style = Face.ui(14.sp), color = Palette.dim)
        for (band in shown.chunked(columns)) {
            Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                for ((title, mine) in band) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Caps("$title · ${mine.size}")
                        for (r in mine) TicketCard(r, state.cards["$board/${r.id}"].orEmpty(), { open(r) }, talk)
                    }
                }
                repeat(columns - band.size) { Spacer(Modifier.weight(1f)) }
            }
        }
        if (done.isNotEmpty()) {
            Row(
                Modifier.clickable(onClick = fold).padding(vertical = 4.dp).testTag("board-done"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(if (allDone) Icons.Outlined.ExpandMore else Icons.Outlined.ChevronRight, null, Modifier.size(14.dp), tint = Palette.ok)
                Text(if (done.size == 1) "1 done ticket" else "${done.size} done tickets", style = Face.mono(12.sp, FontWeight.Bold), color = Palette.ok)
            }
            if (allDone) {
                Column {
                    for (r in done) {
                        DoneRow(r)
                        HorizontalDivider(color = Palette.raised.copy(alpha = 0.6f))
                    }
                }
            }
        }
    }
}

/**
 * A ticket on the Board level: its number and title, its PR or checks, a word
 * for how it stands, and the agents on it, whose names open them. It zooms to
 * its Work level.
 */
@Composable
private fun TicketCard(row: BoardDetail.Row, agents: List<BoardSession>, open: () -> Unit, talk: (String) -> Unit) {
    val (word, tone) = row.word(agents)
    ToneCard(tone, Modifier.testTag("ticket-card-${row.live?.number ?: row.id}"), glow = tone == Tone.ACCENT) {
        Column(Modifier.fillMaxWidth().clickable(onClick = open).testTag("ticket-${row.live?.number ?: row.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(row.words, Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 3, overflow = TextOverflow.Ellipsis)
                Text(word, Modifier.testTag("ticket-word"), style = Face.mono(11.sp, FontWeight.Bold), color = tone.color)
            }
            (row.prLine ?: if (agents.isEmpty()) "no agent yet" else null)?.let {
                Text(it, style = Face.mono(11.sp), color = Palette.dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (agents.isNotEmpty()) {
            FlowRow(Modifier.padding(top = 7.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for (a in agents) {
                    Row(
                        Modifier.clip(CircleShape).background(Palette.surface).border(BorderStroke(1.dp, a.standing.tone.color.copy(alpha = 0.5f)), CircleShape)
                            .clickable { talk(a.peeked.id) }.padding(horizontal = 8.dp, vertical = 4.dp).testTag("ticket-agent-${a.peeked.id}"),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Dot(a.standing.tone, 6)
                        Text(a.name, style = Face.mono(11.sp, FontWeight.Bold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

/**
 * Its word: asks you (its ask, or an agent of yours on it waiting); asks
 * someone else by name (Arugula #1392); working, in review or next.
 */
fun BoardDetail.Row.word(agents: List<BoardSession>): Pair<String, Tone> {
    if (ask?.mine == true || agents.any { it.standing == Standing.NEEDS }) return "asks you" to Tone.ACCENT
    ask?.takeIf { !it.who.isNullOrEmpty() }?.let { return Standing.WAITS.word(it.whoName) to Tone.INFO }
    agents.firstOrNull { it.standing == Standing.WAITS }?.let { return it.word to Tone.INFO }
    return when (lane ?: "") {
        "lane_doing", "doing" -> "working" to Tone.WARN
        "lane_review", "review" -> "in review" to Tone.INFO
        else -> "next" to Tone.MUTED
    }
}

/** Its PR, its own or the first attached as work, in the board's words. */
val BoardDetail.Row.prLine: String?
    get() {
        val work = attachments.filter { it.role == "work" && !it.released }.mapNotNull { it.live }
        val pr = (listOfNotNull(live) + work).firstOrNull { it.kind == "pr" } ?: return null
        val n = pr.number?.let { "PR #$it" } ?: "A PR"
        val state = when (pr.state ?: "") {
            "checks_failed" -> "checks failing"
            "checks_running" -> "checks running"
            "checks_passed" -> "checks pass"
            else -> pr.state ?: ""
        }
        return if (state.isEmpty()) n else "$n · $state"
    }

/** A done ticket, folded under the open ones: its number and title. */
@Composable
private fun DoneRow(row: BoardDetail.Row) {
    Row(Modifier.fillMaxWidth().padding(vertical = 7.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Icon(Icons.Outlined.Check, null, Modifier.size(12.dp), tint = Palette.ok)
        row.live?.number?.let { Text("#$it", style = Face.mono(11.sp, FontWeight.Bold), color = Palette.dim) }
        Text(row.live?.title ?: row.note ?: "A note", style = Face.ui(13.sp), color = Palette.subtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

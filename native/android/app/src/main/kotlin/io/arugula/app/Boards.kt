// The current project's boards and issues, and You: as the iPhone's
// HomeView.swift shows them. Boards lists the initiatives first (Arugula
// #2117). A board's lanes stack; Done shows its latest rows as single lines
// until it's opened; a row with a native issue opens it.

package io.arugula.app

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * Something that loads: a spinner, then [content], or what went wrong with
 * Try again. Pulled down, it loads again; [every] looks again on a timer, and
 * [trigger] whenever it changes (a live stream's cue). [key] starts it over.
 * [cached] is what it showed last time, shown at once while it looks again
 * (Arugula #2120); [waiting] stands for the spinner while nothing is there
 * yet: a list's skeleton.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun <T> Loaded(
    key: Any?, every: Long? = null, trigger: Int = 0, load: suspend () -> T, cached: (() -> T?)? = null, waiting: (@Composable () -> Unit)? = null,
    content: @Composable (T, refresh: () -> Unit) -> Unit,
) {
    var value by remember(key) { mutableStateOf<T?>(cached?.invoke()) }
    var problem by remember(key) { mutableStateOf<String?>(null) }
    var refreshing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val current by rememberUpdatedState(key)
    suspend fun refresh() {
        val asked = key
        try {
            val got = load()
            // A read for the key before, come in after it changed, is that key's: not shown for this one.
            if (current != asked) return
            value = got
            problem = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (current == asked) problem = describe(e)
        }
    }
    LaunchedEffect(key) {
        refresh()
        if (every != null) while (isActive) {
            delay(every)
            refresh()
        }
    }
    LaunchedEffect(trigger) { if (trigger != 0) refresh() }
    val again: () -> Unit = {
        scope.launch {
            refreshing = true
            refresh()
            refreshing = false
        }
    }
    val v = value
    when {
        v != null -> PullToRefreshBox(refreshing, again, Modifier.fillMaxSize()) { content(v, again) }
        problem != null -> Problem(problem!!, again)
        waiting != null -> waiting()
        else -> Loading()
    }
}

/**
 * The current project's boards, initiatives first (Arugula #2117, B1), as the
 * web's phone and the iPhone's: the initiatives, what needs you first, each
 * with what it says and its top item, folding open to its urgent rows in
 * place; then Other boards and Done, each one folded line. A board opens its
 * Board level, as its row on Home does (its lead, its thread and its lanes
 * are a tap from there); an urgent row its native issue, else the board; a
 * closed board its lanes, the record. The open boards' rows are Home's
 * model's ([home]), read here too when Boards opens first.
 */
@Composable
fun BoardsScreen(api: Api, home: HomeModel) {
    val scope = LocalScope.current
    Column(Modifier.fillMaxSize()) {
        TabHeading("Boards")
        val p = scope.current ?: return@Column Loading()
        LaunchedEffect(p.id) { if (home.project != p.id || !home.loaded) home.load(p.id) }
        Loaded(key = p.id, load = { api.get("/api/projects/${p.id}/boards").list("boards", Board::of) }) { boards, _ ->
            if (boards.isEmpty()) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Caps("No boards") }
            } else {
                BoardsTabList(boards, home, p.id)
            }
        }
    }
}

/** A board's row as the Boards tab reads it: it needs you as Home's Needs you counts it (your ask, or failing checks or a review as the worst it says), and something blocks it while it has a `blocked_by` mark. */
fun BoardDetail.Row.tabRow(): BoardsTab.Row {
    val worst = says().minOrNull()
    return BoardsTab.Row(
        id, lane, !BoardsTab.done(lane) && (ask?.mine == true || worst == Standing.CHECKS_FAILING || worst == Standing.REVIEW),
        "blocked_by" in marks, updatedAt ?: 0, words, if (pointer?.kind == "issue") pointer.id else null,
    )
}

/** A board on the Boards tab, with its rows when Home's model has read them. */
fun Board.tabEntry(view: BoardDetail?) =
    BoardsTab.Entry(id, title, goal, source != null, closedAt, updatedAt ?: 0, view?.lanes?.flatMap { it.rows }?.map { it.tabRow() })

@Composable
private fun BoardsTabList(boards: List<Board>, home: HomeModel, project: String) {
    val nav = LocalNav.current
    var unfolded by remember(project) { mutableStateOf(setOf<String>()) }
    var othersOpen by remember(project) { mutableStateOf(false) }
    var doneOpen by remember(project) { mutableStateOf(false) }
    val views = home.views
    val g = BoardsTab.groups(boards.map { it.tabEntry(views[it.id]) })
    val byId = boards.associateBy { it.id }
    val board: @Composable (BoardsTab.Line, Boolean) -> Unit = { line, goal ->
        byId[line.entry.id]?.let { b ->
            val open = line.entry.id in unfolded
            BoardTabRow(line, b, goal, open, fold = { unfolded = if (open) unfolded - b.id else unfolded + b.id }, opens = { nav.push(Dest.BoardLevel(b)) })
            if (open) for (u in line.urgent) {
                UrgentRow(u, Modifier.clickable { nav.push(u.row.issue?.let { Dest.IssueRef(it) } ?: Dest.BoardLevel(b)) }.testTag("board-urgent-${u.row.id}"))
            }
            HorizontalDivider(color = Palette.raised)
        }
    }
    LazyColumn(Modifier.fillMaxSize().testTag("boards-list"), contentPadding = androidx.compose.foundation.layout.PaddingValues(vertical = 12.dp)) {
        if (g.first.isNotEmpty()) {
            item(key = "first") {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp).testTag("boards-initiatives"), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Caps(g.heading)
                    Text("${g.first.size}", style = Face.mono(11.sp, FontWeight.Bold), color = Palette.dim)
                }
                HorizontalDivider(color = Palette.raised)
            }
            items(g.first, key = { "b-${it.entry.id}" }) { line -> board(line, true) }
        }
        if (g.others.isNotEmpty()) {
            item(key = "others") {
                FoldLine("Other boards", g.others.size, g.othersNeeding.takeIf { it > 0 }?.let { BoardsTab.says(it, 0) }, othersOpen, Modifier.testTag("boards-others")) { othersOpen = !othersOpen }
            }
            if (othersOpen) items(g.others, key = { "o-${it.entry.id}" }) { line -> board(line, false) }
        }
        if (g.done.isNotEmpty()) {
            item(key = "done") {
                FoldLine("Done", g.done.size, null, doneOpen, Modifier.testTag("boards-done")) { doneOpen = !doneOpen }
            }
            if (doneOpen) items(g.done, key = { "d-${it.id}" }) { e ->
                byId[e.id]?.let { b ->
                    Row(
                        Modifier.fillMaxWidth().clickable { nav.push(Dest.Lanes(b)) }.testTag("board-${b.title}").padding(start = 38.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("✓", style = Face.ui(12.sp, FontWeight.Bold), color = Palette.ok)
                        Text(b.title, style = Face.ui(14.sp), color = Palette.subtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
        item { Spacer(Modifier.height(24.dp)) }
    }
}

/** Other boards or Done: one line, its count and what needs you, that folds its boards open in place. */
@Composable
private fun FoldLine(title: String, n: Int, says: String?, open: Boolean, modifier: Modifier, toggle: () -> Unit) {
    Row(
        modifier.fillMaxWidth().clickable(onClick = toggle).padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(if (open) Icons.Outlined.ExpandMore else Icons.Outlined.ChevronRight, null, Modifier.size(14.dp), tint = Palette.dim)
        Text(title, style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg)
        Text("$n", style = Face.mono(12.sp, FontWeight.Bold), color = Palette.dim)
        says?.let { Text(it, style = Face.ui(13.sp), color = Palette.accent) }
    }
    HorizontalDivider(color = Palette.raised)
}

/**
 * A board on the Boards tab: the chevron at its end, a 48dp target, folds
 * its urgent rows open under it (Arugula #2292); the rest, its title and
 * done/total, its goal's first line, what needs you and what's blocked, the
 * first that needs you and its lane bar, opens it. Its rows' words wait
 * until Home has read them.
 */
@Composable
private fun BoardTabRow(line: BoardsTab.Line, b: Board, goal: Boolean, open: Boolean, fold: () -> Unit, opens: () -> Unit) {
    val p = b.progress
    val total = p?.total ?: 0
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).clickable(onClick = opens).testTag("board-${b.title}").padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(b.title, Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(if (total > 0) "${p?.done ?: 0}/$total" else "–", style = Face.mono(12.sp, FontWeight.Bold), color = Palette.dim)
            }
            if (goal) b.goal?.lineSequence()?.firstOrNull { it.isNotBlank() }?.let {
                Text(it, style = Face.ui(13.sp), color = Palette.subtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (line.read) {
                Text(line.says, style = Face.ui(13.sp), color = if (line.needs > 0) Palette.accent else if (line.blocked > 0) Palette.danger else Palette.dim)
                line.top?.let { Text(it.words, style = Face.ui(13.sp), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
            LaneBar(p?.done ?: 0, p?.review ?: 0, p?.doing ?: 0, total.coerceAtLeast(1), Modifier.padding(top = 2.dp))
        }
        Box(
            Modifier.size(48.dp).clickable(enabled = line.urgent.isNotEmpty(), onClickLabel = if (open) "Fold its urgent rows" else "Its urgent rows", onClick = fold).testTag("board-fold-${b.title}"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(if (open) Icons.Outlined.ExpandMore else Icons.Outlined.ChevronRight, null, Modifier.size(20.dp), tint = if (line.urgent.isEmpty()) Palette.muted else Palette.subtle)
        }
    }
}

/** An urgent row, on one line: its words and its need. */
@Composable
private fun UrgentRow(u: BoardsTab.Urgent, modifier: Modifier) {
    Row(modifier.fillMaxWidth().padding(start = 40.dp, end = 52.dp, top = 7.dp, bottom = 7.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(u.row.words, Modifier.weight(1f), style = Face.ui(13.sp), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(u.need.word, style = Face.mono(11.sp, FontWeight.Bold), color = needTone(u.need).color)
    }
}

private fun needTone(n: BoardsTab.Need) = when (n) {
    BoardsTab.Need.NEEDS -> Tone.ACCENT
    BoardsTab.Need.REVIEW -> Tone.INFO
    BoardsTab.Need.BLOCKED -> Tone.DANGER
    BoardsTab.Need.DOING -> Tone.WARN
}

/** The four lanes' tones, as the web's board has them (Next plain, Doing warn, Review accent, Done ok). */
fun laneTone(id: String) = when (id) {
    "lane_doing" -> Tone.WARN
    "lane_review" -> Tone.ACCENT
    "lane_done" -> Tone.OK
    else -> Tone.MUTED
}

private const val DONE_SHOWN = 8

/**
 * A board: its goal, the four lanes' counts, and the lanes with their rows as
 * cards in each lane's tone. [row], scrolled to and marked: an ask's row,
 * opened from its link (Arugula #1633).
 */
@Composable
fun BoardScreen(api: Api, board: Board, row: String? = null) {
    val nav = LocalNav.current
    var allDone by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    var scrolled by remember { mutableStateOf(false) }
    var fullGoal by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        DetailBar(board.title)
        Loaded(key = board.id, load = { BoardDetail.of(api.get("/api/boards/${board.id}")) }) { b, _ ->
            val open: (BoardDetail.Row) -> Unit = { r -> if (r.pointer?.kind == "issue") r.pointer.id?.let { nav.push(Dest.IssueRef(it)) } }
            val lit = { r: BoardDetail.Row -> if (r.id == row) Modifier.border(2.dp, Palette.accent, RoundedCornerShape(10.dp)).testTag("row-lit") else Modifier }
            LaunchedEffect(b, row, allDone) {
                if (row == null || scrolled) return@LaunchedEffect
                // A done row past the latest few shows them all first, then it's scrolled to.
                val done = b.lanes.firstOrNull { it.id == "lane_done" }?.rows.orEmpty()
                if (!allDone && done.sortedByDescending { it.updatedAt ?: 0 }.drop(DONE_SHOWN).any { it.id == row }) {
                    allDone = true
                    return@LaunchedEffect
                }
                scrolled = true
                rowIndex(b, row, allDone)?.let { list.animateScrollToItem(it) }
            }
            LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = androidx.compose.foundation.layout.PaddingValues(vertical = 16.dp)) {
                item {
                    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        b.goal?.takeIf { it.isNotEmpty() }?.let {
                            Text(it, Modifier.clickable { fullGoal = !fullGoal }, style = Face.ui(14.sp), color = Palette.subtle, maxLines = if (fullGoal) Int.MAX_VALUE else 3, overflow = TextOverflow.Ellipsis)
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(22.dp)) {
                            for (lane in b.lanes) {
                                Column {
                                    Text("${lane.rows.size}", style = Face.display(40.sp, FontWeight.Black), color = laneTone(lane.id).color)
                                    Caps(lane.title)
                                }
                            }
                        }
                        val n = { id: String -> b.lanes.firstOrNull { it.id == id }?.rows?.size ?: 0 }
                        LaneBar(n("lane_done"), n("lane_review"), n("lane_doing"), b.lanes.sumOf { it.rows.size })
                    }
                }
                for (lane in b.lanes) {
                    val tone = laneTone(lane.id)
                    item(key = lane.id) {
                        Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text(lane.title.uppercase(), style = Face.display(22.sp), color = tone.color)
                                Text("${lane.rows.size}", Modifier.padding(bottom = 3.dp), style = Face.mono(12.sp, FontWeight.Bold), color = Palette.dim)
                            }
                            HorizontalDivider(color = tone.color.copy(alpha = 0.6f))
                        }
                    }
                    if (lane.rows.isEmpty()) {
                        item { Caps("Nothing here", Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) }
                    } else if (lane.id == "lane_done") {
                        // Done is the record, not the work: its latest rows, one line each.
                        val latest = lane.rows.sortedByDescending { it.updatedAt ?: 0 }
                        val shown = if (allDone) latest else latest.take(DONE_SHOWN)
                        items(shown, key = { "done-${it.id}" }) { r -> DoneRow(r, Modifier.then(lit(r)).clickable { open(r) }) }
                        if (lane.rows.size > DONE_SHOWN) {
                            item {
                                TextButton({ allDone = !allDone }, Modifier.padding(horizontal = 8.dp)) {
                                    Text(if (allDone) "Show the latest $DONE_SHOWN" else "Show all ${lane.rows.size}", style = Face.mono(12.sp, FontWeight.Bold), color = Palette.ok)
                                }
                            }
                        }
                    } else {
                        items(lane.rows, key = { "${lane.id}-${it.id}" }) { r ->
                            BoardRowCard(r, b.groupTitle(r.group), tone, live = lane.id == "lane_doing", Modifier.padding(horizontal = 16.dp, vertical = 5.dp).then(lit(r)).clickable { open(r) })
                        }
                    }
                }
            }
        }
    }
}

/** Where [row] sits in BoardScreen's list: its goal, then each lane's heading and its rows (or "Nothing here"), as drawn. */
private fun rowIndex(b: BoardDetail, row: String, allDone: Boolean): Int? {
    var i = 1
    for (lane in b.lanes) {
        i++
        val rows = if (lane.id == "lane_done") lane.rows.sortedByDescending { it.updatedAt ?: 0 }.let { if (allDone) it else it.take(DONE_SHOWN) } else lane.rows
        val at = rows.indexOfFirst { it.id == row }
        if (at >= 0) return i + at
        i += rows.size.coerceAtLeast(1) + if (lane.id == "lane_done" && lane.rows.size > DONE_SHOWN) 1 else 0
    }
    return null
}

/** A done row on one line: a check, its number and its title. */
@Composable
private fun DoneRow(r: BoardDetail.Row, modifier: Modifier) {
    Column(modifier.padding(horizontal = 16.dp)) {
        Row(Modifier.padding(vertical = 7.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("✓", style = Face.ui(12.sp, FontWeight.Bold), color = Palette.ok)
            r.live?.number?.let { Text("#$it", style = Face.mono(11.sp, FontWeight.Bold), color = Palette.dim) }
            Text(r.live?.title ?: r.note ?: "A note", style = Face.ui(13.sp), color = Palette.subtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HorizontalDivider(color = Palette.raised.copy(alpha = 0.6f))
    }
}

/** A board's row as a card in its lane's tone: the item's number and kind, its title, the row's note and its group. */
@Composable
private fun BoardRowCard(r: BoardDetail.Row, group: String?, tone: Tone, live: Boolean, modifier: Modifier) {
    ToneCard(tone, modifier, glow = live) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            val l = r.live
            if (l?.number != null) {
                Text("#${l.number}", style = Face.mono(12.sp, FontWeight.Bold), color = tone.color)
                l.kind?.let { Caps(if (it == "native") "issue" else it) }
            } else {
                Caps("note")
            }
            Spacer(Modifier.weight(1f))
            l?.state?.let { StateChip(it) }
        }
        r.live?.title?.let { Text(it, style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 3, overflow = TextOverflow.Ellipsis) }
        val note = r.note
        if (!note.isNullOrEmpty() && !repeats(note, r.live?.title)) {
            Text(note, style = Face.ui(13.sp), color = Palette.subtle, maxLines = if (r.live == null) 5 else 2, overflow = TextOverflow.Ellipsis)
        } else if (r.live == null) {
            r.pointer?.url?.let { Text(it, style = Face.mono(11.sp), color = Palette.subtle, maxLines = 2) }
        }
        group?.let { Caps(it) }
    }
}

/** A note that only says the title again (rows brought in from GitHub were noted with their title). */
private fun repeats(note: String, title: String?) = !title.isNullOrEmpty() && note.lowercase().startsWith(title.lowercase())

/** A native issue, by its id. */
@Composable
fun IssueScreen(api: Api, id: String, project: String? = null) {
    // A Doc's link may name an issue by its number in its project.
    val path = if (project != null && !id.startsWith("iss_")) "/api/projects/$project/issues/$id" else "/api/issues/$id"
    Column(Modifier.fillMaxSize()) {
        DetailBar("Issue")
        Loaded(key = path, load = { Issue.of(api.get(path)) }) { issue, _ -> IssueBody(issue) }
    }
}

@Composable
private fun IssueBody(issue: Issue) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp).widthIn(max = 760.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("#${issue.number}", style = Face.mono(13.sp, FontWeight.Bold), color = Palette.accent)
            StateChip(issue.state)
            for (l in issue.labels) Caps(l)
        }
        Text(issue.title, style = Face.display(32.sp), color = Palette.fg)
        ChatText(issue.body)
    }
}

/** The current project's open issues, from its menu. */
@Composable
fun IssuesScreen(api: Api) {
    val scope = LocalScope.current
    val nav = LocalNav.current
    Column(Modifier.fillMaxSize()) {
        DetailBar("Issues · ${scope.current?.name ?: ""}")
        val p = scope.current ?: return@Column Loading()
        Loaded(key = p.id, load = { api.get("/api/projects/${p.id}/issues").list("issues", Issue::of) }) { issues, _ ->
            if (issues.isEmpty()) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Caps("No open issues") }
            } else {
                LazyColumn(Modifier.fillMaxSize()) {
                    items(issues, key = { it.id }) { i ->
                        Row(
                            Modifier.fillMaxWidth().clickable { nav.push(Dest.IssueRef(i.id)) }.padding(horizontal = 16.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text("#${i.number}", Modifier.widthIn(min = 44.dp), style = Face.mono(12.sp, FontWeight.Medium), color = Palette.dim)
                            Text(i.title, Modifier.weight(1f), style = Face.ui(15.sp, FontWeight.Medium), color = Palette.fg, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            StateChip(i.state)
                        }
                        HorizontalDivider(color = Palette.raised)
                    }
                }
            }
        }
    }
}

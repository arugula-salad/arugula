// The Work level (Arugula #1637, the iPhone's #1307, the web's #1289): a
// card's sessions, or one session on no card, live. A terminal is drawn by
// the core's terminal at the pane's own size, so nobody's panes resize, and a
// tap types into it. An agent block shows what it says as it says it, with a
// box that types to it; a session in Arugula cloud, its last words and a
// reply in its thread. What an agent asks sits over the panes with its
// answers as buttons, answered as Needs you answers it. On a tablet up to
// four panes stand side by side and the rest wait in a strip; on a phone one
// at a time, the others in a strip over it. A teammate's session is read, not
// typed into.

package io.arugula.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.arugula.core.Term
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject

/** One session's pane at the Work level. */
sealed interface WorkSlot {
    val peeked: Peeked
    val id get() = peeked.id

    data class Terminal(val m: MachineSession, val p: PaneRow) : WorkSlot {
        override val peeked get() = Peeked.Pane(m, p)
    }

    data class Block(val m: MachineSession, val p: PaneRow) : WorkSlot {
        override val peeked get() = Peeked.Pane(m, p)
    }

    /** A Doc, a PR, a board, changes: its card (#1795). */
    data class Card(val m: MachineSession, val p: PaneRow) : WorkSlot {
        override val peeked get() = Peeked.Pane(m, p)
    }

    data class Hosted(val s: SessionRow) : WorkSlot {
        override val peeked get() = Peeked.Hosted(s)
    }

    companion object {
        fun of(p: Peeked): WorkSlot = when (p) {
            is Peeked.Pane -> if (p.p.isBlock) Card(p.m, p.p) else if (p.p.type == "agent") Block(p.m, p.p) else Terminal(p.m, p.p)
            is Peeked.Hosted -> Hosted(p.s)
        }
    }
}

/** How many panes stand side by side on a tablet. */
private const val SIDE = 4

/** A card's work, or one session's on no card: its sessions live, and what they ask over them. */
@Composable
fun WorkLevelScreen(api: Api, d: Dest.Work, model: HomeModel, fleet: HomeFleet) {
    val nav = LocalNav.current
    val project = LocalScope.current.current ?: return
    var peek by remember { mutableStateOf<Peeked?>(null) }
    // The pane in front: the one shown on a phone, the first on a tablet.
    var front by rememberSaveable(d) { mutableStateOf<String?>(null) }
    // What was answered here, by need and ask: folded away.
    var folded by remember(d) { mutableStateOf(emptySet<String>()) }
    val snack = remember { SnackbarHostState() }
    val coroutines = rememberCoroutineScope()
    val toast: (String) -> Unit = { t -> coroutines.launch { snack.showSnackbar(t) } }
    val board = d.board?.let { b -> model.boards.firstOrNull { it.id == b.id } ?: b }
    val card = board?.let { b -> d.row?.let { r -> model.views[b.id]?.lanes?.flatMap { it.rows }?.firstOrNull { it.id == r } } }
    val lone = d.session?.let { peekedOf(it, fleet, model) }
    val sessions = when {
        board != null && d.row != null -> HomeState(project, fleet, model).cards["${board.id}/${d.row}"].orEmpty().map { it.peeked }
        lone != null -> listOf(lone)
        else -> emptyList()
    }
    val slots = sessions.map(WorkSlot::of)
    // A lead whose machine isn't here: its name and machine, from its key.
    val away = d.session?.takeIf { it.startsWith("lead:") }?.removePrefix("lead:")?.split(":", limit = 2)
    val title = card?.words ?: lone?.name ?: away?.getOrNull(1) ?: if (d.session == null) "A card" else "A session"
    // What the card's agents ask, and the card's own ask when it's yours.
    val needs = (slots.mapNotNull { need(it, model) } + listOfNotNull(cardNeed(board, card)))
        .filter { "${it.id}|${it.ask}" !in folded }

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().testTag("work-level")) {
            DetailBar(title)
            ZoomPath(project.id, if (board != null) Zoom.Card(board.id, d.row.orEmpty()) else Zoom.Work(d.session.orEmpty()), board = board, work = title)
            if (needs.isNotEmpty()) {
                Column(
                    Modifier.fillMaxWidth().heightIn(max = 320.dp).verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    for (n in needs) {
                        ToneCard(Tone.ACCENT, Modifier.testTag("work-ask-${n.id}"), glow = true) {
                            NeedRow(n)
                            NeedAnswer(n, api, model) { words ->
                                folded = folded + "${n.id}|${n.ask}"
                                toast("${n.who}: $words")
                            }
                        }
                    }
                }
            }
            if (slots.isEmpty()) {
                None(d, board, away, model, fleet, project)
            } else {
                val ordered = order(slots, front ?: d.session)
                val panes: @Composable (WorkSlot, Modifier) -> Unit = { s, mod ->
                    WorkPane(api, s, outlined = s.id == d.session, mod, peek = { peek = it }) { m, p -> nav.push(Dest.Terminal(m.machine.id, p.id, p.tab)) }
                }
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                    if (maxWidth >= 600.dp) Wide(ordered, panes) { front = it } else Narrow(ordered, panes) { front = it }
                }
            }
        }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
    peek?.let { p -> SessionPeek(api, p, onDismiss = { peek = null }, toast = toast) }
}

/** The pane in front first (the one picked, else the session zoomed to), then the rest as they came. */
private fun order(slots: List<WorkSlot>, key: String?): List<WorkSlot> {
    val i = slots.indexOfFirst { it.id == key }
    if (i <= 0) return slots
    return listOf(slots[i]) + slots.filterIndexed { n, _ -> n != i }
}

/** A pane's question, permission or failure, or a hosted session's wait, as Needs you reads it. */
private fun need(slot: WorkSlot, model: HomeModel): Need? = when (slot) {
    is WorkSlot.Terminal, is WorkSlot.Block, is WorkSlot.Card -> {
        val (m, row) = (slot.peeked as Peeked.Pane).let { it.m to it.p }
        val p = m.pane(row.id) ?: row
        if (p.needsYou) paneNeed(m, p).copy(who = slot.peeked.name) else null
    }
    is WorkSlot.Hosted -> hostedNeed(slot.s, model)
}

/** The card's own ask on its board, when it's for you. */
private fun cardNeed(board: Board?, card: BoardDetail.Row?): Need? {
    val a = card?.ask ?: return null
    if (board == null || !a.mine) return null
    return Need(
        "ask:${board.id}:${card.id}", a.id, 1, a.createdAt ?: 0, a.askedBy?.takeIf { it.isNotEmpty() } ?: "The board",
        Standing.ASKS, board.title, a.question, false, Need.Target.OnBoard(board, card),
    )
}

/** A tablet: up to four side by side, the pane in front first, the rest in a strip under them. */
@Composable
private fun Wide(ordered: List<WorkSlot>, pane: @Composable (WorkSlot, Modifier) -> Unit, pick: (String) -> Unit) {
    val shown = ordered.take(SIDE)
    val more = ordered.drop(SIDE)
    Column(Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        val columns = if (shown.size == 1) 1 else 2
        Column(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            for (line in shown.chunked(columns)) {
                Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    for (s in line) pane(s, Modifier.weight(1f).fillMaxSize())
                    // An odd last pane keeps its column's width.
                    if (line.size < columns) Box(Modifier.weight(1f))
                }
            }
        }
        if (more.isNotEmpty()) Strip(more, "More here:", null, pick)
    }
}

/** A phone: the pane in front, the others in a strip over it. */
@Composable
private fun Narrow(ordered: List<WorkSlot>, pane: @Composable (WorkSlot, Modifier) -> Unit, pick: (String) -> Unit) {
    Column(Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (ordered.size > 1) Strip(ordered, null, ordered.first().id, pick)
        pane(ordered.first(), Modifier.weight(1f).fillMaxWidth())
    }
}

/** The sessions to pick from, each a chip: [on] is the one in front. */
@Composable
private fun Strip(slots: List<WorkSlot>, label: String?, on: String?, pick: (String) -> Unit) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        label?.let { Caps(it) }
        for (s in slots) {
            val lit = s.id == on
            Row(
                Modifier.clip(RoundedCornerShape(50)).background(if (lit) Palette.accent else Palette.surface).clickable { pick(s.id) }
                    .padding(horizontal = 9.dp, vertical = 5.dp).testTag("work-pick-${s.id}"),
                horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Dot(s.peeked.standing.tone, 6)
                Text(s.peeked.name, style = Face.mono(11.sp, FontWeight.Bold), color = if (lit) Palette.void else Palette.fg, maxLines = 1)
            }
        }
    }
}

/** No session here: why, and who could start one. */
@Composable
private fun None(d: Dest.Work, board: Board?, away: List<String>?, model: HomeModel, fleet: HomeFleet, project: Project) {
    val nav = LocalNav.current
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            if (d.session == null) (if (model.loaded) "No agent works on this card yet." else "Looking…")
            else if (away != null) {
                val machine = fleet.directory.firstOrNull { it.id == away[0] }?.name ?: "its machine"
                "${away.getOrNull(1) ?: "It"} runs on $machine, which this phone doesn't reach now."
            } else "This session isn't on a machine this phone reaches.",
            Modifier.testTag("work-none"), style = Face.ui(14.sp), color = Palette.dim,
        )
        if (d.session == null && board != null) {
            val lead = board.lead
            if (lead != null) {
                AnswerButton("Ask the lead to start one", Modifier.testTag("work-ask-lead"), primary = true) {
                    nav.push(Dest.Work(session = LeadLine(lead, fleet, project).opening))
                }
            } else {
                AnswerButton("Board thread", Modifier.testTag("work-board-thread")) { nav.push(Dest.BoardThread(board)) }
            }
        }
    }
}

// ---- one pane

/** One pane at the Work level: its name, where it runs and how it stands over it, and the pane itself, live. */
@Composable
private fun WorkPane(api: Api, slot: WorkSlot, outlined: Boolean, modifier: Modifier, peek: (Peeked) -> Unit, terminal: (MachineSession, PaneRow) -> Unit) {
    val standing = slot.peeked.standing
    val shape = RoundedCornerShape(8.dp)
    Column(
        modifier.clip(shape).border(if (outlined) 2.dp else 1.dp, if (outlined) Palette.accent else standing.tone.color.copy(alpha = 0.45f), shape)
            .testTag("work-pane-${slot.id}"),
    ) {
        Row(
            Modifier.fillMaxWidth().background(Palette.surface).padding(horizontal = 10.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Dot(standing.tone)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(slot.peeked.name, style = Face.ui(14.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    "${slot.peeked.place} · ${if (standing == Standing.IDLE) "quiet" else standing.word}",
                    style = Face.mono(10.sp), color = Palette.dim, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            // Stop, Silence and its thread, as Home's peek has them.
            Text("⋯", Modifier.clickable(onClickLabel = "More") { peek(slot.peeked) }.padding(horizontal = 6.dp).testTag("work-more-${slot.id}"), style = Face.mono(16.sp, FontWeight.Bold), color = Palette.accent)
            if (slot is WorkSlot.Terminal) {
                AnswerButton("⤢", Modifier.semantics { contentDescription = "Full screen" }.testTag("work-full-${slot.p.id}")) { terminal(slot.m, slot.p) }
            }
        }
        when (slot) {
            is WorkSlot.Terminal -> WorkTerminal(slot.m, slot.p, Modifier.weight(1f))
            is WorkSlot.Block -> BlockSlot(slot.m, slot.p, Modifier.weight(1f))
            is WorkSlot.Card -> BlockCard(slot.m, slot.p, Modifier.weight(1f).padding(10.dp))
            is WorkSlot.Hosted -> HostedSlot(api, slot.s, Modifier.weight(1f))
        }
    }
}

/** The smallest the terminal's face is drawn, scaled to fit, before it scrolls instead. */
private const val SMALLEST = 5f

/** The largest. */
private const val LARGEST = 14f

/**
 * A terminal, live at its own size (the pane's cell in its tab on the
 * machine), scaled to fit, top-aligned, and scrollable at the smallest face.
 * A tap brings up the keyboard and its key bar; keys go straight to the pane.
 * Nothing claims the pane's size. A viewer's isn't typed into.
 */
@Composable
private fun WorkTerminal(m: MachineSession, row: PaneRow, modifier: Modifier) {
    val p = m.pane(row.id) ?: row
    val (cols, rows) = m.grid(p.id) ?: (80 to 24)
    val term = remember(m, p.id, cols, rows) { Term(cols.coerceAtLeast(2), rows.coerceAtLeast(1)) }
    // It takes the pane's bytes while it's on screen.
    DisposableEffect(m, term) {
        m.terms[p.id] = term
        m.drawAlone(p.id)
        onDispose {
            m.stopAlone(p.id)
            if (m.terms[p.id] === term) m.terms.remove(p.id)
            term.close()
        }
    }
    LaunchedEffect(m) { m.connect() }
    val typeable = m.role(p) != "viewer"
    val typing = remember(m, term) { TermTyping(term) { m.input(p.id, it) } }
    val focus = remember { FocusRequester() }
    var typingHere by remember { mutableStateOf(false) }
    val keyboard = LocalSoftwareKeyboardController.current
    val cell = termCell()
    val density = LocalDensity.current
    Column(modifier.fillMaxWidth().background(Color.Black)) {
        if (typeable) TermInput(typing, focus, "work-input-${p.id}", Modifier.onFocusChanged { typingHere = it.isFocused })
        BoxWithConstraints(
            Modifier.weight(1f).fillMaxWidth().then(
                if (typeable) Modifier.clickable(onClickLabel = "Type", indication = null, interactionSource = null) {
                    focus.requestFocus()
                    keyboard?.show()
                } else Modifier,
            ),
        ) {
            val (w, h) = with(density) { maxWidth.toPx() to maxHeight.toPx() }
            val base = TERM_STYLE.fontSize.value
            val fit = minOf(w / (cols * cell.width), h / (rows * cell.height))
            // Half-points, as the iPhone rounds them, between the smallest and the largest.
            val s = (fit * base * 2).toInt().div(2f).coerceIn(SMALLEST, LARGEST) / base
            val tw = with(density) { (cols * cell.width * s).toDp() }
            val th = with(density) { (rows * cell.height * s).toDp() }
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState())) {
                TermView(term, m.frames, cols, null, Modifier.size(tw, th).testTag("work-terminal-${p.id}"), described = true)
            }
        }
        if (typingHere) KeyBar(typing, focus)
    }
}

/** An agent block: what it says, as it says it (its capture every 2 seconds), and a box that types to it. */
@Composable
private fun BlockSlot(m: MachineSession, p: PaneRow, modifier: Modifier) {
    var lines by remember(p.id) { mutableStateOf("") }
    var problem by remember { mutableStateOf<String?>(null) }
    suspend fun look() {
        try {
            lines = last(m.request("GET", "/api/panes/${p.id}/capture") as? String ?: "", 200)
            problem = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            problem = describe(e)
        }
    }
    LaunchedEffect(m, p.id) {
        while (isActive) {
            look()
            delay(2_000)
        }
    }
    Said(lines, problem, "work-block-${p.id}", modifier, if (m.role(p) == "viewer") null else "Type to the agent…", "work-say-${p.id}") { text ->
        m.request("POST", "/api/panes/${p.id}/send", JSONObject().put("text", text).put("enter", true))
        look()
    }
}

/** A session in Arugula cloud: its last words, and a reply in its thread. */
@Composable
private fun HostedSlot(api: Api, s: SessionRow, modifier: Modifier) {
    var lines by remember(s.session) { mutableStateOf("") }
    var may by remember(s.session) { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    suspend fun look() {
        try {
            val v = SessionView.of(api.get("/api/sessions/${s.session}"))
            may = v.may
            lines = v.events.takeLast(40).joinToString("\n")
            problem = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            problem = describe(e)
        }
    }
    LaunchedEffect(s.session) {
        while (isActive) {
            look()
            delay(3_000)
        }
    }
    Said(lines, problem, "work-hosted-${s.session}", modifier, if (may) "Reply in its thread…" else null, "work-reply-${s.session}") { text ->
        api.post("/api/chat/rooms/${s.room}/messages", JSONObject().put("text", text).put("parent", s.parent))
        look()
    }
}

/** What a session said, kept scrolled to its end, and a box to answer it ([prompt]; none for a reader). */
@Composable
private fun Said(lines: String, problem: String?, tag: String, modifier: Modifier, prompt: String?, boxTag: String, send: suspend (String) -> Unit) {
    var words by remember { mutableStateOf("") }
    var failed by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val scroll = rememberScrollState()
    LaunchedEffect(lines) { scroll.scrollTo(scroll.maxValue) }
    Column(modifier.fillMaxWidth().background(Palette.void)) {
        Text(
            lines.ifEmpty { "…" },
            Modifier.weight(1f).fillMaxWidth().verticalScroll(scroll).padding(8.dp).testTag(tag),
            style = Face.mono(11.sp), color = Palette.subtle,
        )
        (failed ?: problem)?.let { Text(it, Modifier.padding(horizontal = 8.dp), style = Face.mono(11.sp), color = Palette.danger, maxLines = 3) }
        if (prompt != null) {
            Row(Modifier.padding(8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedTextField(words, { words = it }, Modifier.weight(1f).testTag(boxTag), placeholder = { Text(prompt) }, maxLines = 4, textStyle = Face.ui(14.sp))
                AnswerButton("Send", Modifier.padding(top = 10.dp).testTag("$boxTag-send"), primary = true, enabled = words.isNotBlank()) {
                    val text = words.trim()
                    scope.launch {
                        try {
                            send(text)
                            words = ""
                            failed = null
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            failed = describe(e)
                        }
                    }
                }
            }
        }
    }
}

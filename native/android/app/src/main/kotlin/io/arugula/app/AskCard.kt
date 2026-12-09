// An ask's link in a chat message, unfurled under it (Arugula #1633, the
// iPhone's AskCard.swift and the web's AskCard in web/src/shared/chat/previews.tsx):
// the row's ask as Needs you draws it, the question, who it's for and its
// row's issue, why (folded), and its options as buttons with the recommended
// one first and marked. Answered through its board (AskPreviewRead.kt), so
// the row, Needs you and the asking agent's wake-up follow; answered
// anywhere, it's the receipt. Its room reads it again when its board
// changes. Its board's name, or the link, opens the board at the ask's row.

package io.arugula.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** [again]: read the room's cards again, after an answer here. */
@Composable
fun AskCard(api: Api, card: AskPreview, again: suspend () -> Unit) {
    val nav = LocalNav.current
    val coroutines = rememberCoroutineScope()
    var busy by remember { mutableStateOf<String?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var why by remember { mutableStateOf(false) }
    // "Something else…" is open: words instead of an option (Arugula #2048).
    var other by remember { mutableStateOf(false) }

    fun send(option: String? = null, text: String? = null) {
        val (path, body) = card.answer(option, text)
        busy = option ?: text
        problem = null
        coroutines.launch {
            try {
                api.post(path, body)
                again()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                problem = describe(e)
            }
            busy = null
        }
    }

    val shape = RoundedCornerShape(10.dp)
    Column(
        Modifier.fillMaxWidth().alpha(if (busy != null) 0.6f else 1f).background(Palette.surface, shape).border(1.dp, Palette.raised, shape)
            .padding(10.dp).testTag("ask-card-${card.ask.id}"),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Caps("Asked on ${card.boardTitle}", Modifier.weight(1f))
            Text(
                if (card.answered == null) "WAITING" else "ANSWERED", Modifier.testTag("ask-state"),
                style = Face.mono(10.sp, FontWeight.Bold).copy(letterSpacing = 0.8.sp), color = if (card.answered == null) Palette.warn else Palette.ok,
            )
        }
        Text(card.ask.question, style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg)
        Text(card.line, style = Face.mono(12.sp), color = Palette.dim)
        card.ask.why?.takeIf { it.isNotEmpty() && card.answered == null }?.let { w ->
            Text(if (why) "Hide why" else "Why", Modifier.clickable { why = !why }.testTag("ask-why"), style = Face.mono(12.sp, FontWeight.Bold), color = Palette.accent)
            if (why) Text(w, style = Face.ui(14.sp), color = Palette.subtle)
        }
        val a = card.answered
        when {
            a != null -> Row(Modifier.testTag("ask-receipt"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("✓", style = Face.ui(12.sp, FontWeight.Bold), color = Palette.ok)
                Text(card.receipt.orEmpty(), style = Face.ui(14.sp), color = Palette.fg)
                Text(DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(a.answeredAt)), style = Face.mono(11.sp), color = Palette.dim)
            }
            card.answerable && card.options.isEmpty() -> Own("Your answer", busy == null) { send(text = it) }
            card.answerable -> {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (o in card.options) {
                        val recommended = o == card.ask.recommend
                        AnswerButton(if (recommended) "$o · recommended" else o, Modifier.testTag("ask-option-$o"), primary = recommended, enabled = busy == null) { send(option = o) }
                    }
                    AnswerButton("Something else…", Modifier.testTag("ask-other"), primary = other, enabled = busy == null) { other = !other }
                }
                if (other) Own("Your answer", busy == null) { send(text = it) }
            }
            else -> Text("Waiting for ${if (card.forWhom == "you") "your answer" else card.forWhom}.", style = Face.ui(14.sp), color = Palette.dim)
        }
        Text(
            "on ${card.boardTitle}", Modifier.clickable { coroutines.launch { openAsk(api, nav, card.url) } }.testTag("ask-board"),
            style = Face.mono(12.sp), color = Palette.accent,
        )
        problem?.let { Text(it, Modifier.testTag("ask-problem"), style = Face.mono(11.sp), color = Palette.danger, maxLines = 3) }
    }
}

/**
 * Open an ask's link in the app: its board's lanes at its row, or the board
 * when the row can't be found. False when it isn't an ask's link, or its
 * board can't be read.
 */
suspend fun openAsk(api: Api, nav: Nav, url: String): Boolean {
    val link = AskLink.of(url) ?: return false
    val o = runCatching { api.get("/api/boards/${link.board}") }.getOrNull() ?: return false
    val b = runCatching { BoardDetail.of(o) }.getOrNull() ?: return false
    nav.push(Dest.Lanes(Board(link.board, b.title, b.goal, null, b.closedAt, b.lead), row = askRow(o, link.ask)))
    return true
}

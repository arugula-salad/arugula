// An agent's approval card (`ask_approval`, Arugula #1278, #1599) in a chat
// room: the message `ask:prp_…` read as its card, as the web's ProposalCard
// (web/src/shared/chat/ask-card.tsx) and the iPhone's ProposalCard.swift draw
// it. Open and the reader's, it has Approve and Deny, plain buttons with
// neither one prominent (an approval starts work, Arugula #1593), sent as
// `POST /api/chat/rooms/{room}/asks/{seq}` `{choice}`, the route the web uses.
// Otherwise it says its state at a glance: waiting, approved, denied, failed
// or withdrawn. A start's prompt comes after its Why, folded until it's asked
// for, then in a box that scrolls. A card this app can't read (or a to-do's,
// answered from Needs you) says so and links to the web page where it can be
// answered.

package io.arugula.app

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@Composable
fun ProposalCard(api: Api, room: ChatRoom, message: ChatMessage) {
    val context = LocalContext.current
    val coroutines = rememberCoroutineScope()
    val base = LocalHeading.current?.model?.url
    val project = LocalScope.current.current?.id
    var read by remember(room.id, message.seq) { mutableStateOf<ProposalRead?>(null) }
    var busy by remember { mutableStateOf<String?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    val path = "/api/chat/rooms/${Uri.encode(room.id)}/asks/${message.seq}"

    suspend fun load() {
        try {
            read = ProposalRead.of(api.get(path))
            problem = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            problem = describe(e)
        }
    }
    // Again when the message changes: control rewrites its text as it's answered.
    LaunchedEffect(room.id, message.seq, message.text) { load() }

    fun send(choice: String) {
        busy = choice
        problem = null
        coroutines.launch {
            try {
                api.post(path, org.json.JSONObject().put("choice", choice))
                load()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                problem = describe(e)
            }
            busy = null
        }
    }

    /** Where it can be answered instead: the web's page for it. */
    @Composable
    fun Elsewhere(why: String) {
        Text(why, style = Face.ui(14.sp), color = Palette.dim)
        cardPage(base, room.id, message.seq, project)?.let { page ->
            AnswerButton("Answer it on the web", Modifier.testTag("proposal-web")) { openTab(context, page) }
        }
    }

    val shape = RoundedCornerShape(10.dp)
    Column(
        Modifier.fillMaxWidth().background(Palette.surface, shape).border(1.dp, Palette.raised, shape).padding(10.dp).testTag("proposal-card-${message.seq}"),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val r = read
        val p = r?.proposal
        if (r != null && p != null) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Caps("Chief of staff · ${p.what}", Modifier.weight(1f))
                Text(
                    p.word.uppercase(), Modifier.testTag("proposal-state"), style = Face.mono(10.sp, FontWeight.Bold).copy(letterSpacing = 0.8.sp),
                    color = when (p.word) {
                        "waiting" -> Palette.warn
                        "approved" -> Palette.ok
                        "denied", "failed" -> Palette.danger
                        else -> Palette.dim
                    },
                )
            }
            p.issue?.let { Text("#${it.number} ${it.title}", Modifier.testTag("proposal-issue"), style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg) }
            p.repo?.let { Text("in $it", style = Face.mono(12.sp), color = Palette.dim) }
            p.run?.lines?.forEachIndexed { i, l ->
                Text(
                    l.text, Modifier.testTag(if (i == 0) "proposal-board" else "proposal-run-line"),
                    style = if (i == 0) Face.ui(15.sp, FontWeight.SemiBold) else Face.ui(14.sp),
                    color = when (l.tone) {
                        ProposalRead.RunLine.Tone.Bad -> Palette.danger
                        ProposalRead.RunLine.Tone.Dim -> Palette.dim
                        else -> Palette.fg
                    },
                )
            }
            p.why?.takeIf { it.isNotEmpty() }?.let { Text("Why: $it", Modifier.testTag("proposal-why"), style = Face.ui(14.sp), color = Palette.fg) }
            // A start's prompt, after its Why and folded until it's asked for (Arugula #1885).
            p.prompt?.let { prompt ->
                var fold by remember(p.id) { mutableStateOf(PromptFold.Folded) }
                if (fold != PromptFold.Folded) {
                    val box = Modifier.fillMaxWidth().border(1.dp, Palette.raised, RoundedCornerShape(8.dp))
                    val capped = if (fold == PromptFold.Capped) box.heightIn(max = (PromptFold.LINES * 21 + 16).dp).verticalScroll(rememberScrollState()) else box
                    Column(capped.padding(8.dp).testTag("proposal-prompt")) { ChatText(prompt) }
                }
                AnswerButton(fold.label, Modifier.testTag("proposal-prompt-fold")) { fold = fold.next(prompt) }
            }
            p.noBrowser?.let { Text(it, Modifier.testTag("proposal-no-browser"), style = Face.ui(14.sp), color = Palette.dim) }
            when {
                p.word != "waiting" || !r.open -> Text(p.line, Modifier.testTag("proposal-line"), style = Face.ui(14.sp), color = Palette.subtle)
                p.action == "todo" -> Elsewhere("A to-do is answered from Needs you, or on the web.")
                p.action == "dismiss_asks" -> Elsewhere("Dismissing asks is answered from Needs you, or on the web, where it lists them.")
                r.mine -> FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (c in listOf("Approve", "Deny")) {
                        AnswerButton(
                            if (busy == c) (if (c == "Approve") "Starting…" else "Denying…") else c, Modifier.testTag("proposal-${c.lowercase()}"),
                            enabled = busy == null,
                        ) { send(c) }
                    }
                }
                else -> Text("Waiting for ${r.askerName ?: "its person"}.", style = Face.ui(14.sp), color = Palette.dim)
            }
        } else {
            Text(message.text, style = Face.ui(15.sp), color = Palette.fg)
            if (problem != null || r != null) Elsewhere("This app can't show the card.")
        }
        problem?.let { Text(it, Modifier.testTag("proposal-problem"), style = Face.mono(11.sp), color = Palette.danger, maxLines = 3) }
    }
}

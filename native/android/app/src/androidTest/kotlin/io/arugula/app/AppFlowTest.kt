package io.arugula.app

import android.content.Intent
import android.graphics.Bitmap
import android.view.KeyEvent
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The app itself on an emulator, tapped through as a person would, against a
 * real control and machine: native/android/test-app.sh runs it, and the cloud
 * repository's testnet `native-android` claim drives that. The same flow as
 * the iPhone's FlowTests.swift.
 *
 * Arguments (`-e`): `control` (control's address, as this device reaches it),
 * `machine` (a machine's name there), `room` (a chat room's id), and `board`
 * and `ask` (a board in the personal project, and its row's question to the
 * person signing in). `team` names a team's project with `grant_board`, a
 * board with a grant the person gave, and `run_board`, one with no lead and
 * no grant (Arugula #1456), whose card the test approves under Needs you (#1459). `todo` is a stand-in agent's to-do in `team`
 * (its prp_ id, Arugula #1470), marked Done under Needs you with `todo_note`.
 * `card` (any value) says `room` has an agent's start card (Arugula #1599):
 * the test taps Approve on it and sees it read approved. Something else allows the sign-in: the app writes its
 * ticket to `files/handoff/ticket`, and the test waits for the address the
 * Allow was sent to in `files/handoff/callback` and types it in. Screenshots
 * go to `files/handoff` as PNGs.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class AppFlowTest {
    @get:Rule
    val rule = createEmptyComposeRule()

    private val args = InstrumentationRegistry.getArguments()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val handoff = File(instrumentation.targetContext.filesDir, "handoff")

    @Test
    fun signsInGoesThroughTheTabsChatsAndTypesInATerminal() {
        val url = args.getString("control")
        assumeTrue("no control given (-e control URL)", url != null)
        val machine = args.getString("machine") ?: "box-systemd"
        handoff.deleteRecursively()
        handoff.mkdirs()

        val intent = Intent(instrumentation.targetContext, MainActivity::class.java)
            .putExtra("control", url).putExtra("signin_by_hand", true).putExtra("reset", true)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        ActivityScenario.launch<MainActivity>(intent).use {
            // Sign in: the ticket goes to whoever allows it, and the address comes back.
            tap("signin-start")
            wait("signin-ticket")
            shot("1-signin")
            val callback = File(handoff, "callback")
            val until = System.currentTimeMillis() + 120_000
            while (!callback.exists() || callback.readText().isBlank()) {
                check(System.currentTimeMillis() < until) { "nobody allowed the sign-in" }
                Thread.sleep(500)
            }
            rule.onNode(hasTestTag("signin-callback")).performTextInput(callback.readText().trim())
            tap("signin-finish")

            // Home, with a phone's bar under it, Home · Boards · ＋ · Chat ·
            // More (Arugula #1814), and New on the bar; a tablet's rail has the
            // web's five places (Arugula #1362) and New in the heading. The
            // bell and your picture are in the heading, or at the rail's foot
            // (Arugula #1366).
            wait("home-list", 30_000)
            phone = rule.onAllNodes(hasTestTag("tab-More")).fetchSemanticsNodes().isNotEmpty()
            if (phone) {
                for (name in listOf("Home", "Boards", "New", "Chat", "More")) wait("tab-$name")
                for (gone in listOf("Overview", "Docs", "Machines")) check(rule.onAllNodes(hasTestTag("tab-$gone")).fetchSemanticsNodes().isEmpty()) { "$gone is still on a phone's bar" }
                // More: its places, then Running and Settings; Back closes it.
                tap("tab-More")
                for (name in listOf("Docs", "Machines", "Running", "Settings")) wait("more-$name")
                back()
                until("More closed", 5_000) { rule.onAllNodes(hasTestTag("more-sheet")).fetchSemanticsNodes().isEmpty() }
                // ＋ New: Tell a board and New idea; Back closes it.
                tap("tab-New")
                wait("new-board")
                wait("new-idea")
                back()
                until("New closed", 5_000) { rule.onAllNodes(hasTestTag("new-board")).fetchSemanticsNodes().isEmpty() }
            } else {
                for (name in listOf("Overview", "Boards", "Docs", "Machines", "Chat")) wait("tab-$name")
                wait("heading-new")
            }
            check(rule.onAllNodes(hasTestTag("tab-You")).fetchSemanticsNodes().isEmpty()) { "You is still a tab" }
            val rail = rule.onAllNodes(hasTestTag("rail-inbox")).fetchSemanticsNodes().isNotEmpty()
            val bell = if (rail) "rail-inbox" else "heading-inbox"
            val account = if (rail) "rail-account" else "account"
            wait(bell)
            wait(account)
            if (rail) check(rule.onAllNodes(hasTestTag("heading-inbox")).fetchSemanticsNodes().isEmpty()) { "the bell is in the heading beside the rail" }
            inbox(bell)
            args.getString("board")?.takeIf { it.isNotEmpty() }?.let { board -> home(board, args.getString("ask")) }
            shot("2-home")
            args.getString("team")?.takeIf { it.isNotEmpty() }?.let { team -> runAndRevoke(team, args.getString("grant_board"), args.getString("run_board")) }

            // The project's issues, from its menu.
            tap("project-switcher")
            tap("project-issues")
            until("the issues", 15_000) { rule.onAllNodes(hasText("Issues", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            tap("back")

            // Boards, initiatives first (Arugula #2117): a board with no goal
            // is under Other boards, folded. A board opens its Board level, as
            // its row on Home does.
            tap("tab-Boards")
            args.getString("board")?.takeIf { it.isNotEmpty() }?.let { board ->
                until("the board or Other boards", 20_000) {
                    listOf("board-$board", "boards-others").any { rule.onAllNodes(hasTestTag(it)).fetchSemanticsNodes().isNotEmpty() }
                }
                if (rule.onAllNodes(hasTestTag("board-$board")).fetchSemanticsNodes().isEmpty()) tap("boards-others")
                wait("board-$board", 20_000)
                tap("board-$board")
                wait("board-level", 15_000)
                shot("3-board")
                // The bar is still there.
                wait(placeTag("Overview"))
            }

            // Chat: the room, a message posted from the phone.
            args.getString("room")?.let { room -> chat(room) }

            // Machines: a new terminal on the machine, typed into, its answer on screen.
            place("Machines")
            // A machine with nothing in the project is folded into one line.
            until("the machine or the fold", 20_000) {
                listOf("machine-$machine", "machines-quiet").any { rule.onAllNodes(hasTestTag(it)).fetchSemanticsNodes().isNotEmpty() }
            }
            if (rule.onAllNodes(hasTestTag("machine-$machine")).fetchSemanticsNodes().isEmpty()) {
                rule.onNode(hasTestTag("machines-list")).performScrollToNode(hasTestTag("machines-quiet"))
                tap("machines-quiet")
            }
            rule.onNode(hasTestTag("machines-list")).performScrollToNode(hasTestTag("machine-$machine"))
            wait("machine-$machine", 20_000)
            tap("machine-$machine")
            until("New terminal enabled", 60_000) {
                rule.onAllNodes(hasTestTag("new-terminal")).fetchSemanticsNodes().any { n ->
                    !n.config.contains(SemanticsProperties.Disabled)
                }
            }
            tap("new-terminal")
            wait("terminal", 20_000)
            Thread.sleep(2_000)
            rule.onNode(hasTestTag("term-input")).performTextInput("echo ANDROID-$((6*7))\n")
            until("ANDROID-42 in the terminal", 30_000) { terminalText().contains("ANDROID-42") }
            shot("5-terminal")

            // Docs (Arugula #1364): the project's Docs, newest first, or a
            // plain word that it has none yet. One opens in its web view.
            place("Docs")
            wait("docs-place")
            val docRow = SemanticsMatcher("a Doc's row") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("doc-row-") == true }
            until("a Doc or the word there are none", 30_000) {
                listOf(hasTestTag("docs-none"), docRow).any { rule.onAllNodes(it).fetchSemanticsNodes().isNotEmpty() }
            }
            shot("6-docs")
            if (rule.onAllNodes(docRow).fetchSemanticsNodes().isNotEmpty()) {
                rule.onAllNodes(docRow).onFirst().performClick()
                wait("doc-web", 15_000)
                shot("6-doc")
                tap("back")
            }

            // Your picture: sign out, and the app asks for a sign-in again.
            place("Overview")
            tap(account)
            tap("sign-out")
            wait("signin-start", 15_000)
        }
    }

    /** The bell opens the Inbox (Arugula #1365): its groups, or that nothing wants you; then Done. */
    private fun inbox(bell: String) {
        tap(bell)
        wait("inbox")
        until("the Inbox's groups or its empty state", 20_000) {
            rule.onAllNodes(hasTestTag("inbox-empty")).fetchSemanticsNodes().isNotEmpty() ||
                rule.onAllNodes(hasTestTagPrefix("inbox-group-")).fetchSemanticsNodes().isNotEmpty()
        }
        shot("2-inbox")
        tap("inbox-done")
        until("the Inbox closed", 10_000) { rule.onAllNodes(hasTestTag("inbox")).fetchSemanticsNodes().isEmpty() }
    }

    private fun hasTestTagPrefix(prefix: String) = SemanticsMatcher("test tag starts with $prefix") { n ->
        n.config.getOrElse(SemanticsProperties.TestTag) { "" }.startsWith(prefix)
    }

    /**
     * Needs you at one kind, from its chip on Home's card (Arugula #2113):
     * Home shows only Next, so a row past it is on that page. Back returns.
     */
    private fun needsAt(kind: String) {
        tap("home-kind-$kind")
        wait("home-needs-page")
    }

    /** The Overview shows the board, and its row's question under Needs you (at its asks), answered there. */
    private fun home(board: String, ask: String?) {
        if (!ask.isNullOrEmpty()) {
            wait("home-kind-asks", 45_000)
            shot("2-home-card")
            needsAt("asks")
            until("the board's question under Needs you", 45_000) { rule.onAllNodes(hasText(ask, substring = true)).fetchSemanticsNodes().isNotEmpty() }
            shot("2-home-asks")
            rule.onAllNodes(hasTestTag("answer-Yes")).onFirst().performClick()
            until("the answered question gone", 20_000) { rule.onAllNodes(hasText(ask, substring = true)).fetchSemanticsNodes().isEmpty() }
            tap("back")
            wait("home-list")
        }
        rule.onNode(hasTestTag("home-list")).performScrollToNode(hasTestTag("home-board-$board"))
        tap("home-board-$board")
        // Its thread, then its lanes.
        wait("open-board", 15_000)
        wait("board-lead")
        tap("open-board")
        until("the lanes", 15_000) { rule.onAllNodes(hasText("NEXT")).fetchSemanticsNodes().isNotEmpty() }
        tap("back")
        tap("back")
        wait("home-list")
    }

    /** A stand-in agent's to-do under Needs you (Arugula #1470): it opens in its row, its how is copied, and it's marked Done with [note]. */
    private fun todo(id: String, note: String) {
        val row = "need-todo:$id"
        wait("home-kind-todos", 60_000)
        needsAt("todos")
        until("the to-do under Needs you", 60_000) { rule.onAllNodes(hasTestTag(row)).fetchSemanticsNodes().isNotEmpty() }
        rule.onNode(hasTestTag("home-needs-page")).performScrollToNode(hasTestTag(row))
        tap(row)
        wait("todo-how")
        rule.onNode(hasTestTag("todo-copy")).performClick()
        rule.onNode(hasTestTag("todo-note")).performTextInput(note)
        shot("2-todo")
        rule.onNode(hasTestTag("todo-Done")).performClick()
        until("the to-do's row cleared", 30_000) { rule.onAllNodes(hasTestTag(row)).fetchSemanticsNodes().isEmpty() }
        shot("2-todo-done")
        tap("back")
        wait("home-list")
    }

    /**
     * In the team's project (Arugula #1456): a board's grant, under who leads
     * it on its thread's heading, with Revoke, which takes it away; and Run
     * this board on a board with no lead and no grant, whose card goes in
     * Needs you. Then back to the personal project, where the rest is.
     */
    private fun runAndRevoke(team: String, grantBoard: String?, runBoard: String?) {
        val start = runBlocking { App.model.control!!.get("/api/projects") }.list("projects", Project::of).firstOrNull { it.team == null }?.name
        tap("project-switcher")
        until("$team in the switcher", 10_000) { rule.onAllNodes(hasText(team)).fetchSemanticsNodes().isNotEmpty() }
        rule.onAllNodes(hasText(team)).onFirst().performClick()
        rule.waitForIdle()
        if (!grantBoard.isNullOrEmpty()) {
            openBoard(grantBoard)
            wait("board-grant-line", 20_000)
            val line = rule.onAllNodes(hasTestTag("board-grant-line")).fetchSemanticsNodes().first()
                .config.getOrElse(SemanticsProperties.Text) { emptyList() }.joinToString()
            check(line.startsWith("Grant: lead on ")) { "the grant line says: $line" }
            shot("2-board-grant")
            tap("board-grant-revoke")
            until("the grant gone", 15_000) { rule.onAllNodes(hasTestTag("board-grant-line")).fetchSemanticsNodes().isEmpty() }
            shot("2-board-revoked")
            tap("back")
            wait("home-list")
        }
        if (!runBoard.isNullOrEmpty()) {
            openBoard(runBoard)
            wait("board-run", 20_000)
            check(rule.onAllNodes(hasTestTag("board-grant-line")).fetchSemanticsNodes().isEmpty()) { "a board with no grant shows one" }
            shot("2-board-run")
            tap("board-run")
            until("where its card went", 10_000) { rule.onAllNodes(hasText("in Needs you", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            shot("2-board-run-asked")
            tap("back")
            wait("home-list")
            runCard(runBoard)
        }
        // A stand-in's to-do, in this project's staff room (Arugula #1470).
        args.getString("todo")?.takeIf { it.isNotEmpty() }?.let { todo -> todo(todo, args.getString("todo_note") ?: "done from the phone") }
        start?.let { name ->
            tap("project-switcher")
            until("$name in the switcher", 10_000) { rule.onAllNodes(hasText(name)).fetchSemanticsNodes().isNotEmpty() }
            rule.onAllNodes(hasText(name)).onFirst().performClick()
            rule.waitForIdle()
        }
    }

    /** A board's row on the Overview opens its thread, with who leads it at its head. */
    private fun openBoard(title: String) {
        until("$title on home", 45_000) { rule.onAllNodes(hasTestTag("home-board-$title")).fetchSemanticsNodes().isNotEmpty() }
        rule.onNode(hasTestTag("home-list")).performScrollToNode(hasTestTag("home-board-$title"))
        tap("home-board-$title")
        wait("board-lead", 15_000)
    }

    private fun chat(room: String) {
        val name = runBlocking { App.model.control!!.get("/api/chat") }.list("rooms", ChatRoom::of).first { it.id == room }.name
        tap("tab-Chat")
        wait("room-$name", 20_000)
        tap("room-$name")
        val marker = "ANDROID-APP-${System.currentTimeMillis() % 100000}"
        wait("chat-draft", 10_000)
        rule.onNode(hasTestTag("chat-draft")).performTextInput(marker)
        tap("chat-send")
        until("the message in the room", 20_000) { rule.onAllNodes(hasText(marker, substring = true)).fetchSemanticsNodes().isNotEmpty() }
        val page = runBlocking { App.model.control!!.call("GET", "/api/chat/rooms/$room/messages") }
        check(page.contains(marker)) { "the message isn't in its room" }
        shot("4-chat")
        // An agent's start card (`ask_approval`, Arugula #1599) is in the room: it
        // shows waiting with Approve and Deny, neither a default; Approve answers
        // it as the web does, and the card then reads approved.
        if (!args.getString("card").isNullOrEmpty()) card()
        tap("back")
    }

    /** Lead this board's card under Needs you (#1459): its title and lines, as the web's; Approve answers it, and its row folds away. */
    private fun runCard(board: String) {
        fun row() = rule.onAllNodes(hasText("Lead board $board", substring = true)).fetchSemanticsNodes()
        wait("home-kind-approvals", 60_000)
        needsAt("approvals")
        until("the Lead this board card under Needs you", 60_000) { row().isNotEmpty() }
        until("its lead line", 5_000) { rule.onAllNodes(hasText("leads it on", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        shot("2-board-run-card")
        rule.onAllNodes(hasTestTag("answer-Approve")).onFirst().performClick()
        until("the card's row to fold away", 30_000) { row().isEmpty() }
        shot("2-board-run-approved")
        tap("back")
        wait("home-list")
    }

    /** The room's start card: waiting with its two buttons, tapped Approve, then approved with no buttons. */
    private fun card() {
        fun state() = rule.onAllNodes(hasTestTag("proposal-state")).fetchSemanticsNodes()
            .flatMap { it.config.getOrElse(SemanticsProperties.Text) { emptyList() } }.joinToString("") { it.text }.lowercase()
        until("the room's approval card", 30_000) { rule.onAllNodes(hasTestTag("proposal-state")).fetchSemanticsNodes().isNotEmpty() }
        check(state() == "waiting") { "the card should be waiting: ${state()}" }
        wait("proposal-approve")
        wait("proposal-deny")
        shot("4-card-waiting")
        tap("proposal-approve")
        until("the card to read approved", 30_000) { state() == "approved" }
        shot("4-card-approved")
        check(rule.onAllNodes(hasTestTag("proposal-approve")).fetchSemanticsNodes().isEmpty()) { "an answered card still has Approve" }
    }

    private fun terminalText() = rule.onAllNodes(hasTestTag("terminal")).fetchSemanticsNodes()
        .flatMap { it.config.getOrElse(SemanticsProperties.ContentDescription) { emptyList() } }.joinToString("\n")

    private fun wait(tag: String, ms: Long = 10_000) = until("$tag on screen", ms) {
        rule.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()
    }

    /** [what] comes within [ms], or the test fails saying so, with the screen as it was. */
    private fun until(what: String, ms: Long, ok: () -> Boolean) {
        try {
            rule.waitUntil(ms, ok)
        } catch (e: Throwable) {
            shot("failed")
            throw AssertionError("no $what after $ms ms", e)
        }
    }

    /** A phone's bar (Arugula #1814): Home is the Overview's, and Docs and Machines are More's. */
    private var phone = false

    /** The system's Back, to whichever window has it (a sheet's own). */
    private fun back() {
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        rule.waitForIdle()
    }

    private fun placeTag(name: String) = if (phone && name == "Overview") "tab-Home" else "tab-$name"

    private fun place(name: String) {
        if (phone && name in listOf("Docs", "Machines")) {
            tap("tab-More")
            tap("more-$name")
        } else {
            tap(placeTag(name))
        }
    }

    private fun tap(tag: String) {
        wait(tag)
        rule.onAllNodes(hasTestTag(tag)).onFirst().performClick()
        rule.waitForIdle()
    }

    /** The screen as it is, for the PR and the claim's record. */
    private fun shot(name: String) {
        rule.waitForIdle()
        Thread.sleep(600)
        val b = instrumentation.uiAutomation.takeScreenshot() ?: return
        File(handoff, "$name.png").outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}

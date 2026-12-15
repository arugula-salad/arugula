// One navigation: the web's places (#1262, Arugula #1362) — the Overview,
// the project's Boards and Docs, Machines (the project's sessions on each
// machine, Arugula #1352, #1358) and Chat — each with its own back stack, as
// the iPhone's HomeView.swift. On a phone (Places.kt, Arugula #1814) the bar
// is Home · Boards · ＋ · Chat · More, as the web phone's: Home is the
// Overview's, ＋ is New, and More holds Docs, Machines, Running and Settings;
// on its side the same items are a slim rail. On a tablet the five places
// are a navigation rail, with the bell and your picture at its foot (Arugula
// #1366). The bar stays on every screen, whatever is open. Every place is
// headed by the project's menu, New on a tablet, and on a phone the bell and
// your picture (TabHeading, Account.kt); the project's issues open from its
// menu and from a board's rows. A link into the app (`arugula://…`, Arugula
// #1365) opens a place, the Inbox, or an entry in it.

package io.arugula.app

import android.content.Context
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.material3.VerticalDivider
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.ChatBubbleOutline
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.GridView
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.outlined.PlayCircleOutline
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material.icons.outlined.ViewWeek
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/** A place's icon, on the bar and the rail. */
val AppTab.icon: ImageVector
    get() = when (this) {
        AppTab.OVERVIEW -> Icons.Outlined.GridView
        AppTab.BOARDS -> Icons.Outlined.ViewWeek
        AppTab.DOCS -> Icons.Outlined.Description
        AppTab.MACHINES -> Icons.Outlined.Terminal
        AppTab.CHAT -> Icons.Outlined.ChatBubbleOutline
    }

/** A phone's bar item's icon: Home is the Overview's; New, a ＋; More, three dots. */
val BarItem.icon: ImageVector
    get() = tab?.icon ?: if (this == BarItem.NEW) Icons.Outlined.Add else Icons.Outlined.MoreHoriz

/** Something a tab opens over its list. */
sealed interface Dest {
    /** A board's thread: its lane bar and lead over the conversation. */
    data class BoardThread(val board: Board) : Dest

    /** The reader's staff room in a project: their chief of staff (Arugula #1279). */
    data class Staff(val project: String) : Dest

    /** A board's Board level, zoomed to from the Overview (Arugula #1634). */
    data class BoardLevel(val board: Board) : Dest

    /** A card's Work level ([board] and [row]), or a session's on no card, by its key ([session]). */
    data class Work(val board: Board? = null, val row: String? = null, val session: String? = null) : Dest

    /** A board's lanes; [row], scrolled to and marked (an ask's, Arugula #1633). */
    data class Lanes(val board: Board, val row: String? = null) : Dest

    /** A room, or one message's thread in it. */
    data class Room(val room: ChatRoom, val thread: Long? = null, val title: String? = null) : Dest

    /** Needs you, whole, or at [kind]: a chip on Home's card (Arugula #2113). */
    data class Needs(val kind: NeedKind? = null) : Dest

    /** The New ideas, whole: their Show all. */
    data object Ideas : Dest

    /** A thread found by its object (a New idea's issue). */
    data class ObjectThread(val target: String, val title: String) : Dest

    /** An issue by its id (`iss_…`), or by its number in [project]. */
    data class IssueRef(val id: String, val project: String? = null) : Dest

    /** A project Doc, in its page's web view; [over], another project's, over everything. */
    data class Doc(val ref: DocRef, val over: Boolean = false) : Dest

    /** The current project's open issues. */
    data object Issues : Dest

    /** The web's Settings, in a web view the app's sign-in is handed to (Arugula #1420). */
    data object Settings : Dest

    /** Acknowledgements: the app's third-party notices (Arugula #2193). */
    data object Notices : Dest

    /** One of them, its licence's text. */
    data class NoticeText(val notice: Notice) : Dest

    /** The web's Running, a project's, in the same web view (More, Arugula #1814). */
    data class Running(val project: String) : Dest

    data class MachineD(val machine: Machine) : Dest

    data class Terminal(val machine: String, val pane: Int, val tab: Int) : Dest

    /** A machine's session, a tab at a time: [tab] first, else its last; [lit], the pane picked in it. */
    data class Session(val machine: String, val session: Int, val tab: Int? = null, val lit: Int? = null) : Dest
}

/** What every screen inside the shell can reach. */
class Nav(val tab: () -> AppTab, private val stacks: Map<AppTab, SnapshotStateList<Dest>>, val select: (AppTab) -> Unit) {
    fun push(d: Dest) = stacks.getValue(tab()).add(d)
    fun pop() = stacks.getValue(tab()).removeLastOrNull()

    /** Show [d] in place of whatever the tab had open: a tablet's detail, beside its list. */
    fun replace(d: Dest) = stacks.getValue(tab()).apply { clear(); add(d) }

    /** Zoom the Overview to [levels] (Zoom.kt): none is its Project level, the Overview itself. */
    fun zoom(levels: List<Dest>) {
        stacks.getValue(AppTab.OVERVIEW).apply { clear(); addAll(levels) }
        select(AppTab.OVERVIEW)
    }

    /** Open [d] on [t]'s stack, over its list, and go there. */
    fun open(t: AppTab, d: Dest) {
        stacks.getValue(t).apply { clear(); add(d) }
        select(t)
    }
}

val LocalNav = staticCompositionLocalOf<Nav> { error("no Nav") }
val LocalScope = staticCompositionLocalOf<Scope> { error("no Scope") }

/** A tablet's rail is showing: the bell and your picture are at its foot, not in the heading (Arugula #1366). */
val LocalRail = compositionLocalOf { false }

/** A phone, upright or on its side: ＋ New is on its bar, not in the heading, and Home pages to the chief of staff (Arugula #1814). */
val LocalPhone = compositionLocalOf { false }

/**
 * The project the app is in, as the web's current project: the Overview,
 * Boards, Docs, Machines, Chat and its issues show what's in it. Kept on this device; the reader's
 * personal project until they pick another.
 */
class Scope(context: Context) {
    var projects by mutableStateOf<List<Project>>(emptyList())
        private set
    var current by mutableStateOf<Project?>(null)
        private set
    var me by mutableStateOf<Me?>(null)
        private set
    private var names = emptyMap<String, String>()
    var problem by mutableStateOf<String?>(null)
        private set
    private val prefs = context.getSharedPreferences("arugula", Context.MODE_PRIVATE)

    suspend fun load(api: Api) {
        try {
            val p = Projects.of(api.get("/api/projects"))
            projects = p.projects
            me = p.me
            names = p.names
            val kept = prefs.getString(KEY, null)
            current = p.projects.firstOrNull { it.id == kept } ?: p.projects.firstOrNull { it.team == null } ?: p.projects.firstOrNull()
            problem = null
        } catch (e: Exception) {
            problem = describe(e)
        }
    }

    fun pick(p: Project) {
        current = p
        prefs.edit().putString(KEY, p.id).apply()
    }

    /** A teammate's name, as their teams list it, else their account. */
    fun nameOf(account: String) = names[account] ?: account

    /** Chat's rooms: the project's team's, or every room in the personal project, which has no team. */
    fun showsRoom(room: ChatRoom): Boolean {
        val team = current?.team ?: return true
        return room.team == team.id
    }

    private companion object {
        const val KEY = "current-project"
    }
}

@Composable
fun Shell(api: Api, model: AppModel) {
    val context = LocalContext.current
    val scope = remember(api) { Scope(context) }
    val live = remember(api) { LiveChat(api) }
    val home = remember(api) { HomeModel(api) }
    val fleet = remember(api) { HomeFleet(api) }
    var tab by rememberSaveable { mutableStateOf(AppTab.OVERVIEW) }
    val stacks = remember(api) { AppTab.entries.associateWith { mutableStateListOf<Dest>() } }
    val nav = remember(api) { Nav({ tab }, stacks) { tab = it } }
    val stack = stacks.getValue(tab)
    val coroutines = rememberCoroutineScope()
    val snack = remember { SnackbarHostState() }
    /** New, from any place's heading, and the bell's Inbox. */
    var making by remember { mutableStateOf(false) }
    var inbox by remember { mutableStateOf(false) }
    /** A phone's More (Arugula #1814). */
    var more by remember { mutableStateOf(false) }
    val heading = remember(api) { Heading(api, model, makeNew = { making = true }, showInbox = { inbox = true }, fleet = fleet, home = home) }

    LaunchedEffect(api) {
        live.start()
        // The projects, again until they come (offline as the app opened).
        scope.load(api)
        while (scope.current == null) {
            kotlinx.coroutines.delay(5_000)
            scope.load(api)
        }
    }
    // Another project: nothing of the last one stays open.
    LaunchedEffect(scope.current?.id) {
        for (t in AppTab.entries) stacks.getValue(t).clear()
    }
    // The bell's count (Arugula #1365): as the app opens or comes back, once signed in.
    val lifecycle = LocalLifecycleOwner.current
    LaunchedEffect(heading, scope.me != null) {
        if (scope.me == null) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { heading.inbox.load() }
    }
    // And when the stream says it changed (Arugula #1435): its count at once, its list with the read; or a
    // new stream, which may have missed it.
    LaunchedEffect(heading) {
        snapshotFlow { live.inbox to live.epoch }.collectLatest { (n, epoch) ->
            if (n == 0 && epoch <= 1) return@collectLatest
            live.inboxCount?.let { heading.inbox.heard(it) }
            heading.inbox.load()
        }
    }
    // An address (Arugula #1634): the Overview zooms to it once its project
    // is picked and read; an address in a project the reader isn't in is dropped.
    var route by remember { mutableStateOf<ZoomRoute?>(null) }
    LaunchedEffect(route, scope.projects) {
        val r = route ?: return@LaunchedEffect
        if (scope.projects.isEmpty()) return@LaunchedEffect
        val p = scope.projects.firstOrNull { it.id == r.project }
        if (p == null) {
            route = null
            return@LaunchedEffect
        }
        if (scope.current?.id != p.id) scope.pick(p)
        tab = AppTab.OVERVIEW
        // Its boards, for their titles; a level opens anyway on a slow read.
        withTimeoutOrNull(10_000) { snapshotFlow { home.loaded && home.project == p.id }.first { it } }
        route = null
        nav.zoom(home.levels(r.zoom))
    }
    val address: (String) -> Boolean = { link ->
        val r = ZoomRoute.parse(link, model.url)
        if (r != null) route = r
        r != null
    }
    // A pane's link (a push about it, Arugula #1693), as the iPhone's: the
    // Overview zooms to it once its machine lists it (the Overview reads the
    // machines); a pane gone, or a machine away, opens Machines.
    var pane by remember { mutableStateOf<PaneLink?>(null) }
    LaunchedEffect(pane) {
        val l = pane ?: return@LaunchedEffect
        tab = AppTab.OVERVIEW
        val row = withTimeoutOrNull(8_000) { snapshotFlow { fleet.find(l.machine)?.pane(l.pane) }.first { it != null } }
        val r = row?.let { l.route(it, scope.projects.firstOrNull { p -> p.team == null }?.id) }
        pane = null
        if (r != null) route = r else tab = AppTab.MACHINES
    }
    // A link into the app (Arugula #1365), once the projects are in: a
    // place, the Inbox, or an entry in it, seen as it opens; or an address.
    LaunchedEffect(model.link, scope.current?.id) {
        val link = model.link ?: return@LaunchedEffect
        if (scope.current == null) return@LaunchedEffect
        model.link = null
        if (address(link)) return@LaunchedEffect
        PaneLink.parse(link)?.let {
            pane = it
            return@LaunchedEffect
        }
        val uri = Uri.parse(link)
        val host = uri.host.orEmpty()
        AppTab.ofLink(host)?.let {
            tab = it
            return@LaunchedEffect
        }
        if (host != "inbox") return@LaunchedEffect
        val item = uri.pathSegments.firstOrNull()
        if (item == null) {
            inbox = true
            return@LaunchedEffect
        }
        // A native issue on its page here; anything else as its entry opens, a run on the platform's page.
        if (item.startsWith("iss_")) nav.push(Dest.IssueRef(item))
        heading.inbox.later {
            markItem(item)
            if (item.startsWith("iss_")) return@later
            // A link names an item by its id, or by the PR, issue or run it's about.
            val i = items?.firstOrNull { it.id == item || it.subject.id == item || it.id.startsWith("$item:") }
            when {
                i != null -> openItem(context, heading, nav, i)
                item.startsWith("run_") -> openOnPlatform(context, model.url, "/runs/$item")
                else -> inbox = true
            }
        }
    }
    // Back: off the place's stack, then to the Overview, then out of the app.
    BackHandler(enabled = stack.isNotEmpty() || tab != AppTab.OVERVIEW) {
        if (stack.isNotEmpty()) stack.removeAt(stack.lastIndex) else tab = AppTab.OVERVIEW
    }
    // The place again: back to its list.
    val go: (AppTab) -> Unit = { t -> if (tab == t) stacks.getValue(t).clear() else tab = t }
    // A phone's bar: a place, or New's or More's sheet.
    val bar: (BarItem) -> Unit = { b ->
        when (b) {
            BarItem.NEW -> making = true
            BarItem.MORE -> more = true
            else -> b.tab?.let(go)
        }
    }

    // A link in a message: an address zooms the Overview, anything else opens as before.
    val uris = LocalUriHandler.current
    val handler = remember(uris) {
        object : UriHandler {
            override fun openUri(uri: String) {
                if (!address(uri)) uris.openUri(uri)
            }
        }
    }
    androidx.compose.runtime.CompositionLocalProvider(
        LocalNav provides nav, LocalScope provides scope, LocalHeading provides heading, LocalAddress provides address, LocalUriHandler provides handler,
    ) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            // A tablet: the same places in a rail down the left, as the iPad's
            // sidebar; a wide one, a place's list beside what it opened.
            val rail = maxWidth >= 600.dp
            val wide = maxWidth >= 840.dp
            // A phone, on its side too, has option B's places (Arugula #1814).
            val phone = isPhone(maxWidth.value, maxHeight.value)
            // More lights for what it opened: its places, and Running or Settings over Home.
            val lit = if (stack.lastOrNull().let { it is Dest.Running || it == Dest.Settings }) BarItem.MORE else tab.lit
            CompositionLocalProvider(LocalRail provides rail, LocalPhone provides phone) {
                Scaffold(
                    containerColor = Palette.void,
                    snackbarHost = { SnackbarHost(snack) },
                    bottomBar = { if (!rail) PlacesBar(lit, bar) },
                ) { padding ->
                    Row(Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding)) {
                        if (rail) {
                            PlacesRail(heading) { if (phone) PhoneRailItems(lit, bar) else RailPlaces(tab, go) }
                            VerticalDivider(color = Palette.raised)
                        }
                        Box(Modifier.weight(1f).fillMaxHeight().imePadding()) {
                            val top = stack.lastOrNull()
                            val list: @Composable () -> Unit = {
                                when (tab) {
                                    AppTab.OVERVIEW -> HomeScreen(api, home, fleet, live)
                                    AppTab.BOARDS -> BoardsScreen(api, fleet)
                                    AppTab.DOCS -> DocsScreen(api, stack.filterIsInstance<Dest.Doc>().lastOrNull()?.ref)
                                    AppTab.MACHINES -> {}
                                    AppTab.CHAT -> ChatRoomsScreen(api, live)
                                }
                            }
                            // A wide tablet, as the iPad: the place's list beside what
                            // it opened. A terminal takes the whole width, and so does
                            // another project's Doc. Machines lays itself out
                            // (ListDetailPaneScaffold).
                            if (tab == AppTab.MACHINES && top !is Dest.Terminal) {
                                MachinesScreen(api, fleet, home, top) { Destination(api, it, home, fleet, live) }
                            } else if (wide && top !is Dest.Terminal && (top as? Dest.Doc)?.over != true) {
                                Row(Modifier.fillMaxSize()) {
                                    Box(Modifier.width(380.dp).fillMaxHeight()) { list() }
                                    VerticalDivider(color = Palette.raised)
                                    Box(Modifier.weight(1f).fillMaxHeight()) {
                                        if (top != null) Destination(api, top, home, fleet, live) else Pick(tab)
                                    }
                                }
                            } else if (top != null) {
                                Destination(api, top, home, fleet, live)
                            } else {
                                list()
                            }
                        }
                    }
                }
            }
        }
        // New over whichever place is open; what it makes opens on the Overview, which lists it.
        if (making) {
            NewSheet(api, home, fleet, onDismiss = { making = false }, toast = { t -> coroutines.launch { snack.showSnackbar(t) } }, made = {
                coroutines.launch { scope.current?.let { home.load(it.id) } }
            })
        }
        if (inbox) InboxSheet(heading) { inbox = false }
        if (more) {
            // Settings' web view warms and signs in while More is open (Arugula #2121).
            LaunchedEffect(Unit) { WebPane.warm(api, context) }
            MoreSheet(tab, onDismiss = { more = false }) { item ->
                more = false
                when (item) {
                    MoreItem.RUNNING -> scope.current?.let { nav.open(AppTab.OVERVIEW, Dest.Running(it.id)) }
                    MoreItem.SETTINGS -> nav.open(AppTab.OVERVIEW, Dest.Settings)
                    else -> item.tab?.let(go)
                }
            }
        }
    }
}

/** A phone's bar along the bottom: Home · Boards · ＋ · Chat · More (Arugula #1814). */
@Composable
private fun PlacesBar(lit: BarItem, go: (BarItem) -> Unit) {
    NavigationBar(containerColor = Palette.void, tonalElevation = 0.dp) {
        for (b in BarItem.entries) {
            NavigationBarItem(
                selected = lit == b,
                onClick = { go(b) },
                icon = { Icon(b.icon, null) },
                label = { Text(b.label, style = Face.ui(12.sp, FontWeight.Medium)) },
                modifier = Modifier.testTag("tab-${b.label}"),
                colors = NavigationBarItemDefaults.colors(
                    selectedIconColor = Palette.void,
                    indicatorColor = Palette.accent,
                    selectedTextColor = Palette.accent,
                    unselectedIconColor = Palette.dim,
                    unselectedTextColor = Palette.dim,
                ),
            )
        }
    }
}

/**
 * The places down the left, centered, with the bell and your picture at its
 * foot (Arugula #1366), as the web's rail: a tablet's five places, or a
 * phone's bar on its side. On a short screen the places scroll; the foot stays.
 */
@Composable
private fun PlacesRail(heading: Heading, places: @Composable () -> Unit) {
    NavigationRail(containerColor = Palette.void) {
        BoxWithConstraints(Modifier.weight(1f)) {
            val room = maxHeight
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                Column(Modifier.heightIn(min = room), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                    places()
                }
            }
        }
        Column(Modifier.padding(top = 8.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            InboxBell(heading, Modifier.testTag("rail-inbox"))
            AccountMenu(heading, tag = "rail-account")
        }
    }
}

@Composable
private fun RailPlaces(tab: AppTab, go: (AppTab) -> Unit) {
    for (t in AppTab.entries) {
        NavigationRailItem(
            selected = tab == t,
            onClick = { go(t) },
            icon = { Icon(t.icon, null) },
            label = { Text(t.label, style = Face.ui(12.sp, FontWeight.Medium)) },
            modifier = Modifier.testTag("tab-${t.label}"),
            colors = NavigationRailItemDefaults.colors(
                selectedIconColor = Palette.void,
                indicatorColor = Palette.accent,
                selectedTextColor = Palette.accent,
                unselectedIconColor = Palette.dim,
                unselectedTextColor = Palette.dim,
            ),
        )
    }
}

/** A phone's bar on its side: the same items as upright (Arugula #1814). */
@Composable
private fun PhoneRailItems(lit: BarItem, go: (BarItem) -> Unit) {
    for (b in BarItem.entries) {
        NavigationRailItem(
            selected = lit == b,
            onClick = { go(b) },
            icon = { Icon(b.icon, null) },
            label = { Text(b.label, style = Face.ui(12.sp, FontWeight.Medium)) },
            modifier = Modifier.testTag("tab-${b.label}"),
            colors = NavigationRailItemDefaults.colors(
                selectedIconColor = Palette.void,
                indicatorColor = Palette.accent,
                selectedTextColor = Palette.accent,
                unselectedIconColor = Palette.dim,
                unselectedTextColor = Palette.dim,
            ),
        )
    }
}

/** A phone's More (Arugula #1814), as the web's: the places off the bar, then Running and Settings. Back closes it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MoreSheet(tab: AppTab, onDismiss: () -> Unit, pick: (MoreItem) -> Unit) {
    ModalBottomSheet(onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Palette.bg) {
        Column(Modifier.padding(bottom = 24.dp).testTag("more-sheet")) {
            Text("More", Modifier.padding(horizontal = 16.dp, vertical = 6.dp), style = Face.display(26.sp), color = Palette.fg)
            for (m in MoreItem.entries) {
                val lit = m.tab != null && m.tab == tab
                Row(
                    Modifier.fillMaxWidth().clickable { pick(m) }.padding(horizontal = 16.dp, vertical = 12.dp).testTag("more-${m.label}"),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Icon(m.tab?.icon ?: if (m == MoreItem.RUNNING) Icons.Outlined.PlayCircleOutline else Icons.Outlined.Settings, null, tint = if (lit) Palette.accent else Palette.dim)
                    Column(Modifier.weight(1f)) {
                        Text(m.label, style = Face.ui(16.sp, FontWeight.SemiBold), color = if (lit) Palette.accent else Palette.fg)
                        m.detail?.let { Text(it, style = Face.ui(13.sp), color = Palette.dim) }
                    }
                }
            }
        }
    }
}

/** What a tablet's detail shows before anything is picked. */
@Composable
fun Pick(tab: AppTab) {
    val words = when (tab) {
        AppTab.OVERVIEW -> "Pick a conversation"
        AppTab.BOARDS -> "Pick a board"
        AppTab.CHAT -> "Pick a room"
        AppTab.DOCS -> "Pick a Doc"
        else -> "Pick a session"
    }
    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(tab.icon, null, Modifier.size(34.dp), tint = Palette.muted)
        Caps(words)
    }
}

@Composable
private fun Destination(api: Api, d: Dest, home: HomeModel, fleet: HomeFleet, live: LiveChat) {
    when (d) {
        is Dest.BoardThread -> BoardThreadScreen(api, d.board, home, fleet, live)
        is Dest.Staff -> StaffRoomScreen(api, d.project, home, fleet, live)
        is Dest.BoardLevel -> BoardLevelScreen(api, d.board, home, fleet)
        is Dest.Work -> WorkLevelScreen(api, d, home, fleet)
        is Dest.Lanes -> BoardScreen(api, d.board, d.row)
        is Dest.Room -> ChatRoomScreen(api, d.room, live, title = d.title, thread = d.thread)
        is Dest.ObjectThread -> ObjectThreadScreen(api, d.target, d.title, live)
        is Dest.Needs -> NeedsScreen(api, home, fleet, d.kind)
        Dest.Ideas -> IdeasScreen(home)
        is Dest.IssueRef -> IssueScreen(api, d.id, d.project)
        is Dest.Doc -> DocScreen(api, d.ref)
        Dest.Issues -> IssuesScreen(api)
        Dest.Settings -> SettingsScreen(api)
        Dest.Notices -> NoticesScreen()
        is Dest.NoticeText -> NoticeTextScreen(d.notice)
        is Dest.Running -> WebPageScreen(api, "Running", runningPath(d.project), "running")
        is Dest.MachineD -> MachineScreen(api, d.machine, fleet)
        is Dest.Terminal -> TerminalScreen(api, d, fleet)
        is Dest.Session -> SessionScreen(api, d, fleet, home)
    }
}

/**
 * The heading at the top of every place's list, as the web phone's top bar
 * (Arugula #1362): the current project, as a menu of every project and its
 * issues, with whose it is; then New, the bell (the Inbox, with its count,
 * Arugula #1365) and your picture (Settings, Send feedback, Sign out). On a
 * tablet the bell and your picture are at the rail's foot instead (Arugula
 * #1366). The place's own name is already on the bar. The three buttons take
 * 120dp, so the four fit on a 360dp phone; a long project name truncates,
 * the buttons don't. [title] is what it says before the projects come.
 */
@Composable
fun TabHeading(title: String) {
    val scope = LocalScope.current
    val nav = LocalNav.current
    val heading = LocalHeading.current
    val rail = LocalRail.current
    var open by remember { mutableStateOf(false) }
    // The bell's count again as a place comes up, unless it was just read.
    LaunchedEffect(heading, scope.current?.id) {
        if (scope.current == null) return@LaunchedEffect
        heading?.inbox?.refresh()
    }
    Column(Modifier.fillMaxWidth().background(Palette.void).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Box(Modifier.weight(1f)) {
                Row(Modifier.clickable { open = true }.testTag("project-switcher"), verticalAlignment = Alignment.CenterVertically) {
                    Text((scope.current?.name ?: title).uppercase(), Modifier.weight(1f, fill = false), style = Face.display(30.sp), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Icon(Icons.Outlined.KeyboardArrowDown, null, tint = Palette.accent)
                }
                DropdownMenu(open, { open = false }, containerColor = Palette.surface) {
                    Caps("Projects", Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
                    for (p in scope.projects) {
                        DropdownMenuItem(
                            text = { Text(p.name, style = Face.ui(15.sp)) },
                            leadingIcon = { if (p.id == scope.current?.id) Icon(Icons.Outlined.Check, null, tint = Palette.accent) else Spacer(Modifier.width(24.dp)) },
                            onClick = {
                                open = false
                                scope.pick(p)
                            },
                        )
                    }
                    HorizontalDivider(color = Palette.raised)
                    DropdownMenuItem(
                        text = { Text("Issues", style = Face.ui(15.sp)) },
                        onClick = {
                            open = false
                            nav.push(Dest.Issues)
                        },
                        modifier = Modifier.testTag("project-issues"),
                    )
                }
            }
            if (heading != null) {
                // A phone's ＋ is on its bar (Arugula #1814).
                if (!LocalPhone.current) HeadingButton(Icons.Outlined.Add, "New", Modifier.testTag("heading-new"), primary = true, onClick = heading.makeNew)
                if (!rail) {
                    InboxBell(heading, Modifier.testTag("heading-inbox"))
                    AccountMenu(heading)
                }
            }
        }
        scope.current?.team?.let { Caps("${it.name} · ${it.role}") }
        scope.problem?.let { Text(it, style = Face.mono(11.sp), color = Palette.danger, maxLines = 2) }
    }
}

/** A detail's bar: back (unless it's what shows before anything is picked), its title, and what goes on the right. */
@Composable
fun DetailBar(title: String, back: Boolean = true, trailing: @Composable () -> Unit = {}) {
    val nav = LocalNav.current
    Row(Modifier.fillMaxWidth().background(Palette.void).padding(start = if (back) 0.dp else 16.dp, end = 12.dp).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        if (back) IconButton({ nav.pop() }, Modifier.testTag("back")) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back", tint = Palette.fg) }
        Text(title, Modifier.weight(1f), style = Face.ui(17.sp, FontWeight.SemiBold), color = Palette.fg, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { trailing() }
    }
    HorizontalDivider(color = Palette.raised)
}

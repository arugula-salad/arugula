// The account, in every place's heading on a phone and at the rail's foot on
// a tablet (Arugula #1362, #1366), now that You has left the tab bar: your
// picture opens your name, Settings, Send feedback, the app's version,
// Acknowledgements (Notices.kt) and Sign out, as the web's avatar menu; the
// bell beside it opens the Inbox (Inbox.kt, Arugula #1365). Settings is the
// web's page, in a web view here: control hands the app's sign-in to it
// (`POST /api/handoff`, Arugula #1420) for a web session of its own, which
// signing out ends (one web view for the app's run, Arugula #2121). Send
// feedback goes to control's `POST /api/feedback` as the person signed in.
// Your picture is control's (`/api/chat/avatar/{account}`), as the web shows
// it. The iPhone's Account.swift.

package io.arugula.app

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Feedback
import androidx.compose.material.icons.automirrored.outlined.Logout
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import android.annotation.SuppressLint
import android.graphics.BitmapFactory
import android.net.Uri
import android.webkit.CookieManager
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import java.net.URL
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.draw.alpha
import android.content.Context
import android.content.MutableContextWrapper
import android.os.SystemClock
import android.view.ViewGroup
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebSettings
import android.widget.FrameLayout
import java.net.URI
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

/** What every place's heading does with its buttons: New, the bell, and the account's. Unset, the heading has the project's menu alone. */
class Heading(
    val api: Api, val model: AppModel, val makeNew: () -> Unit, val showInbox: () -> Unit,
    /** The links to your machines and home's model, for an agent's ask answered in the Inbox (Arugula #1435). */
    val fleet: HomeFleet, val home: HomeModel,
) {
    /** The Inbox and the bell's count, the heading's and the rail's alike (Arugula #1365). */
    val inbox = InboxModel(api)
}

val LocalHeading = staticCompositionLocalOf<Heading?> { null }

/** The app's version and build, as Settings › Apps says it. */
val appVersion get() = "${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})"

/** Where the platform's page is, as `/control.json` names it: the web's Settings, and anything else the app can't open itself. */
suspend fun platformOrigin(control: String): String? = withContext(Dispatchers.IO) {
    runCatching {
        JSONObject(URL(control.trimEnd('/') + "/control.json").readText()).str("platform")?.trimEnd('/')?.takeIf { it.isNotEmpty() }
    }.getOrNull()
}

/** One of the heading's round buttons: 36dp, with its word for TalkBack. */
@Composable
fun HeadingButton(icon: ImageVector, label: String, modifier: Modifier = Modifier, primary: Boolean = false, onClick: () -> Unit) {
    Box(
        modifier.size(36.dp).clip(CircleShape).background(if (primary) Palette.accent else Palette.raised).clickable(onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, null, Modifier.size(20.dp), tint = if (primary) Palette.void else Palette.fg)
    }
}

/** Your picture (your initials in your tone until it comes, as chat shows people), opening the account's menu. [tag]: `account` in a heading, `rail-account` on the rail. */
@Composable
fun AccountMenu(heading: Heading, tag: String = "account") {
    val scope = LocalScope.current
    val nav = LocalNav.current
    var open by remember { mutableStateOf(false) }
    var feedback by remember { mutableStateOf(false) }
    val me = scope.me
    val picture by produceState<ImageBitmap?>(null, me?.account) {
        val account = me?.account ?: return@produceState
        value = withContext(Dispatchers.IO) {
            runCatching { heading.api.control.bytes("/api/chat/avatar/$account") }.getOrNull()
                ?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
        }
    }
    // Settings' web view warms and signs in while the menu is open (Arugula #2121).
    val context = LocalContext.current
    LaunchedEffect(open) { if (open) WebPane.warm(heading.api, context) }
    Box {
        Box(Modifier.size(36.dp).clip(CircleShape).clickable { open = true }.testTag(tag).semantics { contentDescription = "You: ${me?.name ?: "your account"}" }) {
            Avatar(me?.name?.ifEmpty { null } ?: me?.login ?: "?", 36, picture = picture)
        }
        DropdownMenu(open, { open = false }, containerColor = Palette.surface) {
            Column(Modifier.padding(horizontal = 12.dp, vertical = 6.dp)) {
                Text(me?.name?.ifEmpty { null } ?: "Signed in", style = Face.ui(15.sp, FontWeight.SemiBold), color = Palette.fg)
                me?.login?.let { Text(it, style = Face.mono(12.sp), color = Palette.dim) }
            }
            HorizontalDivider(color = Palette.raised)
            DropdownMenuItem(
                text = { Text("Settings", style = Face.ui(15.sp)) },
                leadingIcon = { Icon(Icons.Outlined.Settings, null, tint = Palette.subtle) },
                onClick = {
                    open = false
                    nav.push(Dest.Settings)
                },
                modifier = Modifier.testTag("account-settings"),
            )
            DropdownMenuItem(
                text = { Text("Send feedback", style = Face.ui(15.sp)) },
                leadingIcon = { Icon(Icons.Outlined.Feedback, null, tint = Palette.subtle) },
                onClick = {
                    open = false
                    feedback = true
                },
                modifier = Modifier.testTag("account-feedback"),
            )
            HorizontalDivider(color = Palette.raised)
            Caps("Arugula for Android $appVersion", Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
            DropdownMenuItem(
                text = { Text("Acknowledgements", style = Face.ui(15.sp)) },
                leadingIcon = { Icon(Icons.Outlined.Description, null, tint = Palette.subtle) },
                onClick = {
                    open = false
                    nav.push(Dest.Notices)
                },
                modifier = Modifier.testTag("account-notices"),
            )
            DropdownMenuItem(
                text = { Text("Sign out", style = Face.ui(15.sp), color = Palette.danger) },
                leadingIcon = { Icon(Icons.AutoMirrored.Outlined.Logout, null, tint = Palette.danger) },
                onClick = {
                    open = false
                    heading.model.signOut()
                },
                modifier = Modifier.testTag("sign-out"),
            )
        }
    }
    if (feedback) FeedbackSheet(heading) { feedback = false }
}

/** Send feedback, as the web's sheet: what it is, a title and what happened. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FeedbackSheet(heading: Heading, onDismiss: () -> Unit) {
    val coroutines = rememberCoroutineScope()
    var kind by remember { mutableStateOf("bug") }
    var title by remember { mutableStateOf("") }
    var words by remember { mutableStateOf("") }
    var contact by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var sent by remember { mutableStateOf<String?>(null) }
    val kinds = listOf("bug" to "Something's broken", "missing" to "Something's missing", "idea" to "An idea", "praise" to "Praise", "other" to "Other")

    fun send() = coroutines.launch {
        busy = true
        val body = JSONObject().put("kind", kind).put("title", title.trim().take(200)).put("body", words).put("contact_ok", contact)
            .put("source", "person").put("surface", "other").put("context", JSONObject().put("version", appVersion).put("os", "other"))
        try {
            sent = heading.api.post("/api/feedback", body).str("shown")?.takeIf { it.isNotEmpty() } ?: "feedback"
            problem = null
        } catch (e: Exception) {
            problem = describe(e)
        }
        busy = false
    }

    ModalBottomSheet(onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Palette.bg) {
        Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 24.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Send feedback", Modifier.weight(1f), style = Face.display(26.sp), color = Palette.fg)
                TextLink(if (sent == null) "Cancel" else "Done", onDismiss)
            }
            Caps("What is it")
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                for ((k, says) in kinds) {
                    FilterChip(
                        kind == k, { kind = k }, { Text(says, style = Face.ui(13.sp)) },
                        colors = FilterChipDefaults.filterChipColors(selectedContainerColor = Palette.accent, selectedLabelColor = Palette.void, labelColor = Palette.subtle),
                    )
                }
            }
            OutlinedTextField(title, { title = it }, Modifier.fillMaxWidth().testTag("feedback-title"), singleLine = true, label = { Text("Title") }, textStyle = Face.ui(16.sp))
            OutlinedTextField(
                words, { words = it }, Modifier.fillMaxWidth().heightIn(min = 120.dp).testTag("feedback-body"),
                label = { Text("What happened") }, textStyle = Face.ui(16.sp), minLines = 4, maxLines = 12,
            )
            Row(Modifier.clickable { contact = !contact }, verticalAlignment = Alignment.CenterVertically) {
                Checkbox(contact, { contact = it }, colors = CheckboxDefaults.colors(checkedColor = Palette.accent, checkmarkColor = Palette.void))
                Text("You may contact me about it", style = Face.ui(14.sp), color = Palette.fg)
            }
            val s = sent
            if (s != null) {
                Text("Sent as $s. Thank you.", style = Face.ui(14.sp), color = Palette.ok)
            } else {
                problem?.let { Text(it, style = Face.mono(12.sp), color = Palette.danger) }
                AnswerButton(if (busy) "Sending…" else "Send", Modifier.testTag("feedback-send"), primary = true, enabled = !busy && title.isNotBlank()) { send() }
            }
        }
    }
}


/**
 * Settings, the web's page, in a web view (Arugula #1420): the app asks
 * control for a one-time code with its session, and the web view posts it,
 * in the request's body, for a web session of its own and the page. Pages
 * off control's and the platform's hosts open in the browser. The web view
 * is the app's one ([WebPane]), warm and signed in from More, and a
 * skeleton shaped like Settings stands in until the page is drawn
 * (Arugula #2121).
 */
@Composable
fun SettingsScreen(api: Api) = WebPageScreen(api, "Settings", "/settings", "settings")

/** One of the web's pages, [path], signed in as Settings is: Running, from a phone's More (Arugula #1814). */
@Composable
fun WebPageScreen(api: Api, title: String, path: String, tag: String) {
    val context = LocalContext.current
    DisposableEffect(api, path) {
        WebPane.open(api, context, path)
        onDispose { WebPane.leave() }
    }
    Column(Modifier.fillMaxSize().testTag(tag)) {
        DetailBar(title)
        Box(Modifier.weight(1f).fillMaxWidth()) {
            WebPaneView(WebPane.view, Modifier.fillMaxSize().testTag("$tag-web"))
            val problem = WebPane.problem
            androidx.compose.animation.AnimatedVisibility(problem == null && !WebPane.painted, enter = EnterTransition.None, exit = fadeOut(tween(150))) { SettingsSkeleton() }
            problem?.let { Problem(it) }
        }
    }
}

/** [WebPane]'s web view, in whichever screen shows it. */
@Composable
private fun WebPaneView(view: WebView?, modifier: Modifier) {
    AndroidView(
        factory = { FrameLayout(it).apply { setBackgroundColor(Palette.void.toArgb()) } },
        update = { box ->
            if (view != null && view.parent !== box) {
                (view.parent as? ViewGroup)?.removeView(view)
                box.removeAllViews()
                box.addView(view, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            }
        },
        onRelease = { box -> box.removeAllViews() },
        modifier = modifier,
    )
}

/** What stands in for the web's Settings until it's drawn (Arugula #2121): its scopes' tabs and its rows, in the app's colors, breathing. */
@Composable
private fun SettingsSkeleton() {
    val alpha by rememberInfiniteTransition(label = "skeleton").animateFloat(
        1f, 0.55f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "skeleton-alpha",
    )
    @Composable
    fun bar(width: Int, height: Int, radius: Int = 4) =
        Box(Modifier.size(width.dp, height.dp).clip(RoundedCornerShape(radius.dp)).background(Palette.raised))
    Column(
        Modifier.fillMaxSize().background(Palette.void).alpha(alpha).testTag("settings-skeleton")
            .semantics { contentDescription = "Loading" },
    ) {
        Row(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            repeat(3) { bar(64, 28, 14) }
        }
        for ((a, b) in listOf(120 to 170, 150 to 120, 96 to 190, 132 to 140, 110 to 160, 140 to 110, 100 to 150)) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(7.dp)) {
                    bar(a, 14)
                    bar(b, 10)
                }
                bar(8, 14, 2)
            }
            HorizontalDivider(Modifier.padding(start = 16.dp), thickness = 0.5.dp, color = Palette.raised)
        }
    }
}

/**
 * The web's pages' one web view (Arugula #2121): made and signed in when
 * More or the account's menu opens, before a tap, and kept for the app's
 * run, so opening Settings again is a move within a signed-in page whose
 * app shell is in the web view's HTTP cache. It hands over again only when
 * its web session is gone. Signing out, or another sign-in, ends that web
 * session at control, as signing out there would.
 */
@SuppressLint("StaticFieldLeak")
object WebPane {
    var view by mutableStateOf<WebView?>(null)
        private set

    /** The page a screen wants is drawn ([WEB_PAINTED]), or waiting longer would show nothing more. */
    var painted by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)
        private set

    private val scope = MainScope()
    private val keep = WebKeep<Api> { reset() }
    private val api: Api? get() = keep.owner
    private var context: MutableContextWrapper? = null
    private var session: WebSession? = null
    private var stored: String? = null
    private var platform: String? = null

    /** Where the page may go in here: control's host and the platform's. */
    private var hosts: Set<String> = emptySet()

    private var sign = WebSign.OUT

    /** The web session's cookie at control, once the hand-over has landed: what signing out ends. */
    private var webCookie: String? = null
    private var handing: Job? = null

    /** The page a screen shows, while one does. */
    private var want: String? = null

    /** A load [go] started hasn't committed: the page there is the last one. */
    private var moving = false
    private var watching: Job? = null

    /** This open has handed over again once already. */
    private var again = false

    /** The last one's cookies are gone: a hand-over waits for it. */
    private var cleared: CompletableDeferred<Unit>? = null

    /** Make the web view and sign it in, for [path], unless it is already. */
    fun warm(api: Api, context: Context, path: String = "/settings") {
        keep.use(api)
        this.context?.baseContext = context
        if (view == null) view = make(context)
        if (sign == WebSign.OUT) {
            sign = WebSign.HANDING
            val to = want ?: path
            handing = scope.launch { handOver(to) }
        }
        if (watching == null) watch()
    }

    /** A screen shows [path]. */
    fun open(api: Api, context: Context, path: String) {
        want = path
        problem = null
        painted = false
        again = false
        warm(api, context, path)
        go()
        watch()
    }

    /** The screen has closed: the view stays, signed in, for the next. */
    fun leave() {
        want = null
    }

    /** Signed out, or signed in as another: the web session ends at control, and the view and the web view's cookies go. */
    fun end() = keep.end()

    private fun reset() {
        val kept = view != null || session != null
        handing?.cancel()
        handing = null
        watching?.cancel()
        watching = null
        view?.let { v ->
            (v.parent as? ViewGroup)?.removeView(v)
            v.stopLoading()
            v.destroy()
        }
        val s = session
        val st = stored
        val web = webCookie
        if (s != null && st != null && web != null) endWebSession(s, st, web)
        // On disk by default: none of it outlives the session it was for.
        if (kept) {
            val done = CompletableDeferred<Unit>()
            cleared = done
            CookieManager.getInstance().removeAllCookies {
                CookieManager.getInstance().flush()
                done.complete(Unit)
            }
        }
        view = null
        context = null
        session = null
        stored = null
        platform = null
        hosts = emptySet()
        sign = WebSign.OUT
        moving = false
        webCookie = null
        want = null
        painted = false
        problem = null
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun make(context: Context): WebView {
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        val wrap = MutableContextWrapper(context)
        this.context = wrap
        return WebView(wrap).apply {
            setBackgroundColor(Palette.void.toArgb())
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            // The app shell's assets are immutable: from the HTTP cache after the first open.
            settings.cacheMode = WebSettings.LOAD_DEFAULT
            val view = this
            CookieManager.getInstance().apply {
                setAcceptCookie(true)
                setAcceptThirdPartyCookies(view, false)
            }
            webViewClient = Client()
        }
    }

    /** `POST /api/handoff` with the app's session, then the web view posts the code, in the request's body, to `/auth/handoff`. */
    private suspend fun handOver(path: String) {
        val me = currentCoroutineContext()[Job]
        try {
            val api = api ?: return
            val s = WebSession.of(api.stored)
            val st = api.stored
            if (s == null || st == null) {
                sign = WebSign.OUT
                return fail("This app isn't signed in.")
            }
            coroutineScope {
                val origin = async { platformOrigin(s.url.toString()) }
                val code = api.post("/api/handoff").str("code") ?: return@coroutineScope run {
                    sign = WebSign.OUT
                    fail("Control didn't hand the sign-in over.")
                }
                val platform = origin.await()
                val view = view
                if (api !== this@WebPane.api || view == null) return@coroutineScope
                session = s
                stored = st
                this@WebPane.platform = platform
                hosts = setOfNotNull(s.url.host, platform?.let { Uri.parse(it).host })
                cleared?.await()
                sign = WebSign.LANDING
                view.postUrl("${s.url.toString().trimEnd('/')}/auth/handoff", handoffBody(code, want ?: path).toByteArray())
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            sign = WebSign.OUT
            fail(describe(e))
        } finally {
            if (handing === me) handing = null
        }
    }

    /** Signed in: the page wanted, unless it's the one there. Never while the hand-over is landing: a load then would cut the platform page's sign-in hop short. */
    private fun go() {
        val view = view ?: return
        val want = want ?: return
        val s = session ?: return
        if (sign != WebSign.SIGNED_IN) return
        val url = webPageUrl(want, platform, s.url.toString())
        val now = view.url?.let { runCatching { URI(it) }.getOrNull() }
        if (now == null || now.host != URI(url).host || now.path != want) {
            moving = true
            view.loadUrl(url)
        }
    }

    /**
     * Ask the page whether it's drawn ([WEB_PAINTED]): the first time after
     * the hand-over, it's signed in (its hop is done); while a screen waits,
     * its page is there. A screen waits 20 s at most, then sees whatever the
     * web view shows; a hand-over nobody waits on, a minute.
     */
    private fun watch() {
        watching?.cancel()
        val job = scope.launch {
            val started = SystemClock.elapsedRealtime()
            while (view != null && sign != WebSign.OUT && (sign != WebSign.SIGNED_IN || (want != null && !painted))) {
                val waited = SystemClock.elapsedRealtime() - started
                val v = view
                if ((sign == WebSign.LANDING || sign == WebSign.SIGNED_IN) && !moving && v != null && drawn(v)) {
                    if (sign == WebSign.LANDING) {
                        sign = WebSign.SIGNED_IN
                        landed()
                        go()
                    }
                    if (sign == WebSign.SIGNED_IN && !moving && want != null) painted = true
                } else if (want != null && waited > 20_000) {
                    painted = true
                } else if (want == null && waited > 60_000) {
                    break
                }
                delay(120)
            }
        }
        watching = job
        job.invokeOnCompletion { if (watching === job) watching = null }
    }

    private suspend fun drawn(v: WebView) = suspendCancellableCoroutine { c ->
        v.evaluateJavascript("document.querySelector('$WEB_PAINTED') !== null") { c.resume(it == "true") }
    }

    private fun fail(message: String) {
        problem = message
    }

    /** Signed in: its web session's cookie at control, kept for signing out (a Doc's page may set the app's own there later). */
    private fun landed() {
        val s = session ?: return
        val name = s.cookie.substringBefore('=')
        val web = CookieManager.getInstance().getCookie(s.url.toString())?.split(';')?.map { it.trim() }?.firstOrNull { it.startsWith("$name=") }
        if (web != null && web != s.cookie) webCookie = web
    }

    private class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (!request.isForMainFrame) return false
            val to = request.url.toString()
            return when (webNav(to, session?.url?.host ?: "", hosts)) {
                WebNav.STAY -> false
                WebNav.BROWSER -> {
                    browse(view.context, to)
                    true
                }
                WebNav.HAND_OVER_AGAIN -> {
                    // A fresh view, as the first time: this one's page has just tried its hop, and wouldn't try again for a while.
                    val api = api
                    val context = context?.baseContext
                    if (again || api == null || context == null) {
                        sign = WebSign.OUT
                        fail("Settings couldn't sign in. Close it and open it again.")
                    } else {
                        val wanted = want
                        scope.launch {
                            end()
                            want = wanted
                            again = true
                            warm(api, context)
                        }
                    }
                    true
                }
            }
        }

        override fun onPageCommitVisible(view: WebView, url: String?) {
            moving = false
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            moving = false
            // The hand-over didn't land: the next open hands over again.
            if (sign == WebSign.LANDING) sign = WebSign.OUT
            fail(error.description?.toString() ?: "The page didn't load.")
        }

        /** Its page's process went (memory, most likely): the view can't go on, so a fresh one signs in at the next open. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            val shown = want != null
            end()
            if (shown) fail("The page stopped. Close it and open it again.")
            return true
        }
    }
}

/** The web session ends at control, as signing out there would, and its cookie goes unless another page has set the app's since. */
private fun endWebSession(session: WebSession, stored: String, web: String) {
    val base = session.url.toString().trimEnd('/')
    val cookies = CookieManager.getInstance()
    val name = session.cookie.substringBefore('=')
    val now = cookies.getCookie(base)?.split(';')?.map { it.trim() }?.firstOrNull { it.startsWith("$name=") }
    if (now == web) {
        val secure = if (session.url.scheme == "https") "; Secure" else ""
        cookies.setCookie(base, "$name=; Path=/; Max-Age=0$secure")
        cookies.flush()
    }
    val signedIn = runCatching { JSONObject(stored).put("cookie", web) }.getOrNull() ?: return
    kotlinx.coroutines.CoroutineScope(Dispatchers.IO).launch {
        runCatching { io.arugula.core.Control(signedIn.toString()).use { it.signOut() } }
    }
}

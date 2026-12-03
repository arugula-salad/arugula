// Push (Arugula #1436), as the iPhone's Push.swift: the app subscribes this
// device at FCM with keys of its own, as a browser subscribes at its push
// service, and decrypts what arrives with them (WebPush.kt). Each push about
// an Inbox item is tagged with its id, so a newer one replaces it; when items
// clear, control sends a quiet update (`inbox-clear`, Arugula #1432) that
// names them, and their notifications go. A turn that finished is lighter: a
// channel of its own, with no sound. A tap opens what it's about through the
// app's links (`arugula://inbox/<item>`, which marks it seen; a
// pane's `arugula://pane/<machine>/<pane>`, Arugula #1693). Each
// notification carries the Inbox's count, for a launcher that shows one.

package io.arugula.app

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.google.android.gms.tasks.Task
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject

object Push {
    private const val LOG = "push"

    /** The channels: what needs you, with sound; and a turn that finished, without. */
    const val INBOX = "inbox"
    const val LIGHT = "light"

    /** A notification's own: the Inbox items it answers to (PushRead.names). */
    private const val NAMES = "io.arugula.app.push.names"

    /** The endpoint subscribed, for unsubscribing: the iPhone's `arugula.push-endpoint`. */
    private const val SUBSCRIBED = "endpoint"
    private const val ASKED = "asked"

    /** Tagged notifications are told apart by their tag; one with none gets an id of its own. */
    private const val TAGGED = 1
    private val untagged = AtomicInteger(2)

    /** The session last started for: a new activity on the same one doesn't subscribe again. */
    private var started: Api? = null

    private fun prefs(context: Context) = context.getSharedPreferences("push", Context.MODE_PRIVATE)

    /**
     * As the app starts: Firebase, and the channels. Firebase is set up here
     * from the build's config (BuildConfig, which `-Parugula.firebase.*` can
     * point at another project) rather than by the google-services plugin
     * and its JSON: the values are Firebase's public client config, not
     * secrets, and this keeps the build to one place for them. The manifest
     * drops Firebase's own start-up provider, which would look for the
     * plugin's resources.
     */
    fun setUp(context: Context) {
        if (FirebaseApp.getApps(context).isEmpty()) {
            FirebaseApp.initializeApp(
                context,
                FirebaseOptions.Builder()
                    .setProjectId(BuildConfig.FIREBASE_PROJECT)
                    .setApplicationId(BuildConfig.FIREBASE_APP)
                    .setGcmSenderId(BuildConfig.FIREBASE_SENDER)
                    .setApiKey(BuildConfig.FIREBASE_KEY)
                    .build(),
            )
        }
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(INBOX, "Needs you", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Questions, approvals and what names you: one per Inbox item."
                setShowBadge(true)
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(LIGHT, "Turn finished", NotificationManager.IMPORTANCE_LOW).apply {
                description = "An agent finished its turn or a command finished: no sound."
                setShowBadge(true)
            },
        )
    }

    /**
     * Signed in, with an activity to ask from: ask to notify (Android 13 on),
     * once; and subscribe FCM's token for this device with control. Again on
     * each start of the app: control keeps one per endpoint.
     */
    suspend fun start(activity: ComponentActivity, api: Api, ask: ActivityResultLauncher<String>) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED &&
            !prefs(activity).getBoolean(ASKED, false)
        ) {
            prefs(activity).edit().putBoolean(ASKED, true).apply()
            ask.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        if (started === api) return
        started = api
        val token = try {
            // FCM's token, which control's send address names. Firebase 26
            // deprecates it for register() and onRegistered, a mode an app
            // opts into (`firebase_messaging_installation_id_enabled`) and
            // that control hasn't been tried with: this is the one it knows.
            @Suppress("DEPRECATION")
            FirebaseMessaging.getInstance().token.await()
        } catch (e: Exception) {
            Log.w(LOG, "FCM gave no token: ${describe(e)}")
            started = null
            return
        }
        subscribe(activity, api, token)
    }

    /** Subscribe [token]'s endpoint with control, with this install's keys. */
    suspend fun subscribe(context: Context, api: Api, token: String) {
        val endpoint = pushEndpoint(token)
        try {
            val keys = keys(context)
            val account = api.get("/api/me").getString("account")
            val sub = JSONObject()
                .put("v", 1).put("account", account).put("device", "").put("endpoint", endpoint)
                .put("p256dh", keys.p256dh).put("auth", keys.authText).put("at", System.currentTimeMillis()).put("sig", "")
            api.post("/api/push/subscribe", JSONObject().put("sub", sub))
            prefs(context).edit().putString(SUBSCRIBED, endpoint).apply()
        } catch (e: Exception) {
            // Control without FCM (`fcm_off`), or offline: the next start
            // tries again.
            started = null
            Log.w(LOG, "not subscribed: ${describe(e)}")
        }
    }

    /** Signing out: this device hears nothing more for the account. */
    suspend fun stop(context: Context, api: Api) {
        started = null
        val endpoint = prefs(context).getString(SUBSCRIBED, null) ?: return
        runCatching { api.post("/api/push/unsubscribe", JSONObject().put("endpoint", endpoint)) }
            .onFailure { Log.w(LOG, "not unsubscribed: ${describe(it)}") }
        prefs(context).edit().remove(SUBSCRIBED).apply()
        NotificationManagerCompat.from(context).cancelAll()
    }

    /** The subscription's keys, made and kept the first time, sealed as the sign-in is. */
    @Synchronized
    private fun keys(context: Context): PushKeys {
        val store = SessionStore(context, "push-keys", "arugula-push")
        store.load()?.let(PushKeys::of)?.let { return it }
        return PushKeys.make().also { store.save(it.json()) }
    }

    private fun kept(context: Context): PushKeys? = SessionStore(context, "push-keys", "arugula-push").load()?.let(PushKeys::of)

    /** A push came. */
    fun heard(context: Context, data: Map<String, String>) {
        val keys = kept(context)
        when (val r = PushRead.of(data) { sealed -> keys?.let { WebPush.decrypt(sealed, it) } }) {
            is PushRead.Clear -> withdraw(context, r.items)
            is PushRead.Show -> show(context, r)
        }
    }

    private fun show(context: Context, s: PushRead.Show) {
        val intent = if (s.link != null) {
            Intent(Intent.ACTION_VIEW, Uri.parse(s.link), context, MainActivity::class.java)
        } else {
            Intent(context, MainActivity::class.java).setAction(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        }
        val id = if (s.tag != null) TAGGED else untagged.getAndIncrement()
        val tap = PendingIntent.getActivity(
            context, (s.tag ?: id.toString()).hashCode(), intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = NotificationCompat.Builder(context, if (s.light) LIGHT else INBOX)
            .setSmallIcon(R.drawable.ic_notify)
            .setColor(ContextCompat.getColor(context, R.color.accent))
            .setContentTitle(s.title)
            .setContentText(s.body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(s.body))
            .setContentIntent(tap)
            .setAutoCancel(true)
            .addExtras(Bundle().apply { putStringArray(NAMES, s.names.toTypedArray()) })
        // The launcher's badge, where it shows a number: the Inbox's count.
        s.badge?.let { n.setNumber(it) }
        try {
            NotificationManagerCompat.from(context).notify(s.tag, id, n.build())
        } catch (e: SecurityException) {
            // Notifications aren't allowed: nothing shows.
            Log.i(LOG, "not shown: ${describe(e)}")
        }
    }

    /** Take away the notifications of items that cleared. */
    fun withdraw(context: Context, items: List<String>) {
        if (items.isEmpty()) return
        val manager = context.getSystemService(NotificationManager::class.java)
        for (n in manager.activeNotifications) {
            val names = n.notification.extras.getStringArray(NAMES)?.toList().orEmpty()
            if (PushRead.belongs(items, n.tag, names)) manager.cancel(n.tag, n.id)
        }
    }
}

/** FCM's side: a new token, and each push, which is data only, so it always comes here first. */
class PushService : FirebaseMessagingService() {
    /** Its token changed: subscribe the new one (see Push.start on why the token and not onRegistered). */
    @Deprecated("Firebase 26 has onRegistered for its opt-in registration; this app uses tokens.")
    override fun onNewToken(token: String) {
        val api = App.model.control ?: return
        // On FCM's worker thread, which waits for it.
        runBlocking { withTimeoutOrNull(20_000) { Push.subscribe(this@PushService, api, token) } }
    }

    override fun onMessageReceived(message: RemoteMessage) {
        Push.heard(this, message.data)
    }
}

private suspend fun <T> Task<T>.await(): T = suspendCancellableCoroutine { c ->
    addOnCompleteListener { t ->
        val e = t.exception
        if (e != null) c.resumeWithException(e) else if (t.isCanceled) c.cancel() else c.resume(t.result)
    }
}

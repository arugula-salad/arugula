// What a push from control says to do (Arugula #1436), read apart from
// Android so the JVM's tests read it. Control sends FCM a data-only message:
// `e`, the notification encrypted for this device (RFC 8291, WebPush.kt);
// `badge`, the Inbox's count; `quiet` ("1"), an update that shows nothing;
// `sound` ("0"), a lighter one, a turn that finished. What `e` says is what
// the iPhone's extension reads: title, body, tag, and what it's about.

package io.arugula.app

import java.net.URLEncoder
import java.util.Base64
import org.json.JSONObject

/** What to do with a push. */
sealed interface PushRead {
    /**
     * Show a notification. [tag]: one per tag (a pane's, an Inbox item's), as
     * a browser shows them: a newer one replaces it. [light]: on the quiet
     * channel, with no sound. [link]: where a tap goes (null: the app as it
     * is). [names]: the Inbox items it's about, for taking it away when
     * they clear. [said]: what it said, as it came.
     */
    data class Show(
        val tag: String?, val title: String, val body: String, val light: Boolean, val badge: Int?,
        val link: String?, val names: List<String>, val said: String?,
    ) : PushRead

    /** A quiet update: the notifications of [items] go (it may name none), and the count is [badge]. */
    data class Clear(val items: List<String>, val badge: Int?) : PushRead

    companion object {
        /** What iOS says when it can't say more. */
        const val TITLE = "Arugula"
        const val GENERIC = "Open Arugula to see what's new."

        /** [data]: the FCM message's; [open] decrypts `e`, or gives null. */
        fun of(data: Map<String, String>, open: (ByteArray) -> ByteArray?): PushRead {
            val badge = data["badge"]?.toIntOrNull()
            val said = data["e"]?.let { e -> runCatching { Base64.getDecoder().decode(e) }.getOrNull() }
                ?.let { runCatching { open(it) }.getOrNull() }
                ?.let { String(it, Charsets.UTF_8) }
                ?.let { text -> runCatching { JSONObject(text) }.getOrNull()?.let { text to it } }
            if (data["quiet"] == "1") {
                val o = said?.second
                val items = if (o?.optString("tag") == "inbox-clear") o.optJSONArray("clear").strings() else emptyList()
                return Clear(items, badge)
            }
            val light = data["sound"] == "0"
            // Anything that doesn't decrypt is shown as it came: that something did.
            val (text, o) = said ?: return Show(null, TITLE, GENERIC, light, badge, null, emptyList(), null)
            val tag = o.str("tag")?.takeIf { it.isNotEmpty() }?.let { t -> listOfNotNull(o.str("daemon"), t).joinToString("/") }
            return Show(
                tag, o.str("title")?.takeIf { it.isNotEmpty() } ?: TITLE, o.str("body").orEmpty(), light, badge,
                link(o), names(o), text,
            )
        }

        /**
         * Where a tap goes, as the app's links can say it: an Inbox item
         * opens at its entry and is marked seen (Shell.kt); a deploy waits
         * in the Inbox; a pane opens at its own link (Arugula #1693) and a
         * room in Chat.
         */
        fun link(said: JSONObject): String? {
            val inbox = said.obj("inbox")
            val item = inbox?.str("item")?.takeIf { it.isNotEmpty() } ?: inbox?.optJSONArray("ids").strings().firstOrNull()
            return when {
                !item.isNullOrEmpty() -> "arugula://inbox/" + URLEncoder.encode(item, "UTF-8").replace("+", "%20")
                said.str("deploy")?.startsWith("dep_") == true -> "arugula://inbox"
                !said.str("daemon").isNullOrEmpty() && (said.int("pane") ?: 0) > 0 -> PaneLink(said.str("daemon")!!, said.int("pane")!!).url
                said.obj("chat")?.str("room") != null || inbox?.str("room") != null -> "arugula://chat"
                inbox != null -> "arugula://inbox"
                else -> null
            }
        }

        /** The ids a notification answers to when items clear: its tag, and the Inbox item or items it names. */
        fun names(said: JSONObject): List<String> {
            val inbox = said.obj("inbox")
            return (listOfNotNull(said.str("tag"), inbox?.str("item")) + inbox?.optJSONArray("ids").strings()).filter { it.isNotEmpty() }.distinct()
        }

        /** A notification is a cleared item's when it was tagged with its id, or names it, as the iPhone's PushCenter.withdrawn. */
        fun belongs(gone: Collection<String>, tag: String?, names: List<String>) =
            (tag != null && tag in gone) || names.any { it in gone }
    }
}

/** The endpoint control pushes to for FCM's [token]: FCM's v1 send address for it. */
fun pushEndpoint(token: String, project: String = BuildConfig.FIREBASE_PROJECT) =
    "https://fcm.googleapis.com/v1/projects/$project/devices/$token"

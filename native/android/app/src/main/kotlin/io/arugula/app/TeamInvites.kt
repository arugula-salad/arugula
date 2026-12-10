// Invites to a team for the reader (Arugula #2100, the web's
// team-invite-needs.tsx, #1830), as the iPhone's TeamInviteRead.swift: an
// owner invited this account by its GitHub login or email, and it joins in
// one tap. Control lists them as `GET /api/teams`' `invited`, the reader's own
// alone; Join is `POST /api/me/team-invites/{id}/accept` and Decline
// `…/decline`. They're the account's, not a project's, so Needs you lists them
// first in every project. Settings › Teams lists them too: the web's page, in
// its web view.

package io.arugula.app

import org.json.JSONObject

/** [expires]: when it lapses, in milliseconds. */
data class TeamInvite(val id: String, val team: String, val name: String, val role: String, val byName: String?, val expires: Long) {
    /** Who invited them, as the web says it. */
    val by: String get() = byName?.takeIf { it.isNotEmpty() } ?: "An owner"

    /** Its row's title: "Join Acme". */
    val title: String get() = "Join $name"

    /** Its line: "Sam invited you to Acme as an editor." */
    val line: String get() = "$by invited you to $name as ${ROLE_A[role] ?: role}."

    /** How long it has left, roughly, as the web's expiresIn (web/src/shared/team-roster.ts): "expires in 7 days". */
    fun expiresIn(now: Long = System.currentTimeMillis()): String {
        val min = maxOf(1L, Math.round((expires - now) / 60_000.0))
        if (min < 90) return "expires in $min min"
        val h = Math.round(min / 60.0)
        return if (h < 48) "expires in $h h" else "expires in ${Math.round(h / 24.0)} days"
    }

    /** Join or Decline, through [post] (control's POST): what the row says once it's done. */
    suspend fun answer(join: Boolean, post: suspend (String) -> Unit): String {
        post(path(id, join))
        return if (join) "Joined $name" else "Declined"
    }

    companion object {
        private val ROLE_A = mapOf("owner" to "an owner", "editor" to "an editor", "viewer" to "a viewer")

        fun of(o: JSONObject) = TeamInvite(o.getString("id"), o.getString("team"), o.getString("name"), o.optString("role"), o.str("by_name"), o.getLong("expires"))

        /** The invites in `GET /api/teams`' answer: none when it lists none, and one that can't be read is left out. */
        fun read(o: JSONObject): List<TeamInvite> = o.list("invited", ::of)

        /** Where Join (`accept`) or Decline (`decline`) is sent. */
        fun path(id: String, join: Boolean) =
            "/api/me/team-invites/${java.net.URLEncoder.encode(id, "UTF-8").replace("+", "%20")}/${if (join) "accept" else "decline"}"
    }
}

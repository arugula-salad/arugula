// Invites to a team for the reader (Arugula #2100, the web's
// team-invite-needs.tsx, #1830): an owner invited this account by its GitHub
// login or email, and it joins in one tap. Control lists them as `GET
// /api/teams`' `invited`, the reader's own alone; Join is `POST
// /api/me/team-invites/{id}/accept` and Decline `…/decline`. They're the
// account's, not a project's, so Needs you lists them first in every project.
// Settings › Teams lists them too: the web's page, in its web view. No UI, so
// PushTests/invite.swift runs it on a Mac.

import Foundation

struct TeamInvite: Decodable, Identifiable, Equatable {
    /// The invite's id.
    var id: String
    var team: String
    var name: String
    var role: String
    var by_name: String?
    /// When it lapses, in milliseconds.
    var expires: Double

    /// Who invited them, as the web says it.
    var by: String { (by_name ?? "").isEmpty ? "An owner" : by_name! }

    /// Its row's title: "Join Acme".
    var title: String { "Join \(name)" }

    /// Its line: "Sam invited you to Acme as an editor."
    var line: String { "\(by) invited you to \(name) as \(Self.roleA[role] ?? role)." }

    private static let roleA = ["owner": "an owner", "editor": "an editor", "viewer": "a viewer"]

    /// How long it has left, roughly, as the web's expiresIn
    /// (web/src/shared/team-roster.ts): "expires in 7 days".
    func expiresIn(now: Double = Date().timeIntervalSince1970 * 1000) -> String {
        let min = max(1, ((expires - now) / 60_000).rounded())
        if min < 90 { return "expires in \(Int(min)) min" }
        let h = (min / 60).rounded()
        return h < 48 ? "expires in \(Int(h)) h" : "expires in \(Int((h / 24).rounded())) days"
    }

    /// Where Join (`accept`) or Decline (`decline`) is sent.
    static func path(_ id: String, join: Bool) -> String {
        let safe = id.addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(CharacterSet(charactersIn: "-_.~"))) ?? id
        return "/api/me/team-invites/\(safe)/\(join ? "accept" : "decline")"
    }

    /// Join or Decline, through `post` (control's POST): what the row says
    /// once it's done.
    func answer(join: Bool, post: (String) async throws -> Void) async throws -> String {
        try await post(Self.path(id, join: join))
        return join ? "Joined \(name)" : "Declined"
    }

    /// The invites in `GET /api/teams`' answer: none when it lists none, and
    /// one that can't be read is left out.
    static func read(_ data: Data) throws -> [TeamInvite] {
        struct Teams: Decodable {
            struct Lenient: Decodable {
                var invite: TeamInvite?
                init(from d: Decoder) throws { invite = try? TeamInvite(from: d) }
            }
            var invited: [Lenient]?
        }
        return try JSONDecoder().decode(Teams.self, from: data).invited?.compactMap(\.invite) ?? []
    }
}

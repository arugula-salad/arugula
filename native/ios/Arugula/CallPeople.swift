// What a call says, as the web's call-people.ts reads it (Arugula #2177):
// whose a join is, who's on, and the packets the app sends and hears. The
// iPhone's call must speak the same words to the web's joins and to the
// call's worker, so each one here keeps the web's shape.

import Foundation

/// Control's answer to `POST /api/chat/projects/{project}/staff/call`
/// (control-wire's `ChatStaffCall`, Arugula #2180): the staff room, a token
/// for its call, and the reader's chief of staff as the call shows it.
struct StaffCall: Decodable {
    var room: ChatRoom
    var ticket: CallTicket
    /// None when the reader has no chief of staff whose session runs where
    /// the room is.
    var chief: CallCharacter?
}

/// A token for one join of a room's call (`ChatCallTicket`).
struct CallTicket: Decodable, Equatable {
    /// LiveKit's address, `wss://…`.
    var url: String
    var room: String
    var token: String
    /// This join's identity: a new one each join. Not to be parsed.
    var identity: String
    var name: String
    var expires_at: Int64
    /// What's said on the call is written into the room.
    var transcribed: Bool
}

/// A character on a call, or that could be (`CallCharacter`, Arugula #2002).
struct CallCharacter: Decodable, Equatable {
    var key: String
    /// The name it's shown and addressed by ("Chief").
    var name: String
    var template: String
    var owner_name: String
    var mine: Bool?
    var on: Bool?
    /// Why it can't join now; none when it can.
    var cant: String?
}

/// Whose a join is, by its token's metadata (`{"kind": "account" |
/// "character" | "transcriber", "id": …}`): an account, a character
/// (`agent`) or the call's worker (`transcriber`), as the web's `whoseJoin`.
struct Whose: Equatable {
    var id: String
    var agent = false
    var transcriber = false

    init(id: String, agent: Bool = false, transcriber: Bool = false) {
        self.id = id
        self.agent = agent
        self.transcriber = transcriber
    }

    init(identity: String, metadata: String?) {
        let m = metadata.flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) } as? [String: Any]
        let kind = m?["kind"] as? String
        if let id = m?["id"] as? String, !id.isEmpty, kind == "transcriber" {
            self.init(id: id, transcriber: true)
        } else if let id = m?["id"] as? String, !id.isEmpty, kind == "account" || kind == "character" {
            self.init(id: id, agent: kind == "character")
        } else if let account = m?["account"] as? String, !account.isEmpty {
            self.init(id: account)
        } else {
            self.init(id: identity)
        }
    }
}

/// One join, as LiveKit says it.
struct CallJoin: Equatable {
    var identity: String
    var whose: Whose
    var name: String
    var me: Bool
    var muted: Bool
    var speaking: Bool
    var joinedAt: Date?
    /// What the join says of itself: a character's talker sets `stage`
    /// (Arugula #2285).
    var attributes: [String: String]

    init(identity: String, metadata: String?, name: String, me: Bool = false, muted: Bool = false, speaking: Bool = false, joinedAt: Date? = nil, attributes: [String: String] = [:]) {
        self.identity = identity
        whose = Whose(identity: identity, metadata: metadata)
        self.name = name
        self.me = me
        self.muted = muted
        self.speaking = speaking
        self.joinedAt = joinedAt
        self.attributes = attributes
    }
}

/// What the bar says of a character asked onto the call until it's on with
/// its notes (Arugula #2285, #2304), in the web's words (call-people.ts's
/// `joiningWords`, `readingOf`, `JOIN_SLOW_MS`).
enum CallJoining {
    /// How long a character is only "joining…" before the bar says why. A
    /// warm join is on in about this.
    static let slowAfter: Duration = .seconds(4)

    /// Whether a character's talker is on the call but still reading its
    /// notes (its pack), from its join's `stage` attribute.
    static func reading(_ joins: [CallJoin]) -> Bool {
        joins.contains { $0.whose.agent && $0.attributes["stage"] == "reading" }
    }

    /// "joining…" from the moment it's asked; once that's been `slowAfter`
    /// (`slow`) with the call's worker not in the call yet (`worker`), that
    /// its machine is getting ready (the worker starts there, and builds
    /// after an update); on the call (`joined`), while it reads its notes.
    /// Then nothing.
    static func words(_ name: String, joined: Bool, reading: Bool, worker: Bool, slow: Bool) -> String? {
        if joined { return reading ? "\(name) is reading its notes…" : nil }
        if slow, !worker { return "\(name) is joining: getting its machine ready…" }
        return "\(name) is joining…"
    }
}

/// A person (or a character) on the call, however many joins they have.
struct CallPerson: Equatable, Identifiable {
    /// An account, or a character's id (`agent`).
    var account: String
    var agent: Bool
    var name: String
    var me: Bool
    /// Every one of their joins is muted.
    var muted: Bool
    var speaking: Bool
    var joins: Int

    var id: String { account }

    /// Joins grouped by person: you first, then by name. The worker isn't
    /// anyone, so it's left out.
    static func of(_ joins: [CallJoin]) -> [CallPerson] {
        var by: [String: CallPerson] = [:]
        var order: [String] = []
        for j in joins where !j.whose.transcriber {
            guard var p = by[j.whose.id] else {
                by[j.whose.id] = CallPerson(account: j.whose.id, agent: j.whose.agent, name: j.name.isEmpty ? j.whose.id : j.name, me: j.me, muted: j.muted, speaking: j.speaking, joins: 1)
                order.append(j.whose.id)
                continue
            }
            p.me = p.me || j.me
            p.muted = p.muted && j.muted
            p.speaking = p.speaking || j.speaking
            p.joins += 1
            if j.me, !j.name.isEmpty { p.name = j.name }
            by[j.whose.id] = p
        }
        return order.compactMap { by[$0] }.sorted { a, b in
            a.me != b.me ? a.me : a.name.localizedCompare(b.name) == .orderedAscending
        }
    }
}

/// Who has a person's microphone among their joins (Arugula #2153): the
/// newest join speaks, and one that takes it back ("Use this device") sends
/// the others a claim, numbered one past the highest it has seen. A claim
/// outranks another by its number, then by its join's identity, so two
/// taken at once settle on the same one everywhere.
struct MicClaim: Equatable {
    var n: Int
    var identity: String

    /// The claim in a packet from `identity`, or nil when it isn't one.
    init?(packet: Data, from identity: String) {
        struct Packet: Decodable { var n: Int }
        guard let n = (try? JSONDecoder().decode(Packet.self, from: packet))?.n, n > 0 else { return nil }
        self.init(n: n, identity: identity)
    }

    init(n: Int, identity: String) {
        self.n = n
        self.identity = identity
    }

    /// Whether this claim's join has the microphone over `other`'s.
    func outranks(_ other: MicClaim?) -> Bool {
        guard let other else { return true }
        return n != other.n ? n > other.n : identity > other.identity
    }

    /// Its packet, on `CallTopic.mic`.
    var packet: Data { Data(#"{"n":\#(n)}"#.utf8) }
}

/// The data topics the app speaks, as the web's call.ts names them.
enum CallTopic {
    /// "Hold to ask": to the call's worker, which hears for the character.
    static let ptt = "ptt"
    /// A microphone claim among one person's joins.
    static let mic = "call.mic"
    /// Your character hung up for you (Arugula #2230).
    static let end = "call.end"

    /// Push-to-ask's packet: held (`down`) or let go.
    static func pttPacket(_ down: Bool) -> Data {
        Data(#"{"state":"\#(down ? "down" : "up")"}"#.utf8)
    }
}

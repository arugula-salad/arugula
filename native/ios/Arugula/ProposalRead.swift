// What an approval card reads from control (`GET /api/chat/rooms/{room}/asks/{seq}`,
// Arugula #1513) and how it says its state: no UI, so PushTests/proposal.swift
// runs it on a Mac. The card that draws it is ProposalCard.swift.

import Foundation

/// `GET /api/chat/rooms/{room}/asks/{seq}`, as much of it as this card draws.
struct ProposalRead: Decodable {
    struct Issue: Decodable { var number: Int; var title: String }
    struct Proposal: Decodable {
        var id: String
        var action: String
        var issue: Issue?
        var repo: String?
        var why: String?
        var state: String
        var answered_by_name: String?
        var outcome: String?
    }
    var room: String
    var seq: Int
    var asker_name: String?
    var open: Bool
    var mine: Bool
    var proposal: Proposal?
}

extension ProposalRead.Proposal {
    /// Its state in one word: waiting, approved, denied, failed or withdrawn.
    var word: String {
        switch state {
        case "open": return "waiting"
        case "approved", "denied", "failed": return state
        case "cancelled", "withdrawn", "superseded": return "withdrawn"
        default: return state
        }
    }

    /// What answering it did, in a line, as the web says it.
    var line: String {
        let who = answered_by_name ?? "Someone"
        switch word {
        case "denied": return "\(who) denied it."
        case "failed": return "\(who) approved it, and it failed: \(outcome ?? "no reason given")"
        case "withdrawn": return "Its agent withdrew it."
        case "waiting": return "Waiting for an answer."
        default: return "\(who) approved: \(outcome ?? "done")"
        }
    }
}

/// The page where a card can be answered, on the web: the room at its message.
func cardPage(base: String?, room: String, seq: Int, project: String?) -> URL? {
    guard let base, let project else { return nil }
    return URL(string: "\(base)/p/\(project)/chat/\(room)?msg=\(seq)")
}

// What an approval card reads from control (`GET /api/chat/rooms/{room}/asks/{seq}`,
// Arugula #1513) and how it says its state: no UI, so PushTests/proposal.swift
// runs it on a Mac. The card that draws it is ProposalCard.swift.

import Foundation

/// `GET /api/chat/rooms/{room}/asks/{seq}`, as much of it as this card draws.
struct ProposalRead: Decodable {
    struct Issue: Decodable { var number: Int; var title: String }
    struct Machine: Decodable { var id: String; var name: String }
    struct Checkout: Decodable { var machine: String; var repo: String? }
    /// A run_board card's grant (Arugula #1862): the board, its lead and where it runs.
    struct Run: Decodable {
        var board: String
        var board_title: String
        var lead_machine: Machine
        var session: String?
        var replaces: String?
        var machines: [Machine]
        var cap: Int
        var lapse_days: Int?
        var repo: String?
        var checkouts: [Checkout]?
        /// Its issue agents on Cloud workspaces open their PRs as the person (Arugula #1869).
        var sends_prs: Bool?
    }
    struct Proposal: Decodable {
        var id: String
        var action: String
        var issue: Issue?
        var repo: String?
        var why: String?
        var state: String
        var answered_by_name: String?
        var outcome: String?
        var run: Run?
        /// A start's prompt, Markdown: what the new session is told (Arugula #1885).
        var prompt: String?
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

extension ProposalRead.Proposal {
    static let noBrowserLine = "No browser: it can't use your Chrome, so it hands any browser steps to you."

    /// An open start's word that its agent has no browser (Arugula #2354: no Claude in Chrome, #1854), as the web's card says it.
    var noBrowser: String? {
        guard word == "waiting", !["close", "run_board", "todo", "dismiss_asks", "guided_findings"].contains(action) else { return nil }
        return Self.noBrowserLine
    }

    /// Its prompt, when it says something.
    var shownPrompt: String? {
        guard let prompt, !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        return prompt
    }
}

/// How a start's prompt shows on a phone (Arugula #1885), as Android's
/// PromptFold: folded under its Why at first; opened, in a box of about
/// `cap` lines that scrolls when it's longer, with Show all; then all of it.
enum PromptFold: Equatable {
    case folded, capped, all

    /// The box's height, in lines.
    static let cap = 12

    /// `text`'s lines as a phone's card wraps them, at about `width` characters.
    static func lines(_ text: String, width: Int = 40) -> Int {
        text.split(separator: "\n", omittingEmptySubsequences: false).reduce(0) { $0 + max(1, ($1.count + width - 1) / width) }
    }

    /// Its button's words.
    var label: String {
        switch self {
        case .folded: return "Show prompt"
        case .capped: return "Show all"
        case .all: return "Hide prompt"
        }
    }

    /// What its button makes it, for `text`.
    func next(_ text: String) -> PromptFold {
        switch self {
        case .folded: return PromptFold.lines(text) > PromptFold.cap ? .capped : .all
        case .capped: return .all
        case .all: return .folded
        }
    }
}

/// One line of a run_board card: dim or bad as the web's `session-card-line` is.
struct RunLine: Equatable {
    enum Tone { case plain, dim, bad }
    var text: String
    var tone: Tone = .plain
}

extension ProposalRead.Run {
    /// What it asks for, a line each, as the web's `RunLines` says it: the
    /// board first, then who leads it and where, whose lead it replaces,
    /// where its issue agents run and how many, the clones missing, that
    /// its Cloud workspaces' agents open PRs as the person, and when it lapses.
    var lines: [RunLine] {
        let said = Dictionary((checkouts ?? []).map { ($0.machine, $0.repo) }, uniquingKeysWith: { a, _ in a })
        let lead = lead_machine
        // Some(nil): the lead's machine said it has no clone.
        let leadAt: String?? = repo != nil ? said[lead.id] : nil
        let others = machines.filter { $0.id != lead.id }
        let without = repo != nil ? others.filter { said[$0.id] == .some(nil) } : []
        let unasked = repo != nil ? machines.filter { said[$0.id] == nil } : []
        var out = [RunLine(text: "Lead \(board_title.isEmpty ? board : board_title)")]
        if let session {
            out.append(RunLine(text: "Lead: \(session) on \(lead.name)"))
        } else {
            switch leadAt {
            case .some(.some(let at)): out.append(RunLine(text: "Lead: a new session on \(lead.name) · in \(at)"))
            case .some(.none): out.append(RunLine(text: "Lead: a new session on \(lead.name) · no clone of \(repo ?? "") there, so it won't start", tone: .bad))
            case .none: out.append(RunLine(text: "Lead: a new session on \(lead.name)"))
            }
        }
        if let replaces { out.append(RunLine(text: "Instead of \(replaces), whose schedules move over", tone: .dim)) }
        out.append(RunLine(text: "Issue agents on \(machines.map(\.name).joined(separator: ", ")) · up to \(cap) at once"))
        if !without.isEmpty {
            out.append(RunLine(text: "No clone of \(repo ?? "") on \(without.map(\.name).joined(separator: ", ")): no issue agent starts there", tone: .bad))
        }
        if sends_prs == true {
            out.append(RunLine(text: "Issue agents on Cloud workspaces open their PRs as you, through your machines"))
        }
        if !unasked.isEmpty {
            out.append(RunLine(text: "Couldn't ask \(unasked.map(\.name).joined(separator: ", ")) for a clone of \(repo ?? "")"))
        }
        let days = lapse_days ?? 0
        out.append(RunLine(text: days == 0 ? "Until the board closes" : days == 1 ? "For 1 day, or until the board closes" : "For \(days) days, or until the board closes"))
        return out
    }
}

/// The page where a card can be answered, on the web: the room at its message.
func cardPage(base: String?, room: String, seq: Int, project: String?) -> URL? {
    guard let base, let project else { return nil }
    return URL(string: "\(base)/p/\(project)/chat/\(room)?msg=\(seq)")
}

// An ask's link in a chat message, unfurled (Arugula #1583, the web's #1581):
// control reads `/p/{project}/boards/{board}/asks/{ask_…}` in a message as an
// `ask` preview (`GET /api/chat/rooms/{room}/previews?seqs=…`), the row's ask as
// the reader sees it on the board, and once answered its receipt. It's answered
// through the board (`POST /api/boards/{board}/asks/{ask}/answer`), as the row
// and Needs you answer it. No UI, so PushTests/ask.swift runs it on a Mac. The
// card that draws it is AskCard.swift.

import Foundation

/// An ask's link: `…/p/{project}/boards/{board}/asks/{ask_…}`, the web's
/// (web/src/platform/paths.ts), slugs and all.
struct AskLink: Equatable {
    var project: String
    var board: String
    var ask: String

    init?(url: URL) {
        guard url.scheme == "https" || url.scheme == "http" else { return nil }
        let parts = url.path(percentEncoded: false).split(separator: "/").map(String.init)
        guard parts.count == 6, parts[0] == "p", parts[2] == "boards", parts[4] == "asks", parts[5].hasPrefix("ask_") else { return nil }
        let id = { (s: String) in s.split(separator: "-", maxSplits: 1).first.map(String.init) ?? s }
        let project = id(parts[1]), board = id(parts[3])
        guard project.hasPrefix("prj_") || project == "personal", board.hasPrefix("brd_") else { return nil }
        self.project = project
        self.board = board
        ask = parts[5]
    }

    /// Whether a message's text may hold one: only those are asked about.
    static func mayBeIn(_ text: String) -> Bool { text.contains("/asks/ask_") }
}

/// One `ask` card of `GET /api/chat/rooms/{room}/previews`.
struct AskPreview: Decodable, Equatable {
    struct Ask: Decodable, Equatable {
        var id: String
        var question: String
        var options: [String]?
        var recommend: String?
        var why: String?
        var who_name: String?
        var mine: Bool?
        var can_answer: Bool?
        var asked_by: String?
        var created_at: Int?
    }
    struct Answered: Decodable, Equatable {
        var answer: String
        var answered_by: String
        var answered_at: Int
    }
    var kind: String
    var url: String
    var board: String
    var board_title: String
    var issue: Int?
    var ask: Ask
    var answered: Answered?

    /// Its options, the recommended one first (the web's `askNeed`).
    var options: [String] {
        let all = ask.options ?? []
        guard let r = ask.recommend, all.contains(r) else { return all }
        return [r] + all.filter { $0 != r }
    }

    /// Who it's for, as Needs you says it.
    var forWhom: String { ask.mine == true ? "you" : ask.who_name.flatMap { $0.isEmpty ? nil : $0 } ?? "someone" }

    /// The reader can answer it here: it's open and theirs to answer.
    var answerable: Bool { answered == nil && ask.can_answer == true }

    /// The line under the question: who it's for, its row's issue, who asked.
    var line: String {
        var parts = ["for \(forWhom)"]
        if let issue { parts.append("#\(issue)") }
        if let by = ask.asked_by, !by.isEmpty { parts.append("asked by \(by)") }
        return parts.joined(separator: " · ")
    }

    /// Answered: what and by whom, as the web's receipt says it.
    var receipt: String? { answered.map { "\($0.answer) by \($0.answered_by)" } }

    var answeredAt: Date? { answered.map { Date(timeIntervalSince1970: Double($0.answered_at) / 1000) } }

    /// The board's answer call for a pick (`option`) or the reader's own
    /// words (`text`), the body the row and Needs you send.
    func answer(option: String? = nil, text: String? = nil) -> (path: String, body: [String: Any]) {
        var body: [String: Any] = [:]
        if let option { body["option"] = option } else { body["text"] = text ?? "" }
        return ("/api/boards/\(board)/asks/\(ask.id)/answer", body)
    }
}

/// `GET /api/chat/rooms/{room}/previews?seqs=…`'s `ask` cards, by message: a
/// card of another kind is skipped, never a failure.
func askPreviews(_ data: Data) throws -> [Int: [AskPreview]] {
    struct One: Decodable {
        var ask: AskPreview?
        init(from d: Decoder) throws {
            let a = try? AskPreview(from: d)
            ask = a?.kind == "ask" ? a : nil
        }
    }
    struct Page: Decodable { var previews: [String: [One]] }
    var out: [Int: [AskPreview]] = [:]
    for (seq, cards) in try JSONDecoder().decode(Page.self, from: data).previews {
        let asks = cards.compactMap(\.ask)
        if let n = Int(seq), !asks.isEmpty { out[n] = asks }
    }
    return out
}

/// The previews to ask for: messages that may hold an ask's link, 50 to a call
/// as the web asks.
func askPreviewPaths(room: String, seqs: [Int]) -> [String] {
    stride(from: 0, to: seqs.count, by: 50).map { i in
        "/api/chat/rooms/\(room)/previews?seqs=" + seqs[i..<min(i + 50, seqs.count)].map(String.init).joined(separator: ",")
    }
}

/// The row an ask is on, in `GET /api/boards/{board}`: open on it, or kept in
/// its history once answered.
struct AskRows: Decodable {
    struct Id: Decodable { var id: String }
    struct Row: Decodable { var id: String; var ask: Id?; var asked: [Id]? }
    struct Zone: Decodable { var rows: [Row] }
    var zones: [Zone]

    func row(of ask: String) -> String? {
        zones.flatMap(\.rows).first { $0.ask?.id == ask || ($0.asked ?? []).contains { $0.id == ask } }?.id
    }
}

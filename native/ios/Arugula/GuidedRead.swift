// A guided session on a call (Arugula #2256, the web's #2241 on #2240's
// object): a checklist or an interview guide run step by step, kept by
// control. The call bar (./GuidedBar.swift) shows its step, one clock, Back
// and Next, Passed and Snag. Everyone on the call sees the same step: a tap
// here, a click on the desktop or the talker's step word (#2242) moves it for
// all of them.
//
// As the web's store (web/src/shared/chat/guided.ts) and words
// (guided-words.ts):
// - `GET /api/chat/rooms/{room}/guided`: the running one, else the last.
// - On the chat stream's `guided {room, id, rev}`, `GET …/guided/{id}?after=`
//   the seq the log is whole to, unless this rev is here already.
// - `POST …/guided/{id}/moves`: each move with a key of its own, so one sent
//   again after control's answer was lost lands once; Next and Back carry
//   `from`, so two people pressing Next at once move it once.
// - A control without guided sessions (a bare 404, or a 405) shows nothing
//   of them, and no error.
// Starting one stays on the desktop and the web. No UI here, so
// PushTests/guided.swift runs it on a Mac.

import Combine
import Foundation

/// A step's state.
enum StepState: String, Decodable, CaseIterable {
    case open, passed, snagged, skipped

    init(from decoder: Decoder) throws {
        self = StepState(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .open
    }

    /// Its mark and its word: the list never says it in colour alone.
    var mark: String {
        switch self {
        case .open: "○"
        case .passed: "✓"
        case .snagged: "✕"
        case .skipped: "↷"
        }
    }

    var word: String {
        switch self {
        case .open: "open"
        case .passed: "passed"
        case .snagged: "snag"
        case .skipped: "skipped"
        }
    }
}

struct GuidedStep: Decodable, Equatable, Identifiable {
    var id: String
    /// What to do, or the question to ask, in Markdown.
    var title: String
    var see = ""
    var snagIf = ""
    /// Its time budget, in seconds.
    var budget: Int?
    var group: String?
    var state = StepState.open

    enum CodingKeys: String, CodingKey { case id, title, see, snag_if, budget, group, state }

    init(id: String, title: String, see: String = "", snagIf: String = "", budget: Int? = nil, group: String? = nil, state: StepState = .open) {
        self.id = id
        self.title = title
        self.see = see
        self.snagIf = snagIf
        self.budget = budget
        self.group = group
        self.state = state
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        title = try c.decode(String.self, forKey: .title)
        see = try c.decodeIfPresent(String.self, forKey: .see) ?? ""
        snagIf = try c.decodeIfPresent(String.self, forKey: .snag_if) ?? ""
        budget = try c.decodeIfPresent(Int.self, forKey: .budget)
        group = try c.decodeIfPresent(String.self, forKey: .group)
        state = try c.decodeIfPresent(StepState.self, forKey: .state) ?? .open
    }
}

/// One line of the log, oldest first, never rewritten.
struct GuidedEntry: Decodable, Equatable {
    struct By: Decodable, Equatable {
        var name = ""
        init(name: String = "") { self.name = name }
        init(from decoder: Decoder) throws {
            name = try decoder.container(keyedBy: CodingKeys.self).decodeIfPresent(String.self, forKey: .name) ?? ""
        }
        enum CodingKeys: String, CodingKey { case name }
    }

    var seq: Int
    /// When, in milliseconds.
    var at: Int
    var step: String?
    /// `started`, `moved`, `passed`, `snagged`, `note`…: kept as a word, so a
    /// newer control's kind reads too.
    var kind: String
    var text = ""
    var by = By()

    enum CodingKeys: String, CodingKey { case seq, at, step, kind, text, by }

    init(seq: Int, at: Int, step: String? = nil, kind: String, text: String = "", by: By = By()) {
        self.seq = seq
        self.at = at
        self.step = step
        self.kind = kind
        self.text = text
        self.by = by
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        seq = try c.decode(Int.self, forKey: .seq)
        at = try c.decode(Int.self, forKey: .at)
        step = try c.decodeIfPresent(String.self, forKey: .step)
        kind = try c.decode(String.self, forKey: .kind)
        text = try c.decodeIfPresent(String.self, forKey: .text) ?? ""
        by = try c.decodeIfPresent(By.self, forKey: .by) ?? By()
    }
}

struct GuidedSession: Decodable, Equatable {
    var id: String
    var room: String
    var title: String
    var steps: [GuidedStep]
    /// The step it's on; none once past the last.
    var current: String?
    /// The clock's start, in milliseconds.
    var startedAt: Int
    var endedAt: Int?
    var rev: Int
    var log: [GuidedEntry]

    enum CodingKeys: String, CodingKey { case id, room, title, steps, current, started_at, ended_at, rev, log }

    init(id: String, room: String, title: String, steps: [GuidedStep], current: String?, startedAt: Int, endedAt: Int? = nil, rev: Int = 0, log: [GuidedEntry] = []) {
        self.id = id
        self.room = room
        self.title = title
        self.steps = steps
        self.current = current
        self.startedAt = startedAt
        self.endedAt = endedAt
        self.rev = rev
        self.log = log
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        room = try c.decodeIfPresent(String.self, forKey: .room) ?? ""
        title = try c.decodeIfPresent(String.self, forKey: .title) ?? ""
        steps = try c.decodeIfPresent([GuidedStep].self, forKey: .steps) ?? []
        current = try c.decodeIfPresent(String.self, forKey: .current)
        startedAt = try c.decodeIfPresent(Int.self, forKey: .started_at) ?? 0
        endedAt = try c.decodeIfPresent(Int.self, forKey: .ended_at)
        rev = try c.decodeIfPresent(Int.self, forKey: .rev) ?? 0
        log = try c.decodeIfPresent([GuidedEntry].self, forKey: .log) ?? []
    }

    var running: Bool { endedAt == nil }
    var step: GuidedStep? { steps.first { $0.id == current } }
    var first: Bool { steps.first?.id == current }
}

/// A move's answer: the session and the move's own entries.
struct GuidedMoved: Decodable {
    var session: GuidedSession
    var entries: [GuidedEntry]

    enum CodingKeys: String, CodingKey { case session, entries }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        session = try c.decode(GuidedSession.self, forKey: .session)
        entries = try c.decodeIfPresent([GuidedEntry].self, forKey: .entries) ?? []
    }
}

/// A move, as `POST …/moves` takes it.
enum GuidedOp: Equatable {
    case go(step: String)
    case next(from: String?)
    case back(from: String?)
    /// Passed, Snag or Skip, with the note; `next` moves on after.
    case mark(step: String, state: StepState, text: String, next: Bool)
    case note(step: String?, text: String)
    case end

    /// Its body, with `key`.
    func body(key: String) -> [String: Any] {
        var b: [String: Any] = ["key": key]
        switch self {
        case .go(let step):
            b["op"] = "go"
            b["step"] = step
        case .next(let from):
            b["op"] = "next"
            if let from { b["from"] = from }
        case .back(let from):
            b["op"] = "back"
            if let from { b["from"] = from }
        case .mark(let step, let state, let text, let next):
            b["op"] = "mark"
            b["step"] = step
            b["state"] = state.rawValue
            let said = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !said.isEmpty { b["text"] = said }
            if next { b["next"] = true }
        case .note(let step, let text):
            b["op"] = "log"
            b["kind"] = "note"
            b["text"] = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if let step { b["step"] = step }
        case .end:
            b["op"] = "end"
        }
        return b
    }

    /// Passed and Skip move on; Snag stays, for more notes on it (the web's).
    static func mark(_ step: String, _ state: StepState, note: String) -> GuidedOp {
        .mark(step: step, state: state, text: note, next: state != .snagged)
    }

    /// A move's own name: sent again with it, it changes nothing.
    static func newKey() -> String {
        "app:" + String(Int(Date().timeIntervalSince1970 * 1000), radix: 36) + String(UInt32.random(in: 0 ... .max), radix: 36)
    }
}

/// Control refused, with its status and its words: it answered, so the
/// move isn't sent again.
struct GuidedRefused: Error, LocalizedError {
    var status: Int
    var words: String
    var errorDescription: String? { words.isEmpty ? "HTTP \(status)" : words }
}

/// What control's answer to a read means.
enum GuidedAnswer: Equatable {
    /// One, running or the last.
    case session(GuidedSession)
    /// The room never had one.
    case none
    /// Control has no guided sessions yet: a bare 404, a 405, or a 200
    /// that isn't one. The bar shows nothing of them, and no error.
    case unsupported
    /// Anything else, in control's words.
    case failed(String)

    static func of(_ got: Result<Data, Error>) -> GuidedAnswer {
        switch got {
        case .success(let data):
            guard let s = try? JSONDecoder().decode(GuidedSession.self, from: data), s.id.hasPrefix("gds_") else { return .unsupported }
            return .session(s)
        case .failure(let e as GuidedRefused):
            let said = e.words.trimmingCharacters(in: .whitespacesAndNewlines)
            if e.status == 405 || e.status == 501 || (e.status == 404 && said.isEmpty) { return .unsupported }
            if e.status == 404 { return .none }
            return .failed(e.errorDescription ?? "")
        case .failure(let e):
            return .failed(e.localizedDescription)
        }
    }
}

/// The words and sums the bar shows, as the web's guided-words.ts.
enum GuidedWords {
    /// `ms` as the clock reads: `4:07`, or `1:02:07` past an hour.
    static func clock(_ ms: Int) -> String {
        let s = max(0, ms / 1000)
        let h = s / 3600, m = (s % 3600) / 60, ss = s % 60
        let two = { (n: Int) in n < 10 ? "0\(n)" : "\(n)" }
        return h > 0 ? "\(h):\(two(m)):\(two(ss))" : "\(m):\(two(ss))"
    }

    /// The clock: from its start to now, or to its end once it ended.
    static func clockOf(_ s: GuidedSession, now: Int) -> Int {
        (s.endedAt ?? now) - s.startedAt
    }

    /// How long the current step has been current: since the last entry
    /// that made it so.
    static func onStep(_ s: GuidedSession, now: Int) -> Int {
        guard let cur = s.current else { return 0 }
        var since = s.startedAt
        for e in s.log where (e.kind == "moved" || e.kind == "started") && e.step == cur { since = e.at }
        return max(0, (s.endedAt ?? now) - since)
    }

    /// "0:42 on this step", or "2:10 of 2:00 · over budget".
    static func budget(_ step: GuidedStep?, onStep: Int) -> (words: String, over: Bool) {
        let on = clock(onStep)
        guard let b = step?.budget, b > 0 else { return ("\(on) on this step", false) }
        let over = onStep > b * 1000
        return ("\(on) of \(clock(b * 1000))\(over ? " · over budget" : "")", over)
    }

    /// The log with `more` in it: by seq, each once, a newer copy winning.
    static func withEntries(_ log: [GuidedEntry], _ more: [GuidedEntry]) -> [GuidedEntry] {
        guard !more.isEmpty else { return log }
        var by: [Int: GuidedEntry] = [:]
        for e in log { by[e.seq] = e }
        for e in more { by[e.seq] = e }
        return by.values.sorted { $0.seq < $1.seq }
    }

    /// The seq the log is whole up to: a read `after` it fills a gap.
    static func wholeTo(_ log: [GuidedEntry]) -> Int {
        var n = 0
        for e in log {
            if e.seq != n + 1 { break }
            n = e.seq
        }
        return n
    }

    /// The steps still to run, in order: the skipped ones first, as the end
    /// offers them again, then the open ones.
    static func stillToRun(_ s: GuidedSession) -> [GuidedStep] {
        s.steps.filter { $0.state == .skipped } + s.steps.filter { $0.state == .open }
    }

    /// At its end: past the last step, or every step marked but the skipped.
    static func atEnd(_ s: GuidedSession) -> Bool {
        s.current == nil || s.steps.allSatisfy { $0.state != .open }
    }

    /// "7 passed · 2 snags · 1 skipped · 3 to run", leaving out the noughts.
    static func tally(_ steps: [GuidedStep]) -> String {
        let n = { (st: StepState) in steps.filter { $0.state == st }.count }
        var parts: [String] = []
        if n(.passed) > 0 { parts.append("\(n(.passed)) passed") }
        if n(.snagged) > 0 { parts.append("\(n(.snagged)) \(n(.snagged) == 1 ? "snag" : "snags")") }
        if n(.skipped) > 0 { parts.append("\(n(.skipped)) skipped") }
        if n(.open) > 0 { parts.append("\(n(.open)) to run") }
        return parts.isEmpty ? "No steps" : parts.joined(separator: " · ")
    }

    /// Where it is: "Step 3 of 12", or "Past the last step".
    static func place(_ s: GuidedSession) -> String {
        guard let i = s.steps.firstIndex(where: { $0.id == s.current }) else { return "Past the last step" }
        return "Step \(i + 1) of \(s.steps.count)"
    }

    /// An ended one, for the bar: "Session ended at 41:09 · 7 passed · 2 snags".
    static func ended(_ s: GuidedSession) -> String {
        "Session ended at \(clock(clockOf(s, now: s.endedAt ?? s.startedAt))) · \(tally(s.steps))"
    }

    /// A step's Markdown as one plain line: no `**`, `_`, backticks or
    /// links' brackets.
    static func plain(_ md: String) -> String {
        md.replacingOccurrences(of: #"\[([^\]]*)\]\([^)]*\)"#, with: "$1", options: .regularExpression)
            .replacingOccurrences(of: #"[*_`]+"#, with: "", options: .regularExpression)
            .replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression)
            .trimmingCharacters(in: .whitespaces)
    }
}

/// The chat stream's word that a room's guided session moved:
/// `guided {room, id, rev}`.
struct GuidedPing: Equatable {
    var id: String
    var rev: Int
}

/// A room's guided session as the app knows it: read from control, moved by
/// a tap, and read again when the stream says it moved.
@MainActor
final class GuidedWatch: ObservableObject {
    /// Control's request: method, path and body; a `GuidedRefused` when
    /// control answered no.
    typealias Call = (_ method: String, _ path: String, _ body: [String: Any]?) async throws -> Data

    enum Read: Equatable {
        /// The room's running one, else its last: at first, and after a gap.
        case room
        /// What's new of this one.
        case news(String)
    }

    let room: String
    /// The running one, else the last; none when the room never had one.
    @Published private(set) var session: GuidedSession?
    /// Read once at least.
    @Published private(set) var loaded = false
    /// Why the last read failed, in words; empty when it didn't.
    @Published private(set) var error = ""
    /// Whether control has guided sessions: false shows nothing of them.
    @Published private(set) var supported = true

    private let call: Call
    private var reading = false
    private var again: Read?

    init(room: String, call: @escaping Call) {
        self.room = room
        self.call = call
    }

    private static func escape(_ s: String) -> String {
        s.addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(CharacterSet(charactersIn: "-_.~"))) ?? s
    }

    var base: String { "/api/chat/rooms/\(Self.escape(room))/guided" }

    /// The stream said `id` moved to `rev`: read it unless that's here.
    func heard(id: String, rev: Int) async {
        if let s = session, s.id == id, rev <= s.rev { return }
        await read(.news(id))
    }

    /// Read the room's, or one's news; one asked for while a read is out
    /// runs after it (the room's, if either asked for it).
    func read(_ what: Read) async {
        if reading {
            again = again == .room || what == .room ? .room : what
            return
        }
        reading = true
        let path: String
        if case .news(let id) = what, let s = session, s.id == id {
            path = "\(base)/\(Self.escape(id))?after=\(GuidedWords.wholeTo(s.log))"
        } else {
            path = base
        }
        let got: Result<Data, Error>
        do {
            got = .success(try await call("GET", path, nil))
        } catch {
            got = .failure(error)
        }
        switch GuidedAnswer.of(got) {
        case .session(let s):
            keep(s, entries: s.log)
        case .none:
            session = nil
            error = ""
            supported = true
        case .unsupported:
            session = nil
            error = ""
            supported = false
        case .failed(let words):
            error = words
        }
        loaded = true
        reading = false
        if let next = again {
            again = nil
            await read(next)
        }
    }

    /// Send one move: kept as control answers it, the log read to fill a gap.
    /// One that never reached control is sent once more with its key, so it
    /// lands once. Throws control's words.
    func move(_ op: GuidedOp, key: String = GuidedOp.newKey()) async throws {
        guard let id = session?.id else { return }
        let path = "\(base)/\(Self.escape(id))/moves"
        let body = op.body(key: key)
        let data: Data
        do {
            data = try await call("POST", path, body)
        } catch let e as GuidedRefused {
            throw e
        } catch {
            data = try await call("POST", path, body)
        }
        let moved = try JSONDecoder().decode(GuidedMoved.self, from: data)
        keep(moved.session, entries: moved.entries)
        if let s = session, let last = s.log.last?.seq, GuidedWords.wholeTo(s.log) < last {
            await read(.news(s.id))
        }
    }

    /// Keep `got`, its log `entries` added to what's here of the same one.
    /// An older rev of the same one adds its entries and changes nothing else.
    private func keep(_ got: GuidedSession, entries: [GuidedEntry]) {
        let was = session?.id == got.id ? session : nil
        let log = GuidedWords.withEntries(was?.log ?? [], entries)
        var s = was.map { got.rev < $0.rev ? $0 : got } ?? got
        s.log = log
        session = s
        loaded = true
        error = ""
        supported = true
    }
}

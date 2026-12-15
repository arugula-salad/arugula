// The Overview (Arugula #1255; Home until #1361): the project's
// conversations, sorted by what needs you, as the desktop's Overview reads
// them (web/src/app/overview.tsx). In a team's
// project the chief of staff comes first (Arugula #1279): the reader's staff
// room and who leads it. Then Needs you, merged from every machine's panes,
// the boards' rows and the hosted sessions, worst first; then one row per open
// board, with its lane bar, its count, its lead and what's going on in words.
// then the New ideas and one row per open board. Each folds to its top few
// rows, with Show all to the whole list (Arugula #2115); the people are in
// Chat, not here (Arugula #2116). It is the zoom's Project level
// (Arugula #1304): a board's row zooms to its Board level and a ticket there
// to its Work level (Zoom.swift), each at an address a link or a notification
// opens. It is the first of the app's places (Arugula #1262). On an iPad it
// is the left column of a split view, and what it opens sits beside it. A row of Needs you is answered where it is
// (Answer.swift), and a session opens a peek. New, in an iPad's headings and
// on an iPhone's bar, tells a board or starts a New idea (New.swift), whose
// conversations are listed under New ideas. On an iPhone it's called Home
// (Arugula #1928): the chief of staff is one swipe right of it in a team's
// project, and a board's row opens the board's thread, with Lanes one tap
// away (Places.swift).

import Combine
import SwiftUI

/// What home opens beside it (on an iPhone, over it).
enum Opened: Hashable {
    /// A board's Board level (Arugula #1304).
    case board(Board)
    /// A board's thread: telling a board opens it.
    case thread(Board)
    /// The Work level of a session on no card, by its key.
    case work(String)
    case room(ChatRoom)
    /// The reader's staff room in a project (Arugula #1275): where they talk
    /// to their chief of staff.
    case staff(project: String)
    case session(SessionWave.Row)
    /// A New idea's conversation: its session's thread (`room`, and the
    /// message it hangs off), or the issue's thread when it has no session.
    case idea(room: String?, parent: Int?, issue: String? = nil, title: String)
    /// A native issue, by its id: a notification about one opens it here.
    case issue(String)
    /// Home's Needs you, whole: its Show all (Arugula #2115).
    case needs
    /// The New ideas, whole: their Show all.
    case ideas
}

private struct GoOverviewKey: EnvironmentKey {
    static let defaultValue: (() -> Void)? = nil
}

private struct GoBoardsKey: EnvironmentKey {
    static let defaultValue: (() -> Void)? = nil
}

private struct ShowIssuesKey: EnvironmentKey {
    static let defaultValue: (() -> Void)? = nil
}

private struct MakeNewKey: EnvironmentKey {
    static let defaultValue: (() -> Void)? = nil
}

private struct ShowInboxKey: EnvironmentKey {
    static let defaultValue: (() -> Void)? = nil
}

private struct SidebarFootKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    /// Select the Overview.
    var goOverview: (() -> Void)? {
        get { self[GoOverviewKey.self] }
        set { self[GoOverviewKey.self] = newValue }
    }

    /// Select Boards: Home's Boards' Show all (Arugula #2115).
    var goBoards: (() -> Void)? {
        get { self[GoBoardsKey.self] }
        set { self[GoBoardsKey.self] = newValue }
    }

    /// Open the current project's issues, from its menu.
    var showIssues: (() -> Void)? {
        get { self[ShowIssuesKey.self] }
        set { self[ShowIssuesKey.self] = newValue }
    }

    /// New, from any place's heading: tell a board or start a New idea.
    /// Unset, the heading has no New.
    var makeNew: (() -> Void)? {
        get { self[MakeNewKey.self] }
        set { self[MakeNewKey.self] = newValue }
    }

    /// The bell in a place's heading: the Inbox. Unset, no bell.
    var showInbox: (() -> Void)? {
        get { self[ShowInboxKey.self] }
        set { self[ShowInboxKey.self] = newValue }
    }

    /// The bell and your picture are at the foot of an iPad's sidebar
    /// (Arugula #1366), so a place's heading leaves them out.
    var sidebarFoot: Bool {
        get { self[SidebarFootKey.self] }
        set { self[SidebarFootKey.self] = newValue }
    }
}

// ---- the machines, as the web's fleet (web/src/shell/fleet.ts)

/// A link to each of the account's machines that's online, kept while the
/// app runs, for what their panes are up to. Opened a few at a time.
@MainActor
final class HomeFleet: ObservableObject {
    @Published private(set) var machines: [MachineSession] = []
    /// Every machine the directory lists, online or not: whose each is.
    @Published private(set) var directory: [Machine] = []
    private var watching: [String: AnyCancellable] = [:]
    private static let atOnce = 4

    #if DEBUG
    /// The fixture's machines (Fixture.swift), as if reached.
    func load(fixture: [MachineSession]) { machines = fixture }
    #endif

    func load(_ control: Control) async {
        guard let d = try? await control.get("/api/directory", as: Directory.self) else { return }
        directory = d.daemons
        let online = d.daemons.filter { $0.online == true }
        let ids = Set(online.map(\.id))
        for gone in machines where !ids.contains(gone.machine.id) {
            gone.disconnect()
            watching[gone.machine.id] = nil
        }
        var kept = machines.filter { ids.contains($0.machine.id) }
        for m in online where !kept.contains(where: { $0.machine.id == m.id }) {
            let s = MachineSession(control: control, machine: m)
            watching[m.id] = s.objectWillChange.sink { [weak self] _ in self?.objectWillChange.send() }
            kept.append(s)
        }
        machines = kept
        await reconnect()
    }

    /// Open every link that isn't, a few at a time.
    func reconnect() async {
        let closed = machines.filter { !$0.connected }
        for start in stride(from: 0, to: closed.count, by: Self.atOnce) {
            await withTaskGroup(of: Void.self) { g in
                for s in closed[start..<min(start + Self.atOnce, closed.count)] {
                    g.addTask { await s.connect() }
                }
            }
        }
    }
}

// ---- what home reads from control

@MainActor
final class HomeModel: ObservableObject {
    /// The project's open boards, as its list orders them.
    @Published private(set) var boards: [Board] = []
    /// Each open board's rows, by its id.
    @Published private(set) var views: [String: BoardDetail] = [:]
    @Published private(set) var rooms: [ChatRoom] = []
    @Published private(set) var hosted: [SessionWave.Row] = []
    /// What each hosted session that waits on you asks, and whether you may answer.
    @Published private(set) var opened: [String: SessionView] = [:]
    /// Each open board's thread, by the board's id: its changes come on it.
    @Published private(set) var threads: [String: ChatRoom] = [:]
    @Published private(set) var problem: String?
    @Published private(set) var loaded = false
    /// The project's open New ideas: its issues titled "Idea: …".
    @Published private(set) var ideas: [Issue] = []
    /// The Doc each New idea's agent posted in its thread, by the idea's
    /// issue (Arugula #1266): once found, it isn't looked for again.
    @Published private(set) var ideaDocs: [String: DocRef] = [:]
    /// The thread of each New idea that runs on a machine, by its issue.
    private var ideaRooms: [String: String] = [:]
    /// What the reader is called, for an idea's agent.
    @Published private(set) var me: String?
    /// When it last asked, to space out what the stream sets off.
    private(set) var loadedAt: Date?
    /// The project it reads.
    private(set) var project: String?
    /// Invites to a team for the reader (Arugula #2100): the account's, so
    /// Needs you lists them in every project.
    @Published private(set) var invites: [TeamInvite] = []

    func load(_ control: Control, project: String) async {
        loadedAt = Date()
        if project != self.project {
            self.project = project
            boards = []
            views = [:]
            hosted = []
            ideaDocs = [:]
            ideaRooms = [:]
            loaded = false
        }
        async let b = control.get("/api/projects/\(project)/boards", as: BoardList.self)
        async let r = control.rooms(project: project)
        async let s = control.get("/api/projects/\(project)/sessions", as: SessionWave.self)
        async let i = control.get("/api/projects/\(project)/issues", as: IssueList.self)
        async let who = control.get("/api/projects", as: Projects.self)
        async let t = control.call("GET", "/api/teams")
        do {
            let open = try await b.boards.filter { $0.closed_at == nil }
            var read: [String: BoardDetail] = [:]
            await withTaskGroup(of: (String, BoardDetail?).self) { g in
                for board in open {
                    g.addTask { (board.id, try? await control.get("/api/boards/\(board.id)", as: BoardDetail.self)) }
                }
                for await (id, v) in g { if let v { read[id] = v } }
            }
            guard self.project == project else { return }
            boards = open
            views = read
            problem = nil
        } catch is CancellationError {
            return
        } catch {
            guard self.project == project else { return }
            problem = describe(error)
        }
        // Everything else is read first and written at once, and only while
        // the project is still this one (Arugula #1354): a project picked
        // meanwhile gets nothing of this one, and a cancelled read wipes
        // nothing.
        let rooms = try? await r.rooms
        // A hub or an account without hosted sessions has none to wait on.
        let hosted = (try? await s.sessions) ?? []
        var asks: [String: SessionView] = [:]
        for w in hosted where w.waiting != nil {
            if let v = try? await control.get("/api/sessions/\(w.session)", as: SessionView.self) { asks[w.session] = v }
        }
        let ideas = ((try? await i.issues) ?? []).filter { $0.title.hasPrefix("Idea: ") }
        let docs = await ideaDocs(control, project: project, ideas: ideas, hosted: hosted)
        var name = me
        if name == nil { name = try? await who.me.name }
        let invites = try? TeamInvite.read(await t)
        guard self.project == project, !Task.isCancelled else { return }
        if let invites { self.invites = invites }
        if let rooms { self.rooms = rooms }
        self.hosted = hosted
        opened = asks
        self.ideas = ideas
        ideaDocs = docs
        me = name
        loaded = true
        await openThreads(control)
    }

    /// The Doc each New idea's agent has posted so far: looked for in the
    /// thread of an idea whose agent has settled, or that runs on a machine,
    /// as `IdeaLine.says` would otherwise read "replied" there.
    private func ideaDocs(_ control: Control, project: String, ideas: [Issue], hosted: [SessionWave.Row]) async -> [String: DocRef] {
        var docs = ideaDocs
        for idea in ideas where docs[idea.id] == nil {
            let session = hosted.first { $0.issue?.id == idea.id }
            if let s = session, s.waiting != nil || ["queued", "starting", "working", "running"].contains(s.state) { continue }
            let path: String
            if let s = session {
                path = "/api/chat/rooms/\(s.room)/messages?thread=\(s.parent)"
            } else {
                if ideaRooms[idea.id] == nil,
                    let d = try? await control.call("POST", "/api/chat/targets", body: ["machine": "", "kind": "object", "target": idea.id]),
                    let room = try? JSONDecoder().decode(ChatRoom.self, from: d)
                {
                    ideaRooms[idea.id] = room.id
                }
                guard let room = ideaRooms[idea.id] else { continue }
                path = "/api/chat/rooms/\(room)/messages"
            }
            guard let page = try? await control.get(path, as: ChatMessages.self) else { continue }
            let texts = page.messages.sorted { $0.seq < $1.seq }.filter { $0.deleted == nil }.map(\.text)
            docs[idea.id] = DocRef.posted(in: texts, project: project)
        }
        return docs
    }

    /// Load again, but no sooner than five seconds after the last: what the
    /// stream sets off in a burst comes to one load.
    func soon(_ control: Control, project: String) async {
        guard !pending else { return }
        pending = true
        let wait = 5 - Date().timeIntervalSince(loadedAt ?? .distantPast)
        if wait > 0 { try? await Task.sleep(for: .seconds(wait)) }
        pending = false
        // Another project was picked meanwhile: its own load has run, and
        // this one would put the last project's back.
        guard project == self.project else { return }
        await load(control, project: project)
    }
    private var pending = false

    /// A board as a write answered it (its grant revoked, Arugula #1456).
    func put(_ id: String, view: BoardDetail) {
        views[id] = view
    }

    /// The reader's staff room in a project, as the rooms list has it: its
    /// lead and unread count. None until it's first opened.
    func staffListed(project: String) -> ChatRoom? {
        rooms.first { $0.isStaff && $0.project == project }
    }

    /// The reader's staff room in a team's project (Arugula #1275), made the
    /// first time it's opened.
    func staff(_ control: Control, project: String) async throws -> ChatRoom {
        let d = try await control.call("POST", "/api/chat/projects/\(project)/staff")
        let room = try JSONDecoder().decode(ChatRoom.self, from: d)
        if !rooms.contains(room) { rooms.append(room) }
        return room
    }

    /// The board's thread, made the first time someone opens it.
    func thread(_ control: Control, board: Board) async throws -> ChatRoom {
        if let t = threads[board.id] { return t }
        let d = try await control.call("POST", "/api/chat/targets", body: ["machine": "", "kind": "object", "target": board.id])
        let room = try JSONDecoder().decode(ChatRoom.self, from: d)
        threads[board.id] = room
        return room
    }

    /// Open each board's thread once, as the web's Overview does: a board's
    /// change comes as a change on its thread.
    private func openThreads(_ control: Control) async {
        for b in boards where threads[b.id] == nil {
            _ = try? await thread(control, board: b)
        }
    }

    /// The board whose thread this room is.
    func board(ofThread room: String) -> Board? {
        guard let id = threads.first(where: { $0.value.id == room })?.key else { return nil }
        return boards.first { $0.id == id }
    }
}

// ---- how things stand, in the Overview's words (web/src/shell/swarm/overview.ts)

/// How a card or a session stands, most urgent first. `waits`: it, or its
/// question, waits on someone else (Arugula #1392).
enum Standing: Int, Comparable {
    case needs, asks, failed, checksFailing, waits, quiet, working, checksRunning, review, idle

    static func < (a: Standing, b: Standing) -> Bool { a.rawValue < b.rawValue }

    /// The one word a row says of how it stands.
    var word: String {
        switch self {
        case .needs: "needs you"
        case .asks: "asks you"
        case .failed: "failed"
        case .checksFailing: "checks failing"
        case .waits: "asks someone else"
        case .quiet: "quiet"
        case .working: "working"
        case .checksRunning: "checks running"
        case .review: "in review"
        case .idle: ""
        }
    }

    /// Its word, naming whom it waits on when that's someone else: `asks
    /// Aaron`, or `asks someone` where that isn't known.
    func word(asks who: String?) -> String {
        guard self == .waits else { return word }
        return "asks \((who ?? "").isEmpty ? "someone" : who!)"
    }

    var tone: Tone {
        switch self {
        case .needs, .asks: .accent
        case .failed, .checksFailing: .danger
        case .quiet: .warn
        case .working: .ok
        case .waits, .checksRunning, .review: .info
        case .idle: .muted
        }
    }
}

extension PaneRow {
    /// It needs you: it asks, or it failed (web/src/shared/needs-you.ts).
    var needsYou: Bool {
        attention == "needs_input" || (attention == "done" && failed)
    }

    var failed: Bool { reason?.kind == "failed" || reason?.kind == "exited" }

    /// Its place among what wants you: a gate first, then the other asks, then failures.
    var needsYouRank: Int {
        if attention == "needs_input" { return reason?.kind == "gate" ? 0 : 1 }
        return failed ? 2 : 3
    }

    var standing: Standing {
        if needsYou { return needsYouRank <= 1 ? .needs : .failed }
        return attention == "working" ? .working : .quiet
    }

    var isAgent: Bool { type == "agent" || work == "agent" }
}

extension MachineSession {
    /// Whose it is when it isn't the reader's: its owner's name (Arugula #1392).
    var owner: String? { machine.owner_name.flatMap { $0.isEmpty ? nil : $0 } }

    /// How a pane stands for the reader: one on someone else's machine
    /// that needs them waits on them, not on you (Arugula #1392).
    func standing(of p: PaneRow) -> Standing {
        p.standing == .needs && owner != nil ? .waits : p.standing
    }
}

extension SessionWave.Row {
    var standing: Standing {
        if waiting != nil { return .needs }
        switch state {
        case "failed", "error", "unresponsive": return .failed
        case "working", "running", "queued": return .working
        default: return .quiet
        }
    }
}

extension BoardDetail.Row {
    /// What a row says of itself, besides its sessions.
    var says: [Standing] {
        var out: [Standing] = []
        if let a = ask { if a.mine { out.append(.asks) } else if !(a.who ?? "").isEmpty { out.append(.waits) } }
        if marks?.contains(where: { $0.kind == "stalled" }) == true { out.append(.quiet) }
        let work = (attachments ?? []).filter { $0.role == "work" && $0.released != true }.compactMap(\.live)
        for l in ([live].compactMap { $0 } + work) where l.kind == "pr" {
            switch l.state {
            case "checks_failed": out.append(.checksFailing)
            case "checks_running": out.append(.checksRunning)
            case "open": out.append(.review)
            default: break
            }
        }
        if lane == "lane_review" || lane == "review" { out.append(.review) }
        return out
    }

    var inFlight: Bool { ["doing", "review", "lane_doing", "lane_review"].contains(lane ?? "") }

    /// `#983 · Its title`, or its note's first line.
    var words: String {
        let label: String? = live.flatMap { l in
            guard let n = l.number, n > 0 else { return nil }
            return l.kind == "native" ? "#\(n)" : "\(l.repo ?? "")#\(n)"
        }
        let title = live?.title ?? note?.split(separator: "\n").first.map(String.init) ?? ""
        let w = [label, title].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        return w.isEmpty ? "A card" : w
    }
}

/// One thing that needs you, as a row of home's first section.
struct Need: Identifiable {
    enum Target {
        case pane(MachineSession, PaneRow)
        /// A board's row: its ask, its failing checks, its review.
        case board(Board, BoardDetail.Row?)
        case session(SessionWave.Row)
        /// An agent's to-do for the reader (Arugula #1470): it opens in its
        /// row, answered Done or Can't with a note.
        case todo(InboxModel.Item)
        /// An agent's approval card for the reader (Arugula #1513), answered
        /// Approve or Deny in its row.
        case card(InboxModel.Item)
        /// An invite to a team for the reader (Arugula #2100), answered Join
        /// or Decline in its row.
        case invite(TeamInvite)
    }
    let id: String
    /// What it asks, exactly: answered, the row folds away until it asks
    /// something else.
    let ask: String
    let rank: Int
    let since: Int
    /// Who or what: an agent, a board's asker, a PR.
    let who: String
    let standing: Standing
    /// Where: its machine or board, and its card.
    let on: String
    let text: String
    let mono: Bool
    let target: Target
    /// An approval card's decision lines, as its staff card says them: a
    /// Lead this board card's lead, machines, cap, lapse and why (#1459).
    var lines: [String] = []

    /// The kind Home's card counts it as (Arugula #2113).
    var kind: NeedKind {
        switch target {
        case .todo: .todos
        case .card: .approvals
        case .invite, .session: .asks
        case .pane: standing == .failed ? .failed : .asks
        case .board: standing == .checksFailing ? .failed : standing == .review ? .reviews : .asks
        }
    }
}

/// A session working on one of a board's cards, as its thread lists it.
struct BoardSession: Identifiable {
    let peeked: Peeked
    let name: String
    /// The card: `#983 · Its title`.
    let card: String
    let standing: Standing
    /// Whom it waits on, when that's someone else (`waits`).
    var asks: String? = nil
    var id: String { peeked.id }
    var word: String { standing == .idle ? "quiet" : standing.word(asks: asks) }
}

/// A lead, a board's (#414) or a staff room's (Arugula #1275), as its chip
/// reads it, as the web's (web/src/shell/swarm/overview.ts `boardLead`): how
/// its session stands from its panes on its machine (none when no machine
/// here tells), its name, a teammate's with theirs, and its machine. Its
/// session's agent pane, else its worst pane, is what a peek opens.
struct LeadLine {
    let lead: Board.Lead
    /// A teammate's name, when the lead runs on their machine.
    let who: String?
    let machine: String
    let standing: Standing?
    let peeked: Peeked?
    /// Its session's name as people read it: a chief of staff's by its
    /// project's (Arugula #1457).
    let label: String

    var name: String { who.map { "\($0)'s \(label)" } ?? label }

    /// `shown` is the board's project: a session of another, of the same
    /// name, isn't its lead's (Arugula #1353).
    @MainActor
    init(_ lead: Board.Lead, fleet: HomeFleet, in shown: Shown?) {
        self.lead = lead
        let label = sessionLabel(lead.session, in: shown)
        self.label = label
        let listed = fleet.directory.first { $0.id == lead.machine }
        // A team's own box has no one to name.
        who = listed.flatMap { $0.team_box == true ? nil : $0.owner_name }.flatMap { $0.isEmpty ? nil : $0 }
        machine = (lead.machine_name ?? "").isEmpty ? (listed?.name ?? "") : lead.machine_name!
        guard let m = fleet.machines.first(where: { $0.machine.id == lead.machine }) else {
            standing = nil
            peeked = nil
            return
        }
        // The daemon names a lead by its Claude Code conversation's title (an
        // agent block's own title), else as the web does, by its session's. A
        // chief of staff's block is titled by its project's name, its session
        // by the project's id (Arugula #1457).
        let yours = m.machine.yours
        let tabs = Set(m.sessions.filter { $0.name == lead.session && Shown.shows(shown, project: $0.project?.id, yours: yours) }.flatMap(\.tabs))
        let all = (m.agents + m.panes.filter { p in !m.agents.contains { $0.id == p.id } })
            .filter { Shown.shows(shown, project: $0.session_project?.id, card: $0.on_issue?.project, yours: yours) }
        let panes = all.filter { p in
            m.conversations[p.id] == lead.session
                || (p.type == "agent" && [lead.session, label].contains(p.title?.trimmingCharacters(in: .whitespaces) ?? ""))
                || tabs.contains(p.tab)
        }
        standing = panes.map { m.standing(of: $0) }.min()
        let best = panes.min { ($0.isAgent ? 0 : 1, $0.standing) < ($1.isAgent ? 0 : 1, $1.standing) }
        peeked = best.map { .pane(m, $0) }
    }
}

/// One open board as home's row reads it.
struct BoardLine: Identifiable {
    let board: Board
    let lead: LeadLine?
    let done: Int, review: Int, doing: Int, total: Int
    let standing: Standing
    /// What's going on, the worst first: `1 needs you · 2 working`.
    let says: [(Standing, String)]
    let still: Bool
    var id: String { board.id }
}

/// What home shows, from what the machines, the boards and the hosted
/// sessions say: worked out each time any of them moves.
struct HomeState {
    var needs: [Need] = []
    /// How many open boards have a row blocked (Arugula #2113): Home's card's chip.
    var blocked = 0
    var boards: [BoardLine] = []
    /// The sessions on each board's cards in flight, by the board's id.
    var sessions: [String: [BoardSession]] = [:]
    /// The sessions on each open card, by `BOARD/ROW` (Arugula #1304).
    var cards: [String: [BoardSession]] = [:]

    init() {}

    /// `todos`: the Inbox's to-dos waiting on the reader, as Needs you
    /// lists them too.
    @MainActor
    init(project: Projects.Project, fleet: HomeFleet, model: HomeModel, todos: [InboxModel.Item] = []) {
        // The project's panes: its sessions', its cards', or, in the personal
        // project, those placed nowhere on your own machines (the core's rule).
        var panes: [(MachineSession, PaneRow)] = []
        for m in fleet.machines {
            for p in m.all
            where Shown.shows(project.shown, project: p.session_project?.id, card: p.on_issue?.project, yours: m.machine.yours) {
                panes.append((m, p))
            }
        }

        for (m, p) in panes where p.needsYou {
            let card = p.on_issue.map { " · \($0.issue)" } ?? ""
            let text = p.reason?.headline.isEmpty == false ? p.reason!.headline : (p.ask?.message ?? "")
            needs.append(Need(
                id: "pane:\(m.machine.id):\(p.id)", ask: p.asking?.id ?? "\(p.reason?.kind ?? ""):\(p.reason?.since_ms ?? 0)",
                rank: p.needsYouRank,
                since: p.reason?.since_ms ?? p.ask?.at_ms ?? 0,
                who: m.conversations[p.id] ?? p.name, standing: p.standing, on: m.machine.name + card,
                text: text, mono: p.asking?.approve == true || p.failed, target: .pane(m, p)))
        }

        for b in model.boards {
            guard let v = model.views[b.id] else { continue }
            for r in v.zones.flatMap(\.rows) where !(r.lane ?? "").hasSuffix("done") {
                let where_ = "\(b.title) · \(r.words)"
                if let a = r.ask, a.mine {
                    needs.append(Need(
                        id: "ask:\(b.id):\(r.id)", ask: a.id, rank: 1, since: a.created_at ?? 0,
                        who: (a.asked_by ?? "").isEmpty ? "The board" : a.asked_by!, standing: .asks, on: where_,
                        text: a.question, mono: false, target: .board(b, r)))
                } else if let worst = r.says.min(), worst == .checksFailing || worst == .review {
                    needs.append(Need(
                        id: "row:\(b.id):\(r.id)", ask: "\(worst)", rank: worst == .checksFailing ? 2 : 3, since: r.updated_at ?? 0,
                        who: r.words, standing: worst, on: b.title,
                        text: worst == .checksFailing ? "Its checks fail." : "It's ready for review.", mono: false,
                        target: .board(b, r)))
                }
            }
        }

        for s in model.hosted {
            guard let waiting = s.waiting else { continue }
            let asks = waiting.contains("question") || waiting.contains("permission")
            needs.append(Need(
                id: "hosted:\(s.session)", ask: model.opened[s.session]?.card.open?.request ?? waiting, rank: asks ? 1 : 2, since: s.updated_at,
                who: s.issue.map { "#\($0.number) \($0.title)" } ?? "A session", standing: .needs,
                on: "Arugula cloud", text: s.question ?? waiting, mono: false, target: .session(s)))
        }

        for t in todos where t.isTodo && (t.subject.project ?? project.id) == project.id {
            needs.append(Need(
                id: "todo:\(t.id)", ask: t.id, rank: 1, since: t.since,
                who: t.from?.name ?? "Your agent", standing: .asks, on: "A to-do for you",
                text: t.title, mono: false, target: .todo(t)))
        }
        for t in todos where t.isCard && (t.subject.project ?? project.id) == project.id {
            needs.append(Need(
                id: "card:\(t.id)", ask: t.id, rank: 1, since: t.since,
                who: t.from?.name ?? "Your agent", standing: .asks, on: "An approval card",
                text: t.title, mono: false, target: .card(t), lines: t.lines ?? []))
        }
        // Invites to a team, first (Arugula #2100), as the web's Needs you:
        // the account's, so every project lists them.
        for i in model.invites {
            needs.append(Need(
                id: "invite:\(i.id)", ask: i.id, rank: 0, since: 0,
                who: i.title, standing: .asks, on: i.expiresIn(),
                text: i.line, mono: false, target: .invite(i)))
        }
        needs = NeedsCard.ranked(needs) { (rank: $0.rank, since: $0.since, id: $0.id) }
        blocked = NeedsCard.blockedBoards(model.boards.compactMap { b in
            model.views[b.id].map { v in v.zones.flatMap(\.rows).map { (lane: $0.lane, marks: ($0.marks ?? []).map(\.kind)) } }
        })

        for b in model.boards {
            let v = model.views[b.id]
            let rows = v?.zones.flatMap(\.rows) ?? []
            var on: [BoardSession] = []
            let flight = rows.filter(\.inFlight).map { r -> Standing in
                var all = r.says
                for (m, p) in panes where Self.on(r, board: b.id, machine: m.machine.id, pane: p) {
                    all.append(m.standing(of: p))
                    on.append(BoardSession(peeked: .pane(m, p), name: m.conversations[p.id] ?? p.name, card: r.words, standing: m.standing(of: p), asks: m.owner))
                }
                for s in model.hosted where s.issue?.id == r.pointer?.id && r.pointer?.kind == "issue" {
                    all.append(s.standing)
                    on.append(BoardSession(peeked: .hosted(s), name: "Arugula cloud", card: r.words, standing: s.standing))
                }
                return all.min() ?? .idle
            }
            sessions[b.id] = on.sorted { ($0.standing, $0.name) < ($1.standing, $1.name) }
            // Every open card's sessions, for its Work level (Arugula #1304).
            for r in rows where !(r.lane ?? "").hasSuffix("done") {
                var mine: [BoardSession] = []
                for (m, p) in panes where Self.on(r, board: b.id, machine: m.machine.id, pane: p) {
                    mine.append(BoardSession(peeked: .pane(m, p), name: m.conversations[p.id] ?? p.name, card: r.words, standing: m.standing(of: p), asks: m.owner))
                }
                for s in model.hosted where s.issue?.id == r.pointer?.id && r.pointer?.kind == "issue" {
                    mine.append(BoardSession(peeked: .hosted(s), name: "Arugula cloud", card: r.words, standing: s.standing))
                }
                cards["\(b.id)/\(r.id)"] = mine.sorted { ($0.standing, $0.name) < ($1.standing, $1.name) }
            }
            var says = [Standing.needs, .asks, .failed, .checksFailing, .waits, .quiet, .working, .checksRunning, .review]
                .map { st in (st, flight.filter { $0 == st }.count) }
                .filter { $0.1 > 0 }
                .map { ($0.0, "\($0.1) \($0.0.word)") }
            let idle = flight.filter { $0 == .idle }.count
            if flight.isEmpty {
                says = [(.idle, "nothing in flight")]
            } else if idle > 0 {
                says.append((.idle, says.isEmpty ? "\(idle) in flight" : "\(idle) more in flight"))
            }
            let p = b.progress
            boards.append(BoardLine(
                board: b, lead: b.lead.map { LeadLine($0, fleet: fleet, in: project.shown) }, done: p?.done ?? 0, review: p?.review ?? 0, doing: p?.doing ?? 0, total: p?.total ?? 0,
                standing: flight.min() ?? .idle, says: says, still: flight.isEmpty))
        }
        boards.sort { a, b in
            (a.still ? 1 : 0, a.standing, a.board.title.lowercased()) < (b.still ? 1 : 0, b.standing, b.board.title.lowercased())
        }
    }

    /// Whether a pane works on a row: its agent's card, or the row's
    /// attachment of its block.
    private static func on(_ r: BoardDetail.Row, board: String, machine: String, pane p: PaneRow) -> Bool {
        if let on = p.on_issue {
            if on.boards?.contains(where: { $0.board == board && $0.row == r.id }) == true { return true }
            if r.pointer?.kind == "issue", on.issue == r.pointer?.id { return true }
            if r.live?.kind == "native", let n = r.live?.number, on.issue.trimmingCharacters(in: .whitespaces) == "#\(n)" { return true }
        }
        return (r.attachments ?? []).contains { a in
            a.role == "work" && a.released != true && a.pointer.kind == "block" && a.pointer.machine == machine
                && a.pointer.pane?.trimmingCharacters(in: CharacterSet(charactersIn: "%")) == String(p.id)
        }
    }
}

// ---- home

struct PhoneHome: View {
    let control: Control
    @ObservedObject var model: HomeModel
    @ObservedObject var fleet: HomeFleet
    @ObservedObject var live: LiveChat
    /// What New made, from any place's heading: opened here.
    @Binding var handed: Opened?
    @ObservedObject private var push = PushCenter.shared
    @ObservedObject private var zoomCenter = ZoomCenter.shared
    @ObservedObject private var approvals = Approvals.shared
    @EnvironmentObject private var scope: Scope
    @Environment(\.scenePhase) private var phase
    @State private var opened: Opened?
    /// A card to zoom to once its board has opened.
    @State private var zoomingTo: ZoomCard?
    @State private var columns = NavigationSplitViewVisibility.all
    @State private var terminal: PaneOpen?
    @State private var path = NavigationPath()
    /// What was answered here, by need and ask: folded away.
    @State private var folded: Set<String> = []
    /// The kind a chip on Home's card opened Needs you at (Arugula #2113); nil, all of them.
    @State private var needsOnly: NeedKind?
    @State private var said: String?
    @State private var peek: Peeked?
    /// The to-dos open in their rows.
    @State private var expanded: Set<String> = []
    @ObservedObject private var inbox = InboxModel.shared
    @ObservedObject private var call = ChiefCall.shared
    @ObservedObject private var talk = TalkCenter.shared
    /// The Doc open (Arugula #1259): the right-hand column on an iPad, over
    /// everything on a phone.
    @State private var doc: DocRef?
    @State private var docOver: DocRef?
    /// On an iPhone in a team's project: Home, or the chief of staff beside it.
    @State private var page = HomePage.home
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.goBoards) private var goBoards

    /// A pane's terminal, over everything.
    struct PaneOpen: Identifiable {
        let session: MachineSession
        let pane: PaneRow
        var id: String { "\(session.machine.id):\(pane.id)" }
    }

    var body: some View {
        Group {
            // With a Doc open, an iPad's three columns: home's list, the
            // conversation, the Doc. Without one, the list and the conversation,
            // as on a phone that's wide enough.
            if width == .regular, let doc {
                NavigationSplitView(columnVisibility: $columns) {
                    sidebar
                } content: {
                    conversation
                } detail: {
                    DocScreen(ref: doc, close: closeDoc, open: follow).id(doc)
                }
            } else {
                NavigationSplitView(columnVisibility: $columns) {
                    sidebar
                } detail: {
                    conversation
                }
            }
        }
        .environment(\.openDoc) { d in present(d) }
        .environment(\.zoom) { z in zoom(z) }
        // A lead's or an agent's name opens that agent (Arugula #1305): over
        // what's open, so Back comes back to it.
        .environment(\.talkTo) { key in
            if opened == nil { opened = .work(key) } else { path.append(WorkKey(key: key)) }
        }
        .fullScreenCover(item: $docOver) { d in DocScreen(ref: d, close: { docOver = nil }, open: follow) }
        .navigationSplitViewStyle(.balanced)
        .fullScreenCover(item: $terminal) { t in TerminalScreen(session: t.session, pane: t.pane) }
        .sheet(item: $peek) { p in
            SessionPeek(
                control: control, peeked: p,
                openPane: { m, pane in
                    // After the sheet has gone: one presentation at a time.
                    Task {
                        try? await Task.sleep(for: .milliseconds(450))
                        terminal = PaneOpen(session: m, pane: pane)
                    }
                },
                openThread: { opened = .session($0) },
                toast: show)
        }
        .overlay(alignment: .bottom) {
            if let said { Toast(text: said).transition(.opacity).allowsHitTesting(false) }
        }
        .onChange(of: handed, initial: true) { _, h in
            guard let h else { return }
            handed = nil
            opened = h
        }
        .onChange(of: opened) { _, _ in
            path = NavigationPath()
            // A chip's kind lasts while its Needs you is open (Arugula #2113).
            if opened != .needs { needsOnly = nil }
            if let card = zoomingTo {
                zoomingTo = nil
                // Once the board is up: on an iPhone a path set as it opens
                // is lost to its push.
                Task {
                    try? await Task.sleep(for: .milliseconds(450))
                    if opened == .board(board(card.board)) { path.append(card) }
                }
            }
            // The Doc was the conversation's: another conversation, no Doc.
            if doc != nil { closeDoc() }
        }
        .onChange(of: scope.current?.id) { _, _ in
            opened = nil
            page = .home
            pressChief()
        }
        // The Action Button, Shortcuts or Siri (Arugula #2178).
        .onChange(of: talk.asked, initial: true) { _, _ in pressChief() }
        // A notification about an issue (#1260): its card's Work level when
        // it's on one of the project's open boards (Arugula #1304), else the
        // issue, beside home.
        .onChange(of: push.route, initial: true) { _, route in
            guard case .issue(let id)? = route else { return }
            push.route = nil
            Task {
                // Opened from a notification, home may not have read yet.
                for _ in 0..<20 where !model.loaded { try? await Task.sleep(for: .milliseconds(400)) }
                if let c = card(ofIssue: id) {
                    zoom(.card(board: c.0.id, row: c.1))
                } else {
                    opened = .issue(id)
                }
            }
        }
        // An address (Arugula #1304): a link, or a notification about a pane.
        .onChange(of: zoomCenter.route, initial: true) { _, _ in follow() }
        .onChange(of: model.loaded) { _, _ in follow() }
        .onChange(of: scope.projects) { _, _ in
            follow()
            pressChief()
        }
        .task {
            live.start()
            await fleet.load(control)
        }
        // Control's word, again every half minute; the stream says sooner.
        .task(id: scope.current?.id) {
            while !Task.isCancelled {
                await refresh()
                try? await Task.sleep(for: .seconds(30))
            }
        }
        // A message anywhere moves the staff room's count; a board's thread
        // changing is the board changing. At most every few seconds.
        .onChange(of: live.rooms) { _, _ in Task { await refresh(soon: true) } }
        .onChange(of: live.changed) { was, now in
            if now.keys.contains(where: { now[$0] != was[$0] && model.board(ofThread: $0) != nil }) {
                Task { await refresh(soon: true) }
            }
        }
        .onChange(of: phase) { _, now in
            if now == .active {
                live.start()
                Task {
                    await fleet.load(control)
                    await refresh()
                }
            }
        }
    }

    /// Home's list; on an iPhone in a team's project, the first of two pages,
    /// with the chief of staff one swipe right (Arugula #1928, Aaron's pick).
    /// Its staff room's page has no Back: a swipe left returns.
    @ViewBuilder private var sidebar: some View {
        let home = list
            .tabHeading(AppTab.overview.label(phone: isPhone))
            .background(Palette.void)
        if let p = scope.current, HomePage.pages(phone: isPhone, team: p.team != nil).contains(.staff) {
            TabView(selection: $page) {
                home.tag(HomePage.home)
                // Drawn only while it shows: a page beside it still lays out,
                // and the room's title, LIVE and open room would be Home's.
                Group {
                    if page == .staff {
                        StaffRoom(control: control, project: p.id, shown: p.shown, model: model, fleet: fleet, live: live) { peek = $0 }
                    } else {
                        Palette.bg
                    }
                }
                .accessibilityIdentifier("home-staff-page")
                .tag(HomePage.staff)
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .background(Palette.void)
            .accessibilityIdentifier("home-pager")
        } else {
            home
        }
    }

    /// The chief of staff: its page beside Home on an iPhone, else opened
    /// beside the list.
    private func openStaff(_ project: String) {
        if HomePage.pages(phone: isPhone, team: scope.current?.team != nil).contains(.staff) {
            withAnimation { page = .staff }
        } else {
            opened = .staff(project: project)
        }
    }

    private var conversation: some View {
        NavigationStack(path: $path) {
            screen(opened)
            // What a row of a whole list opens, over it: Back is the list.
            .navigationDestination(for: Opened.self) { o in
                screen(o).backBesideTabs("Back") { path.removeLast() }
            }
            .navigationDestination(for: BoardLanes.self) {
                BoardScreen(control: control, board: $0.board).backBesideTabs("Back") { path.removeLast() }
            }
            .navigationDestination(for: BoardThreadRef.self) { ref in
                BoardsThread(control: control, board: ref.board, model: model, fleet: fleet, live: live) { peek = $0 }
                    .backBesideTabs("Board") { path.removeLast() }
            }
            .navigationDestination(for: ZoomCard.self) { c in
                if let p = scope.current {
                    WorkLevel(
                        control: control, project: p, board: board(c.board), row: c.row, model: model, fleet: fleet,
                        peek: { peek = $0 }
                    ) { m, pane in
                        terminal = PaneOpen(session: m, pane: pane)
                    }
                    .backBesideTabs("Board") { path.removeLast() }
                }
            }
            .navigationDestination(for: WorkKey.self) { w in
                if let p = scope.current {
                    WorkLevel(control: control, project: p, session: w.key, model: model, fleet: fleet, peek: { peek = $0 }) { m, pane in
                        terminal = PaneOpen(session: m, pane: pane)
                    }
                    .backBesideTabs("Back") { path.removeLast() }
                }
            }
            .navigationDestination(for: IssueRef.self) { ref in
                Loaded(load: { try await control.get("/api/issues/\(ref.id)", as: Issue.self) }) { IssueView(issue: $0) }
                    .backBesideTabs("Back") { path.removeLast() }
            }
            .navigationDestination(for: ProjectIssue.self) { ref in
                Loaded(load: { try await control.get("/api/projects/\(ref.project)/issues/\(ref.number)", as: Issue.self) }) {
                    IssueView(issue: $0)
                }
                    .backBesideTabs("Back") { path.removeLast() }
            }
        }
        .id(opened)
    }

    /// What's open in the conversation's column.
    @ViewBuilder private func screen(_ opened: Opened?) -> some View {
        switch opened {
        case .board(let b):
            if let p = scope.current {
                BoardLevel(control: control, project: p, board: b, model: model, fleet: fleet, run: runBoard(b, in: p), revoke: { revokeGrant(b) })
            }
        case .thread(let b):
            BoardThread(control: control, board: b, shown: scope.current?.shown, model: model, fleet: fleet, live: live, sessions: state.sessions[b.id] ?? []) { peek = $0 }
        case .work(let key):
            if let p = scope.current {
                WorkLevel(control: control, project: p, session: key, model: model, fleet: fleet, peek: { peek = $0 }) { m, pane in
                    terminal = PaneOpen(session: m, pane: pane)
                }
            }
        case .room(let r): ChatRoomView(control: control, room: r, live: live)
        case .staff(let project):
            StaffRoom(control: control, project: project, shown: scope.current?.shown, model: model, fleet: fleet, live: live) { peek = $0 }
        case .session(let s): ChatRoomView(control: control, room: s.thread, live: live, thread: s.parent)
        case .idea(let room, let parent, let issue, let title):
            IdeaThread(control: control, room: room, parent: parent, issue: issue, title: title, live: live)
        case .issue(let id):
            Loaded(load: { try await control.get("/api/issues/\(id)", as: Issue.self) }) { IssueView(issue: $0) }
        case .needs: needsPage
        case .ideas: ideasPage
        case nil: Empty(text: "Pick a conversation", symbol: "bubble.left.and.bubble.right")
        }
    }

    /// A Doc, opened: on an iPad in the right-hand column, with home's list
    /// folded away so the conversation and the Doc share the width (the
    /// sidebar button brings it back); on a phone over everything.
    private func present(_ d: DocRef) {
        if width == .regular {
            doc = d
            columns = .doubleColumn
        } else {
            docOver = d
        }
    }

    /// The iPad's Doc closed: back to the list and the conversation.
    private func closeDoc() {
        doc = nil
        columns = .all
    }

    /// A link in a Doc (Arugula #1259): another Doc opens in its place; a
    /// board or a room the app knows opens as home would open it; an issue in
    /// the conversation's column; anything else in the browser.
    private func follow(_ link: DocLink) {
        switch link {
        case .doc(let d):
            present(d)
        case .board(_, let id, _):
            guard model.boards.contains(where: { $0.id == id }) else { return link.openOutside() }
            docOver = nil
            zoom(.board(id))
        case .room(let id, _):
            guard let r = model.rooms.first(where: { $0.id == id }) else { return link.openOutside() }
            docOver = nil
            opened = .room(r)
        case .issue(let project, let id):
            docOver = nil
            if id.hasPrefix("iss_") { path.append(IssueRef(id: id)) } else { path.append(ProjectIssue(project: project, number: id)) }
        case .web(let u):
            // An Overview address opens here (Arugula #1304).
            if zoomCenter.open(u) {
                docOver = nil
            } else {
                UIApplication.shared.open(u)
            }
        }
    }

    /// Zoom to a level of the current project (Arugula #1304); nil is the
    /// Project level, home itself.
    private func zoom(_ z: Zoom?) {
        switch z {
        case nil:
            opened = nil
            path = NavigationPath()
        case .board(let id):
            if opened == .board(board(id)) { path = NavigationPath() } else { opened = .board(board(id)) }
        case .card(let id, let row):
            let card = ZoomCard(board: id, row: row)
            if opened == .board(board(id)) {
                path = NavigationPath()
                path.append(card)
            } else {
                zoomingTo = card
                opened = .board(board(id))
            }
        case .work(let key):
            opened = .work(key)
        }
    }

    /// Run this board (Arugula #1416, #1456), on a board no one leads and
    /// nothing is granted, in a team's project (a staff room is a team's):
    /// its card, with the defaults filled in, goes in the reader's staff
    /// room, under Needs you.
    private func runBoard(_ b: Board, in p: Projects.Project) -> (() -> Void)? {
        let line = model.boards.first { $0.id == b.id } ?? b
        guard p.team != nil, line.lead == nil, line.closed_at == nil, model.views[b.id]?.grant == nil else { return nil }
        return {
            Task {
                do {
                    let d = try await control.call("POST", "/api/boards/\(b.id)/run")
                    let r = try JSONDecoder().decode(BoardRunAsked.self, from: d)
                    show(r.again == true ? RunBoardSaid.again : RunBoardSaid.asked)
                    await refresh()
                } catch {
                    show("Couldn't ask to run it: \(describe(error))")
                }
            }
        }
    }

    /// Revoke the board's grant: its lead and agents run on, and nothing
    /// more starts under it.
    private func revokeGrant(_ b: Board) {
        Task {
            do {
                let d = try await control.call("DELETE", "/api/boards/\(b.id)/grant")
                let view = try JSONDecoder().decode(BoardDetail.self, from: d)
                model.put(b.id, view: view)
            } catch {
                show("Couldn't change it: \(describe(error))")
            }
        }
    }

    /// One of the project's boards, by its id; a closed one by its id alone.
    private func board(_ id: String) -> Board {
        model.boards.first { $0.id == id } ?? Board(id: id, title: "A board")
    }

    /// The open card an issue is on, on one of the project's open boards.
    private func card(ofIssue id: String) -> (Board, String)? {
        for b in model.boards {
            for r in model.views[b.id]?.zones.flatMap(\.rows) ?? [] where r.pointer?.kind == "issue" && r.pointer?.id == id {
                if !(r.lane ?? "").hasSuffix("done") { return (b, r.id) }
            }
        }
        return nil
    }

    /// Go to the address waiting, once home reads its project: another
    /// project is picked first, and an address in a project the reader isn't
    /// in is dropped.
    private func follow() {
        guard let r = zoomCenter.route, !scope.projects.isEmpty else { return }
        guard let p = scope.projects.first(where: { $0.id == r.project }) else {
            zoomCenter.route = nil
            return
        }
        if scope.current?.id != p.id {
            scope.pick(p)
            return
        }
        guard model.loaded, model.project == p.id else { return }
        zoomCenter.route = nil
        zoom(r.zoom)
    }

    /// The intent's press (Arugula #2178), or ＋'s (#2214), once home reads
    /// its project: the call's own, else the staff room opened last. That
    /// project is picked first, then its staff room opens and the call is
    /// pressed there.
    private func pressChief() {
        guard talk.asked != nil, !scope.projects.isEmpty else { return }
        // On a thread's call (Arugula #2228): the Action Button mutes or
        // unmutes it where you are, and ＋'s chief of staff waits for it.
        if call.isOn, call.roomID != nil {
            let from = talk.from
            guard talk.take() else { return }
            switch from {
            case .intent: Task { _ = await call.pressFromIntent(fetch: ChiefCall.fetch(control)) }
            case .menu: show("Leave the thread's call first")
            }
            return
        }
        let p = call.pressProject.flatMap { id in scope.projects.first { $0.id == id } }
        if let p, scope.current?.id != p.id {
            scope.pick(p)
            return
        }
        let from = talk.from
        guard talk.take() else { return }
        guard let p else {
            show("Open your chief of staff once, then this calls it")
            return
        }
        openStaff(p.id)
        let fetch = ChiefCall.fetch(control)
        Task {
            switch from {
            case .intent: _ = await call.pressFromIntent(fetch: fetch)
            case .menu: _ = await call.pressFromMenu(fetch: fetch)
            }
        }
    }

    private func refresh(soon: Bool = false) async {
        guard let p = scope.current else { return }
        if !soon { await approvals.load(control) }
        if soon { await model.soon(control, project: p.id) } else { await model.load(control, project: p.id) }
    }

    /// The New ideas, newest first, each with its session if it has one.
    private var ideaLines: [IdeaLine] {
        model.ideas.sorted { $0.number > $1.number }.map { i in
            IdeaLine(issue: i, session: model.hosted.first { $0.issue?.id == i.id }, doc: model.ideaDocs[i.id])
        }
    }

    /// The reader's own to-dos waiting in the Inbox, not a teammate's.
    private var todos: [InboxModel.Item] {
        inbox.shown.filter { ($0.isTodo || $0.isCard) && ($0.waitsOn == nil || $0.waitsOn == scope.me?.account) }
    }

    private var state: HomeState {
        scope.current.map { HomeState(project: $0, fleet: fleet, model: model, todos: todos) } ?? HomeState()
    }

    /// A short word of what was done.
    private func show(_ text: String) {
        withAnimation { said = text }
        Task {
            try? await Task.sleep(for: .seconds(1.8))
            if said == text { withAnimation { said = nil } }
        }
    }

    private var list: some View {
        let state = self.state
        let needs = state.needs.filter { !folded.contains("\($0.id)|\($0.ask)") }
        // Each list folds to its top few, with Show all past them (Arugula #2115).
        let ideasTop = HomeFold.ideas.top(ideaLines)
        let boardsTop = HomeFold.boards.top(state.boards)
        return List(selection: $opened) {
            // What needs you, first, as one card (Arugula #2113, H1): how
            // many, a chip a kind, and Next, answered in its row.
            Section {
                NeedsCardHead(
                    count: needs.count + approvals.waiting.count,
                    kinds: NeedsCard.counts(needs.map(\.kind) + approvals.waiting.map { _ in NeedKind.approvals }),
                    blocked: state.blocked,
                    loaded: model.loaded,
                    pick: { k in needsOnly = k; opened = .needs },
                    boards: goBoards)
                    .voidRow()
                switch NeedsCard.next(deploys: approvals.waiting.count, needs: needs.count) {
                case .deploy: deployRow(approvals.waiting[0])
                case .need: needRow(needs[0])
                case .none: EmptyView()
                }
            } header: {
                Caps(NEEDS_YOU)
            }
            // The chief of staff (Arugula #1279): the reader's staff
            // room in the project, a team's only, as chat is a team's.
            if let project = scope.current, project.team != nil {
                Section {
                    let room = model.staffListed(project: project.id)
                    HStack(spacing: 8) {
                        Button { openStaff(project.id) } label: {
                            StaffRow(room: room, lead: room?.lead.map { LeadLine($0, fleet: fleet, in: project.shown) }, open: opened == .staff(project: project.id))
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("home-staff")
                        // Talk to it from here (Arugula #2177).
                        ChiefTalkButton(control: control, project: project.id, call: call, compact: true)
                    }
                    .voidRow()
                } header: {
                    Caps("Chief of staff")
                }
            }
            if !ideaLines.isEmpty {
                Section {
                    ForEach(ideasTop.rows) { line in ideaRow(line) }
                    if ideasTop.more {
                        ShowAllRow(id: "ideas") { opened = .ideas }
                    }
                } header: {
                    Caps("New ideas")
                }
            }
            Section {
                if model.loaded && state.boards.isEmpty {
                    Text("No open boards").font(Face.ui(14)).foregroundStyle(Palette.dim).voidRow()
                }
                // The row zooms to the board; its lead's name opens that
                // agent, and the board's thread is a button of its own
                // (Arugula #1305). On an iPhone the row opens the board's
                // thread, whose Lanes is one tap away, and the button its
                // Board level (Arugula #1928).
                ForEach(boardsTop.rows) { b in
                    switch BoardOpens.fromHome(phone: isPhone) {
                    case .thread:
                        BoardLineRow(
                            line: b,
                            zoom: { opened = .thread(b.board) },
                            talk: b.lead.map { l in { zoom(.work(l.opening)) } },
                            thread: { zoom(.board(b.board.id)) },
                            other: .level)
                        .voidRow()
                    case .level:
                        BoardLineRow(
                            line: b,
                            zoom: { zoom(.board(b.board.id)) },
                            talk: b.lead.map { l in { zoom(.work(l.opening)) } },
                            thread: { opened = .thread(b.board) })
                        .voidRow()
                    }
                }
                // The whole list is the Boards place.
                if boardsTop.more, let goBoards {
                    ShowAllRow(id: "boards", action: goBoards)
                }
            } header: {
                Caps("Boards")
            }
        }
        .voidList()
        .refreshable {
            await fleet.load(control)
            await refresh()
        }
    }

    /// Needs you, whole, or at the kind a chip on Home's card picked (Arugula #2113).
    private var needsPage: some View {
        let needs = state.needs.filter { !folded.contains("\($0.id)|\($0.ask)") && (needsOnly == nil || $0.kind == needsOnly) }
        let deploys = needsOnly == nil || needsOnly == .approvals ? approvals.waiting : []
        return List {
            if let only = needsOnly {
                HStack(spacing: 6) {
                    Text(only.only).font(Face.ui(13)).foregroundStyle(Palette.dim)
                    Button(HomeFold.showAll) { needsOnly = nil }
                        .font(Face.ui(13, "Medium")).foregroundStyle(Palette.accent)
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("needs-only-clear")
                }
                .voidRow()
            }
            ForEach(deploys) { d in deployRow(d) }
            if needs.isEmpty && deploys.isEmpty { needsNone }
            ForEach(needs) { n in needRow(n) }
        }
        .voidList()
        .refreshable { await refresh() }
        .detailTitle(NEEDS_YOU)
        .accessibilityIdentifier("home-needs-page")
    }

    /// The New ideas, whole.
    private var ideasPage: some View {
        List {
            ForEach(ideaLines) { line in ideaRow(line) }
        }
        .voidList()
        .refreshable { await refresh() }
        .detailTitle("New ideas")
        .accessibilityIdentifier("home-ideas-page")
    }

    /// Whether a whole list is open: what its rows open goes over it, so
    /// Back comes back to the list.
    private var listing: Bool { opened == .needs || opened == .ideas }

    private func open(_ o: Opened) {
        if listing { path.append(o) } else { opened = o }
    }

    private var needsNone: some View {
        Text(model.loaded ? "Nothing needs you." : "Looking…")
            .font(Face.ui(14)).foregroundStyle(Palette.dim)
            .voidRow()
            .accessibilityIdentifier("needs-none")
    }

    /// A deploy waiting on the reader: it opens over the app (#604).
    private func deployRow(_ d: DeployView) -> some View {
        Button { approvals.open = .deploy(d.id) } label: { DeployNeedRow(deploy: d) }
            .buttonStyle(.plain)
            .voidRow()
            .accessibilityIdentifier("need-deploy-\(d.id)")
    }

    private func ideaRow(_ line: IdeaLine) -> some View {
        Button {
            // Its Doc, once posted, over its conversation (beside
            // it on an iPad): closing the Doc lands there.
            if let d = line.doc { present(d) }
            if let s = line.session {
                open(.idea(room: s.room, parent: s.parent, title: line.issue.title))
            } else {
                open(.idea(room: nil, parent: nil, issue: line.issue.id, title: line.issue.title))
            }
        } label: {
            IdeaRow(line: line)
        }
        .buttonStyle(.plain)
        .voidRow()
        .accessibilityIdentifier("home-idea-\(line.issue.number)")
    }

    /// A row of Needs you: tapped, a session's peek or a board's thread;
    /// its answer under it.
    private func needRow(_ n: Need) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Button {
                switch n.target {
                case .pane(let m, let p): peek = .pane(m, p)
                // A board's row zooms to its card's work (Arugula #1304).
                case .board(let b, let r):
                    if listing {
                        path.append(Opened.board(b))
                        if let r { path.append(ZoomCard(board: b.id, row: r.id)) }
                    } else if let r {
                        zoom(.card(board: b.id, row: r.id))
                    } else {
                        opened = .board(b)
                    }
                case .session(let s): peek = .hosted(s)
                case .todo(let t):
                    if expanded.remove(t.id) == nil { expanded.insert(t.id) }
                    if !t.seen { Task { try? await inbox.mark(control, item: t.id, seen: true) } }
                case .card(let t):
                    if !t.seen { Task { try? await inbox.mark(control, item: t.id, seen: true) } }
                case .invite:
                    // Answered by its buttons.
                    break
                }
            } label: {
                NeedRow(need: n)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("need-\(n.id)")
            if case .todo(let t) = n.target {
                if expanded.contains(t.id) {
                    TodoAnswer(item: t, control: control) { said in
                        withAnimation { _ = folded.insert("\(n.id)|\(n.ask)") }
                        show("\(n.who): \(said)")
                    }
                }
            } else {
                NeedAnswer(need: n, control: control, model: model) { said in
                    withAnimation { _ = folded.insert("\(n.id)|\(n.ask)") }
                    if case .invite = n.target {
                        show(said)
                        // Joined, the team's projects come with it.
                        Task {
                            await scope.load(control)
                            await refresh()
                        }
                    } else {
                        show("\(n.who): \(said)")
                        Task { await refresh(soon: true) }
                    }
                }
            }
        }
        .voidRow()
    }
}

/// The label for what needs you, as the web's (web/src/shared/needs-you.ts).
let NEEDS_YOU = "Needs you"

/// The project menu's items: every project to pick, then the current one's
/// issues.
struct ProjectMenu: View {
    @EnvironmentObject private var scope: Scope
    @Environment(\.showIssues) private var showIssues

    var body: some View {
        Section("Projects") {
            ForEach(scope.projects) { p in
                Button { scope.pick(p) } label: {
                    if p == scope.current { Label(p.name, systemImage: "checkmark") } else { Text(p.name) }
                }
            }
        }
        Section {
            if let showIssues {
                Button(action: showIssues) { Label("Issues", systemImage: "smallcircle.filled.circle") }
                    .accessibilityIdentifier("project-issues")
            }
            // Its standing grant for runs (#604).
            if let p = scope.current {
                Button { Approvals.shared.open = .runs(project: p.id, name: p.name) } label: {
                    Label("Runs", systemImage: "play.circle")
                }
                .accessibilityIdentifier("project-runs")
            }
        }
    }
}

/// Show all, under a list Home folds (Arugula #2115): to the whole list.
struct ShowAllRow: View {
    let id: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Text(HomeFold.showAll).font(Face.ui(14, "Medium")).foregroundStyle(Palette.accent)
                Image(systemName: "chevron.right").font(.system(size: 11, weight: .bold)).foregroundStyle(Palette.accent)
                Spacer()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .voidRow()
        .accessibilityIdentifier("home-show-all-\(id)")
    }
}

/// A row of Needs you: a dot, who, how it stands, where, and what it asks.
struct NeedRow: View {
    let need: Need

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: 7) {
                Circle().fill(need.standing.tone.color).frame(width: 7, height: 7)
                Text(need.who).font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg).lineLimit(1)
                Spacer(minLength: 4)
                Text(need.standing.word).font(Face.mono(11, "Bold")).foregroundStyle(need.standing.tone.color)
            }
            Text(need.on).font(Face.mono(11)).foregroundStyle(Palette.dim).lineLimit(1)
            if !need.text.isEmpty {
                Text(need.text)
                    .font(need.mono ? Face.mono(12) : Face.ui(14))
                    .foregroundStyle(Palette.subtle)
                    .lineLimit(3)
            }
            ForEach(Array(need.lines.enumerated()), id: \.offset) { _, l in
                Text(verbatim: l).font(Face.mono(11)).foregroundStyle(Palette.subtle).lineLimit(4)
            }
        }
        .padding(.vertical, 4)
        .contentShape(Rectangle())
    }
}

/// A board on home: its title and count, its lane bar and what's going on,
/// which zoom to the board; under them who leads it, which opens that agent,
/// and the board's thread (Arugula #1305).
struct BoardLineRow: View {
    let line: BoardLine
    var zoom: () -> Void = {}
    var talk: (() -> Void)?
    var thread: () -> Void = {}
    /// What the button beside its lead opens, when the row opens the
    /// thread: its Board level (an iPhone's, Arugula #1928).
    var other: BoardOpens = .thread

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button(action: zoom) {
                VStack(alignment: .leading, spacing: 5) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(line.board.title).font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg).lineLimit(2)
                        Spacer(minLength: 4)
                        Text(verbatim: line.total > 0 ? "\(line.done)/\(line.total)" : "–")
                            .font(Face.mono(12, "Bold")).foregroundStyle(Palette.dim)
                            .accessibilityIdentifier("board-count")
                    }
                    LaneBar(done: line.done, review: line.review, doing: line.doing, total: max(line.total, 1))
                    line.says.enumerated().reduce(Text("")) { acc, x in
                        let (i, s) = x
                        let word = Text(s.1).foregroundColor(s.0 == .idle ? Palette.dim : s.0.tone.color)
                        return i == 0 ? word : acc + Text(" · ").foregroundColor(Palette.dim) + word
                    }
                    .font(Face.ui(13))
                    .lineLimit(2)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("home-board-\(line.board.title)")
            HStack(spacing: 8) {
                if let talk {
                    Button(action: talk) { LeadChip(lead: line.lead) }
                        .buttonStyle(.borderless)
                        .accessibilityIdentifier("home-lead-\(line.board.title)")
                } else {
                    LeadChip(lead: line.lead)
                }
                Spacer(minLength: 4)
                if other == .level {
                    Button(action: thread) {
                        Label("Board", systemImage: "rectangle.split.3x1")
                            .font(Face.mono(11, "Bold"))
                            .foregroundStyle(Palette.accent)
                            .labelStyle(.titleAndIcon)
                    }
                    .buttonStyle(.borderless)
                    .accessibilityIdentifier("home-level-\(line.board.title)")
                } else {
                    ThreadButton(action: thread).accessibilityIdentifier("home-thread-\(line.board.title)")
                }
            }
        }
        .padding(.vertical, 4)
    }

    /// Who leads it, in words: a session on a machine, or nobody. A chief
    /// of staff's session reads by `shown`'s name, when it's that project's
    /// (Arugula #1457).
    static func lead(_ l: Board.Lead?, in shown: Shown? = nil) -> String {
        guard let l else { return "No lead" }
        let on = (l.machine_name ?? "").isEmpty ? "" : " on \(l.machine_name!)"
        return "Led by \(sessionLabel(l.session, in: shown))\(on)"
    }
}

/// Who leads a board or a staff room, on one line: a dot for how its session
/// stands (hollow where nothing here tells), its name, a teammate's with
/// theirs, and its machine; or nobody.
struct LeadChip: View {
    let lead: LeadLine?
    var none = "No lead"

    var body: some View {
        Group {
            if let lead {
                (Text(lead.standing == nil ? "○ " : "● ")
                    .foregroundColor(lead.standing?.tone.color ?? Palette.dim)
                    + Text("Led by ").foregroundColor(Palette.dim)
                    + Text(lead.name).font(Face.mono(11, "Bold")).foregroundColor(Palette.fg)
                    + Text(lead.machine.isEmpty ? "" : " on \(lead.machine)").foregroundColor(Palette.dim)
                    + Text(lead.standing.map { $0 == .idle ? "" : " · \($0.word(asks: lead.who))" } ?? "").foregroundColor(lead.standing?.tone.color ?? Palette.dim))
            } else {
                Text(none).foregroundColor(Palette.dim)
            }
        }
        .font(Face.mono(11))
        .lineLimit(1)
    }
}

// ---- a board's thread

/// A board's lanes, pushed from its thread.
struct BoardLanes: Hashable { let board: Board }

/// A board's thread: its lane bar and who leads it over the conversation,
/// which reaches the session that leads it, and the sessions on its cards,
/// each opening its peek. Lanes opens its lanes.
struct BoardThread: View {
    let control: Control
    let board: Board
    /// The board's project, where its lead's session is looked for.
    let shown: Shown?
    @ObservedObject var model: HomeModel
    @ObservedObject var fleet: HomeFleet
    @ObservedObject var live: LiveChat
    let sessions: [BoardSession]
    let peek: (Peeked) -> Void
    @State private var room: ChatRoom?
    @State private var problem: String?

    var body: some View {
        Group {
            if let room {
                ChatRoomView(control: control, room: room, live: live, title: board.title, heading: AnyView(heading))
            } else if let problem {
                Problem(message: problem) { Task { await open() } }
            } else {
                ProgressView().tint(Palette.accent).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Palette.bg)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: BoardLanes(board: board)) {
                    Text("Lanes").font(Face.mono(12, "Bold"))
                }
                .accessibilityIdentifier("open-board")
            }
        }
        .task { await open() }
    }

    private func open() async {
        do {
            room = try await model.thread(control, board: board)
            problem = nil
        } catch {
            problem = describe(error)
        }
    }

    private var heading: some View {
        let line = model.boards.first { $0.id == board.id } ?? board
        let p = line.progress
        let total = p?.total ?? 0, done = p?.done ?? 0, review = p?.review ?? 0, doing = p?.doing ?? 0
        return VStack(alignment: .leading, spacing: 5) {
            LaneBar(done: done, review: review, doing: doing, total: max(total, 1))
            Text("\(done) done · \(review) review · \(doing) doing · \(max(0, total - done - review - doing)) next")
                .font(Face.mono(11)).foregroundStyle(Palette.dim)
            LeadHeading(lead: line.lead.map { LeadLine($0, fleet: fleet, in: shown) }, id: "board-lead", peek: peek)
            WhoLine(text: "Talking in \(line.title)'s thread: a post goes to the board's thread, where its lead and anyone mentioned read it.")
            if !sessions.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(sessions) { s in
                            Button { peek(s.peeked) } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    HStack(spacing: 6) {
                                        Circle().fill(s.standing.tone.color).frame(width: 6, height: 6)
                                        Text(s.name).font(Face.ui(13, "SemiBold")).foregroundStyle(Palette.fg).lineLimit(1)
                                    }
                                    Text("\(s.card) · \(s.word)")
                                        .font(Face.mono(10)).foregroundStyle(Palette.dim).lineLimit(1)
                                }
                                .frame(maxWidth: 240, alignment: .leading)
                                .card(s.standing.tone)
                            }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("board-session-\(s.id)")
                        }
                    }
                }
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.void)
    }
}

/// A board's thread, as a button of its own: where a post reaches its lead
/// and anyone mentioned, not the lead alone (Arugula #1305).
struct ThreadButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Label("Board thread", systemImage: "bubble.left")
                .font(Face.mono(11, "Bold"))
                .foregroundStyle(Palette.accent)
                .labelStyle(.titleAndIcon)
        }
        .buttonStyle(.borderless)
        .accessibilityHint("Its lead and anyone mentioned read it")
    }
}

/// Who leads a thread, over it: the lead's chip, whose name opens that agent
/// (Arugula #1305), and Peek at its session when a machine here tells of it.
struct LeadHeading: View {
    let lead: LeadLine?
    let id: String
    var none = "No lead"
    let peek: (Peeked) -> Void
    @Environment(\.talkTo) private var talkTo
    @EnvironmentObject private var scope: Scope

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            LeadChip(lead: lead, none: none)
                .accessibilityIdentifier(id)
                .onTapGesture { talk() }
                .accessibilityAction { talk() }
                .accessibilityHint(lead == nil ? "" : "Opens the lead")
            Spacer(minLength: 4)
            if let p = lead?.peeked {
                Button { peek(p) } label: {
                    Text("Peek").font(Face.mono(11, "Bold")).foregroundStyle(Palette.accent)
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("lead-peek")
            }
        }
    }

    private func talk() {
        guard let lead else { return }
        openAgent(lead.opening, talkTo: talkTo, project: scope.current?.id)
    }
}

/// Under a conversation's heading: who you're talking to, and where what you
/// post goes (Arugula #1305).
struct WhoLine: View {
    let text: String

    var body: some View {
        Text(text)
            .font(Face.ui(12)).foregroundStyle(Palette.dim)
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityIdentifier("who-line")
    }
}

extension SessionWave.Row {
    /// Its thread's room, for the chat view.
    var thread: ChatRoom {
        ChatRoom(
            id: room, kind: "thread", name: issue.map { "#\($0.number) \($0.title)" } ?? "Session", last: 0, unread: 0,
            mentions: 0, archived: false, writable: true)
    }
}

/// A New idea's conversation: its session's thread, or its issue's.
struct IdeaThread: View {
    let control: Control
    let room: String?
    let parent: Int?
    let issue: String?
    let title: String
    @ObservedObject var live: LiveChat
    @State private var found: String?
    @State private var problem: String?

    var body: some View {
        Group {
            if let id = room ?? found {
                ChatRoomView(
                    control: control,
                    room: ChatRoom(id: id, kind: "thread", name: title, last: 0, unread: 0, mentions: 0, archived: false, writable: true),
                    live: live, title: title, thread: parent)
            } else if let problem {
                Problem(message: problem)
            } else {
                ProgressView().tint(Palette.accent).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .task {
            guard room == nil, let issue else { return }
            do {
                let d = try await control.call("POST", "/api/chat/targets", body: ["machine": "", "kind": "object", "target": issue])
                found = try JSONDecoder().decode(ChatRoom.self, from: d).id
            } catch {
                problem = describe(error)
            }
        }
    }
}

/// The staff room on home: ask the chief of staff, who leads it, and how
/// many messages wait there.
/// Home's card's head (Arugula #2113, H1): "6 need you" in the display
/// face, then a chip a kind, each opening Needs you at it, and the blocked
/// boards' chip, opening Boards.
struct NeedsCardHead: View {
    let count: Int
    let kinds: [(kind: NeedKind, n: Int)]
    let blocked: Int
    let loaded: Bool
    let pick: (NeedKind) -> Void
    let boards: (() -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if count > 0 || loaded {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    if count > 0 {
                        Text("\(count)").font(Face.display(44)).foregroundStyle(Palette.accent)
                        Text(count == 1 ? "needs you" : "need you").font(Face.ui(15, "Medium")).foregroundStyle(Palette.fg)
                    } else {
                        Text(NeedsCard.headline(0)).font(Face.display(36)).foregroundStyle(Palette.ok)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("home-needs-count")
            } else {
                Text("Looking…").font(Face.ui(14)).foregroundStyle(Palette.dim)
            }
            if !kinds.isEmpty || blocked > 0 {
                FlowRow {
                    ForEach(kinds, id: \.kind) { k in
                        chip(k.kind.chip(k.n), tone: k.kind.tone, id: "home-kind-\(k.kind)") { pick(k.kind) }
                    }
                    if blocked > 0 {
                        chip(NeedsCard.blocked(blocked), tone: Palette.warn, id: "home-kind-blocked") { boards?() }
                    }
                }
            }
        }
        .padding(.vertical, 4)
    }

    private func chip(_ text: String, tone: Color, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(text).font(Face.ui(13, "Medium")).foregroundStyle(Palette.fg)
                .padding(.horizontal, 10).padding(.vertical, 6)
                .background(Palette.surface, in: Capsule())
                .overlay(Capsule().strokeBorder(tone.opacity(0.5), lineWidth: 1))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(id)
    }
}

extension NeedKind {
    /// Its chip's edge, as the prototype's: asks accent, approvals peach, reviews info, failed danger, to-dos warn.
    var tone: Color {
        switch self {
        case .asks: Palette.accent
        case .approvals: Palette.peach
        case .reviews: Palette.info
        case .failed: Palette.danger
        case .todos: Palette.warn
        }
    }
}

struct StaffRow: View {
    let room: ChatRoom?
    let lead: LeadLine?
    let open: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                Image(systemName: "person.badge.key").font(.system(size: 14, weight: .semibold)).foregroundStyle(Palette.accent)
                Text("Ask your chief of staff").font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg).lineLimit(1)
                Spacer(minLength: 4)
                if let room, room.unread > 0, !open {
                    Text(verbatim: "\(room.unread)")
                        .font(Face.mono(11, "Bold"))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1)
                        .background(Palette.accent, in: Capsule())
                        .foregroundStyle(Palette.void)
                }
            }
            LeadChip(lead: lead, none: "Nobody leads it yet")
        }
        .padding(.vertical, 4)
    }
}

/// The reader's staff room in a project (Arugula #1275, #1279): them and
/// their own agents, where they talk to the chief of staff, the session
/// that leads it. Its lead over it, with a peek at its session.
struct StaffRoom: View {
    let control: Control
    let project: String
    let shown: Shown?
    @ObservedObject var model: HomeModel
    @ObservedObject var fleet: HomeFleet
    @ObservedObject var live: LiveChat
    let peek: (Peeked) -> Void
    @ObservedObject private var call = ChiefCall.shared
    @State private var room: ChatRoom?
    @State private var problem: String?

    var body: some View {
        Group {
            if let room {
                ChatRoomView(control: control, room: room, live: live, title: "Chief of staff", heading: AnyView(heading))
            } else if let problem {
                Problem(message: problem) { Task { await open() } }
            } else {
                ProgressView().tint(Palette.accent).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Palette.bg)
        .task { await open() }
    }

    private func open() async {
        // A call with no screen to start from goes to the staff room opened
        // last (Jake's pick on #2178).
        ChiefCall.remember(project: project)
        do {
            room = try await model.staff(control, project: project)
            problem = nil
        } catch {
            problem = describe(error)
        }
    }

    private var heading: some View {
        // The rooms list is the newer word on who leads it.
        let lead = (model.staffListed(project: project) ?? room)?.lead
        return VStack(alignment: .leading, spacing: 4) {
            LeadHeading(lead: lead.map { LeadLine($0, fleet: fleet, in: shown) }, id: "staff-lead", none: "Nobody leads it yet", peek: peek)
            Text(lead == nil
                ? "Only you and your own agents are here. What you post waits until one of your sessions takes the lead."
                : "Only you and your own agents are here. What you post reaches the session that leads it.")
                .font(Face.ui(12)).foregroundStyle(Palette.dim)
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.void)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            ChiefCallBar(control: control, project: project, call: call,
                         guide: room.map { GuidedSource(live: live, room: $0.id, control: control) })
        }
    }
}

/// Back, where iPadOS's tabs cover it (Arugula #1262): on an iPad the tab bar
/// floats over the top of the split view, across the detail's back button,
/// so what home's detail pushes gets one on the other side ("‹ Thread", as
/// the prototype has it). An iPhone keeps its own.
struct BackBesideTabs: ViewModifier {
    let title: String
    let back: () -> Void
    @Environment(\.horizontalSizeClass) private var width

    func body(content: Content) -> some View {
        content.toolbar {
            if width == .regular {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(action: back) { Label(title, systemImage: "chevron.left").labelStyle(.titleAndIcon) }
                        .font(Face.mono(12, "Bold"))
                        .accessibilityIdentifier("detail-back")
                }
            }
        }
    }
}

extension View {
    func backBesideTabs(_ title: String, back: @escaping () -> Void) -> some View {
        modifier(BackBesideTabs(title: title, back: back))
    }
}

/// What Lead this board says once its card is asked for: the web's words
/// (Arugula #1416, #1829). The card is in Needs you here too, with its
/// lines and Approve and Deny (#1459).
enum RunBoardSaid {
    static let asked = "Lead this board: approve its card in Needs you."
    static let again = "Its Lead this board card is waiting in Needs you."
}

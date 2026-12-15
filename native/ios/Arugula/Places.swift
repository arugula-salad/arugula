// The app's places, and an iPhone's bar of them (navigation option B, Arugula
// #1928), as the web's phone (#1813) and Android's (#1814): Home · Boards ·
// ＋ · Chat · More. Home is the Overview's place; ＋ is New; More is a sheet
// of the places off the bar (Docs, Machines, Running, Settings), and lights
// while Docs or Machines is open. An iPad keeps the five places in its
// sidebar. Nothing here draws, so PushTests/run.sh checks it with swiftc.

import Foundation

/// The app's places, always on its bar (Arugula #1262), as the web's rail
/// has them (Arugula #1361): Overview, Boards and Docs lead, then Machines
/// and Chat. Issues aren't a place: a board's rows open theirs, and the
/// project's menu opens the list. The Inbox and the account are in every
/// place's heading (TabHeading), or at the foot of an iPad's sidebar, not
/// on the bar. An iPhone's bar shows only some of them (BarItem).
enum AppTab: String, CaseIterable, Identifiable {
    case overview = "Overview", boards = "Boards", docs = "Docs", machines = "Machines", chat = "Chat"
    var id: String { rawValue }
    var symbol: String {
        switch self {
        case .overview: "square.grid.2x2"
        case .boards: "rectangle.split.3x1"
        case .docs: "doc.text"
        case .machines: "terminal"
        case .chat: "bubble.left.and.bubble.right"
        }
    }

    /// What it's called on a phone's bar and heading: the Overview is Home there.
    func label(phone: Bool) -> String {
        phone && self == .overview ? BarItem.home.rawValue : rawValue
    }

    /// The bar's item lit while it's open: Docs and Machines are More's.
    var lit: BarItem {
        switch self {
        case .overview: .home
        case .boards: .boards
        case .chat: .chat
        case .docs, .machines: .more
        }
    }

    /// Where the app opens: Home (Aaron's pick, 12-02).
    static let first = AppTab.overview
}

/// An iPhone's bar, in its order.
enum BarItem: String, CaseIterable, Identifiable {
    case home = "Home", boards = "Boards", new = "New", chat = "Chat", more = "More"
    var id: String { rawValue }
    var symbol: String {
        switch self {
        case .home: "house"
        case .boards: AppTab.boards.symbol
        case .new: "plus.circle.fill"
        case .chat: AppTab.chat.symbol
        case .more: "ellipsis"
        }
    }

    /// The place it goes to; New and More open a sheet instead.
    var tab: AppTab? {
        switch self {
        case .home: .overview
        case .boards: .boards
        case .chat: .chat
        case .new, .more: nil
        }
    }
}

/// More's sheet, as the web's (#3252) and Android's: the places off the bar,
/// then Running and Settings. The web's More also has Look, this device's
/// theme (web/src/platform/rail.tsx, `data-more-look`); the app has one
/// look, so there's nothing to choose here until it has more. Running and
/// Settings are the web's pages, signed in through `/auth/handoff`, whose
/// `to` takes any path on the site (control's `safe_next`).
enum MoreItem: String, CaseIterable, Identifiable {
    case docs = "Docs", machines = "Machines", running = "Running", settings = "Settings"
    var id: String { rawValue }
    var symbol: String {
        switch self {
        case .docs: AppTab.docs.symbol
        case .machines: AppTab.machines.symbol
        case .running: "play.circle"
        case .settings: "gearshape"
        }
    }

    var detail: String? {
        self == .running ? "What runs in the project" : nil
    }

    /// The place it opens, when it's one of the app's own.
    var tab: AppTab? {
        switch self {
        case .docs: .docs
        case .machines: .machines
        case .running, .settings: nil
        }
    }

    /// The web page it opens in the signed-in web view, in a project.
    func page(project: String?) -> WebPage? {
        switch self {
        case .docs, .machines: nil
        case .running: project.map { WebPage(title: rawValue, path: runningPath(project: $0)) }
        case .settings: .settings
        }
    }
}

/// One of the web's pages, opened signed in (SettingsScreen).
struct WebPage: Hashable, Identifiable {
    let title: String
    let path: String
    var id: String { path }

    static let settings = WebPage(title: "Settings", path: "/settings")
}

/// The web's Running, a project's: its Runs address, which the web moves
/// there (Arugula #1483).
func runningPath(project: String) -> String { "/p/\(project)/runs" }

/// What marks a web page drawn (Arugula #2121): Settings' list, Running's
/// machines, or the page saying it can't (signed out, an error). The app's
/// skeleton stays over the web view until one is there, not until the first
/// load ends: that comes before the platform page's sign-in hop.
let webPainted = "[data-settings-page], [data-platform-machines], [data-platform-signed-out], .control-error"

/// Whose sign-in the warm web view holds (Arugula #2121): only ever the
/// app's session in use. Using it for another session drops what was kept
/// (its view, its store and the web session in it) first, and so does
/// signing out: no account inherits another's.
final class WebKeep<Owner: AnyObject> {
    private(set) var owner: Owner?
    private let drop: () -> Void

    init(drop: @escaping () -> Void) { self.drop = drop }

    /// `owner` is about to use it: anything kept for another goes first.
    func use(_ owner: Owner) {
        if self.owner !== owner { end() }
        self.owner = owner
    }

    /// Signed out: nothing is kept.
    func end() {
        drop()
        owner = nil
    }
}

/// Where the web's pages' web view is in signing in.
enum WebSign: Equatable {
    case out
    /// Asking control for a code.
    case handing
    /// The code is posted, and the platform page is on its sign-in hop: no
    /// other load until a page is drawn.
    case landing
    case signedIn
}

/// What a main-frame load in the web's pages' web view does.
enum WebNav: Equatable {
    /// Control's or the platform's own: it loads in place.
    case stay
    /// Another site's: the browser.
    case browser
    /// The platform page's hop found no web session at control (it ended,
    /// or the web view's store went): a fresh hand-over instead of
    /// control's sign-in page.
    case handOverAgain
}

func webNav(_ to: URL, control: String, hosts: Set<String>) -> WebNav {
    if to.scheme == "about" || to.scheme == "blob" || to.scheme == "data" { return .stay }
    guard let host = to.host(), hosts.contains(host) else { return .browser }
    if host == control, to.fragment?.hasPrefix("platform-signin=") == true { return .handOverAgain }
    return .stay
}

/// A page's address once the web view is signed in: on the platform page,
/// where the hand-over lands, else control's own site.
func webPageURL(_ path: String, platform: URL?, control: URL) -> URL? {
    let origin = (platform ?? control).absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
    return URL(string: origin + path)
}

/// What the web view posts to `/auth/handoff`: the code (hex) and the page
/// to land on, form-encoded.
func handoffBody(code: String, to: String) -> String {
    var safe = CharacterSet.alphanumerics
    safe.insert(charactersIn: "-._~")
    let path = to.addingPercentEncoding(withAllowedCharacters: safe) ?? ""
    return "code=\(code)&to=\(path)"
}

/// Home's pages on an iPhone: in a team's project the chief of staff is one
/// swipe right of Home (Aaron's pick, 12-02); a personal project has no
/// staff room, so Home alone. An iPad's Home is its list, whose row opens
/// the chief of staff.
enum HomePage: Hashable {
    case home, staff

    static func pages(phone: Bool, team: Bool) -> [HomePage] {
        phone && team ? [.home, .staff] : [.home]
    }
}

/// Home's long lists, folded to their top few rows (Arugula #2115, Aaron's
/// pick 12-10), as the web's phone and Android's: New ideas 2, Boards 3.
/// A heading keeps its whole count; with more than its limit, a Show all
/// row follows, to the whole list (Boards' is the Boards place). Needs you
/// is Home's card instead (`NeedsCard`, Arugula #2113). People isn't on
/// Home (Arugula #2116): Chat lists the DMs.
enum HomeFold: CaseIterable {
    case ideas, boards

    var limit: Int {
        switch self {
        case .ideas: 2
        case .boards: 3
        }
    }

    static let showAll = "Show all"

    /// The rows Home shows, and whether a Show all follows them.
    func top<T>(_ all: [T]) -> (rows: [T], more: Bool) {
        (Array(all.prefix(limit)), all.count > limit)
    }
}

/// A kind of what needs you, as Home's card counts it (Arugula #2113, H1,
/// Aaron's pick 12-14): asks (a pane's, a board's, a hosted session's, an
/// invite), approvals (a deploy, an approval card), reviews, failed (a pane,
/// a row's checks) and to-dos, in the card's order, as the web's phone and
/// Android's.
enum NeedKind: CaseIterable {
    case asks, approvals, reviews, failed, todos

    /// Its chip's word for one, and for many.
    var words: (one: String, many: String) {
        switch self {
        case .asks: ("ask", "asks")
        case .approvals: ("approval", "approvals")
        case .reviews: ("review", "reviews")
        case .failed: ("failed", "failed")
        case .todos: ("to-do", "to-dos")
        }
    }

    /// "1 ask", "3 asks".
    func chip(_ n: Int) -> String { "\(n) \(n == 1 ? words.one : words.many)" }

    /// Only these, as Needs you says it when a chip opened it.
    var only: String { "Only \(words.many)" }
}

/// Home's card (Arugula #2113, H1): "N need you", a chip a kind (none at
/// zero) and one for the boards with a row blocked, then Next, the first of
/// Needs you in its order (a deploy, then the rest by rank, oldest first).
enum NeedsCard {
    /// "6 need you", "1 needs you", or "All clear".
    static func headline(_ n: Int) -> String {
        n == 0 ? "All clear" : "\(n) \(n == 1 ? "needs" : "need") you"
    }

    /// Each kind with its count, in the card's order, leaving out a kind with none.
    static func counts(_ kinds: [NeedKind]) -> [(kind: NeedKind, n: Int)] {
        NeedKind.allCases.map { k in (k, kinds.filter { $0 == k }.count) }.filter { $0.n > 0 }
    }

    /// The boards blocked chip: "1 board blocked", "2 boards blocked".
    static func blocked(_ n: Int) -> String { "\(n) \(n == 1 ? "board" : "boards") blocked" }

    /// Needs you's order (Arugula #451): by rank (an invite, a gate, then
    /// asks, failures, reviews), then oldest first, then id.
    static func ranked<T>(_ all: [T], key: (T) -> (rank: Int, since: Int, id: String)) -> [T] {
        all.sorted { a, b in
            let x = key(a), y = key(b)
            return (x.rank, x.since, x.id) < (y.rank, y.since, y.id)
        }
    }

    /// What Next is: a deploy waiting on you first, as the list puts them; else the first need.
    enum Next: Equatable { case deploy, need, none }
    static func next(deploys: Int, needs: Int) -> Next {
        deploys > 0 ? .deploy : needs > 0 ? .need : .none
    }

    /// How many open boards have a row not done that something blocks (a
    /// `blocked_by` mark): each board's rows as their lane and marks' kinds.
    static func blockedBoards(_ boards: [[(lane: String?, marks: [String])]]) -> Int {
        boards.filter { rows in rows.contains { !($0.lane ?? "").hasSuffix("done") && $0.marks.contains("blocked_by") } }.count
    }
}

/// What a board's row on Home opens: on an iPhone its thread (the channel),
/// with Lanes one tap away, as the web's phone and Android open it; on an
/// iPad its Board level, as before.
enum BoardOpens: Equatable {
    case thread, level

    static func fromHome(phone: Bool) -> BoardOpens { phone ? .thread : .level }
}

/// A phone's Boards tab, initiatives first (Arugula #2117, B1), as the web's
/// phone (#3601) and Android's: Arugula has no level above a board, so an
/// initiative is an open board with a goal, or one that follows a Plane
/// epic. Each says how many of its rows need you and how many are blocked,
/// and the first that needs you, and folds open to its urgent rows. The
/// open boards with neither are Other boards, one folded line, and the
/// closed ones Done, another. With no initiative, the open boards take
/// their place, headed Boards.
enum BoardsTab {
    /// Why a row not done is urgent, the most urgent first: it needs you
    /// (as Home's Needs you counts it), it's in review, something blocks
    /// it, or it's being done.
    enum Need: Int, Comparable, CaseIterable {
        case needs, review, blocked, doing

        static func < (a: Need, b: Need) -> Bool { a.rawValue < b.rawValue }

        /// The word an urgent row says of itself.
        var word: String {
            switch self {
            case .needs: "needs you"
            case .review: "in review"
            case .blocked: "blocked"
            case .doing: "doing"
            }
        }
    }

    /// A board's row, as the tab reads it: its lane, whether it needs you
    /// and whether something blocks it, when it last changed, its words
    /// (`#983 · Its title`) and its native issue's id, when it points at one.
    struct Row: Equatable {
        var id: String
        var lane: String?
        var needsYou = false
        var blocked = false
        var updated = 0
        var words = ""
        var issue: String?
    }

    /// A board on the tab: its goal, whether it follows a Plane epic, when
    /// it closed and last changed, and its rows, nil while they aren't read.
    struct Entry: Equatable {
        var id: String
        var title: String
        var goal: String?
        var plane = false
        var closedAt: Int?
        var updated = 0
        var rows: [Row]?
    }

    /// An open board as the tab shows it: how many of its rows need you and
    /// how many are blocked, its urgent rows (most urgent first, then the
    /// one that changed last), the first that needs you, and when it or a
    /// row last changed. `read` is false while its rows aren't known: it
    /// counts nothing yet.
    struct Line: Equatable {
        var entry: Entry
        var needs = 0
        var blocked = 0
        var urgent: [(row: Row, need: Need)] = []
        var top: Row?
        var last = 0
        var read = false

        /// `2 need you · 1 blocked`, or `quiet`.
        var says: String { BoardsTab.says(needs: needs, blocked: blocked) }

        static func == (a: Line, b: Line) -> Bool {
            a.entry == b.entry && a.needs == b.needs && a.blocked == b.blocked && a.top == b.top && a.last == b.last && a.read == b.read
                && a.urgent.map(\.row) == b.urgent.map(\.row) && a.urgent.map(\.need) == b.urgent.map(\.need)
        }
    }

    /// The tab: its first group (Initiatives, or Boards when there are
    /// none), Other boards (none when the first is Boards), and Done.
    struct Groups {
        var heading: String
        var first: [Line]
        var others: [Line]
        var done: [Entry]

        /// How many of Other boards have something that needs you.
        var othersNeeding: Int { others.filter { $0.needs > 0 }.count }
    }

    /// An initiative has a goal, or follows a Plane epic.
    static func isInitiative(_ e: Entry) -> Bool {
        !(e.goal ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || e.plane
    }

    /// A lane is Done by its id's end: `lane_done` or `done`.
    static func done(_ lane: String?) -> Bool { (lane ?? "").hasSuffix("done") }

    /// How a row stands, as `Need`; nil when it's done or nothing urgent.
    static func need(_ r: Row) -> Need? {
        let lane = r.lane ?? ""
        if done(lane) { return nil }
        if r.needsYou { return .needs }
        if lane.hasSuffix("review") { return .review }
        if r.blocked { return .blocked }
        if lane.hasSuffix("doing") { return .doing }
        return nil
    }

    /// `e` as the tab shows it, from its rows when they're read.
    static func line(_ e: Entry) -> Line {
        let rows = e.rows ?? []
        let urgent = rows.compactMap { r in need(r).map { (row: r, need: $0) } }.sorted { a, b in
            if a.need != b.need { return a.need < b.need }
            if a.row.updated != b.row.updated { return a.row.updated > b.row.updated }
            return a.row.id < b.row.id
        }
        let needs = urgent.filter { $0.need == .needs }
        return Line(
            entry: e,
            needs: needs.count,
            blocked: rows.filter { !done($0.lane) && $0.blocked }.count,
            urgent: urgent,
            top: needs.first?.row,
            last: ([e.updated] + rows.map(\.updated)).max() ?? e.updated,
            read: e.rows != nil)
    }

    /// What needs you first, then the latest activity, then by title.
    static func byNeed(_ a: Line, _ b: Line) -> Bool {
        if (a.needs > 0) != (b.needs > 0) { return a.needs > 0 }
        if a.last != b.last { return a.last > b.last }
        return a.entry.title.lowercased() < b.entry.title.lowercased()
    }

    /// The tab's groups: the open initiatives and the other open boards,
    /// each in `byNeed`'s order, and the closed boards, the last closed
    /// first. With no initiative, the open boards are the first group,
    /// headed Boards, and there's no Other boards.
    static func groups(_ all: [Entry]) -> Groups {
        let open = all.filter { $0.closedAt == nil }.map(line)
        let initiatives = open.filter { isInitiative($0.entry) }.sorted(by: byNeed)
        let others = open.filter { !isInitiative($0.entry) }.sorted(by: byNeed)
        let closed = all.filter { $0.closedAt != nil }.sorted { ($0.closedAt ?? 0) > ($1.closedAt ?? 0) }
        return initiatives.isEmpty
            ? Groups(heading: "Boards", first: others, others: [], done: closed)
            : Groups(heading: "Initiatives", first: initiatives, others: others, done: closed)
    }

    /// What a board's line says: `1 needs you`, `2 need you`, then how many
    /// are blocked; `quiet` for none.
    static func says(needs: Int, blocked: Int) -> String {
        var out: [String] = []
        if needs > 0 { out.append("\(needs) \(needs == 1 ? "needs" : "need") you") }
        if blocked > 0 { out.append("\(blocked) blocked") }
        return out.isEmpty ? "quiet" : out.joined(separator: " · ")
    }
}

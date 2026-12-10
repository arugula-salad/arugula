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
/// pick 12-10), as the web's phone and Android's: Needs you 3, New ideas 2,
/// Boards 3. A heading keeps its whole count; with more than its limit, a
/// Show all row follows, to the whole list (Boards' is the Boards place).
/// People isn't on Home (Arugula #2116): Chat lists the DMs.
enum HomeFold: CaseIterable {
    case needs, ideas, boards

    var limit: Int {
        switch self {
        case .needs: 3
        case .ideas: 2
        case .boards: 3
        }
    }

    static let showAll = "Show all"

    /// The rows Home shows, and whether a Show all follows them.
    func top<T>(_ all: [T]) -> (rows: [T], more: Bool) {
        (Array(all.prefix(limit)), all.count > limit)
    }

    /// Two lists shown as one, in order (Needs you's deploys, then the rest):
    /// how many of each fit, and whether a Show all follows.
    func top(_ first: Int, then second: Int) -> (first: Int, second: Int, more: Bool) {
        let a = min(first, limit)
        let b = min(second, limit - a)
        return (a, b, first + second > limit)
    }
}

/// What a board's row on Home opens: on an iPhone its thread (the channel),
/// with Lanes one tap away, as the web's phone and Android open it; on an
/// iPad its Board level, as before.
enum BoardOpens: Equatable {
    case thread, level

    static func fromHome(phone: Bool) -> BoardOpens { phone ? .thread : .level }
}

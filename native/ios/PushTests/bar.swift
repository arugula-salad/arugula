// An iPhone's places (Arugula #1928, navigation option B): the bar, More's
// items, where the app opens, Home's pages and where a board's row goes, and
// Running's address through the sign-in's hand-over. Compiled with
// Arugula/Places.swift by run.sh.

import Foundation

var failedPlaces = 0
func checkPlace(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedPlaces += 1 }
}

func checkPlaces() {
    // The bar: Home · Boards · ＋ · Chat · More, as the web phone's and Android's.
    checkPlace(BarItem.allCases.map(\.rawValue) == ["Home", "Boards", "New", "Chat", "More"], "the bar is Home · Boards · New · Chat · More")
    checkPlace(BarItem.home.tab == .overview && BarItem.boards.tab == .boards && BarItem.chat.tab == .chat, "Home is the Overview's place")
    checkPlace(BarItem.new.tab == nil && BarItem.more.tab == nil, "New and More open sheets, not places")

    // More: the places off the bar, then the web's pages; no Look.
    checkPlace(MoreItem.allCases.map(\.rawValue) == ["Docs", "Machines", "Running", "Settings"], "More is Docs, Machines, Running, Settings")
    checkPlace(MoreItem.docs.tab == .docs && MoreItem.machines.tab == .machines, "Docs and Machines are places")
    checkPlace(MoreItem.running.tab == nil && MoreItem.settings.tab == nil, "Running and Settings aren't")
    checkPlace(MoreItem.running.page(project: "prj_1")?.path == "/p/prj_1/runs", "Running is the project's Runs address")
    checkPlace(MoreItem.running.page(project: nil) == nil, "no project, no Running")
    checkPlace(MoreItem.settings.page(project: nil) == .settings && WebPage.settings.path == "/settings", "Settings is the web's /settings")
    checkPlace(MoreItem.docs.page(project: "prj_1") == nil, "Docs isn't a web page")

    // Every place is on the bar or in More, and lights its item.
    for t in AppTab.allCases {
        let reached = BarItem.allCases.contains { $0.tab == t } || MoreItem.allCases.contains { $0.tab == t }
        checkPlace(reached, "\(t.rawValue) is reachable")
    }
    checkPlace(AppTab.allCases.map(\.lit) == [.home, .boards, .more, .more, .chat], "Docs and Machines light More")
    checkPlace(AppTab.overview.label(phone: true) == "Home" && AppTab.overview.label(phone: false) == "Overview", "the Overview is Home on a phone")
    checkPlace(AppTab.boards.label(phone: true) == "Boards", "the rest keep their names")

    // It opens on Home, with the chief of staff one swipe right in a team's
    // project only (a personal project has no staff room), on a phone only.
    checkPlace(AppTab.first == .overview && AppTab.first.lit == .home, "the app opens on Home")
    checkPlace(HomePage.pages(phone: true, team: true) == [.home, .staff], "a team's Home has the chief of staff one swipe right")
    checkPlace(HomePage.pages(phone: true, team: false) == [.home], "a personal project's Home has no staff page")
    checkPlace(HomePage.pages(phone: false, team: true) == [.home], "an iPad's Home is its list")

    // A board from Home lands on its thread on a phone; an iPad's on its Board level.
    checkPlace(BoardOpens.fromHome(phone: true) == .thread, "a phone's board row opens its thread")
    checkPlace(BoardOpens.fromHome(phone: false) == .level, "an iPad's opens its Board level")

    // Home's long lists fold (Arugula #2115): New ideas 2, Boards 3, as
    // the web's phone and Android's, with Show all past them.
    checkPlace(HomeFold.allCases == [.ideas, .boards], "Home folds New ideas, then Boards")
    checkPlace(HomeFold.allCases.map(\.limit) == [2, 3], "New ideas 2, Boards 3")
    checkPlace(HomeFold.showAll == "Show all", "the row says Show all")
    let five = HomeFold.boards.top([1, 2, 3, 4, 5])
    checkPlace(five.rows == [1, 2, 3] && five.more, "five boards: three, and Show all")
    let three = HomeFold.boards.top([1, 2, 3])
    checkPlace(three.rows == [1, 2, 3] && !three.more, "three boards: all three, no Show all")
    checkPlace(HomeFold.ideas.top([Int]()).rows.isEmpty && !HomeFold.ideas.top([Int]()).more, "no ideas: none, no Show all")
    checkPlace(HomeFold.ideas.top([7, 8, 9]).rows == [7, 8] && HomeFold.ideas.top([7, 8, 9]).more, "three ideas: two, and Show all")

    // Needs you's card (Arugula #2113, H1): how many, a chip a kind, Next.
    checkPlace(NeedsCard.headline(6) == "6 need you" && NeedsCard.headline(1) == "1 needs you" && NeedsCard.headline(0) == "All clear", "the card says how many need you, or All clear")
    let kinds: [NeedKind] = [.todos, .failed, .asks, .reviews, .asks, .approvals, .asks]
    let counted = NeedsCard.counts(kinds)
    checkPlace(counted.map(\.kind) == [.asks, .approvals, .reviews, .failed, .todos] && counted.map(\.n) == [3, 1, 1, 1, 1], "the chips go asks, approvals, reviews, failed, to-dos, each its count")
    checkPlace(NeedsCard.counts([.reviews, .reviews]).map(\.kind) == [.reviews], "a kind with none has no chip")
    checkPlace(NeedsCard.counts([]).isEmpty, "nothing needs you: no chips")
    checkPlace(NeedKind.asks.chip(1) == "1 ask" && NeedKind.todos.chip(2) == "2 to-dos" && NeedKind.failed.chip(3) == "3 failed", "a chip says one or many")
    checkPlace(NeedKind.reviews.only == "Only reviews", "Needs you at a chip's kind says so")
    checkPlace(NeedsCard.blocked(1) == "1 board blocked" && NeedsCard.blocked(2) == "2 boards blocked", "the blocked boards' chip")
    // Ranked as Needs you is: by rank, then oldest, then id; Next is its first, after a deploy.
    let ranked = NeedsCard.ranked([("b", 1, 20), ("a", 2, 1), ("c", 1, 10), ("d", 0, 99), ("e", 1, 10)]) { (rank: $0.1, since: $0.2, id: $0.0) }
    checkPlace(ranked.map(\.0) == ["d", "c", "e", "b", "a"], "ranked: an invite first, then by rank, oldest first, then id")
    checkPlace(NeedsCard.next(deploys: 1, needs: 3) == .deploy, "a deploy waiting is Next, as the list puts it first")
    checkPlace(NeedsCard.next(deploys: 0, needs: 3) == .need && NeedsCard.next(deploys: 0, needs: 0) == .none, "else the first need; none, no Next")
    // A board is blocked while a row not done has a blocked_by mark.
    let boards: [[(lane: String?, marks: [String])]] = [
        [("doing", ["blocked_by"])],
        [("done", ["blocked_by"]), ("lane_done", ["blocked_by"])],
        [("next", ["stalled"]), (nil, [])],
        [("review", ["cancelled", "blocked_by"]), ("next", ["blocked_by"])],
    ]
    checkPlace(NeedsCard.blockedBoards(boards) == 2 && NeedsCard.blockedBoards([]) == 0, "two of four boards are blocked")

    // The hand-over's body: the path form-encoded, as control's safe_next takes it.
    checkPlace(handoffBody(code: "ab12", to: "/settings") == "code=ab12&to=%2Fsettings", "Settings' hand-over is as before")
    checkPlace(handoffBody(code: "ab12", to: runningPath(project: "prj_3e5d")) == "code=ab12&to=%2Fp%2Fprj_3e5d%2Fruns", "Running's hand-over")
    checkPlace(handoffBody(code: "c", to: "/a b?x=1&y") == "code=c&to=%2Fa%20b%3Fx%3D1%26y", "a path's & and = don't split the form")

    // The warm web view (Arugula #2121): where its loads go, and where a
    // page is once it's signed in.
    let hosts: Set<String> = ["control.arugula.io", "app.arugula.io"]
    func nav(_ s: String) -> WebNav { webNav(URL(string: s)!, control: "control.arugula.io", hosts: hosts) }
    checkPlace(nav("https://app.arugula.io/settings") == .stay, "the platform page loads in place")
    checkPlace(nav("https://control.arugula.io/signin/platform?return=x") == .stay, "the platform page's hop through control does too")
    checkPlace(nav("https://control.arugula.io/#platform-signin=abc") == .handOverAgain, "control's sign-in page means a fresh hand-over")
    checkPlace(nav("https://app.arugula.io/#platform-signin=abc") == .stay, "only control's host signs in")
    checkPlace(nav("https://github.com/arugula-salad") == .browser, "another site opens in the browser")
    checkPlace(nav("about:blank") == .stay && nav("blob:https://app.arugula.io/1") == .stay, "about: and blob: stay")
    let control = URL(string: "https://control.arugula.io")!
    checkPlace(webPageURL("/settings", platform: URL(string: "https://app.arugula.io/"), control: control)?.absoluteString == "https://app.arugula.io/settings", "a page is on the platform page")
    checkPlace(webPageURL("/p/prj_1/runs", platform: nil, control: control)?.absoluteString == "https://control.arugula.io/p/prj_1/runs", "else on control's own site")
    // Whose it is: the same session keeps it; another, or signing out, drops it.
    final class Session {}
    var drops = 0
    let keep = WebKeep<Session> { drops += 1 }
    let ada = Session(), bea = Session()
    keep.use(ada)
    let first = drops
    keep.use(ada)
    checkPlace(drops == first && keep.owner === ada, "the same session keeps the warm view")
    keep.use(bea)
    checkPlace(drops == first + 1 && keep.owner === bea, "another account's sign-in drops it first")
    keep.end()
    checkPlace(drops == first + 2 && keep.owner == nil, "signing out drops it")

    checkPlace(webPainted.contains("[data-settings-page]") && webPainted.contains("[data-platform-machines]"), "Settings and Running each have a mark of being drawn")
}

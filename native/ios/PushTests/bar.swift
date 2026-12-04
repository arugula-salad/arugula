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

    // The hand-over's body: the path form-encoded, as control's safe_next takes it.
    checkPlace(handoffBody(code: "ab12", to: "/settings") == "code=ab12&to=%2Fsettings", "Settings' hand-over is as before")
    checkPlace(handoffBody(code: "ab12", to: runningPath(project: "prj_3e5d")) == "code=ab12&to=%2Fp%2Fprj_3e5d%2Fruns", "Running's hand-over")
    checkPlace(handoffBody(code: "c", to: "/a b?x=1&y") == "code=c&to=%2Fa%20b%3Fx%3D1%26y", "a path's & and = don't split the form")
}

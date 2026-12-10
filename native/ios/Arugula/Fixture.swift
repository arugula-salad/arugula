// Debug builds only: the app's own views over a machine summary held here,
// with no sign-in and no machine, for screenshots on a simulator (#1795):
//   xcrun simctl launch booted io.arugula.ios -fixture session
//   xcrun simctl io booted screenshot cards.png
// `session` is a session's tab stacked, as an iPhone shows it; `needs` is the
// Overview's Needs you, as HomeState merges it; `work` is the Work level of
// the block that asks, with its question over it; `heading` is a place's
// heading on an iPhone's bar, paged as Home in a team's project, with the
// bell's count (Arugula #2114); `more` is an iPhone's More sheet over it.

#if DEBUG
import SwiftUI

enum Fixture {
    /// The screen `-fixture` names, if the app was launched with one.
    static var launched: String? { UserDefaults.standard.string(forKey: "fixture") }

    /// A machine's summary as the core's `aru_link_panes` gives it: one
    /// session whose tab holds a Doc that asks, a PR, a board, changes and a
    /// kind this build doesn't know.
    static let summary = """
    {
      "panes": [], "agents": [],
      "blocks": [
        {"id": 21, "tab": 10, "running": true, "attention": "needs_input", "type": "doc",
         "title": "Block types: how to add one", "word": "doc", "glyph": "doc", "line": null,
         "session_project": {"id": "prj_fixture"},
         "reason": {"kind": "ask", "headline": "Share this Doc by link?", "since_ms": 1,
                    "ask": {"id": "ask_fixture", "what": "question",
                            "questions": [{"question": "Share this Doc by link?",
                                           "options": [{"label": "Share"}, {"label": "Not now"}]}]}}},
        {"id": 22, "tab": 10, "running": true, "attention": "idle", "type": "forge", "work": "pr",
         "title": "arugula-salad/arugula#3229 Block kinds: one table of facts", "word": "forge", "glyph": "pr",
         "line": "arugula · main", "session_project": {"id": "prj_fixture"}},
        {"id": 23, "tab": 10, "running": true, "attention": "idle", "type": "board",
         "title": "Board", "word": "board", "glyph": "board", "line": null, "session_project": {"id": "prj_fixture"}},
        {"id": 24, "tab": 10, "running": true, "attention": "working", "type": "diff",
         "title": "Changes in arugula", "word": "changes", "glyph": "diff",
         "line": "/Users/sam/src/arugula", "session_project": {"id": "prj_fixture"}},
        {"id": 25, "tab": 10, "running": true, "attention": "idle", "type": "unknown",
         "title": null, "word": "block", "glyph": "terminal", "line": null, "session_project": {"id": "prj_fixture"}}
      ],
      "tabs": [{"id": 10, "name": "review", "cols": 160, "rows": 48, "cells": [
        {"pane": 21, "kind": "doc", "x": 0, "y": 0, "cols": 80, "rows": 24},
        {"pane": 22, "kind": "forge", "x": 80, "y": 0, "cols": 80, "rows": 24},
        {"pane": 23, "kind": "board", "x": 0, "y": 24, "cols": 80, "rows": 24},
        {"pane": 24, "kind": "diff", "x": 80, "y": 24, "cols": 40, "rows": 24},
        {"pane": 25, "kind": "unknown", "x": 120, "y": 24, "cols": 40, "rows": 24}]}],
      "sessions": [{"id": 1, "name": "block cards", "project": {"id": "prj_fixture", "name": "Arugula"}, "tabs": [10]}]
    }
    """

    /// A machine session over the summary: no link, nothing reached.
    @MainActor
    static func session() -> MachineSession? {
        let stored = #"{"url": "https://control.arugula.io", "cookie": "", "account": "fixture"}"#
        guard let control = try? Control(stored: stored),
              let machine = try? JSONDecoder().decode(Machine.self, from: Data(#"{"id": "fixture", "name": "dust"}"#.utf8))
        else { return nil }
        let m = MachineSession(control: control, machine: machine)
        m.load(fixture: summary)
        return m
    }
}

/// What `-fixture` shows.
struct FixtureScreen: View {
    let name: String
    @StateObject private var model = HomeModel()
    @State private var session: MachineSession?

    var body: some View {
        switch name {
        case "heading": heading
        case "more": heading.sheet(isPresented: .constant(true)) {
            MoreSheet(project: "prj_fixture") { _ in }
        }
        default: screens
        }
    }

    private var screens: some View {
        NavigationStack {
            if let m = session {
                switch name {
                case "work": work(m)
                case "needs": needs(m)
                default: SessionScreen(session: m, id: 1, shown: nil, tab: 10, last: nil) { _ in }
                }
            } else {
                Empty(text: "No fixture", symbol: "exclamationmark.triangle")
            }
        }
        .onAppear { session = Fixture.session() }
    }

    /// Needs you, as home merges it from the machines and draws its rows.
    private func needs(_ m: MachineSession) -> some View {
        let fleet = HomeFleet()
        fleet.load(fixture: [m])
        let project = try? JSONDecoder().decode(Projects.Project.self, from: Data(#"{"id": "prj_fixture", "name": "Arugula"}"#.utf8))
        let state = project.map { HomeState(project: $0, fleet: fleet, model: model) } ?? HomeState()
        return List {
            Section {
                ForEach(state.needs) { n in
                    VStack(alignment: .leading, spacing: 8) {
                        NeedRow(need: n)
                        NeedAnswer(need: n, control: m.control, model: model) { _ in }
                    }
                    .voidRow()
                }
            } header: {
                Caps("\(NEEDS_YOU) · \(state.needs.count)")
            }
        }
        .voidList()
        .navigationTitle("Overview")
        .navigationBarTitleDisplayMode(.inline)
    }

    /// A place's heading on an iPhone's bar, paged as Home in a team's
/// project, with 12 waiting on the bell.
    private var heading: some View {
        let scope = Scope()
        scope.current = try? JSONDecoder().decode(Projects.Project.self, from: Data(#"{"id": "prj_fixture", "name": "Arugula"}"#.utf8))
        InboxModel.shared.load(fixture: 12)
        return TabView {
            NavigationStack {
                // Paged, as Home is in a team's project (Arugula #1928).
                TabView {
                    List {
                        ForEach(1...12, id: \.self) { n in Text("Row \(n)").voidRow() }
                    }
                    .voidList()
                    .tabHeading("Home")
                    .background(Palette.void)
                    Palette.bg
                }
                .tabViewStyle(.page(indexDisplayMode: .never))
                .background(Palette.void)
            }
            .environment(\.showInbox, {})
            .tabItem { Label("Home", systemImage: "house") }
        }
        .environmentObject(scope)
        .environmentObject(AppModel())
    }

    /// The asking block's Work level: its question over it, as WorkLevel draws one.
    private func work(_ m: MachineSession) -> some View {
        let p = m.blocks[0]
        let need = Need(
            id: "pane:\(m.machine.id):\(p.id)", ask: p.asking?.id ?? "", rank: p.needsYouRank, since: 1, who: p.name,
            standing: p.standing, on: m.machine.name, text: p.reason?.headline ?? "", mono: false, target: .pane(m, p))
        return VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading, spacing: 8) {
                NeedRow(need: need)
                NeedAnswer(need: need, control: m.control, model: model) { _ in }
            }
            .card(.accent, glow: true)
            WorkPane(slot: .card(m, p), control: m.control, outlined: true) { _, _ in }
        }
        .padding()
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Palette.void)
        .navigationTitle(p.name)
        .navigationBarTitleDisplayMode(.inline)
    }
}

extension MachineSession {
    /// Take a summary as if the machine had sent it.
    func load(fixture s: String) {
        guard let list = try? JSONDecoder().decode(PaneList.self, from: Data(s.utf8)) else { return }
        took(s, list)
    }
}
#endif

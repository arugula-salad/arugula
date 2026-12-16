// Debug builds only: the app's own views over a machine summary held here,
// with no sign-in and no machine, for screenshots on a simulator (#1795):
//   xcrun simctl launch booted io.arugula.ios -fixture session
//   xcrun simctl io booted screenshot cards.png
// `session` is a session's tab stacked, as an iPhone shows it; `needs` is the
// Overview's Needs you, as HomeState merges it; `work` is the Work level of
// the block that asks, with its question over it; `heading` is a place's
// heading on an iPhone's bar, paged as Home in a team's project, with the
// bell's count (Arugula #2114); `more` is an iPhone's More sheet over it;
// `call` is the chief of staff's call bar off and on the call, and Home's
// talk button (Arugula #2177), and a thread's call with a guided session on
// it, one step passed and one skipped (Arugula #2256); `rooms` is Chat's
// rooms list whose DM's call fills two seconds in, its call alone changing
// (Arugula #2216);
// `callrows` is a DM with an ended call and a live one, each its own row
// (Arugula #2251).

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
        case "call": call
        case "rooms": FixtureRooms()
        case "callrows": FixtureCallRows()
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

    /// The chief of staff's call bar off the call, then on it with the
    /// chief of staff speaking and a teammate's laptop, and Home's button;
    /// then a DM's 📞 with two on its call, and its bar on it (Arugula #2228).
    private var call: some View { FixtureCall() }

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

private struct FixtureCall: View {
    /// A guided session four minutes in: a1 passed, a2 skipped, on a3.
    static var guided: String {
        let start = Int(Date().timeIntervalSince1970 * 1000) - 247_000
        return """
        {"id":"gds_fixture","room":"room_dm","title":"Onboarding rehearsal · run 2","current":"a3","started_at":\(start),"rev":4,
         "runner":{"kind":"chief_of_staff","name":"Chief"},"findings":{},"started_by":{"kind":"account","id":"fixture"},
         "steps":[
          {"id":"a1","title":"Install the app","see":"It opens on sign-in.","state":"passed"},
          {"id":"a2","title":"Sign in with GitHub","see":"One click, then back in the app.","state":"skipped"},
          {"id":"a3","title":"Open **app.arugula.io** on the phone","see":"This machine, and the waiting prompt as a card.","snag_if":"Offline, or no card.","budget":120},
          {"id":"a4","title":"Answer it on the phone","see":"The pane on the machine moves on."}],
         "log":[{"seq":1,"at":\(start),"step":"a1","kind":"started","by":{"kind":"account","id":"fixture","name":"Sam"}},
                {"seq":2,"at":\(start + 200_000),"step":"a3","kind":"moved","by":{"kind":"account","id":"fixture","name":"Sam"}}]}
        """
    }

    @StateObject private var off = ChiefCall(makeRoom: { _ in FixtureCallRoom() }, makeSystem: { (PlainAudioSystem(), false) })
    @StateObject private var on = ChiefCall(makeRoom: { _ in FixtureCallRoom() }, makeSystem: { (PlainAudioSystem(), false) })
    @StateObject private var thread = ChiefCall(makeRoom: { _ in FixtureCallRoom() }, makeSystem: { (PlainAudioSystem(), false) })
    private let dm = try? JSONDecoder().decode(ChatRoom.self, from: Data(#"{"id":"room_dm","kind":"dm","name":"Dana","last":0,"unread":0,"mentions":0,"archived":false,"writable":true,"call":{"people":["acc_dana","acc_sam"]}}"#.utf8))
    private let control = try? Control(stored: #"{"url": "https://control.arugula.io", "cookie": "", "account": "fixture"}"#)

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            if let control {
                ChiefCallBar(control: control, project: "prj_fixture", call: off)
                ChiefCallBar(control: control, project: "prj_fixture", call: on)
                HStack {
                    StaffRow(room: nil, lead: nil, open: false)
                    ChiefTalkButton(control: control, project: "prj_fixture", call: on, compact: true)
                }
                .padding(.horizontal)
                if let dm {
                    HStack {
                        Text(dm.title).font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg)
                        Spacer()
                        RoomCallButton(control: control, room: dm, call: off)
                    }
                    .padding(.horizontal)
                    RoomCallBar(room: dm, call: thread, guide: GuidedSource(live: LiveChat(control: control)) {
                        GuidedWatch(room: dm.id) { method, _, _ in
                            guard method == "GET" else { throw GuidedRefused(status: 503, words: "A fixture: moves go nowhere") }
                            return Data(Self.guided.utf8)
                        }
                    })
                }
            }
        }
        .padding(.vertical, 60)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Palette.void)
        .task {
            await on.press(project: "prj_fixture") { _ in
                let ticket = CallTicket(url: "wss://fixture", room: "r", token: "t", identity: "account:fixture:1", name: "Sam", expires_at: 0, transcribed: true)
                let room = try JSONDecoder().decode(ChatRoom.self, from: Data(#"{"id":"r","kind":"dm","name":"","last":0,"unread":0,"mentions":0,"archived":false,"writable":true}"#.utf8))
                return StaffCall(room: room, ticket: ticket, chief: CallCharacter(key: "k", name: "Chief", template: "cos", owner_name: "Sam", mine: true, on: true, cant: nil))
            }
            await thread.join(room: "room_dm", title: "Dana") { _ in
                CallTicket(url: "wss://fixture", room: "r2", token: "t", identity: "account:fixture:1", name: "Sam", expires_at: 0, transcribed: false)
            }
        }
    }
}

/// Chat's rows, then the same rooms again with only the DM's call changed:
/// its row says so, as a room event's list does (Arugula #2216).
private struct FixtureRooms: View {
    @State private var rooms = Self.rooms(call: #"{"people":[]}"#)

    static func rooms(call: String) -> [ChatRoom] {
        let json = #"{"rooms":[{"id":"room_gen","kind":"channel","name":"general","last":2,"unread":0,"mentions":0,"archived":false,"writable":true,"call":{"people":[]}},{"id":"room_dm","kind":"dm","name":"Dana","last":1,"unread":0,"mentions":0,"archived":false,"writable":true,"call":"# + call + #"}]}"#
        return (try? JSONDecoder().decode(ChatRooms.self, from: Data(json.utf8)).rooms) ?? []
    }

    var body: some View {
        List {
            ForEach(rooms) { RoomRow(room: $0, open: false) }
            ForEach(rooms.map { ("who-\($0.id)", $0.call?.onCall ?? "\($0.title): nobody on a call") }, id: \.0) { line in
                Text(line.1).font(Face.ui(13)).foregroundStyle(Palette.dim).voidRow()
            }
        }
        .voidList()
        .background(Palette.void)
        .task {
            try? await Task.sleep(for: .seconds(2))
            rooms = Self.rooms(call: #"{"people":["acc_dana","acc_sam"],"names":["Dana","Sam"]}"#)
        }
    }
}

/// A DM with an ended call (its summary on it, its replies under it), a
/// message, one with replies under it that open its thread (Arugula #2270),
/// and a live call Dana is on (Arugula #2251).
private struct FixtureCallRows: View {
    static let room = #"{"id":"room_dm","kind":"dm","name":"Dana","last":3,"unread":0,"mentions":0,"archived":false,"writable":true,"call":{"people":["acc_dana"],"names":["Dana"]}}"#
    static let messages = #"""
    {"messages":[
     {"seq":1,"at":1797080000000,"name":"","text":"📞 Call · 14 min · Dana, Sam","via":"call",
      "call":{"started_at":1797080000000,"ended_at":1797080840000,"people":["Dana","Sam"],"summary":9},
      "summary":{"started_at":1797080000000,"ended_at":1797080840000,"people":["Dana","Sam"],
                 "decisions":[{"text":"Ship the call row in the next TestFlight"}],"questions":[{"text":"Who reviews the iPad layout?"}],"proposals":[]},
      "thread":{"replies":6,"last":1797080900000}},
     {"seq":2,"at":1797081000000,"author":"acc_sam","name":"Sam","text":"Thanks, I'll take the iPad one."},
     {"seq":4,"at":1797082000000,"author":"acc_dana","name":"Dana","text":"Which simulator do we screenshot on?",
      "thread":{"replies":3,"last":1797082600000}},
     {"seq":3,"at":1797084000000,"name":"","text":"📞 Call","via":"call",
      "call":{"started_at":1797084000000,"people":["Dana"]},"thread":{"replies":2,"last":1797084100000}}
    ]}
    """#

    var body: some View {
        let stored = #"{"url": "https://control.arugula.io", "cookie": "", "account": "fixture"}"#
        let control = try? Control(stored: stored)
        let room = try? JSONDecoder().decode(ChatRoom.self, from: Data(Self.room.utf8))
        let shown = (try? JSONDecoder().decode(ChatMessages.self, from: Data(Self.messages.utf8)).messages) ?? []
        NavigationStack {
            if let control, let room {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(shown) { m in
                            if m.isCallItem {
                                CallItemView(control: control, room: room, live: LiveChat(control: control), call: .shared, message: m)
                            } else {
                                MessageView(message: m, continues: false, replies: m.replies(shownIn: nil).map { n in
                                    AnyView(RepliesLink(count: n, id: "message-replies-\(m.seq)") {
                                        ChatRoomView(control: control, room: room, live: LiveChat(control: control), title: "Thread", thread: m.seq)
                                    })
                                })
                            }
                        }
                    }
                    .padding(.vertical, 8)
                }
                .background(Palette.bg)
                .navigationTitle(room.title)
                .navigationBarTitleDisplayMode(.inline)
            }
        }
    }
}

/// A call with nobody to reach: you, your chief of staff speaking and a
/// teammate, as LiveKit would say them.
@MainActor
final class FixtureCallRoom: CallRoom {
    weak var events: CallRoomEvents?
    func connect(url _: String, token _: String) async throws {}
    func disconnect() async {}
    func setMicrophone(_: Bool) async throws {}
    func releaseMicrophone() async {}
    func send(_: Data, topic _: String, to _: [String]) async throws {}
    var me: CallJoin? { CallJoin(identity: "account:fixture:1", metadata: #"{"kind":"account","id":"fixture"}"#, name: "Sam", me: true) }
    var others: [CallJoin] {
        [CallJoin(identity: "character:chr:2", metadata: #"{"kind":"character","id":"chr"}"#, name: "Chief", speaking: true),
         CallJoin(identity: "account:jo:3", metadata: #"{"kind":"account","id":"jo"}"#, name: "Jo", muted: true),
         CallJoin(identity: "transcriber:m:4", metadata: #"{"kind":"transcriber","id":"m"}"#, name: "Transcript")]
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

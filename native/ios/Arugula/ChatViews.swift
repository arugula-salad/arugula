// Chat: the current project's team's channels and DMs (every room in the
// personal project), and one room, read the way a team chat reads:
// an avatar beside each run of messages, the name and time on one line, the
// text tight under it, and a long message folded. Issues', panes' and
// sessions' threads aren't listed here. Chat's live stream (`LiveChat`) says
// when to look again, as the web's does.

import SwiftUI

struct ChatRoomsView: View {
    let control: Control
    /// The app's one stream, home's.
    @ObservedObject var live: LiveChat
    @EnvironmentObject private var scope: Scope
    @ObservedObject private var push = PushCenter.shared
    /// The room open beside the list, by its id: a room the list reads
    /// again with new counts or a call is still the one picked.
    @State private var picked: String?
    /// That room as it was when picked; its view follows it from there.
    @State private var pickedRoom: ChatRoom?
    @State private var columns = NavigationSplitViewVisibility.all
    @Environment(\.scenePhase) private var phase

    var body: some View {
        NavigationSplitView(columnVisibility: $columns) {
            // The stream says when the list's counts move; a slow look again
            // covers a stream that's down. The list last read in this project
            // shows at once, and with none yet, its skeleton (Arugula #2120):
            // a project picked starts over, never showing the last one's.
            let project = scope.current?.id
            Loaded(load: { try await control.rooms(project: project) }, every: .seconds(60), trigger: live.rooms, cached: { control.keptRooms(project: project) }, waiting: AnyView(RoomsSkeleton())) { r in
                let rooms = r.rooms.filter { $0.isConversation && !$0.archived && scope.showsRoom($0) }.sorted { ($0.unread > 0 ? 1 : 0, $0.last) > ($1.unread > 0 ? 1 : 0, $1.last) }
                let channels = rooms.filter { $0.kind == "channel" }
                let dms = rooms.filter { $0.kind == "dm" }
                List(selection: $picked) {
                    if !channels.isEmpty {
                        Section { ForEach(channels) { RoomRow(room: $0, open: $0.id == picked) } } header: { Caps("Channels") }
                    }
                    if !dms.isEmpty {
                        Section { ForEach(dms) { RoomRow(room: $0, open: $0.id == picked) } } header: { Caps("Direct messages") }
                    }
                }
                .voidList()
                .overlay { if rooms.isEmpty { Caps("No rooms yet") } }
                .onChange(of: picked, initial: true) { _, id in
                    if pickedRoom?.id != id { pickedRoom = r.rooms.first { $0.id == id } }
                }
            }
            .id(project)
            .tabHeading("Chat")
            .background(Palette.void)
        } detail: {
            NavigationStack {
                if let pickedRoom, pickedRoom.id == picked {
                    ChatRoomView(control: control, room: pickedRoom, live: live)
                } else {
                    Empty(text: "Pick a room", symbol: "bubble.left.and.bubble.right")
                }
            }
            .id(picked)
        }
        .navigationSplitViewStyle(.balanced)
        .onChange(of: scope.current?.id) { _, _ in picked = nil; pickedRoom = nil }
        // A notification from a room (#1260): that room.
        .onChange(of: push.route, initial: true) { _, route in
            guard case .room(let id)? = route else { return }
            push.route = nil
            // The room kept from the last list opens at once; else it waits for the list.
            if let room = control.keptRooms(project: scope.current?.id)?.rooms.first(where: { $0.id == id }) {
                pickedRoom = room
                picked = room.id
                return
            }
            Task {
                let rooms = try? await control.rooms(project: scope.current?.id)
                if let room = rooms?.rooms.first(where: { $0.id == id }) {
                    pickedRoom = room
                    picked = room.id
                }
            }
        }
        .task { live.start() }
        .onChange(of: phase) { _, now in
            if now == .active { live.start() }
        }
    }
}

/// The rooms list before control first answers: rows the shape of a room's,
/// under the Channels heading.
struct RoomsSkeleton: View {
    var body: some View {
        List {
            Section {
                ForEach(0..<6, id: \.self) { i in
                    HStack(spacing: 8) {
                        RoundedRectangle(cornerRadius: 4).fill(Palette.raised).frame(width: 20, height: 20)
                        RoundedRectangle(cornerRadius: 4).fill(Palette.raised).frame(width: [140, 96, 170, 120, 84, 150][i], height: 12)
                        Spacer()
                    }
                    .padding(.vertical, 4)
                    .voidRow()
                    .listRowSeparator(.hidden)
                }
            } header: { Caps("Channels") }
        }
        .voidList()
        .allowsHitTesting(false)
        .accessibilityLabel("Loading rooms")
    }
}

/// A room in the list: a channel's # or a DM's avatar, its name, and how many
/// messages wait in it.
struct RoomRow: View {
    let room: ChatRoom
    let open: Bool

    var body: some View {
        NavigationLink(value: room.id) {
            HStack(spacing: 8) {
                if room.kind == "channel" {
                    Text("#").font(Face.mono(15, "Bold")).foregroundStyle(Palette.dim).frame(width: 20)
                } else {
                    Avatar(name: room.title, size: 20)
                }
                Text(room.kind == "channel" ? room.name : room.title)
                    .font(Face.ui(15, room.unread > 0 && !open ? "Bold" : "Regular"))
                    .foregroundStyle(room.unread > 0 && !open ? Palette.fg : Palette.subtle)
                    .lineLimit(1)
                Spacer()
                // A call going on in it (Arugula #2216): who's on, by count.
                if let call = room.call, call.on > 0 {
                    HStack(spacing: 2) {
                        Image(systemName: "phone.fill").font(.system(size: 10, weight: .bold))
                        Text(verbatim: "\(call.on)").font(Face.mono(11, "Bold"))
                    }
                    .foregroundStyle(Palette.ok)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(call.onCall ?? "On a call")
                    .accessibilityIdentifier("room-call-on-\(room.id)")
                }
                if room.unread > 0 && !open {
                    Text(verbatim: "\(room.unread)")
                        .font(Face.mono(11, "Bold"))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1)
                        .background(room.mentions > 0 ? Palette.danger : Palette.accent, in: Capsule())
                        .foregroundStyle(Palette.void)
                }
            }
        }
        .voidRow()
        .listRowSeparator(.hidden)
        .accessibilityIdentifier("room-\(room.name)")
    }
}

struct ChatRoomView: View {
    let control: Control
    let room: ChatRoom
    @ObservedObject var live: LiveChat
    /// What to call it, when not the room's name: a board's thread is the board's.
    var title: String?
    /// Over the messages: a board's lane bar.
    var heading: AnyView?
    /// The replies in the thread of this message instead of the room's list:
    /// a session's conversation hangs off its first message.
    var thread: Int?
    @State private var messages: [ChatMessage] = []
    /// The asks its messages link to, unfurled (Arugula #1583), by message.
    @State private var asks: [Int: [AskPreview]] = [:]
    @State private var draft = ""
    @State private var problem: String?
    @State private var sending = false
    @ObservedObject private var call = ChiefCall.shared
    /// The room as the list says it now, read again on each room event
    /// (Arugula #2216): who's on its call moves while it's open.
    @State private var fresh: ChatRoom?

    private var current: ChatRoom { fresh ?? room }

    /// The room's 📞 (Arugula #2228): where control offers a call, and not
    /// in a staff room, whose own bar holds the chief of staff's.
    private var calls: Bool { current.call != nil && !room.isStaff && thread == nil }

    // The body in parts: one expression this long is more than the Swift
    // type checker manages in time on CI's runner.
    var body: some View {
        VStack(spacing: 0) {
            if let heading { heading }
            callWho
            messageList
            if let problem {
                Text(problem).font(Face.mono(12)).foregroundStyle(Palette.danger).padding(.horizontal)
            }
            if !room.isStaff { RoomCallBar(room: room, call: call, guide: GuidedSource(live: live, room: room.id, control: control), control: control) }
            composer
        }
        .background(Palette.bg)
        .detailTitle(title ?? room.title)
        // The stream says when this room changed; a slow look again covers a
        // stream that's down.
        .task {
            while !Task.isCancelled {
                await load()
                try? await Task.sleep(for: .seconds(live.connected ? 60 : 5))
            }
        }
        .onChange(of: live.changed[room.id]) { _, _ in Task { await load() } }
        .onChange(of: live.rooms) { _, _ in Task { await reread() } }
        .onChange(of: live.epoch) { _, _ in Task { await load() } }
        // An ask's board changed (answered anywhere): its cards read again.
        .onChange(of: live.objects) { old, now in
            let boards = Set(asks.values.joined().map(\.board))
            if boards.contains(where: { old[$0] != now[$0] }) { Task { await loadAsks() } }
        }
        // An ask's link opens its board at the row, in the app.
        .environment(\.openURL, OpenURLAction { url in
            guard AskLink(url: url) != nil else { return .systemAction }
            Task { await openAsk(control, url) }
            return .handled
        })
        .toolbar { tools }
        .onAppear { live.open(room: room.id) }
        .onDisappear { live.open(room: nil) }
    }

    /// A call going on here that you're not on (Arugula #2216): who's on
    /// it, under the head; the toolbar's 📞 joins it.
    @ViewBuilder private var callWho: some View {
        if calls, call.roomID != room.id || !call.isOn, let who = current.call?.onCall {
            HStack(spacing: 6) {
                Image(systemName: "phone.fill").font(.system(size: 11, weight: .bold)).foregroundStyle(Palette.ok)
                Text(who).font(Face.ui(13)).foregroundStyle(Palette.fg).lineLimit(1)
                Spacer()
            }
            .padding(.horizontal)
            .padding(.vertical, 6)
            .background(Palette.surface)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("room-call-who")
        }
    }

    private var messageList: some View {
        ScrollViewReader { proxy in
            ScrollView {
                let shown = messages.filter { $0.deleted == nil }
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(shown.enumerated()), id: \.element.seq) { i, m in
                        if i == 0 || !Calendar.current.isDate(shown[i - 1].date, inSameDayAs: m.date) {
                            DayRule(date: m.date)
                        }
                        row(m, continues: i > 0 && continues(shown[i - 1], m))
                            .id(m.seq)
                    }
                }
                // A readable line on an iPad's width.
                .frame(maxWidth: 820, alignment: .leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 8)
            }
            .onChange(of: messages.last?.seq) { _, last in
                if let last { withAnimation { proxy.scrollTo(last, anchor: .bottom) } }
            }
        }
    }

    /// One message, or a call's item (Arugula #2251): its own row, not a
    /// message from its author.
    @ViewBuilder private func row(_ m: ChatMessage, continues: Bool) -> some View {
        if m.isCallItem {
            CallItemView(control: control, room: current, live: live, call: call, message: m, inThread: thread == m.seq)
        } else {
            MessageView(message: m, continues: continues, card: m.isProposal ? AnyView(ProposalCardView(control: control, room: room, message: m)) : nil, under: asks[m.seq].map { cards in
                AnyView(ForEach(cards, id: \.url) { AskCardView(control: control, card: $0, again: loadAsks) })
            }, replies: replies(m))
        }
    }

    /// A message's "N replies ›" (Arugula #2270): its thread, opened over
    /// this room, with its replies and a Reply box.
    private func replies(_ m: ChatMessage) -> AnyView? {
        guard let n = m.replies(shownIn: thread) else { return nil }
        return AnyView(RepliesLink(count: n, id: "message-replies-\(m.seq)") {
            ChatRoomView(control: control, room: current, live: live, title: "Thread", thread: m.seq)
        })
    }

    @ViewBuilder private var composer: some View {
        if room.writable {
            HStack(alignment: .bottom, spacing: 8) {
                TextField(thread == nil ? "Message \(title ?? room.title)" : "Reply", text: $draft, axis: .vertical)
                    .lineLimit(1...6)
                    .font(Face.ui(16))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 9)
                    .background(Palette.surface, in: RoundedRectangle(cornerRadius: 10))
                    .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Palette.raised, lineWidth: 1))
                    .accessibilityIdentifier("chat-draft")
                Button {
                    Task { await send() }
                } label: {
                    Image(systemName: "arrow.up").font(.system(size: 16, weight: .bold))
                        .foregroundStyle(Palette.void)
                        .frame(width: 38, height: 38)
                        .background(empty ? Palette.muted : Palette.accent, in: RoundedRectangle(cornerRadius: 10))
                }
                .disabled(empty || sending)
                .accessibilityLabel("Send")
                .accessibilityIdentifier("chat-send")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Palette.bg)
        }
    }

    @ToolbarContentBuilder private var tools: some ToolbarContent {
        if calls {
            ToolbarItem(placement: .topBarTrailing) {
                RoomCallButton(control: control, room: current, call: call)
            }
        }
        // Whether the room is live: the stream is up, or it's coming back.
        ToolbarItem(placement: .topBarTrailing) {
            HStack(spacing: 5) {
                Circle().fill(live.connected ? Palette.ok : Palette.warn).frame(width: 6, height: 6)
                    .shadow(color: live.connected ? Palette.ok.opacity(0.8) : .clear, radius: 3)
                Text(live.connected ? "LIVE" : "RECONNECTING")
                    .font(Face.mono(10, "Bold")).tracking(0.8)
                    .foregroundStyle(live.connected ? Palette.ok : Palette.warn)
                    .accessibilityIdentifier("chat-live")
                    .accessibilityValue(room.id)
            }
        }
    }

    private var empty: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    /// The same person (or agent) again within five minutes, on the same day:
    /// no avatar, name and time over it.
    private func continues(_ a: ChatMessage, _ b: ChatMessage) -> Bool {
        !a.isCallItem && a.from == b.from && a.author == b.author && b.at - a.at < 5 * 60 * 1000
            && Calendar.current.isDate(a.date, inSameDayAs: b.date)
    }

    private func load() async {
        do {
            let path = "/api/chat/rooms/\(room.id)/messages" + (thread.map { "?thread=\($0)" } ?? "")
            let page = try await control.get(path, as: ChatMessages.self)
            messages = page.messages.sorted { $0.seq < $1.seq }
            problem = nil
            await loadAsks()
            if let last = messages.last?.seq {
                let read = thread.map { "/api/chat/rooms/\(room.id)/threads/\($0)/read" } ?? "/api/chat/rooms/\(room.id)/read"
                _ = try? await control.call("POST", read, body: ["seq": last])
            }
        } catch is CancellationError {
        } catch {
            problem = describe(error)
        }
    }

    /// The room again, as the rooms list has it now: its call's people.
    private func reread() async {
        guard room.call != nil || fresh?.call != nil,
              let data = try? await control.call("GET", "/api/chat"),
              let now = try? JSONDecoder().decode(ChatRooms.self, from: data).rooms.first(where: { $0.id == room.id })
        else { return }
        if now != current { fresh = now }
    }

    /// The asks the messages link to, as control unfurls them.
    private func loadAsks() async {
        let seqs = messages.filter { $0.deleted == nil && AskLink.mayBeIn($0.text) }.map(\.seq)
        var got: [Int: [AskPreview]] = [:]
        for path in askPreviewPaths(room: room.id, seqs: seqs) {
            guard let data = try? await control.call("GET", path), let page = try? askPreviews(data) else { continue }
            got.merge(page) { $1 }
        }
        if got != asks { asks = got }
    }

    private func send() async {
        sending = true
        defer { sending = false }
        do {
            var body: [String: Any] = ["text": draft]
            if let thread { body["parent"] = thread }
            _ = try await control.call("POST", "/api/chat/rooms/\(room.id)/messages", body: body)
            draft = ""
            await load()
        } catch {
            problem = describe(error)
        }
    }
}

/// A message's "3 replies ›" (Arugula #2270), under it in its room: opens
/// its thread. Every message with replies has one, a call's item too.
struct RepliesLink<Thread: View>: View {
    let count: Int
    let id: String
    @ViewBuilder let thread: () -> Thread

    var body: some View {
        NavigationLink { thread() } label: {
            HStack(spacing: 4) {
                Text(CallItemSaid.replies(count))
                Image(systemName: "chevron.right").font(.system(size: 10, weight: .bold))
            }
            .font(Face.mono(12, "Bold"))
            .foregroundStyle(Palette.accent)
            .padding(.vertical, 4)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(id)
    }
}

/// A day's line between messages.
struct DayRule: View {
    let date: Date

    var body: some View {
        HStack(spacing: 10) {
            Rectangle().fill(Palette.raised).frame(height: 1)
            Caps(Calendar.current.isDateInToday(date) ? "Today" : date.formatted(.dateTime.weekday(.wide).month(.wide).day()))
                .fixedSize()
            Rectangle().fill(Palette.raised).frame(height: 1)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
    }
}

/// Someone's square: their initials on a color their name picks, the same
/// every time, or their picture when there is one. An agent's is the agent
/// mark ✻, never its person's initials or picture (Arugula #2019), with a chip
/// in the corner.
struct Avatar: View {
    let name: String
    var size: CGFloat = 36
    var agent = false
    var picture: UIImage? = nil

    private static let tones: [Color] = [
        Palette.accent, Palette.info, Palette.ok, Palette.peach, Palette.teal, Palette.pink, Palette.warn, Palette.merged,
    ]

    var body: some View {
        let words = name.split(whereSeparator: { $0 == " " || $0 == "-" || $0 == "_" || $0 == "." })
        let initials = words.prefix(2).compactMap(\.first).map(String.init).joined().uppercased()
        let hash = name.unicodeScalars.reduce(UInt32(5381)) { ($0 &* 33) &+ $1.value }
        RoundedRectangle(cornerRadius: size * 0.22)
            .fill(Avatar.tones[Int(hash % UInt32(Avatar.tones.count))])
            .frame(width: size, height: size)
            .overlay {
                if agent {
                    Text("✻")
                        .font(Face.display(size * 0.55, "Black"))
                        .foregroundStyle(Palette.void)
                } else if let picture {
                    Image(uiImage: picture).renderingMode(.original).resizable().scaledToFill()
                        .frame(width: size, height: size)
                        .clipShape(RoundedRectangle(cornerRadius: size * 0.22))
                } else {
                    Text(initials.isEmpty ? "?" : initials)
                        .font(Face.display(size * 0.5, "Black"))
                        .foregroundStyle(Palette.void)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                if agent {
                    Image(systemName: "cpu")
                        .font(.system(size: size * 0.3, weight: .bold))
                        .foregroundStyle(Palette.fg)
                        .padding(2)
                        .background(Palette.bg, in: RoundedRectangle(cornerRadius: 4))
                        .offset(x: 4, y: 4)
                }
            }
    }
}

/// One message, as a team chat shows it: the avatar beside the first of a run
/// with the name and time on one line, then the text, tight. A long message is
/// folded under "Show more".
struct MessageView: View {
    let message: ChatMessage
    let continues: Bool
    /// An approval card (Arugula #1513), drawn in place of the message's text.
    var card: AnyView? = nil
    /// Under its text: the asks it links to, unfurled (Arugula #1583).
    var under: AnyView? = nil
    /// Last: its "N replies ›", which opens its thread (Arugula #2270).
    var replies: AnyView? = nil
    @State private var expanded = false

    /// How much shows before "Show more".
    private static let foldLines = 12
    private static let foldChars = 900

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            if continues {
                Color.clear.frame(width: 36, height: 1)
            } else {
                Avatar(name: message.name.isEmpty ? message.from : message.name, agent: message.agent != nil)
                    .padding(.top, 2)
            }
            VStack(alignment: .leading, spacing: 3) {
                if !continues {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(message.name.isEmpty ? message.from : message.name).font(Face.ui(15, "Bold"))
                        if let agent = message.agent {
                            Text("AGENT").font(Face.mono(9, "Bold")).tracking(0.6).foregroundStyle(Palette.teal)
                                .padding(.horizontal, 4).padding(.vertical, 1)
                                .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(Palette.teal.opacity(0.6), lineWidth: 1))
                            Text("on \(agent.machine_name)").font(Face.mono(11)).foregroundStyle(Palette.dim)
                        } else if let via = message.via, !via.isEmpty {
                            Text("via \(via)").font(Face.mono(11)).foregroundStyle(Palette.dim)
                        }
                        Text(message.date.formatted(date: .omitted, time: .shortened))
                            .font(Face.mono(11)).foregroundStyle(Palette.dim)
                    }
                }
                if let quote = message.quote, !quote.isEmpty {
                    CodeBlock(text: quote)
                }
                if let card {
                    card
                } else if !message.text.isEmpty {
                    ChatText(text: folded ? Self.fold(message.text) : message.text)
                    if long {
                        Button(expanded ? "Show less" : "Show more") { expanded.toggle() }
                            .font(Face.mono(12, "Bold"))
                            .foregroundStyle(Palette.accent)
                            .buttonStyle(.plain)
                    }
                    // The Docs it links to (Arugula #1259), each a card that opens it.
                    ForEach(DocRef.all(in: message.text)) { DocCard(ref: $0) }
                }
                if let under { under }
                if message.edited != nil {
                    Text("(edited)").font(Face.mono(10)).foregroundStyle(Palette.muted)
                }
                if let files = message.files, !files.isEmpty {
                    ForEach(Array(files.enumerated()), id: \.offset) { _, f in
                        Label(f.name, systemImage: "paperclip").font(Face.mono(12)).foregroundStyle(Palette.subtle)
                    }
                }
                if let reactions = message.reactions, !reactions.isEmpty {
                    HStack(spacing: 6) {
                        ForEach(Array(reactions.enumerated()), id: \.offset) { _, r in
                            Text(verbatim: "\(r.emoji) \(r.count)")
                                .font(Face.mono(12))
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(r.mine ? Palette.accent.opacity(0.18) : Palette.raised.opacity(0.6), in: Capsule())
                                .overlay(Capsule().strokeBorder(r.mine ? Palette.accent.opacity(0.7) : .clear, lineWidth: 1))
                        }
                    }
                    .padding(.top, 2)
                }
                if let replies { replies }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 16)
        .padding(.top, continues ? 2 : 10)
    }

    private var long: Bool {
        message.text.count > Self.foldChars || message.text.split(separator: "\n", omittingEmptySubsequences: false).count > Self.foldLines
    }
    private var folded: Bool { long && !expanded }

    /// The first lines of a long message, cut short when they run long, with
    /// any code block it cuts into closed.
    static func fold(_ text: String) -> String {
        var out = text.split(separator: "\n", omittingEmptySubsequences: false).prefix(foldLines).joined(separator: "\n")
        if out.count > foldChars { out = String(out.prefix(foldChars)) }
        let fences = out.split(separator: "\n", omittingEmptySubsequences: false)
            .filter { $0.trimmingCharacters(in: .whitespaces).hasPrefix("```") }.count
        return out + (fences % 2 == 1 ? "\n```" : "") + " …"
    }
}

/// A message's text with the chat's small Markdown, as the web shows it:
/// fenced code as a block, `code`, **bold**, *italic*, links; headings and
/// bullets as bold lines and dots. Nothing in a code block is formatted.
struct ChatText: View {
    let text: String

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(ChatText.parts(text).enumerated()), id: \.offset) { _, part in
                switch part {
                case .code(let s): CodeBlock(text: s)
                case .prose(let s):
                    Text(ChatText.inline(s))
                        .font(Face.ui(15))
                        .lineSpacing(2)
                        .foregroundStyle(Palette.fg)
                        .textSelection(.enabled)
                }
            }
        }
    }

    enum Part { case prose(String), code(String) }

    static func parts(_ text: String) -> [Part] {
        var out: [Part] = []
        var prose: [Substring] = []
        var code: [Substring]?
        func flushProse() {
            let s = prose.joined(separator: "\n").trimmingCharacters(in: .newlines)
            if !s.isEmpty { out.append(.prose(s)) }
            prose = []
        }
        for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
            if line.trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                if let c = code {
                    out.append(.code(c.joined(separator: "\n")))
                    code = nil
                } else {
                    flushProse()
                    code = []
                }
            } else if code != nil {
                code!.append(line)
            } else {
                prose.append(line)
            }
        }
        if let c = code { out.append(.code(c.joined(separator: "\n"))) }  // never closed
        flushProse()
        return out
    }

    /// Inline Markdown, keeping the lines; a heading becomes a bold line and
    /// a bullet a dot. `code` is in the mono face on a raised fill, and links
    /// take the accent.
    static func inline(_ s: String) -> AttributedString {
        let lines = s.split(separator: "\n", omittingEmptySubsequences: false).map { raw -> String in
            let line = String(raw)
            let t = line.drop { $0 == " " }
            if t.hasPrefix("#") {
                let title = t.drop { $0 == "#" }.trimmingCharacters(in: .whitespaces)
                return title.isEmpty ? line : "**\(title)**"
            }
            for bullet in ["- ", "* ", "+ "] where t.hasPrefix(bullet) {
                let indent = String(repeating: " ", count: line.count - t.count)
                return indent + "• " + t.dropFirst(2)
            }
            return line
        }
        let joined = lines.joined(separator: "\n")
        var out = (try? AttributedString(markdown: joined, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)))
            ?? AttributedString(joined)
        for run in out.runs {
            if run.inlinePresentationIntent?.contains(.code) == true {
                out[run.range].font = Face.mono(13)
                out[run.range].backgroundColor = Palette.raised
                out[run.range].foregroundColor = Palette.peach
            }
            if run.link != nil { out[run.range].foregroundColor = Palette.accent }
        }
        return out
    }
}

/// Lines shown as they are: monospaced, scrolling sideways when long.
struct CodeBlock: View {
    let text: String

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            Text(text)
                .font(Face.mono(13))
                .foregroundStyle(Palette.fg)
                .textSelection(.enabled)
                .fixedSize(horizontal: true, vertical: false)
                .padding(10)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.void, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Palette.raised, lineWidth: 1))
    }
}

/// Chat's live stream (`GET /api/chat/live`, the core's `chat_live`): what to
/// fetch again as it happens. `rooms` moves when the room list's counts or
/// rooms do, `changed[room]` when a room's messages do, and `epoch` when a
/// new stream starts (its `hello`: anything could have been missed). A
/// dropped stream is opened again; the room on screen is told to control, so
/// nobody is pushed for what they're reading. `inbox` moves when the reader's
/// Inbox count or items do (the one Inbox, Arugula #1434). `guided[room]` is
/// the newest word on a room's guided session (Arugula #2256): control says
/// it only to a stream that has the room open, so a call bar showing one
/// keeps its room open (`keep`), as the web's `keepOpen` does.
@MainActor
final class LiveChat: ObservableObject {
    @Published private(set) var rooms = 0
    @Published private(set) var changed: [String: Int] = [:]
    @Published private(set) var epoch = 0
    @Published private(set) var inbox = 0
    /// Moves when what an object room is on changes, by its target (a
    /// board, `brd_…`): an ask's card reads again (Arugula #1583).
    @Published private(set) var objects: [String: Int] = [:]
    /// A room's guided session moved: its id and rev, by room.
    @Published private(set) var guided: [String: GuidedPing] = [:]
    @Published private(set) var connected = false
    private let control: Control
    nonisolated(unsafe) private var live: OpaquePointer?
    private var opening = false
    private var failures = 0
    private var stream: String?
    private var shown: String?
    /// Rooms kept open without being on screen, and how many views keep each.
    private var kept: [String: Int] = [:]

    init(control: Control) { self.control = control }

    deinit { if let live { aru_chat_live_free(live) } }

    /// Handed to the core's callback, which can fire once more after the
    /// stream is freed: not tied to this object's life.
    private final class Notifier { weak var live: LiveChat? }

    /// Open the stream, unless it's open or opening.
    func start() {
        guard live == nil, !opening else { return }
        opening = true
        let notifier = Notifier()
        notifier.live = self
        let ctx = UInt(bitPattern: Unmanaged.passRetained(notifier).toOpaque())
        let c = UInt(bitPattern: control.ptr)
        Task {
            let p: UInt? = await Task.detached(priority: .utility) {
                var err: UnsafeMutablePointer<CChar>?
                let got = aru_chat_live_open(OpaquePointer(bitPattern: c), { ctx in
                    guard let ctx else { return }
                    let n = Unmanaged<Notifier>.fromOpaque(ctx).takeUnretainedValue()
                    DispatchQueue.main.async { MainActor.assumeIsolated { n.live?.pump() } }
                }, UnsafeMutableRawPointer(bitPattern: ctx), &err)
                if let err { aru_string_free(err) }
                return got.map { UInt(bitPattern: $0) }
            }.value
            opening = false
            if let p {
                live = OpaquePointer(bitPattern: p)
                pump()
            } else {
                retry()
            }
        }
    }

    /// The room on screen, or none.
    func open(room: String?) {
        shown = room
        tell()
    }

    /// Keep `room` open on the stream while it's off screen (`true`), or
    /// stop (`false`): each keep is let go once.
    func keep(_ room: String, _ on: Bool) {
        let was = kept[room] ?? 0
        let now = max(0, was + (on ? 1 : -1))
        kept[room] = now > 0 ? now : nil
        if (was > 0) != (now > 0) { tell() }
    }

    private func tell() {
        guard let stream else { return }
        let room: Any = shown.map { $0 as Any } ?? NSNull()
        var body: [String: Any] = ["stream": stream, "room": room, "people": [Any](), "machines_online": [Any]()]
        let more = kept.keys.filter { $0 != shown }.sorted()
        if !more.isEmpty { body["more"] = more }
        Task { _ = try? await control.call("POST", "/api/chat/live/open", body: body) }
    }

    /// Take what's queued.
    func pump() {
        guard let l = live else { return }
        while let s = takeString(aru_chat_live_next(l)) {
            guard let ev = try? JSONSerialization.jsonObject(with: Data(s.utf8)) as? [String: Any],
                let type = ev["type"] as? String
            else { continue }
            let room = ev["room"] as? String
            switch type {
            case "hello":
                stream = ev["stream"] as? String
                connected = true
                failures = 0
                epoch += 1
                rooms += 1
                tell()
            case "message", "changed", "reacted", "pinned", "reply":
                if let room { changed[room, default: 0] += 1 }
                if type == "message" { rooms += 1 }
            case "room", "read":
                rooms += 1
            case "inbox":
                inbox += 1
            case "object":
                if let target = ev["target"] as? String { objects[target, default: 0] += 1 }
            case "guided":
                if let room, let id = ev["id"] as? String { guided[room] = GuidedPing(id: id, rev: ev["rev"] as? Int ?? 0) }
            case "closed":
                aru_chat_live_free(l)
                live = nil
                stream = nil
                connected = false
                retry()
                return
            default:
                break
            }
        }
    }

    /// Open it again: in 3 seconds, then longer each time it fails, up to a
    /// minute.
    private func retry() {
        failures += 1
        let wait = min(60, 3 * (1 << min(failures - 1, 5)))
        Task {
            try? await Task.sleep(for: .seconds(wait))
            start()
        }
    }
}

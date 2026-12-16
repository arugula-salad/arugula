// The chief of staff's call in the app (Arugula #2177): one control on Home
// and in the staff room, tapped to join or to mute and unmute, held to ask
// the chief of staff (joining first if you're off the call). In the staff
// room, a call bar under it says who's on, with Mute, Hold to ask and Leave.
// A thread's call (Arugula #2228): its 📞 in the thread's toolbar, and while
// you're on it a bar over the composer with who's on, Mute and Leave.
// On either call, a guided session running on it shows under who's on: its
// step, one clock, Back and Next, Passed and Snag (Arugula #2256,
// ./GuidedBar.swift).

import SwiftUI

/// Tap, or hold: a tap is quick, and a hold starts once it's been down a
/// moment and ends when it's let go.
private struct TapOrHold: ViewModifier {
    let tap: () -> Void
    let hold: (Bool) -> Void
    @State private var down = false
    @State private var holding = false
    @State private var wait: Task<Void, Never>?

    func body(content: Content) -> some View {
        content.gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { _ in
                    guard !down else { return }
                    down = true
                    wait = Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(300))
                        guard !Task.isCancelled, down else { return }
                        holding = true
                        hold(true)
                    }
                }
                .onEnded { _ in
                    wait?.cancel()
                    if holding { hold(false) } else { tap() }
                    down = false
                    holding = false
                })
    }
}

extension View {
    fileprivate func tapOrHold(tap: @escaping () -> Void, hold: @escaping (Bool) -> Void) -> some View {
        modifier(TapOrHold(tap: tap, hold: hold))
    }
}

/// The one control: off the call, Talk (a tap joins, a hold joins and asks);
/// on it, your microphone (a tap mutes or unmutes, a hold asks).
struct ChiefTalkButton: View {
    let control: Control
    let project: String
    @ObservedObject var call: ChiefCall
    var compact = false

    private var here: Bool { call.isOn && call.project == project }
    /// On a call in another project's staff room: this one waits.
    private var away: Bool { call.isOn && call.project != project }

    var body: some View {
        let icon = !here ? "phone.fill" : call.asking ? "waveform" : call.muted ? "mic.slash.fill" : "mic.fill"
        let words = !here ? "Talk" : call.asking ? "Listening…" : call.muted ? "Unmute" : "Mute"
        Group {
            if compact {
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .semibold))
                    .frame(width: 40, height: 40)
            } else {
                Label(words, systemImage: icon)
                    .font(Face.ui(15, "SemiBold"))
                    .padding(.horizontal, 14)
                    .frame(height: 40)
            }
        }
        .foregroundStyle(here && !call.muted || call.asking ? Palette.void : Palette.accent)
        .background(here && !call.muted || call.asking ? Palette.accent : Palette.raised, in: Capsule())
        .contentShape(Capsule())
        .opacity(away ? 0.4 : 1)
        .tapOrHold(
            tap: { if !away { Task { await call.press(control, project: project) } } },
            hold: { down in if !away { Task { await call.ask(down, control, project: project) } } })
        .accessibilityElement()
        .accessibilityLabel(here ? words : "Talk to your chief of staff")
        .accessibilityHint("Tap to \(here ? (call.muted ? "unmute" : "mute") : "join the call"). Hold to ask your chief of staff.")
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { Task { await call.press(control, project: project) } }
        .accessibilityIdentifier(compact ? "chief-talk-home" : "chief-talk")
    }
}

/// The call bar in the staff room: off the call, Talk; on it, who's on,
/// Mute, Hold to ask and Leave.
struct ChiefCallBar: View {
    let control: Control
    let project: String
    @ObservedObject var call: ChiefCall
    /// The staff room's guided session, once the room is known.
    var guide: GuidedSource?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if call.isOn, call.project == project {
                on
            } else {
                HStack(spacing: 10) {
                    ChiefTalkButton(control: control, project: project, call: call)
                    Text(offWords).font(Face.ui(12)).foregroundStyle(Palette.dim)
                }
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.surface)
        .accessibilityIdentifier("chief-call-bar")
    }

    private var offWords: String {
        if case .ended(let why) = call.phase, call.project == project { return why }
        if call.isOn { return call.roomID != nil ? "You're on a thread's call." : "You're on a call in another project." }
        return "Tap to talk to your chief of staff, or hold to ask."
    }

    private var on: some View {
        VStack(alignment: .leading, spacing: 0) {
            onCall
            if let guide { GuidedBar(guide, on: call.phase == .on) }
        }
    }

    private var onCall: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Circle().fill(call.phase == .on ? Palette.ok : Palette.warn).frame(width: 7, height: 7)
                Text(status).font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle)
            }
            if !call.people.isEmpty {
                Text(call.people.map(name).joined(separator: " · "))
                    .font(Face.ui(13)).foregroundStyle(Palette.fg).lineLimit(2)
                    .accessibilityIdentifier("chief-call-people")
            }
            if let joining = call.joining {
                Text(joining).font(Face.ui(12)).foregroundStyle(Palette.dim)
                    .accessibilityIdentifier("chief-call-joining")
            }
            if let chief = chiefWords {
                Text(chief).font(Face.ui(12)).foregroundStyle(Palette.warn)
            }
            if call.elsewhere {
                HStack(spacing: 8) {
                    Text("You're on the call on another device").font(Face.ui(12)).foregroundStyle(Palette.dim)
                    Button("Use this device") { call.setMuted(false) }
                        .font(Face.ui(12, "SemiBold"))
                        .accessibilityIdentifier("chief-call-use-here")
                }
            }
            if call.phase == .on { CallCardRow(control: control, since: call.since, id: "chief-call-card") }
            HStack(spacing: 10) {
                Button { call.setMuted(!call.muted) } label: {
                    Label(call.muted ? "Unmute" : "Mute", systemImage: call.muted ? "mic.slash.fill" : "mic.fill")
                        .font(Face.ui(14, "SemiBold"))
                        .padding(.horizontal, 12).frame(height: 40)
                        .background(Palette.raised, in: Capsule())
                }
                .buttonStyle(.plain)
                .disabled(call.phase != .on)
                .accessibilityIdentifier("chief-call-mute")
                Text(call.asking ? "Listening…" : "Hold to ask \(chiefName)")
                    .font(Face.ui(14, "SemiBold"))
                    .foregroundStyle(call.asking ? Palette.void : Palette.accent)
                    .frame(maxWidth: .infinity).frame(height: 40)
                    .background(call.asking ? Palette.accent : Palette.raised, in: Capsule())
                    .contentShape(Capsule())
                    .gesture(
                        DragGesture(minimumDistance: 0)
                            .onChanged { _ in if !call.asking { Task { await call.ask(true, control, project: project) } } }
                            .onEnded { _ in Task { await call.ask(false, control, project: project) } })
                    .accessibilityElement()
                    .accessibilityLabel("Hold to ask \(chiefName)")
                    .accessibilityAddTraits(.isButton)
                    .accessibilityIdentifier("chief-call-ask")
                Button(role: .destructive) { call.leave() } label: {
                    Label("Leave", systemImage: "phone.down.fill")
                        .font(Face.ui(14, "SemiBold"))
                        .padding(.horizontal, 12).frame(height: 40)
                        .background(Palette.danger.opacity(0.2), in: Capsule())
                }
                .buttonStyle(.plain)
                .foregroundStyle(Palette.danger)
                .accessibilityIdentifier("chief-call-leave")
            }
        }
    }

    private var status: String {
        switch call.phase {
        case .joining: "Joining the call…"
        case .reconnecting: "Reconnecting…"
        default: "On the call"
        }
    }

    private var chiefName: String { call.chief?.name ?? "Chief" }

    private var chiefWords: String? {
        if call.noChief { return "No chief of staff of yours can join this call." }
        if let cant = call.chief?.cant { return "\(chiefName) can't join: \(cant)" }
        return nil
    }

    private func name(_ p: CallPerson) -> String {
        let who = p.me ? "You" : p.name
        return p.muted ? "\(who) (muted)" : p.speaking ? "\(who) (speaking)" : who
    }
}

/// A thread's 📞 (Arugula #2228): joins its call, the web's, as the web's
/// 📞 does; on it, says so. Waits while you're on another call.
struct RoomCallButton: View {
    let control: Control
    let room: ChatRoom
    @ObservedObject var call: ChiefCall

    private var here: Bool { call.isOn && call.roomID == room.id }
    private var away: Bool { call.isOn && call.roomID != room.id }
    private var on: Int { room.call?.on ?? 0 }

    var body: some View {
        Button {
            Task { await call.join(room: room, control) }
        } label: {
            HStack(spacing: 3) {
                Image(systemName: here ? "phone.connection.fill" : "phone.fill")
                    .font(.system(size: 14, weight: .semibold))
                if !here, on > 0 {
                    Text("\(on)").font(Face.mono(11, "Bold"))
                }
            }
            .foregroundStyle(here || on > 0 ? Palette.ok : Palette.accent)
        }
        .disabled(here || away)
        .opacity(away ? 0.4 : 1)
        .accessibilityLabel(here ? "In the call" : away ? "You're on another call" : on > 0 ? "Join the call (\(on) in it)" : "Start a call")
        .accessibilityIdentifier("room-call")
    }
}

/// A thread's call bar, over its composer while you're on its call (or it
/// just ended there): who's on, Mute and Leave.
struct RoomCallBar: View {
    let room: ChatRoom
    @ObservedObject var call: ChiefCall
    /// The room's guided session.
    var guide: GuidedSource?
    /// For the card waiting on you (Arugula #2331); none: no card row.
    var control: Control?

    var body: some View {
        if call.roomID == room.id, call.isOn || ended != nil {
            VStack(alignment: .leading, spacing: 8) {
                if let ended {
                    HStack(spacing: 10) {
                        Text(ended).font(Face.ui(12)).foregroundStyle(Palette.dim)
                        Spacer()
                        Button("OK") { call.dismiss() }.font(Face.ui(12, "SemiBold"))
                            .accessibilityIdentifier("room-call-dismiss")
                    }
                } else {
                    on
                }
            }
            .padding(.horizontal)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Palette.surface)
            .accessibilityIdentifier("room-call-bar")
        }
    }

    private var ended: String? {
        if case .ended(let why) = call.phase { return why }
        return nil
    }

    private var on: some View {
        VStack(alignment: .leading, spacing: 0) {
            onCall
            if let guide { GuidedBar(guide, on: call.phase == .on) }
        }
    }

    private var onCall: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Circle().fill(call.phase == .on ? Palette.ok : Palette.warn).frame(width: 7, height: 7)
                Text(status).font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle)
            }
            if !call.people.isEmpty {
                Text(call.people.map(name).joined(separator: " · "))
                    .font(Face.ui(13)).foregroundStyle(Palette.fg).lineLimit(2)
                    .accessibilityIdentifier("room-call-people")
            }
            if call.elsewhere {
                HStack(spacing: 8) {
                    Text("You're on the call on another device").font(Face.ui(12)).foregroundStyle(Palette.dim)
                    Button("Use this device") { call.setMuted(false) }
                        .font(Face.ui(12, "SemiBold"))
                        .accessibilityIdentifier("room-call-use-here")
                }
            }
            if call.phase == .on, let control { CallCardRow(control: control, since: call.since, id: "room-call-card") }
            HStack(spacing: 10) {
                Button { call.setMuted(!call.muted) } label: {
                    Label(call.muted ? "Unmute" : "Mute", systemImage: call.muted ? "mic.slash.fill" : "mic.fill")
                        .font(Face.ui(14, "SemiBold"))
                        .padding(.horizontal, 12).frame(height: 40)
                        .background(Palette.raised, in: Capsule())
                }
                .buttonStyle(.plain)
                .disabled(call.phase != .on)
                .accessibilityIdentifier("room-call-mute")
                Spacer()
                Button(role: .destructive) { call.leave() } label: {
                    Label("Leave", systemImage: "phone.down.fill")
                        .font(Face.ui(14, "SemiBold"))
                        .padding(.horizontal, 12).frame(height: 40)
                        .background(Palette.danger.opacity(0.2), in: Capsule())
                }
                .buttonStyle(.plain)
                .foregroundStyle(Palette.danger)
                .accessibilityIdentifier("room-call-leave")
            }
        }
    }

    private var status: String {
        switch call.phase {
        case .joining: "Joining the call…"
        case .reconnecting: "Reconnecting…"
        default: "On the call"
        }
    }

    private func name(_ p: CallPerson) -> String {
        let who = p.me ? "You" : p.name
        return p.muted ? "\(who) (muted)" : p.speaking ? "\(who) (speaking)" : who
    }
}

/// The card waiting on you that was raised since you joined the call
/// (Arugula #2331), on its bar: its one line, how many more, and Approve
/// for an approval card, so the chief of staff on the call isn't left
/// waiting while you look for it in chat. Older ones are the Inbox's.
struct CallCardRow: View {
    let control: Control
    let since: Date
    let id: String
    @ObservedObject private var inbox = InboxModel.shared
    @State private var busy = false
    @State private var failed: String?

    /// A card raised this long before you joined still shows: it was
    /// raised as you joined.
    static let before: TimeInterval = 60
    static let kinds: Set<String> = ["approval", "todo", "board_ask"]

    /// The newest card for you raised since `since`, and how many more.
    static func waiting(_ items: [InboxModel.Item], since: Date) -> (item: InboxModel.Item, more: Int)? {
        let from = Int((since.timeIntervalSince1970 - before) * 1000)
        let mine = items
            .filter { kinds.contains($0.kind) && $0.counts && $0.waitsOn == nil && $0.done_at == nil && $0.since >= from }
            .sorted { $0.since > $1.since }
        guard let first = mine.first else { return nil }
        return (first, mine.count - 1)
    }

    var body: some View {
        if let w = Self.waiting(inbox.shown, since: since) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Text(w.more > 0 ? "Waiting on you: \(w.item.title) (+\(w.more) more)" : "Waiting on you: \(w.item.title)")
                        .font(Face.ui(12)).foregroundStyle(Palette.fg).lineLimit(2)
                        .accessibilityIdentifier(id)
                    Spacer(minLength: 0)
                    if approves(w.item) {
                        Button(busy ? "Approving…" : "Approve") { approve(w.item) }
                            .font(Face.ui(12, "SemiBold"))
                            .disabled(busy)
                            .accessibilityIdentifier("\(id)-approve")
                    }
                }
                if let failed {
                    Text("Couldn't answer it: \(failed)").font(Face.ui(12)).foregroundStyle(Palette.warn)
                }
            }
        }
    }

    private func approves(_ item: InboxModel.Item) -> Bool {
        item.kind == "approval" && item.answer?.via == "card" && (item.answer?.options ?? []).contains("Approve")
    }

    private func approve(_ item: InboxModel.Item) {
        busy = true
        failed = nil
        Task {
            do {
                try await inbox.answer(control, item: item.id, choice: "Approve")
            } catch {
                failed = describe(error)
            }
            busy = false
        }
    }
}

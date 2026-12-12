// A call's item in its room (Arugula #2251), as the web's call-item.tsx
// draws it (Arugula #2219): one message per call that Arugula writes, with
// no author, so it's drawn as the call and not as a message from anyone.
// While the call is on it says so, with who's on it now and Join; once it
// ended, how long it ran, who was on it and its summary. What the call
// posted (its transcript, hand-offs, summary) is in the item's thread.

import SwiftUI

/// A call's item in words, as the web's call-summary-words.ts says them.
enum CallItemSaid {
    /// Whether the item is of a call still on.
    static func on(_ c: ChatMessage.Call) -> Bool { c.ended_at == nil }

    /// How long the call ran: "under a minute", "14 min", "1 h 5 min".
    static func length(from start: Int, to end: Int) -> String {
        let min = Int((Double(max(0, end - start)) / 60_000).rounded())
        if min < 1 { return "under a minute" }
        if min < 60 { return "\(min) min" }
        return "\(min / 60) h" + (min % 60 > 0 ? " \(min % 60) min" : "")
    }

    /// The item's line after its mark: "Call · Ada, Sam and 2 more" while
    /// it's on, by who's on it now (the room's `now`; who was on it when the
    /// room has nobody); "Call · 14 min · Ada and Sam" once it ended, by
    /// everyone who was. Names as the room's strip says them (`who`).
    static func heading(_ c: ChatMessage.Call, now: ChatRoom.Call?) -> String {
        let was = ChatRoom.Call(people: c.people, characters: nil, names: c.people)
        let on = on(c)
        let shown = on && (now?.on ?? 0) > 0 ? now! : was
        let parts = on ? ["Call"] : ["Call", length(from: c.started_at, to: c.ended_at ?? c.started_at)]
        return (parts + [shown.on > 0 ? shown.who : ""]).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// Its mark and word: "◉ live", "✓ ended".
    static func mark(_ c: ChatMessage.Call) -> String { on(c) ? "◉ live" : "✓ ended" }

    /// Its thread's footer: "1 reply", "3 replies".
    static func replies(_ n: Int) -> String { "\(n) \(n == 1 ? "reply" : "replies")" }
}

/// A `call` message (Arugula #2251): a card in place of an author's avatar,
/// name and words. An ended call's card opens its thread; a live one's has
/// Join, which joins through `ChiefCall` as the room's 📞 does.
struct CallItemView: View {
    let control: Control
    /// The room as the list says it now: who's on its call.
    let room: ChatRoom
    @ObservedObject var live: LiveChat
    @ObservedObject var call: ChiefCall
    let message: ChatMessage
    /// Drawn at the head of its own thread: no link to it.
    var inThread = false

    private var item: ChatMessage.Call? { message.call }
    private var on: Bool { item.map(CallItemSaid.on) ?? false }
    private var here: Bool { call.isOn && call.roomID == room.id }

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: on ? "phone.fill" : "phone")
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(on ? Palette.ok : Palette.dim)
                .frame(width: 36, height: 36)
                .background(Palette.surface, in: RoundedRectangle(cornerRadius: 8))
            VStack(alignment: .leading, spacing: 6) {
                if on || inThread {
                    card
                } else {
                    NavigationLink { thread } label: { card }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("call-item-open")
                }
                if !inThread, let t = message.thread, t.replies > 0 {
                    NavigationLink { thread } label: {
                        HStack(spacing: 4) {
                            Text(CallItemSaid.replies(t.replies))
                            Image(systemName: "chevron.right").font(.system(size: 10, weight: .bold))
                        }
                        .font(Face.mono(12, "Bold"))
                        .foregroundStyle(Palette.accent)
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("call-item-replies")
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 16)
        .padding(.top, 10)
        .accessibilityIdentifier("call-item-\(message.seq)")
    }

    private var card: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let item {
                    Text(CallItemSaid.mark(item))
                        .font(Face.mono(11, "Bold"))
                        .foregroundStyle(on ? Palette.ok : Palette.dim)
                    Text(CallItemSaid.heading(item, now: room.call)).font(Face.ui(15, "Bold")).foregroundStyle(Palette.fg)
                } else {
                    // From a server that sent no `call`: its words.
                    Text(message.text).font(Face.ui(15, "Bold")).foregroundStyle(Palette.fg)
                }
                Text(Date(timeIntervalSince1970: Double(item?.ended_at ?? item?.started_at ?? message.at) / 1000)
                    .formatted(date: .omitted, time: .shortened))
                    .font(Face.mono(11)).foregroundStyle(Palette.dim)
            }
            if on, !here, room.call != nil {
                Button {
                    Task { await call.join(room: room, control) }
                } label: {
                    Text("Join").font(Face.mono(12, "Bold")).foregroundStyle(Palette.void)
                        .padding(.horizontal, 14).padding(.vertical, 6)
                        .background(call.isOn ? Palette.muted : Palette.ok, in: RoundedRectangle(cornerRadius: 8))
                }
                .buttonStyle(.plain)
                .disabled(call.isOn)
                .accessibilityLabel(call.isOn ? "You're on another call" : "Join the call")
                .accessibilityIdentifier("call-item-join")
            }
            if let s = message.summary, item?.summary != nil { summary(s) }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.surface, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(on ? Palette.ok.opacity(0.6) : Palette.raised, lineWidth: 1))
        .contentShape(Rectangle())
    }

    /// Its summary inside the card, as the web's: what was decided and what
    /// was left open. Its proposals are made on the web.
    @ViewBuilder private func summary(_ s: ChatMessage.Summary) -> some View {
        let decided = s.decisions ?? [], open = s.questions ?? []
        if !decided.isEmpty { points("Decided", decided) }
        if !open.isEmpty { points("Open questions", open) }
        if decided.isEmpty, open.isEmpty, (s.proposals ?? []).isEmpty {
            Text("Nothing was decided or left open.").font(Face.ui(13)).foregroundStyle(Palette.dim)
        }
    }

    private func points(_ title: String, _ list: [ChatMessage.Summary.Point]) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(Face.ui(13, "Bold")).foregroundStyle(Palette.fg)
            ForEach(Array(list.enumerated()), id: \.offset) { _, p in
                Text("• \(p.text)").font(Face.ui(13)).foregroundStyle(Palette.subtle)
            }
        }
    }

    /// The call's thread: its transcript, hand-offs and summary.
    private var thread: some View {
        ChatRoomView(control: control, room: room, live: live, title: "Call", thread: message.seq)
    }
}

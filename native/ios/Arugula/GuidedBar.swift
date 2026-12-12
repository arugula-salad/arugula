// A guided session in the call bar (Arugula #2256, the web's guided-pane.tsx
// of #2241): under who's on the call, the session's step (its id and what
// to do), one clock, Back and Next. A tap on the step opens the rest: what
// you should see, what's a snag, its time against its budget, a note, and
// Passed, Snag and Skip for now; every step with its mark, skipped ones
// marked ↷ and offered again at the end; End session. Everyone on the call
// sees the same step: a tap here moves it on the desktop, and a click there
// (or the talker's step word) moves it here. One that ends while you're on
// the call leaves "Session ended" and its tally. Starting one stays on the
// desktop and the web. What it reads and sends is ./GuidedRead.swift.

import SwiftUI

/// What a call bar needs for its room's guided session: the chat stream,
/// and the store it reads with (control's, or a fixture's).
struct GuidedSource {
    let live: LiveChat
    let make: @MainActor () -> GuidedWatch

    init(live: LiveChat, room: String, control: Control) {
        self.live = live
        make = { GuidedWatch(room: room, call: GuidedWatch.control(control)) }
    }

    init(live: LiveChat, make: @escaping @MainActor () -> GuidedWatch) {
        self.live = live
        self.make = make
    }
}

struct GuidedBar: View {
    @ObservedObject var live: LiveChat
    /// On the call, and it's up: moves are offered.
    let on: Bool
    @StateObject private var watch: GuidedWatch
    /// The one seen running here, whose end the bar shows.
    @State private var seen: String?
    @State private var open = false
    @State private var note = ""
    @State private var failed: String?
    @State private var ending = false
    @Environment(\.scenePhase) private var phase

    init(_ source: GuidedSource, on: Bool) {
        _live = ObservedObject(wrappedValue: source.live)
        self.on = on
        _watch = StateObject(wrappedValue: source.make())
    }

    private var room: String { watch.room }
    /// Why the last move or read failed, if one did.
    private var trouble: String? { failed ?? (watch.error.isEmpty ? nil : watch.error) }
    private var runningID: String? { watch.session?.running == true ? watch.session?.id : nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Something to hang the watching on while nothing shows.
            Color.clear.frame(height: 0)
            if watch.supported, let s = watch.session {
                if s.running {
                    running(s)
                } else if seen == s.id {
                    ended(s)
                }
            }
        }
        .task { await watch.read(.room) }
        .onAppear { live.keep(room, true) }
        .onDisappear { live.keep(room, false) }
        .onChange(of: live.guided[room]) { _, ping in
            if let ping { Task { await watch.heard(id: ping.id, rev: ping.rev) } }
        }
        // A new stream may have missed a move; so may a phone that was locked.
        .onChange(of: live.epoch) { _, _ in Task { await watch.read(.room) } }
        .onChange(of: phase) { _, p in if p == .active { Task { await watch.read(.room) } } }
        .onChange(of: runningID, initial: true) { _, id in if let id { seen = id } }
    }

    // MARK: Running

    private func running(_ s: GuidedSession) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Divider().overlay(Palette.raised).padding(.top, 8)
            HStack(spacing: 8) {
                Text(s.title).font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle).lineLimit(1)
                Spacer()
                TimelineView(.periodic(from: .now, by: 1)) { t in
                    Text(GuidedWords.clock(GuidedWords.clockOf(s, now: ms(t.date))))
                        .font(Face.mono(13, "Bold")).foregroundStyle(Palette.fg).monospacedDigit()
                }
                .accessibilityLabel("Session clock")
                .accessibilityIdentifier("guided-clock")
            }
            Button { open.toggle() } label: {
                HStack(alignment: .top, spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(placeWords(s)).font(Face.mono(11)).foregroundStyle(Palette.dim)
                        if let step = s.step {
                            Text(GuidedWords.plain(step.title)).font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg)
                                .lineLimit(open ? nil : 2).multilineTextAlignment(.leading)
                        }
                    }
                    Spacer(minLength: 0)
                    Image(systemName: open ? "chevron.up" : "chevron.down")
                        .font(.system(size: 13, weight: .semibold)).foregroundStyle(Palette.dim)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint(open ? "Hides the steps" : "Shows the step and every step's mark")
            .accessibilityIdentifier("guided-step")
            HStack(spacing: 10) {
                pill("Back", "chevron.left", id: "guided-back") { move(.back(from: s.current)) }
                    .disabled(!on || s.first || s.current == nil)
                pill("Next", "chevron.right", primary: true, id: "guided-next") { move(.next(from: s.current)) }
                    .disabled(!on || s.current == nil)
                Spacer()
            }
            if let why = trouble {
                HStack(spacing: 8) {
                    Text(why).font(Face.ui(12)).foregroundStyle(Palette.danger)
                    if failed != nil {
                        Button("OK") { failed = nil }.font(Face.ui(12, "SemiBold"))
                    }
                }
                .accessibilityIdentifier("guided-failed")
            }
            if open {
                ScrollView { details(s) }
                    .frame(maxHeight: 320)
                    .scrollBounceBehavior(.basedOnSize)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("guided-bar")
    }

    /// "Step 2 of 12 · a2", or "Past the last step".
    private func placeWords(_ s: GuidedSession) -> String {
        guard let step = s.step else { return GuidedWords.place(s) }
        let mark = step.state == .open ? "" : " · \(step.state.mark) \(step.state.word)"
        return "\(GuidedWords.place(s)) · \(step.id)\(mark)"
    }

    @ViewBuilder private func details(_ s: GuidedSession) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            if let step = s.step {
                if !step.see.isEmpty { said("You should see", step.see) }
                if !step.snagIf.isEmpty { said("Snag if", step.snagIf) }
                TimelineView(.periodic(from: .now, by: 1)) { t in
                    let b = GuidedWords.budget(step, onStep: GuidedWords.onStep(s, now: ms(t.date)))
                    Text(b.words).font(Face.mono(11)).foregroundStyle(b.over ? Palette.warn : Palette.dim)
                }
                TextField("Note: goes with Passed or Snag", text: $note, axis: .vertical)
                    .lineLimit(1...4)
                    .font(Face.ui(15))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .background(Palette.bg, in: RoundedRectangle(cornerRadius: 10))
                    .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Palette.raised, lineWidth: 1))
                    .disabled(!on)
                    .accessibilityIdentifier("guided-note")
                HStack(spacing: 8) {
                    pill("Passed", "checkmark", primary: true, id: "guided-pass") { mark(step, .passed) }
                    pill("Snag", "xmark", id: "guided-snag") { mark(step, .snagged) }
                    pill("Skip for now", "arrow.uturn.right", id: "guided-skip") { mark(step, .skipped) }
                }
                .disabled(!on)
                if !note.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Button("Add note only") {
                        let was = note
                        move(.note(step: step.id, text: was)) { if note == was { note = "" } }
                    }
                    .font(Face.ui(13, "SemiBold"))
                    .disabled(!on)
                    .accessibilityIdentifier("guided-add-note")
                }
            }
            if GuidedWords.atEnd(s) { left(s) }
            steps(s)
            HStack {
                Text(GuidedWords.tally(s.steps)).font(Face.mono(11)).foregroundStyle(Palette.dim)
                    .accessibilityIdentifier("guided-tally")
                Spacer()
                Button("End session", role: .destructive) { ending = true }
                    .font(Face.ui(13, "SemiBold"))
                    .disabled(!on)
                    .accessibilityIdentifier("guided-end")
            }
            .confirmationDialog("End this guided session for everyone on the call?", isPresented: $ending, titleVisibility: .visible) {
                Button("End session", role: .destructive) { move(.end) }
            }
        }
        .padding(.bottom, 4)
    }

    private func said(_ head: String, _ md: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(head).font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle)
            Text(ChatText.inline(md)).font(Face.ui(14)).foregroundStyle(Palette.fg)
        }
    }

    /// At the end: the skipped steps and those not run, to go back to.
    @ViewBuilder private func left(_ s: GuidedSession) -> some View {
        let left = GuidedWords.stillToRun(s)
        VStack(alignment: .leading, spacing: 6) {
            Text(left.isEmpty ? "Every step has run" : "Still to run").font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle)
            if left.isEmpty {
                Text("\(GuidedWords.tally(s.steps)). End the session for its summary.").font(Face.ui(13)).foregroundStyle(Palette.dim)
            } else {
                ForEach(left) { x in
                    Button { move(.go(step: x.id)) } label: {
                        Text("\(x.state.mark) \(x.id) · \(x.state == .skipped ? "skipped" : "not run") · \(GuidedWords.plain(x.title))")
                            .font(Face.ui(14)).lineLimit(1)
                            .padding(.horizontal, 12).frame(height: 36)
                            .background(Palette.raised, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(Palette.accent)
                    .disabled(!on || x.id == s.current)
                    .accessibilityIdentifier("guided-again-\(x.id)")
                }
            }
        }
    }

    /// Every step with its mark and word; a tap goes to it.
    private func steps(_ s: GuidedSession) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(s.steps) { x in
                let cur = x.id == s.current
                Button { if !cur { move(.go(step: x.id)) } } label: {
                    HStack(spacing: 8) {
                        Text(x.state.mark).font(Face.mono(13)).foregroundStyle(color(x.state)).frame(width: 16)
                        Text(x.id).font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle)
                        Text(GuidedWords.plain(x.title)).font(Face.ui(14)).foregroundStyle(Palette.fg).lineLimit(1)
                        Spacer(minLength: 4)
                        Text(x.state.word).font(Face.mono(11)).foregroundStyle(Palette.dim)
                    }
                    .padding(.horizontal, 8).padding(.vertical, 6)
                    .background(cur ? Palette.raised : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!on)
                .accessibilityLabel("\(x.id): \(GuidedWords.plain(x.title)), \(x.state.word)\(cur ? ", current" : "")")
                .accessibilityIdentifier("guided-go-\(x.id)")
            }
        }
    }

    private func color(_ st: StepState) -> Color {
        switch st {
        case .open: Palette.muted
        case .passed: Palette.ok
        case .snagged: Palette.danger
        case .skipped: Palette.warn
        }
    }

    // MARK: Ended

    private func ended(_ s: GuidedSession) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Divider().overlay(Palette.raised).padding(.top, 8)
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(s.title).font(Face.mono(11, "Bold")).foregroundStyle(Palette.subtle).lineLimit(1)
                    Text(GuidedWords.ended(s)).font(Face.ui(13)).foregroundStyle(Palette.fg)
                }
                Spacer()
                Button("OK") { seen = nil }.font(Face.ui(12, "SemiBold"))
                    .accessibilityIdentifier("guided-ended-ok")
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("guided-ended")
    }

    // MARK: Moves

    private func move(_ op: GuidedOp, then: (() -> Void)? = nil) {
        failed = nil
        Task {
            do {
                try await watch.move(op)
                then?()
            } catch {
                failed = describe(error)
            }
        }
    }

    /// Passed, Snag or Skip with the note; sent, the note clears unless more
    /// was typed while it went.
    private func mark(_ step: GuidedStep, _ state: StepState) {
        let was = note
        move(.mark(step.id, state, note: was)) { if note == was { note = "" } }
    }

    private func pill(_ words: String, _ icon: String, primary: Bool = false, id: String, _ run: @escaping () -> Void) -> some View {
        PillButton(words: words, icon: icon, primary: primary, run: run).accessibilityIdentifier(id)
    }

    private func ms(_ d: Date) -> Int { Int(d.timeIntervalSince1970 * 1000) }
}

/// A capsule button, as the call bar's Mute: filled when it's the main one,
/// dimmed when it can't be pressed.
private struct PillButton: View {
    let words: String
    let icon: String
    let primary: Bool
    let run: () -> Void
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        Button(action: run) {
            Label(words, systemImage: icon)
                .font(Face.ui(14, "SemiBold"))
                .padding(.horizontal, 12).frame(height: 40)
                .foregroundStyle(primary ? Palette.void : Palette.accent)
                .background(primary ? Palette.accent : Palette.raised, in: Capsule())
        }
        .buttonStyle(.plain)
        .opacity(enabled ? 1 : 0.4)
    }
}

extension GuidedWatch {
    /// Control's requests, as the store takes them: a refusal (control
    /// answered) as `GuidedRefused`, so a move isn't sent again.
    static func control(_ c: Control) -> Call {
        { method, path, body in
            do {
                return try await c.call(method, path, body: body)
            } catch let e as CoreError where e.status != nil {
                throw GuidedRefused(status: e.status ?? 0, words: e.error)
            }
        }
    }
}

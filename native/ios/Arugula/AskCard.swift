// An ask's link in a chat message, unfurled under it (Arugula #1583, the
// web's AskCard in web/src/shared/chat/previews.tsx): the row's ask as Needs
// you draws it, the question, who it's for and its row's issue, why (folded),
// and its options as buttons with the recommended one first and marked.
// Answered through its board (AskPreviewRead.swift), so the row, Needs you
// and the asking agent's wake-up follow; answered anywhere, it's the receipt.
// Its room reads it again when its board changes. Its board's name opens the
// board at the ask's row.

import SwiftUI

struct AskCardView: View {
    let control: Control
    let card: AskPreview
    /// Read the room's cards again: after an answer here.
    let again: () async -> Void
    @State private var busy: String?
    @State private var problem: String?
    @State private var why = false
    @State private var words = ""
    /// "Something else…" is open: words instead of an option (Arugula #2048).
    @State private var other = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Caps("Asked on \(card.board_title)")
                Spacer()
                Text(card.answered == nil ? "WAITING" : "ANSWERED").font(Face.mono(10, "Bold")).tracking(0.8)
                    .foregroundStyle(card.answered == nil ? Palette.warn : Palette.ok)
                    .accessibilityIdentifier("ask-state")
            }
            Text(card.ask.question).font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg)
            Text(card.line).font(Face.mono(12)).foregroundStyle(Palette.dim)
            if let w = card.ask.why, !w.isEmpty, card.answered == nil {
                Button(why ? "Hide why" : "Why") { why.toggle() }
                    .font(Face.mono(12, "Bold")).foregroundStyle(Palette.accent).buttonStyle(.plain)
                    .accessibilityIdentifier("ask-why")
                if why { Text(w).font(Face.ui(14)).foregroundStyle(Palette.subtle) }
            }
            if let receipt = card.receipt {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark").font(.system(size: 12, weight: .bold)).foregroundStyle(Palette.ok)
                    Text(receipt).font(Face.ui(14)).foregroundStyle(Palette.fg)
                    if let at = card.answeredAt {
                        Text(at.formatted(date: .omitted, time: .shortened)).font(Face.mono(11)).foregroundStyle(Palette.dim)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("ask-receipt")
            } else if card.answerable {
                if !card.options.isEmpty {
                    FlowRow(spacing: 6) {
                        ForEach(card.options, id: \.self) { o in
                            let recommended = o == card.ask.recommend
                            Button(recommended ? "\(o) · recommended" : o) { send(option: o) }
                                .buttonStyle(AnswerButton(primary: recommended))
                                .accessibilityIdentifier("ask-option-\(o)")
                        }
                        Button("Something else…") { other.toggle() }
                            .buttonStyle(AnswerButton(primary: other))
                            .accessibilityIdentifier("ask-other")
                    }
                }
                if card.options.isEmpty || other {
                    HStack(spacing: 6) {
                        TextField("Your answer", text: $words)
                            .font(Face.ui(14))
                            .padding(.horizontal, 10).padding(.vertical, 6)
                            .background(Palette.bg, in: RoundedRectangle(cornerRadius: 8))
                            .accessibilityIdentifier("ask-words")
                        Button(busy == nil ? "Send" : "Sending…") { send(text: words.trimmingCharacters(in: .whitespacesAndNewlines)) }
                            .buttonStyle(AnswerButton(primary: true))
                            .disabled(words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            } else {
                Text("Waiting for \(card.forWhom == "you" ? "your answer" : card.forWhom).").font(Face.ui(14)).foregroundStyle(Palette.dim)
            }
            Button { openRow() } label: {
                Label("on \(card.board_title)", systemImage: "square.grid.3x1.below.line.grid.1x2")
                    .font(Face.mono(12)).foregroundStyle(Palette.accent)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("ask-board")
            if let problem {
                Text(problem).font(Face.mono(11)).foregroundStyle(Palette.danger).lineLimit(3)
                    .accessibilityIdentifier("ask-problem")
            }
        }
        .disabled(busy != nil)
        .opacity(busy != nil ? 0.6 : 1)
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.surface, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Palette.raised, lineWidth: 1))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("ask-card-\(card.ask.id)")
    }

    private func send(option: String? = nil, text: String? = nil) {
        let r = card.answer(option: option, text: text)
        busy = option ?? text
        problem = nil
        Task {
            do {
                _ = try await control.call("POST", r.path, body: r.body)
                words = ""
                await again()
            } catch {
                problem = describe(error)
            }
            busy = nil
        }
    }

    /// The board at the ask's row: its card's Work level, else the board.
    private func openRow() {
        Task { await openAsk(control, URL(string: card.url)) }
    }
}

/// Open an ask's link in the app: the Overview zooms to the board at its
/// row (its card), or the board when the row can't be read. False when it
/// isn't an ask's link.
@MainActor
@discardableResult
func openAsk(_ control: Control, _ url: URL?) async -> Bool {
    guard let url, let link = AskLink(url: url) else { return false }
    let row = (try? await control.get("/api/boards/\(link.board)", as: AskRows.self))?.row(of: link.ask)
    ZoomCenter.shared.route = ZoomRoute(project: link.project, zoom: row.map { .card(board: link.board, row: $0) } ?? .board(link.board))
    return true
}

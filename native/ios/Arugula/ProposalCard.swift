// An agent's approval card (`ask_approval`, Arugula #1278, #1513) in a chat
// room: the message `ask:prp_…` read as its card, as the web's ProposalCard
// (web/src/shared/chat/ask-card.tsx) draws it. Open and the reader's, it has
// Approve and Deny, plain buttons with neither one prominent (an approval
// starts work, Arugula #1593), sent as `POST /api/chat/rooms/{room}/asks/{seq}`
// `{choice}`, the route the web uses. Otherwise it says its state at a glance:
// waiting, approved, denied, failed or withdrawn. A start's prompt comes after
// its Why, folded until it's asked for, then in a box that scrolls. A card this app can't read
// (or a to-do's, answered from Needs you) says so and links to the web page
// where it can be answered.

import SwiftUI

struct ProposalCardView: View {
    let control: Control
    let room: ChatRoom
    let message: ChatMessage
    @State private var read: ProposalRead?
    @State private var busy: String?
    @State private var problem: String?
    @State private var fold = PromptFold.folded
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let p = read?.proposal {
                head(p)
                if let issue = p.issue {
                    Text(verbatim: "#\(issue.number) \(issue.title)").font(Face.ui(15, "SemiBold")).foregroundStyle(Palette.fg)
                        .accessibilityIdentifier("proposal-issue")
                }
                if let repo = p.repo { Text(verbatim: "in \(repo)").font(Face.mono(12)).foregroundStyle(Palette.dim) }
                if let run = p.run {
                    ForEach(Array(run.lines.enumerated()), id: \.offset) { i, l in
                        Text(verbatim: l.text)
                            .font(i == 0 ? Face.ui(15, "SemiBold") : Face.ui(14))
                            .foregroundStyle(l.tone == .bad ? Palette.danger : l.tone == .dim ? Palette.dim : Palette.fg)
                            .accessibilityIdentifier(i == 0 ? "proposal-board" : "proposal-run-line")
                    }
                }
                if let why = p.why, !why.isEmpty {
                    (Text("Why: ").foregroundStyle(Palette.dim) + Text(why)).font(Face.ui(14)).foregroundStyle(Palette.fg)
                        .accessibilityIdentifier("proposal-why")
                }
                // A start's prompt, after its Why and folded until it's asked for (Arugula #1885).
                if let prompt = p.shownPrompt {
                    if fold == .capped {
                        ScrollView { ChatText(text: prompt).padding(8) }
                            .frame(maxHeight: CGFloat(PromptFold.cap) * 21 + 16)
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Palette.raised, lineWidth: 1))
                            .accessibilityIdentifier("proposal-prompt")
                    } else if fold == .all {
                        ChatText(text: prompt).padding(8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Palette.raised, lineWidth: 1))
                            .accessibilityIdentifier("proposal-prompt")
                    }
                    Button(fold.label) { fold = fold.next(prompt) }
                        .buttonStyle(AnswerButton())
                        .accessibilityIdentifier("proposal-prompt-fold")
                }
                if let line = p.noBrowser {
                    Text(line).font(Face.ui(14)).foregroundStyle(Palette.dim)
                        .accessibilityIdentifier("proposal-no-browser")
                }
                if p.word != "waiting" || !(read?.open ?? false) {
                    Text(p.line).font(Face.ui(14)).foregroundStyle(Palette.subtle)
                        .accessibilityIdentifier("proposal-line")
                } else if p.action == "todo" {
                    elsewhere("A to-do is answered from Needs you, or on the web.")
                } else if p.action == "dismiss_asks" {
                    elsewhere("Dismissing asks is answered from Needs you, or on the web, where it lists them.")
                } else if read?.mine == true {
                    FlowRow(spacing: 6) {
                        ForEach(["Approve", "Deny"], id: \.self) { c in
                            Button(busy == c ? (c == "Approve" ? "Starting…" : "Denying…") : c) { send(c) }
                                .buttonStyle(AnswerButton())
                                .accessibilityIdentifier("proposal-\(c.lowercased())")
                        }
                    }
                    .disabled(busy != nil)
                } else {
                    Text("Waiting for \(read?.asker_name ?? "its person").").font(Face.ui(14)).foregroundStyle(Palette.dim)
                }
            } else {
                Text(message.text).font(Face.ui(15)).foregroundStyle(Palette.fg)
                if problem != nil || read != nil {
                    elsewhere("This app can't show the card.")
                }
            }
            if let problem {
                Text(problem).font(Face.mono(11)).foregroundStyle(Palette.danger).lineLimit(3)
                    .accessibilityIdentifier("proposal-problem")
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Palette.surface, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Palette.raised, lineWidth: 1))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("proposal-card-\(message.seq)")
        // Again when the message changes: control rewrites its text as it's answered.
        .task(id: message.text) { await load() }
    }

    private func head(_ p: ProposalRead.Proposal) -> some View {
        HStack(spacing: 8) {
            Caps("Chief of staff · \(p.action == "close" ? "stop sessions" : p.action == "run_board" ? "lead a board" : p.action == "todo" ? "to do" : p.action == "dismiss_asks" ? "dismiss asks" : "start an agent")")
            Spacer()
            Text(p.word.uppercased()).font(Face.mono(10, "Bold")).tracking(0.8)
                .foregroundStyle(p.word == "waiting" ? Palette.warn : p.word == "approved" ? Palette.ok : p.word == "denied" || p.word == "failed" ? Palette.danger : Palette.dim)
                .accessibilityIdentifier("proposal-state")
        }
    }

    /// Where it can be answered instead: the web's page for it.
    @ViewBuilder
    private func elsewhere(_ why: String) -> some View {
        Text(why).font(Face.ui(14)).foregroundStyle(Palette.dim)
        if let page = cardPage(base: control.url, room: room.id, seq: message.seq, project: room.project) {
            Button("Answer it on the web") { openURL(page) }
                .buttonStyle(AnswerButton())
                .accessibilityIdentifier("proposal-web")
        }
    }

    private func path() -> String { "/api/chat/rooms/\(room.id)/asks/\(message.seq)" }

    private func load() async {
        do {
            read = try await control.get(path(), as: ProposalRead.self)
            problem = nil
        } catch is CancellationError {
        } catch {
            problem = describe(error)
        }
    }

    private func send(_ choice: String) {
        busy = choice
        problem = nil
        Task {
            do {
                _ = try await control.call("POST", path(), body: ["choice": choice])
                await load()
            } catch {
                problem = describe(error)
            }
            busy = nil
        }
    }
}

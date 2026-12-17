// An approval card's state in a word and a line (Arugula #1513), as the web
// says it (web/src/shared/chat/ask-card.tsx), and the page it links to when this
// app can't answer it. Compiled with Arugula/ProposalRead.swift by run.sh.

import Foundation

var failedProposal = 0
func checkProposal(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedProposal += 1 }
}

func proposal(_ state: String, by: String? = "Sam", outcome: String? = nil) throws -> ProposalRead.Proposal {
    let json: [String: Any?] = ["id": "prp_1", "action": "start", "state": state, "answered_by_name": by, "outcome": outcome, "why": "x"]
    let data = try JSONSerialization.data(withJSONObject: json.compactMapValues { $0 })
    return try JSONDecoder().decode(ProposalRead.Proposal.self, from: data)
}

func checkProposals() throws {
    let read = try JSONDecoder().decode(ProposalRead.self, from: Data(#"""
        {"room":"dm_cos","seq":2,"parent":null,"kind":"proposal","asker":"a","asker_name":"Sam","question":"","choices":["Approve","Deny"],
         "open":true,"mine":true,"session":null,"proposal":{"id":"prp_1","action":"start","by_session":"ses_1","issue":{"id":"iss_1","number":12,"title":"Fix it"},
         "repo":"acme/app","prompt":null,"sessions":[],"why":"w","state":"open","answered_by_name":null,"outcome":null,"started":null}}
        """#.utf8))
    checkProposal(read.open && read.mine && read.proposal?.issue?.number == 12, "a card as control sends it decodes")
    checkProposal(read.proposal?.word == "waiting", "open reads waiting")
    let approved = try proposal("approved", outcome: "Started a session on #12.")
    checkProposal(approved.word == "approved" && approved.line == "Sam approved: Started a session on #12.", "approved reads approved, with who and what it did")
    checkProposal(try proposal("denied").line == "Sam denied it.", "denied reads denied")
    checkProposal(try proposal("failed", outcome: "no box").line == "Sam approved it, and it failed: no box", "failed says why")
    for gone in ["cancelled", "withdrawn", "superseded"] {
        let p = try proposal(gone, by: nil)
        checkProposal(p.word == "withdrawn" && p.line == "Its agent withdrew it.", "\(gone) reads withdrawn, never approved")
    }
    try checkRunBoard()
    try checkPrompt()
    let open = try proposal("open"), done = try proposal("approved")
    checkProposal(open.noBrowser == ProposalRead.Proposal.noBrowserLine && done.noBrowser == nil, "an open start says its agent has no browser")
    checkProposal(cardPage(base: "https://c.example", room: "dm_cos", seq: 2, project: "t")?.absoluteString == "https://c.example/p/t/chat/dm_cos?msg=2", "a card links to its page on the web")
    checkProposal(cardPage(base: nil, room: "dm_cos", seq: 2, project: "t") == nil, "no link where control's address isn't known")
}

/// A run_board card names the board, its lead and the lead's machine (Arugula #1862), as the web's RunLines does.
func checkRunBoard() throws {
    let read = try JSONDecoder().decode(ProposalRead.self, from: Data(#"""
        {"room":"dm_cos","seq":3,"asker_name":"Sam","open":true,"mine":true,"proposal":{"id":"prp_2","action":"run_board","why":"w","state":"open",
         "answered_by_name":null,"outcome":null,"run":{"board":"brd_1","board_title":"Launch","lead_machine":{"id":"m1","name":"dust"},
         "machines":[{"id":"m1","name":"dust"},{"id":"m2","name":"ash"},{"id":"m3","name":"oak"}],"cap":3,"repo":"acme/app",
         "checkouts":[{"machine":"m1","repo":"acme/app"},{"machine":"m2"}]}}}
        """#.utf8))
    let lines = read.proposal?.run?.lines ?? []
    checkProposal(lines.map(\.text) == [
        "Lead Launch",
        "Lead: a new session on dust · in acme/app",
        "Issue agents on dust, ash, oak · up to 3 at once",
        "No clone of acme/app on ash: no issue agent starts there",
        "Couldn't ask oak for a clone of acme/app",
        "Until the board closes",
    ], "a run_board card names the board, the lead's machine, the agents' machines and the cap")
    checkProposal(lines[3].tone == .bad, "a machine with no clone reads bad")
    let run = try JSONDecoder().decode(ProposalRead.Run.self, from: Data(#"""
        {"board":"brd_1","board_title":"","lead_machine":{"id":"m1","name":"dust"},"session":"cos","replaces":"old on ash",
         "machines":[{"id":"m1","name":"dust"}],"cap":1,"lapse_days":7,"checkouts":[]}
        """#.utf8))
    checkProposal(run.lines.map(\.text) == [
        "Lead brd_1",
        "Lead: cos on dust",
        "Instead of old on ash, whose schedules move over",
        "Issue agents on dust · up to 1 at once",
        "For 7 days, or until the board closes",
    ], "a running session leads, replacing the old lead, for its days")
    let none = try JSONDecoder().decode(ProposalRead.Run.self, from: Data(#"""
        {"board":"b","board_title":"B","lead_machine":{"id":"m1","name":"dust"},"machines":[{"id":"m1","name":"dust"}],"cap":2,"lapse_days":1,
         "repo":"acme/app","checkouts":[{"machine":"m1","repo":null}]}
        """#.utf8))
    checkProposal(none.lines[1] == RunLine(text: "Lead: a new session on dust · no clone of acme/app there, so it won't start", tone: .bad), "no clone on the lead's machine says it won't start")
    checkProposal(none.lines.last?.text == "For 1 day, or until the board closes", "one day reads one day")
    let cloud = try JSONDecoder().decode(ProposalRead.Run.self, from: Data(#"""
        {"board":"b","board_title":"B","lead_machine":{"id":"m1","name":"dust"},"machines":[{"id":"m1","name":"dust"},{"id":"m9","name":"arugula-dev"}],
         "cap":2,"checkouts":[],"sends_prs":true}
        """#.utf8))
    checkProposal(cloud.lines.map(\.text) == [
        "Lead B",
        "Lead: a new session on dust",
        "Issue agents on dust, arugula-dev · up to 2 at once",
        "Issue agents on Cloud workspaces open their PRs as you, through your machines",
        "Until the board closes",
    ], "a card with a Cloud workspace says its agents open their PRs as you (Arugula #1869)")
}

/// A start's prompt (Arugula #1885): decoded, and folded at first, then capped
/// at about 12 lines when it's longer, then all of it, as Android's PromptFold.
func checkPrompt() throws {
    let long = "**Goal:** fix the installer.\n\n" + (1...20).map { "\($0). Read `crates/mux/src/pane.rs` and say what the **\($0)th** check covers, then move on." }.joined(separator: "\n")
    func start(_ prompt: Any) throws -> ProposalRead.Proposal {
        let json: [String: Any] = ["id": "prp_1", "action": "start", "state": "open", "why": "w", "prompt": prompt]
        return try JSONDecoder().decode(ProposalRead.Proposal.self, from: JSONSerialization.data(withJSONObject: json))
    }
    let decoded = try start(long), none = try start(NSNull()), blank = try start(" ")
    checkProposal(long.count > 1500 && decoded.shownPrompt == long, "a start's ~2k-character prompt decodes")
    checkProposal(none.shownPrompt == nil && blank.shownPrompt == nil, "no prompt, or an empty one, shows none")
    checkProposal(PromptFold.folded.label == "Show prompt", "a prompt is folded at first")
    let opened = PromptFold.folded.next(long)
    checkProposal(opened == .capped && opened.label == "Show all", "a long prompt opens capped, with Show all")
    checkProposal(opened.next(long) == .all && PromptFold.all.label == "Hide prompt" && PromptFold.all.next(long) == .folded, "Show all shows it all; Hide folds it")
    checkProposal(PromptFold.folded.next("Fix it with `just fix`.") == .all, "a short prompt opens whole")
    checkProposal(PromptFold.lines(String(repeating: "x", count: 81)) == 3, "a long line counts the lines it wraps to")
}

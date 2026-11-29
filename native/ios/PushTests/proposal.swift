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
    checkProposal(cardPage(base: "https://c.example", room: "dm_cos", seq: 2, project: "t")?.absoluteString == "https://c.example/p/t/chat/dm_cos?msg=2", "a card links to its page on the web")
    checkProposal(cardPage(base: nil, room: "dm_cos", seq: 2, project: "t") == nil, "no link where control's address isn't known")
}

// An ask's link unfurled in chat (Arugula #1583): control's `ask` preview read
// as the card draws it, the board's answer call it sends, and the link's row.
// The previews are as cloud's chat_previews_tests and the web's e2e
// (web/e2e/board-desk.spec.ts, #1581) have them. Compiled with
// Arugula/AskPreviewRead.swift by run.sh.

import Foundation

var failedAsk = 0
func checkAsk(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedAsk += 1 }
}

let openPreviews = #"""
{"previews":{"7":[
  {"kind":"web","url":"https://example.com","site":"example.com","title":"x","description":"","image":null},
  {"kind":"ask","url":"https://app.arugula.io/p/prj_1-arugula/boards/brd_9-launch/asks/ask_1","board":"brd_9","board_title":"Launch","issue":1448,
   "ask":{"id":"ask_1","who":"acc_sam","who_name":"Sam","question":"Ship it?","options":["No","Yes"],"recommend":"Yes","why":"it's green",
          "asked_by":"claude@dust","created_at":1795845007949,"mine":true,"can_answer":true,"raised":false,
          "link":"https://app.arugula.io/p/prj_1-arugula/boards/brd_9-launch/asks/ask_1"},
   "answered":null}],
 "8":[{"kind":"board","url":"https://app.arugula.io/p/prj_1/boards/brd_9","board":"brd_9","title":"Launch"}]},
 "web":true}
"""#

let answeredPreviews = #"""
{"previews":{"7":[
  {"kind":"ask","url":"https://app.arugula.io/p/prj_1/boards/brd_9/asks/ask_1","board":"brd_9","board_title":"Launch","issue":null,
   "ask":{"id":"ask_1","who":"acc_sam","who_name":"Sam","question":"Ship it?","options":["No","Yes"],"recommend":"Yes","why":null,
          "asked_by":"claude@dust","created_at":1795845007949,"mine":false,"can_answer":false},
   "answered":{"id":"ask_1","question":"Ship it?","answer":"Yes","asked_by":"claude@dust","answered_by":"sam","answered_at":1795846000000}}]},
 "web":true}
"""#

func checkAsks() throws {
    let open = try askPreviews(Data(openPreviews.utf8))
    checkAsk(open.keys.sorted() == [7] && open[7]?.count == 1, "only the ask cards are kept, by message; a web or a board card isn't one")
    guard let a = open[7]?.first else { return }
    checkAsk(a.board == "brd_9" && a.board_title == "Launch" && a.issue == 1448 && a.ask.why == "it's green", "an ask preview decodes as control sends it")
    checkAsk(a.options == ["Yes", "No"], "the recommended option comes first")
    checkAsk(a.answerable && a.receipt == nil, "open and the reader's: answerable")
    checkAsk(a.line == "for you · #1448 · asked by claude@dust", "it says who it's for, its row's issue and who asked")
    let pick = a.answer(option: "Yes")
    checkAsk(pick.path == "/api/boards/brd_9/asks/ask_1/answer" && pick.body["option"] as? String == "Yes" && pick.body["text"] == nil, "a pick answers through the board, as {option}")
    let words = a.answer(text: "Later")
    checkAsk(words.path == pick.path && words.body["text"] as? String == "Later" && words.body["option"] == nil, "words answer as {text}")

    let done = try askPreviews(Data(answeredPreviews.utf8))[7]?.first
    checkAsk(done?.answerable == false && done?.receipt == "Yes by sam", "answered: the receipt, and no buttons")
    checkAsk(done?.answeredAt == Date(timeIntervalSince1970: 1795846000), "with when")
    checkAsk(done?.line == "for Sam · asked by claude@dust", "for someone else, with no issue")

    checkAsk((try? askPreviews(Data(#"{"previews":{},"web":false}"#.utf8)))?.isEmpty == true, "no previews: none")

    let link = AskLink(url: URL(string: "https://app.arugula.io/p/prj_1-arugula/boards/brd_9-launch/asks/ask_1")!)
    checkAsk(link == AskLink(url: URL(string: "https://app.arugula.io/p/prj_1/boards/brd_9/asks/ask_1")!) && link?.project == "prj_1" && link?.board == "brd_9" && link?.ask == "ask_1", "an ask's link reads, slugs and all")
    checkAsk(AskLink(url: URL(string: "https://app.arugula.io/p/prj_1/boards/brd_9")!) == nil, "a board's link isn't an ask's")
    checkAsk(AskLink.mayBeIn("Sam, this one's yours: https://app.arugula.io/p/prj_1/boards/brd_9/asks/ask_1") && !AskLink.mayBeIn("see https://example.com"), "only messages that may hold one are asked about")

    let paths = askPreviewPaths(room: "ob_1", seqs: Array(1...51))
    checkAsk(paths.count == 2 && paths[1] == "/api/chat/rooms/ob_1/previews?seqs=51" && paths[0].hasSuffix("seqs=1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50"), "previews are asked for 50 messages at a time")

    let board = try JSONDecoder().decode(AskRows.self, from: Data(#"""
        {"board":{"title":"Launch"},"zones":[{"id":"next","title":"Next","rows":[{"id":"row_1","ask":{"id":"ask_2","question":"?"}}]},
         {"id":"done","title":"Done","rows":[{"id":"row_2","asked":[{"id":"ask_1","question":"Ship it?","answer":"Yes"}]}]}]}
        """#.utf8))
    checkAsk(board.row(of: "ask_2") == "row_1" && board.row(of: "ask_1") == "row_2" && board.row(of: "ask_3") == nil, "its row: open on it, or in its history once answered")
}

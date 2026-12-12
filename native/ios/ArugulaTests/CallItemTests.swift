// A call's item in a room (Arugula #2251): the wire's `via: "call"`
// message (Arugula #2219) read, and its line in the web's words.

import XCTest
@testable import Arugula

final class CallItemTests: XCTestCase {
    private func message(_ json: String) throws -> ChatMessage {
        try JSONDecoder().decode(ChatMessage.self, from: Data(json.utf8))
    }

    private func call(_ people: [String], from start: Int = 0, to end: Int? = nil) -> ChatMessage.Call {
        ChatMessage.Call(started_at: start, ended_at: end, people: people, summary: nil)
    }

    func testAnEndedCallsItemReadsWithItsSummaryAndThread() throws {
        let m = try message(#"""
        {"seq":7,"at":1000,"name":"","text":"📞 Call · 14 min · Ada, Bo","via":"call",
         "call":{"started_at":1000,"ended_at":841000,"people":["Ada","Bo"],"summary":12},
         "summary":{"from":8,"to":11,"started_at":1000,"ended_at":841000,"people":["Ada","Bo"],
                    "decisions":[{"text":"Ship it","at":5000}],"questions":[],"proposals":[{"id":"p1","kind":"issue","title":"x"}]},
         "thread":{"replies":5,"last":900000,"repliers":[],"following":false,"unread":0,"mentions":0}}
        """#)
        XCTAssertTrue(m.isCallItem)
        XCTAssertEqual(m.call, ChatMessage.Call(started_at: 1000, ended_at: 841000, people: ["Ada", "Bo"], summary: 12))
        XCTAssertEqual(m.summary?.decisions?.map(\.text), ["Ship it"])
        XCTAssertEqual(m.summary?.proposals?.count, 1)
        XCTAssertEqual(m.thread?.replies, 5)
        XCTAssertEqual(CallItemSaid.mark(m.call!), "✓ ended")
        XCTAssertEqual(CallItemSaid.heading(m.call!, now: nil), "Call · 14 min · Ada and Bo")
    }

    func testALiveCallsItemSaysWhosOnItNow() throws {
        let m = try message(#"{"seq":3,"at":1,"name":"","text":"📞 Call","via":"call","call":{"started_at":1,"people":["Ada"]}}"#)
        let now = ChatRoom.Call(people: ["a", "b", "c", "d"], characters: nil, names: ["Ada", "Sam", "Bo", "Cy"])
        XCTAssertEqual(CallItemSaid.mark(m.call!), "◉ live")
        XCTAssertEqual(CallItemSaid.heading(m.call!, now: now), "Call · Ada, Sam and 2 more")
        // The room's word says nobody yet: who was on it.
        XCTAssertEqual(CallItemSaid.heading(m.call!, now: ChatRoom.Call(people: [], characters: nil, names: nil)), "Call · Ada")
        XCTAssertNil(m.thread)
    }

    func testAnOrdinaryMessageIsNoCall() throws {
        let m = try message(#"{"seq":1,"at":1,"author":"acc_ada","name":"Ada","text":"hi"}"#)
        XCTAssertFalse(m.isCallItem)
        XCTAssertNil(m.call)
    }

    func testHowLongItRan() {
        XCTAssertEqual(CallItemSaid.length(from: 0, to: 20_000), "under a minute")
        XCTAssertEqual(CallItemSaid.length(from: 0, to: 14 * 60_000), "14 min")
        XCTAssertEqual(CallItemSaid.length(from: 0, to: 60 * 60_000), "1 h")
        XCTAssertEqual(CallItemSaid.length(from: 0, to: 65 * 60_000), "1 h 5 min")
        XCTAssertEqual(CallItemSaid.heading(call([], to: 120_000), now: nil), "Call · 2 min")
    }

    func testReplies() {
        XCTAssertEqual(CallItemSaid.replies(1), "1 reply")
        XCTAssertEqual(CallItemSaid.replies(6), "6 replies")
    }
}

// Which messages open their thread from the room (Arugula #2270): any with
// replies, an ordinary message as much as a call's item, but not the one
// at the head of the thread that's open.

import XCTest
@testable import Arugula

final class ThreadLinkTests: XCTestCase {
    private func message(_ json: String) throws -> ChatMessage {
        try JSONDecoder().decode(ChatMessage.self, from: Data(json.utf8))
    }

    func testAnOrdinaryMessageWithRepliesOpensItsThread() throws {
        let m = try message(#"""
        {"seq":4,"at":1,"author":"acc_dana","name":"Dana","text":"Which simulator?",
         "thread":{"replies":3,"last":9,"repliers":[],"following":false,"unread":0,"mentions":0}}
        """#)
        XCTAssertFalse(m.isCallItem)
        XCTAssertEqual(m.replies(shownIn: nil), 3)
        // In another message's thread it's a reply: still its own count.
        XCTAssertEqual(m.replies(shownIn: 1), 3)
        // At the head of its own thread: no link to where it is.
        XCTAssertNil(m.replies(shownIn: 4))
    }

    func testACallsItemOpensItsThreadTheSameWay() throws {
        let m = try message(#"""
        {"seq":7,"at":1,"name":"","text":"📞 Call","via":"call",
         "call":{"started_at":1,"ended_at":2,"people":["Ada"]},"thread":{"replies":5,"last":3}}
        """#)
        XCTAssertEqual(m.replies(shownIn: nil), 5)
        XCTAssertNil(m.replies(shownIn: 7))
    }

    func testNoRepliesNoLink() throws {
        XCTAssertNil(try message(#"{"seq":1,"at":1,"author":"a","name":"Ada","text":"hi"}"#).replies(shownIn: nil))
        XCTAssertNil(try message(#"{"seq":1,"at":1,"author":"a","name":"Ada","text":"hi","thread":{"replies":0,"last":1}}"#).replies(shownIn: nil))
    }
}

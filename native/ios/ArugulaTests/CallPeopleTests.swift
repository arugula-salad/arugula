// What the call says, read as the web's call-people.ts reads it (Arugula #2177).

import XCTest
@testable import Arugula

final class CallPeopleTests: XCTestCase {
    func testWhoseAJoinIsByItsMetadata() {
        XCTAssertEqual(Whose(identity: "x", metadata: #"{"kind":"account","id":"acc_1"}"#), Whose(id: "acc_1"))
        XCTAssertEqual(Whose(identity: "x", metadata: #"{"kind":"character","id":"chr_1","owner":"acc_1"}"#), Whose(id: "chr_1", agent: true))
        XCTAssertEqual(Whose(identity: "x", metadata: #"{"kind":"transcriber","id":"mac_1"}"#), Whose(id: "mac_1", transcriber: true))
        XCTAssertEqual(Whose(identity: "x", metadata: #"{"account":"acc_2"}"#), Whose(id: "acc_2"))
        XCTAssertEqual(Whose(identity: "x", metadata: "not json"), Whose(id: "x"))
        XCTAssertEqual(Whose(identity: "x", metadata: nil), Whose(id: "x"))
        XCTAssertEqual(Whose(identity: "x", metadata: #"{"kind":"account","id":""}"#), Whose(id: "x"))
    }

    func testPeopleAreGroupedYouFirstThenByName() {
        let joins = [
            CallJoin(identity: "z1", metadata: #"{"kind":"account","id":"zed"}"#, name: "Zed", muted: true),
            CallJoin(identity: "m1", metadata: #"{"kind":"account","id":"me"}"#, name: "", muted: true),
            CallJoin(identity: "m2", metadata: #"{"kind":"account","id":"me"}"#, name: "Aaron", me: true, muted: false, speaking: true),
            CallJoin(identity: "c1", metadata: #"{"kind":"character","id":"chr"}"#, name: "Chief"),
            CallJoin(identity: "t1", metadata: #"{"kind":"transcriber","id":"mac"}"#, name: "Transcript"),
        ]
        let people = CallPerson.of(joins)
        XCTAssertEqual(people.map(\.name), ["Aaron", "Chief", "Zed"])
        XCTAssertEqual(people[0].joins, 2)
        XCTAssertTrue(people[0].me)
        XCTAssertFalse(people[0].muted, "muted only when every join is")
        XCTAssertTrue(people[0].speaking)
        XCTAssertTrue(people[1].agent)
        XCTAssertTrue(people[2].muted)
    }

    func testMicClaimsReadAndRankAsTheWebs() {
        XCTAssertEqual(MicClaim(packet: Data(#"{"n":3}"#.utf8), from: "a"), MicClaim(n: 3, identity: "a"))
        XCTAssertNil(MicClaim(packet: Data(#"{"n":0}"#.utf8), from: "a"))
        XCTAssertNil(MicClaim(packet: Data(#"{"n":1.5}"#.utf8), from: "a"))
        XCTAssertNil(MicClaim(packet: Data(#"{"n":"2"}"#.utf8), from: "a"))
        XCTAssertNil(MicClaim(packet: Data(#"{"n":true}"#.utf8), from: "a"))
        XCTAssertNil(MicClaim(packet: Data("nope".utf8), from: "a"))

        XCTAssertTrue(MicClaim(n: 1, identity: "a").outranks(nil))
        XCTAssertTrue(MicClaim(n: 2, identity: "a").outranks(MicClaim(n: 1, identity: "z")))
        XCTAssertFalse(MicClaim(n: 1, identity: "z").outranks(MicClaim(n: 2, identity: "a")))
        XCTAssertTrue(MicClaim(n: 2, identity: "b").outranks(MicClaim(n: 2, identity: "a")), "a tie goes by identity")
        XCTAssertFalse(MicClaim(n: 2, identity: "a").outranks(MicClaim(n: 2, identity: "a")))
        XCTAssertEqual(String(decoding: MicClaim(n: 7, identity: "a").packet, as: UTF8.self), #"{"n":7}"#)
    }

    func testPushToAsksPackets() {
        XCTAssertEqual(String(decoding: CallTopic.pttPacket(true), as: UTF8.self), #"{"state":"down"}"#)
        XCTAssertEqual(String(decoding: CallTopic.pttPacket(false), as: UTF8.self), #"{"state":"up"}"#)
    }

    func testNoCallKitInChina() {
        XCTAssertTrue(CallRegion.callKit(storefront: "USA", region: "US"))
        XCTAssertTrue(CallRegion.callKit(storefront: nil, region: "GB"))
        XCTAssertTrue(CallRegion.callKit(storefront: nil, region: nil))
        XCTAssertFalse(CallRegion.callKit(storefront: "CHN", region: "US"))
        XCTAssertFalse(CallRegion.callKit(storefront: nil, region: "CN"))
        XCTAssertFalse(CallRegion.callKit(storefront: "USA", region: "CN"))
        XCTAssertTrue(CallRegion.callKit(storefront: "HKG", region: "HK"), "Hong Kong's store isn't China's")
    }

    /// A call's bar shows the newest card raised for you since you joined,
    /// and how many more (Arugula #2331).
    @MainActor
    func testTheCallBarShowsTheCardRaisedSinceYouJoined() throws {
        let joined = Date(timeIntervalSince1970: 1_000)
        let ms = 1_000_000
        func item(_ id: String, _ kind: String, _ since: Int, extra: String = "") throws -> InboxModel.Item {
            try JSONDecoder().decode(InboxModel.Item.self, from: Data("""
            {"id":"\(id)","kind":"\(kind)","group":"asks","counts":true,"title":"\(id)","subject":{"type":"card","id":"\(id)","url":""},"since":\(since)\(extra)}
            """.utf8))
        }
        let items = [
            try item("prp_old", "approval", ms - 600_000),
            try item("prp_joining", "approval", ms - 30_000),
            try item("prp_new", "approval", ms + 5_000),
            try item("todo_done", "todo", ms + 6_000, extra: #","done_at":1"#),
            try item("ask_aaron", "board_ask", ms + 7_000, extra: #","for":"acc_aaron""#),
            try item("pr_review", "review_requested", ms + 8_000),
        ]
        let w = try XCTUnwrap(CallCardRow.waiting(items, since: joined))
        XCTAssertEqual(w.item.id, "prp_new")
        XCTAssertEqual(w.more, 1, "one raised as you joined counts; an older one doesn't")
        XCTAssertNil(CallCardRow.waiting(Array(items.dropFirst(3)), since: joined), "done, someone else's, or not a card")
    }
}

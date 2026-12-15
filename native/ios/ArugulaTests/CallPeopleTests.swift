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
}

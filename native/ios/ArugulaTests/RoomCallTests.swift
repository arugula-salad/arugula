// A thread's call in the app (Arugula #2228): the web's call for a DM, a
// channel or an object's thread, joined by its room's ticket and held by
// the system as the chief of staff's is, with LiveKit and the system stood in
// for (./ChiefCallTests.swift's fakes).

import XCTest
@testable import Arugula

@MainActor
final class RoomCallTests: XCTestCase {
    var room: FakeRoom!
    var system: FakeSystem!
    var call: ChiefCall!
    var fetched: [String] = []

    static let ticket = CallTicket(url: "wss://lk.example", room: "lk_dm", token: "dm-tok", identity: "account:acc_me:bbbb", name: "Me", expires_at: 0, transcribed: false)

    override func setUp() async throws {
        room = FakeRoom()
        system = FakeSystem()
        let room = room!, system = system!
        call = ChiefCall(makeRoom: { _ in room }, makeSystem: { (system, true) })
        fetched = []
    }

    private func fetch(_ answer: Result<CallTicket, Error> = .success(ticket)) -> ChiefCall.RoomFetch {
        { id in
            self.fetched.append(id)
            return try answer.get()
        }
    }

    func testJoiningAThreadUsesItsRoomsTicketUnderTheSystem() async throws {
        ChiefCall.remember(project: "prj_kept")
        await call.join(room: "room_dm", title: "Dana", fetch: fetch())
        XCTAssertEqual(fetched, ["room_dm"])
        XCTAssertEqual(call.place, .room(id: "room_dm", title: "Dana"))
        XCTAssertEqual(call.roomID, "room_dm")
        XCTAssertNil(call.project)
        XCTAssertEqual(system.started.map(\.1), ["Dana"], "the lock screen names the thread")
        XCTAssertEqual(ChiefCall.lastProject, "prj_kept", "a thread's call isn't a staff room opened")

        await call.systemStarted(system.started[0].0)
        XCTAssertEqual(room.connected?.url, "wss://lk.example")
        XCTAssertEqual(room.connected?.token, "dm-tok")
        XCTAssertEqual(call.phase, .on)
        XCTAssertEqual(room.mic, [true])
        XCTAssertNil(call.chief)
        XCTAssertFalse(call.noChief, "no chief of staff is expected on a thread's call")
    }

    func testOneCallAtATime() async throws {
        await call.join(room: "room_dm", title: "Dana", fetch: fetch())
        await call.systemStarted(system.started[0].0)
        await call.join(room: "room_other", title: "# general", fetch: fetch())
        await call.press(project: "prj_1", fetch: { _ in XCTFail("no staff call while on a thread's"); throw Failed() })
        XCTAssertEqual(fetched, ["room_dm"])
        XCTAssertEqual(call.roomID, "room_dm")
        XCTAssertEqual(system.mutes, [], "a staff room's press waits; it doesn't mute another place's call")
    }

    func testTheActionButtonMutesAThreadsCall() async throws {
        await call.join(room: "room_dm", title: "Dana", fetch: fetch())
        let id = system.started[0].0
        await call.systemStarted(id)
        let pressed = await call.pressFromIntent(fetch: { _ in XCTFail("no staff call"); throw Failed() })
        XCTAssertEqual(pressed, .muting(true))
        await call.systemMuted(id, true)
        XCTAssertTrue(call.muted)
        XCTAssertEqual(room.mic, [true, false])
    }

    func testAFailedTicketEndsWithWhy() async throws {
        await call.join(room: "room_dm", title: "Dana", fetch: fetch(.failure(Failed())))
        XCTAssertEqual(call.phase, .ended("Couldn't start the call: no network"))
        XCTAssertEqual(call.roomID, "room_dm", "the thread's bar says why")
        XCTAssertTrue(system.started.isEmpty)
    }

    func testLeavingEndsThroughTheSystem() async throws {
        await call.join(room: "room_dm", title: "Dana", fetch: fetch())
        let id = system.started[0].0
        await call.systemStarted(id)
        call.leave()
        XCTAssertEqual(system.ends, 1)
        await call.systemEnded(id)
        XCTAssertEqual(call.phase, .idle)
        XCTAssertTrue(room.disconnected)
    }

    func testARoomSaysWhetherItHasACall() throws {
        let with = try JSONDecoder().decode(ChatRoom.self, from: Data(#"""
        {"id":"room_dm","kind":"dm","name":"","last":0,"unread":0,"mentions":0,"archived":false,"writable":true,"call":{"people":["acc_a"],"characters":["chr_1"],"names":["Ann","Chief"]}}
        """#.utf8))
        XCTAssertEqual(with.call?.on, 2)
        let without = try JSONDecoder().decode(ChatRoom.self, from: Data(#"""
        {"id":"room_dm","kind":"dm","name":"","last":0,"unread":0,"mentions":0,"archived":false,"writable":true}
        """#.utf8))
        XCTAssertNil(without.call)
    }
}

/// A room's call as the rooms list and the room's head say it (Arugula #2216).
final class RoomCallWordsTests: XCTestCase {
    private func room(_ call: String?) throws -> ChatRoom {
        let c = call.map { #","call":\#($0)"# } ?? ""
        return try JSONDecoder().decode(ChatRoom.self, from: Data(#"{"id":"room_dm","kind":"dm","name":"","last":0,"unread":0,"mentions":0,"archived":false,"writable":true\#(c)}"#.utf8))
    }

    /// The web's words (`onCallWho`, arugula#3552).
    func testWhosOnInWords() throws {
        typealias Call = ChatRoom.Call
        XCTAssertNil(try room(#"{"people":[]}"#).call?.onCall, "nobody on: no words")
        XCTAssertEqual(Call(people: ["a"], names: ["Ada"]).who, "Ada")
        XCTAssertEqual(Call(people: ["a"], characters: ["c"], names: ["Ada", "Chief"]).who, "Ada and Chief")
        XCTAssertEqual(Call(people: ["a", "b", "c"], names: ["Ada", "Sam", "Jo"]).who, "Ada, Sam and Jo")
        XCTAssertEqual(Call(people: ["a", "b", "c", "d"], names: ["Ada", "Sam", "Jo", "Lu"]).who, "Ada, Sam and 2 more")
        XCTAssertEqual(Call(people: ["a", "b"]).who, "2 people", "a server before names")
        XCTAssertEqual(Call(people: ["a"]).who, "1 person")
        XCTAssertEqual(Call(people: ["a", "b"], names: ["Ada", ""]).who, "Ada and 1 more")
        XCTAssertEqual(try room(#"{"people":["a","b"],"names":["Ada","Sam"]}"#).call?.onCall, "On a call: Ada and Sam")
    }

    /// A room whose call alone changed isn't the same room to a view, so its
    /// row and its head redraw; its hash stays its id's.
    func testARoomsCallChangingMakesItAnotherValue() throws {
        let before = try room(#"{"people":[]}"#)
        let after = try room(#"{"people":["a"],"names":["Ann"]}"#)
        XCTAssertNotEqual(before, after)
        XCTAssertEqual(before.hashValue, after.hashValue)
        XCTAssertEqual(before, try room(#"{"people":[]}"#))
    }
}

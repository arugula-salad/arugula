// The chief of staff's call (Arugula #2177), with LiveKit and the system
// stood in for: what a press, a hold, a mute, another device and a drop do.

import XCTest
@testable import Arugula

@MainActor
final class FakeRoom: CallRoom {
    weak var events: CallRoomEvents?
    var connected: (url: String, token: String)?
    var disconnected = false
    var mic: [Bool] = []
    var released = 0
    var sent: [(data: String, topic: String, to: [String])] = []
    var me: CallJoin? = CallJoin(identity: "account:acc_me:aaaa", metadata: #"{"kind":"account","id":"acc_me"}"#, name: "Me", me: true, joinedAt: Date(timeIntervalSince1970: 100))
    var others: [CallJoin] = []
    var failConnect: Error?

    func connect(url: String, token: String) async throws {
        if let failConnect { throw failConnect }
        connected = (url, token)
    }

    func disconnect() async { disconnected = true }
    func setMicrophone(_ on: Bool) async throws { mic.append(on) }
    func releaseMicrophone() async { released += 1 }

    func send(_ data: Data, topic: String, to identities: [String]) async throws {
        sent.append((String(decoding: data, as: UTF8.self), topic, identities))
    }
}

@MainActor
final class FakeSystem: CallSystem {
    weak var delegate: CallSystemDelegate?
    var started: [(UUID, String)] = []
    var connectedIDs: [UUID] = []
    var mutes: [Bool] = []
    var ends = 0
    var ended: [(UUID, Bool)] = []
    var refuse = false

    func start(id: UUID, title: String) async throws {
        if refuse { throw Failed() }
        started.append((id, title))
    }
    func connected(id: UUID) { connectedIDs.append(id) }
    func requestMuted(id _: UUID, _ muted: Bool) { mutes.append(muted) }
    func requestEnd(id _: UUID) { ends += 1 }
    func reportEnded(id: UUID, failed: Bool) { ended.append((id, failed)) }
}

struct Failed: LocalizedError {
    var errorDescription: String? { "no network" }
}

let transcriber = CallJoin(identity: "transcriber:mac:1111", metadata: #"{"kind":"transcriber","id":"mac","owner":"acc_me"}"#, name: "Transcript")
let chiefJoin = CallJoin(identity: "character:chr_1:2222", metadata: #"{"kind":"character","id":"chr_1","owner":"acc_me"}"#, name: "Chief")

func staffCall(chief: CallCharacter? = CallCharacter(key: "k1", name: "Chief", template: "cos", owner_name: "Me", mine: true, on: true, cant: nil)) -> StaffCall {
    let room = try! JSONDecoder().decode(ChatRoom.self, from: Data(#"""
    {"id":"room_staff","kind":"dm","name":"","last":0,"unread":0,"mentions":0,"archived":false,"writable":true,"project":"prj_1","staff":true}
    """#.utf8))
    let ticket = CallTicket(url: "wss://lk.example", room: "lk_room", token: "tok", identity: "account:acc_me:aaaa", name: "Me", expires_at: 0, transcribed: true)
    return StaffCall(room: room, ticket: ticket, chief: chief)
}

@MainActor
final class ChiefCallTests: XCTestCase {
    var room: FakeRoom!
    var system: FakeSystem!
    var call: ChiefCall!
    var fetched: [String] = []

    override func setUp() async throws {
        room = FakeRoom()
        system = FakeSystem()
        let room = room!, system = system!
        call = ChiefCall(makeRoom: { _ in room }, makeSystem: { (system, true) })
        fetched = []
    }

    private func fetch(_ answer: Result<StaffCall, Error> = .success(staffCall())) -> ChiefCall.Fetch {
        { project in
            self.fetched.append(project)
            return try answer.get()
        }
    }

    /// Joins, as the system would start it.
    private func joined() async throws -> UUID {
        await call.press(project: "prj_1", fetch: fetch())
        let id = try XCTUnwrap(system.started.first?.0)
        await call.systemStarted(id)
        return id
    }

    func testAPressOffTheCallJoinsTheStaffRoomsCall() async throws {
        await call.press(project: "prj_1", fetch: fetch())
        XCTAssertEqual(fetched, ["prj_1"])
        XCTAssertEqual(call.phase, .joining)
        XCTAssertEqual(system.started.map(\.1), ["Chief of staff"])
        XCTAssertNil(room.connected, "the room waits for the system's start")
        XCTAssertEqual(ChiefCall.lastProject, "prj_1")

        await call.systemStarted(system.started[0].0)
        XCTAssertEqual(room.connected?.url, "wss://lk.example")
        XCTAssertEqual(room.connected?.token, "tok")
        XCTAssertEqual(call.phase, .on)
        XCTAssertEqual(system.connectedIDs, [system.started[0].0])
        XCTAssertEqual(room.mic, [true])
        XCTAssertFalse(call.muted)
        XCTAssertEqual(call.chief?.name, "Chief")
        XCTAssertFalse(call.noChief)
        XCTAssertEqual(call.people.map(\.name), ["Me"])
    }

    func testAPressOnTheCallMutesThenUnmutes() async throws {
        let id = try await joined()
        await call.press(project: "prj_1", fetch: fetch())
        XCTAssertEqual(system.mutes, [true])
        await call.systemMuted(id, true)
        XCTAssertTrue(call.muted)
        XCTAssertEqual(room.mic, [true, false])

        await call.press(project: "prj_1", fetch: fetch())
        XCTAssertEqual(system.mutes, [true, false])
        await call.systemMuted(id, false)
        XCTAssertFalse(call.muted)
        XCTAssertEqual(room.mic, [true, false, true])
        XCTAssertEqual(fetched, ["prj_1"], "a press on the call asks control nothing")
    }

    func testTheLockScreensMuteIsTheSame() async throws {
        let id = try await joined()
        await call.systemMuted(id, true)
        XCTAssertTrue(call.muted)
        await call.systemMuted(UUID(), false)
        XCTAssertTrue(call.muted, "another call's mute is nothing to this one")
    }

    func testHoldToAskTellsTheWorkerAndUnmutesWhileHeld() async throws {
        room.others = [transcriber, chiefJoin]
        let id = try await joined()
        await call.systemMuted(id, true)

        await call.ask(true, project: "prj_1", fetch: fetch())
        XCTAssertTrue(call.asking)
        XCTAssertEqual(system.mutes, [false], "held while muted, it unmutes")
        XCTAssertEqual(room.sent.map(\.topic), ["ptt"])
        XCTAssertEqual(room.sent.last?.data, #"{"state":"down"}"#)
        XCTAssertEqual(room.sent.last?.to, ["transcriber:mac:1111"], "only to the worker")
        await call.systemMuted(id, false)

        await call.ask(false, project: "prj_1", fetch: fetch())
        XCTAssertFalse(call.asking)
        XCTAssertEqual(system.mutes, [false, true], "let go, it mutes again")
        XCTAssertEqual(room.sent.last?.data, #"{"state":"up"}"#)
    }

    func testHoldToAskUnmutedLeavesTheMicAlone() async throws {
        room.others = [transcriber]
        _ = try await joined()
        await call.ask(true, project: "prj_1", fetch: fetch())
        await call.ask(false, project: "prj_1", fetch: fetch())
        XCTAssertEqual(system.mutes, [])
        XCTAssertEqual(room.sent.map(\.data), [#"{"state":"down"}"#, #"{"state":"up"}"#])
    }

    func testHoldingOffTheCallJoinsThenAsks() async throws {
        room.others = [transcriber]
        await call.ask(true, project: "prj_1", fetch: fetch())
        XCTAssertEqual(call.phase, .joining)
        XCTAssertTrue(room.sent.isEmpty)
        await call.systemStarted(system.started[0].0)
        XCTAssertTrue(call.asking)
        XCTAssertEqual(room.sent.map(\.data), [#"{"state":"down"}"#])
    }

    func testLettingGoBeforeTheCallIsUpDoesntAsk() async throws {
        room.others = [transcriber]
        await call.ask(true, project: "prj_1", fetch: fetch())
        await call.ask(false, project: "prj_1", fetch: fetch())
        await call.systemStarted(system.started[0].0)
        XCTAssertFalse(call.asking)
        XCTAssertTrue(room.sent.isEmpty)
    }

    func testANewerJoinOfYoursTakesTheMic() async throws {
        let id = try await joined()
        let laptop = CallJoin(identity: "account:acc_me:bbbb", metadata: #"{"kind":"account","id":"acc_me"}"#, name: "Me", joinedAt: Date(timeIntervalSince1970: 200))
        room.others = [laptop]
        call.joinArrived(laptop)
        try await eventually { self.call.elsewhere }
        XCTAssertEqual(room.released, 1)
        XCTAssertTrue(call.muted)

        // Use this device: unmuting here takes it back, with a claim to the laptop.
        call.setMuted(false)
        XCTAssertEqual(system.mutes, [false])
        await call.systemMuted(id, false)
        XCTAssertFalse(call.elsewhere)
        XCTAssertFalse(call.muted)
        XCTAssertEqual(room.sent.last?.topic, "call.mic")
        XCTAssertEqual(room.sent.last?.data, #"{"n":2}"#)
        XCTAssertEqual(room.sent.last?.to, ["account:acc_me:bbbb"])
    }

    func testAnOlderJoinOrAnotherPersonsDoesntTakeIt() async throws {
        _ = try await joined()
        let older = CallJoin(identity: "account:acc_me:cccc", metadata: #"{"kind":"account","id":"acc_me"}"#, name: "Me", joinedAt: Date(timeIntervalSince1970: 50))
        let jake = CallJoin(identity: "account:acc_jake:dddd", metadata: #"{"kind":"account","id":"acc_jake"}"#, name: "Jake", joinedAt: Date(timeIntervalSince1970: 300))
        room.others = [older, jake, chiefJoin, transcriber]
        call.joinArrived(older)
        call.joinArrived(jake)
        call.joinArrived(chiefJoin)
        call.joinArrived(transcriber)
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertFalse(call.elsewhere)
        XCTAssertEqual(room.released, 0)
        XCTAssertEqual(call.people.map(\.name), ["Me", "Chief", "Jake"], "you first, the worker left out")
        XCTAssertEqual(call.people.first?.joins, 2)
    }

    func testAClaimThatOutranksYieldsAndOneThatDoesntIsIgnored() async throws {
        _ = try await joined()
        let laptop = CallJoin(identity: "account:acc_me:bbbb", metadata: #"{"kind":"account","id":"acc_me"}"#, name: "Me")
        let jake = CallJoin(identity: "account:acc_jake:dddd", metadata: #"{"kind":"account","id":"acc_jake"}"#, name: "Jake")
        room.others = [laptop, jake]
        // This join claimed n 1 as it joined; Jake's claims are nothing to it.
        call.received(Data(#"{"n":5}"#.utf8), topic: "call.mic", from: jake.identity)
        call.received(Data(#"{"n":1}"#.utf8), topic: "call.mic", from: "account:acc_me:0000")
        call.received(Data(#"{"n":2}"#.utf8), topic: "ptt", from: laptop.identity)
        try await Task.sleep(for: .milliseconds(50))
        XCTAssertFalse(call.elsewhere)

        call.received(Data(#"{"n":2}"#.utf8), topic: "call.mic", from: laptop.identity)
        try await eventually { self.call.elsewhere }
        XCTAssertEqual(room.released, 1)
    }

    func testLeaveEndsThroughTheSystem() async throws {
        let id = try await joined()
        call.leave()
        XCTAssertEqual(system.ends, 1)
        XCTAssertEqual(call.phase, .on, "until the system ends it")
        await call.systemEnded(id)
        XCTAssertEqual(call.phase, .idle)
        XCTAssertTrue(room.disconnected)
        XCTAssertTrue(system.ended.isEmpty, "you ended it: nothing to report")
    }

    func testYourChiefOfStaffHangingUpEndsItAsLeaveDoes() async throws {
        let id = try await joined()
        let jake = CallJoin(identity: "account:acc_jake:dddd", metadata: #"{"kind":"account","id":"acc_jake"}"#, name: "Jake")
        room.others = [jake, chiefJoin, transcriber]
        // Only a character's join ends it.
        call.received(Data("{}".utf8), topic: "call.end", from: jake.identity)
        call.received(Data("{}".utf8), topic: "call.end", from: transcriber.identity)
        call.received(Data("{}".utf8), topic: "call.end", from: "character:chr_9:gone")
        XCTAssertEqual(system.ends, 0)
        call.received(Data("{}".utf8), topic: "call.end", from: chiefJoin.identity)
        XCTAssertEqual(system.ends, 1)
        await call.systemEnded(id)
        XCTAssertEqual(call.phase, .idle)
        XCTAssertTrue(room.disconnected)
    }

    func testADropSaysWhyAndTellsTheSystem() async throws {
        let id = try await joined()
        call.dropped("The call ended.")
        XCTAssertEqual(call.phase, .ended("The call ended."))
        XCTAssertEqual(system.ended.first?.0, id)
        XCTAssertEqual(system.ended.first?.1, true)
        call.dismiss()
        XCTAssertEqual(call.phase, .idle)
    }

    func testReconnectingAndBack() async throws {
        _ = try await joined()
        call.reconnecting(true)
        XCTAssertEqual(call.phase, .reconnecting)
        XCTAssertTrue(call.isOn)
        call.reconnecting(false)
        XCTAssertEqual(call.phase, .on)
    }

    func testACallCallKitRefusesGoesOnWithoutIt() async throws {
        system.refuse = true
        let plain = FakeSystem()
        let room = room!, system = system!
        var madeWith: [Bool] = []
        call = ChiefCall(makeRoom: { madeWith.append($0); return room }, makeSystem: { (system, true) }, makePlain: { plain })
        await call.press(project: "prj_1", fetch: fetch())
        XCTAssertEqual(plain.started.count, 1)
        XCTAssertEqual(call.phase, .joining)
        await call.systemStarted(plain.started[0].0)
        XCTAssertEqual(call.phase, .on)
        XCTAssertEqual(madeWith, [false], "LiveKit sets up the audio itself")
        call.leave()
        XCTAssertEqual(plain.ends, 1)
    }

    func testControlRefusingSaysWhy() async throws {
        await call.press(project: "prj_1", fetch: fetch(.failure(Failed())))
        XCTAssertEqual(call.phase, .ended("Couldn't start the call: no network"))
        XCTAssertTrue(system.started.isEmpty)
    }

    func testARoomThatWontConnectEndsTheSystemsCall() async throws {
        room.failConnect = Failed()
        await call.press(project: "prj_1", fetch: fetch())
        let id = system.started[0].0
        await call.systemStarted(id)
        XCTAssertEqual(call.phase, .ended("Couldn't connect to the call: no network"))
        XCTAssertEqual(system.ended.first?.0, id)
    }

    func testNoChiefOfStaffOrOneThatCantJoin() async throws {
        await call.press(project: "prj_1", fetch: fetch(.success(staffCall(chief: nil))))
        XCTAssertTrue(call.noChief)
        call.leave()
        await call.systemEnded(system.started[0].0)

        let cant = CallCharacter(key: "k1", name: "Chief", template: "cos", owner_name: "Me", mine: true, on: false, cant: "its machine is offline")
        await call.press(project: "prj_1", fetch: fetch(.success(staffCall(chief: cant))))
        XCTAssertFalse(call.noChief)
        XCTAssertEqual(call.chief?.cant, "its machine is offline")
    }

    func testLeavingWhileControlIsAskedStartsNothing() async throws {
        var release: CheckedContinuation<Void, Never>?
        let slow: ChiefCall.Fetch = { _ in
            await withCheckedContinuation { release = $0 }
            return staffCall()
        }
        let joining = Task { await call.press(project: "prj_1", fetch: slow) }
        try await eventually { release != nil }
        call.leave()
        XCTAssertEqual(call.phase, .idle)
        release?.resume()
        await joining.value
        XCTAssertTrue(system.started.isEmpty)
        XCTAssertEqual(call.phase, .idle)
    }

    // MARK: Joining (Arugula #2304, the web's #2285)

    func testTheJoiningWordsAreTheWebs() {
        XCTAssertEqual(CallJoining.words("Chief", joined: false, reading: false, worker: false, slow: false), "Chief is joining…")
        XCTAssertEqual(CallJoining.words("Chief", joined: false, reading: false, worker: true, slow: false), "Chief is joining…")
        XCTAssertEqual(CallJoining.words("Chief", joined: false, reading: false, worker: false, slow: true), "Chief is joining: getting its machine ready…")
        XCTAssertEqual(CallJoining.words("Chief", joined: false, reading: false, worker: true, slow: true), "Chief is joining…", "the worker's in: its machine is ready")
        XCTAssertEqual(CallJoining.words("Ada", joined: true, reading: true, worker: true, slow: true), "Ada is reading its notes…")
        XCTAssertNil(CallJoining.words("Chief", joined: true, reading: false, worker: true, slow: false))
        XCTAssertEqual(CallJoining.slowAfter, .seconds(4))
    }

    func testReadingIsACharactersStage() {
        var talker = chiefJoin
        XCTAssertFalse(CallJoining.reading([talker, transcriber]))
        talker.attributes = ["stage": "reading"]
        XCTAssertTrue(CallJoining.reading([transcriber, talker]))
        talker.attributes = ["stage": ""]
        XCTAssertFalse(CallJoining.reading([talker]))
        var person = CallJoin(identity: "account:acc_2:3333", metadata: #"{"kind":"account","id":"acc_2"}"#, name: "Jo")
        person.attributes = ["stage": "reading"]
        XCTAssertFalse(CallJoining.reading([person]), "only a character reads its notes")
    }

    /// The call, with "getting its machine ready" after `slow`, joined with
    /// a chief of staff control asked on.
    private func joining(slow: Duration) async throws {
        let room = room!, system = system!
        call = ChiefCall(makeRoom: { _ in room }, makeSystem: { (system, true) }, joinSlow: slow)
        let chief = CallCharacter(key: "chr_1", name: "Chief", template: "cos", owner_name: "Me", mine: true, on: true, cant: nil)
        await call.press(project: "prj_1", fetch: fetch(.success(staffCall(chief: chief))))
        XCTAssertNil(call.joining, "nothing until you're on the call")
        await call.systemStarted(try XCTUnwrap(system.started.first?.0))
    }

    func testTheChiefIsJoiningThenItsMachineThenItsNotesThenOn() async throws {
        try await joining(slow: .milliseconds(50))
        XCTAssertEqual(call.joining, "Chief is joining…")
        try await eventually { self.call.joining == "Chief is joining: getting its machine ready…" }

        room.others = [transcriber]
        call.joinArrived(transcriber)
        XCTAssertEqual(call.joining, "Chief is joining…", "its worker is in")

        var talker = chiefJoin
        talker.attributes = ["stage": "reading"]
        room.others = [transcriber, talker]
        call.joinArrived(talker)
        XCTAssertEqual(call.joining, "Chief is reading its notes…")

        talker.attributes = ["stage": ""]
        room.others = [transcriber, talker]
        call.roomChanged()
        XCTAssertNil(call.joining)

        call.leave()
        await call.systemEnded(system.started[0].0)
        XCTAssertNil(call.joining)
    }

    func testAWarmJoinNeverSaysItsMachine() async throws {
        try await joining(slow: .milliseconds(50))
        room.others = [transcriber, chiefJoin]
        call.roomChanged()
        XCTAssertNil(call.joining)
        try await Task.sleep(for: .milliseconds(150))
        XCTAssertNil(call.joining, "the clock stopped once it was on")
    }

    func testAChiefThatCantJoinOrIsntAskedSaysNoJoining() async throws {
        let cant = CallCharacter(key: "chr_1", name: "Chief", template: "cos", owner_name: "Me", mine: true, on: false, cant: "its machine is offline")
        await call.press(project: "prj_1", fetch: fetch(.success(staffCall(chief: cant))))
        await call.systemStarted(try XCTUnwrap(system.started.first?.0))
        XCTAssertEqual(call.phase, .on)
        XCTAssertNil(call.joining)
        call.leave()
        await call.systemEnded(system.started[0].0)

        await call.press(project: "prj_1", fetch: fetch(.success(staffCall(chief: nil))))
        await call.systemStarted(try XCTUnwrap(system.started.last?.0))
        XCTAssertNil(call.joining)
    }

    func testTheStaffCallDecodesAsControlSendsIt() throws {
        let got = try JSONDecoder().decode(StaffCall.self, from: Data(#"""
        {"room":{"id":"room_staff","kind":"dm","name":"","last":3,"unread":0,"mentions":0,"archived":false,"writable":true,"project":"prj_1","staff":true},
         "ticket":{"url":"wss://lk","room":"r","token":"t","identity":"account:a:1","name":"Aaron","expires_at":1797031595433,"transcribed":true},
         "chief":{"key":"k","name":"Chief","template":"cos","owner_name":"Aaron","mine":true,"on":false,"cant":"its machine is offline"}}
        """#.utf8))
        XCTAssertEqual(got.room.id, "room_staff")
        XCTAssertEqual(got.ticket.token, "t")
        XCTAssertEqual(got.chief?.cant, "its machine is offline")
        let none = try JSONDecoder().decode(StaffCall.self, from: Data(#"""
        {"room":{"id":"r","kind":"dm","name":"","last":0,"unread":0,"mentions":0,"archived":false,"writable":true},
         "ticket":{"url":"wss://lk","room":"r","token":"t","identity":"i","name":"n","expires_at":0,"transcribed":false}}
        """#.utf8))
        XCTAssertNil(none.chief)
    }
}

/// Waits a little for `done`, as a Task the call started finishes.
@MainActor
func eventually(_ done: @escaping @MainActor () -> Bool, file: StaticString = #filePath, line: UInt = #line) async throws {
    for _ in 0..<100 {
        if done() { return }
        try await Task.sleep(for: .milliseconds(10))
    }
    XCTFail("never happened", file: file, line: line)
}

// "Talk to Chief of Staff" (Arugula #2178): what the Action Button's press
// does to the call, with #2177's fakes for LiveKit and the system, and how
// long a press waits for Home.

import XCTest
@testable import Arugula

@MainActor
final class TalkToChiefTests: XCTestCase {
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
        UserDefaults.standard.removeObject(forKey: "chiefCall.project")
    }

    private func fetch() -> ChiefCall.Fetch {
        { project in
            self.fetched.append(project)
            return staffCall()
        }
    }

    func testOffTheCallItJoinsTheStaffRoomOpenedLast() async throws {
        ChiefCall.remember(project: "prj_1")
        XCTAssertEqual(call.pressProject, "prj_1")
        let did = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(did, .joining("prj_1"))
        XCTAssertEqual(fetched, ["prj_1"])
        XCTAssertEqual(system.started.map(\.1), ["Chief of staff"])
        await call.systemStarted(system.started[0].0)
        XCTAssertEqual(call.phase, .on)
        XCTAssertFalse(call.muted)
    }

    func testASecondPressMutesAndAThirdUnmutes() async throws {
        ChiefCall.remember(project: "prj_1")
        _ = await call.pressFromIntent(fetch: fetch())
        let id = system.started[0].0
        await call.systemStarted(id)

        let second = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(second, .muting(true))
        XCTAssertEqual(system.mutes, [true])
        await call.systemMuted(id, true)
        XCTAssertTrue(call.muted)

        let third = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(third, .muting(false))
        XCTAssertEqual(system.mutes, [true, false])
        await call.systemMuted(id, false)
        XCTAssertFalse(call.muted)
        XCTAssertEqual(fetched, ["prj_1"], "a press on the call asks control nothing")
        XCTAssertEqual(system.started.count, 1, "and starts no second call")
    }

    func testOnACallItStaysInTheCallsProject() async throws {
        ChiefCall.remember(project: "prj_1")
        _ = await call.pressFromIntent(fetch: fetch())
        await call.systemStarted(system.started[0].0)
        // Another staff room opened while on the call.
        ChiefCall.remember(project: "prj_2")
        XCTAssertEqual(call.pressProject, "prj_1")
        let did = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(did, .muting(true))
        XCTAssertEqual(fetched, ["prj_1"])
    }

    func testAPressWhileJoiningWaits() async throws {
        ChiefCall.remember(project: "prj_1")
        _ = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(call.phase, .joining)
        let did = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(did, .wait)
        XCTAssertEqual(system.started.count, 1)
        XCTAssertEqual(system.mutes, [])
    }

    func testAPressAfterACallEndedJoinsAgain() async throws {
        ChiefCall.remember(project: "prj_1")
        _ = await call.pressFromIntent(fetch: fetch())
        await call.systemStarted(system.started[0].0)
        call.dropped("The call ended.")
        let did = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(did, .joining("prj_1"))
        XCTAssertEqual(system.started.count, 2)
    }

    func testNoStaffRoomOpenedYetCallsNobody() async throws {
        XCTAssertNil(call.pressProject)
        let did = await call.pressFromIntent(fetch: fetch())
        XCTAssertEqual(did, .noProject)
        XCTAssertTrue(fetched.isEmpty)
        XCTAssertTrue(system.started.isEmpty)
    }

    func testHomeTakesAPressOnce() {
        let center = TalkCenter()
        XCTAssertFalse(center.take(), "nothing asked")
        center.request()
        XCTAssertNotNil(center.asked)
        XCTAssertTrue(center.take())
        XCTAssertNil(center.asked)
        XCTAssertFalse(center.take(), "taken already")
    }

    func testAPressLeftWaitingAMinuteIsDropped() {
        var now = Date(timeIntervalSince1970: 1000)
        let center = TalkCenter(now: { now })
        center.request()
        now += 59
        XCTAssertTrue(center.take())
        center.request()
        now += 61
        XCTAssertFalse(center.take(), "a press left through a sign-in starts nothing")
        XCTAssertNil(center.asked)
    }

    func testTheIntentOpensTheAppAndLeavesItsPress() async throws {
        XCTAssertTrue(TalkToChiefIntent.openAppWhenRun, "CallKit can't start a call from the background")
        _ = try await TalkToChiefIntent().perform()
        XCTAssertTrue(TalkCenter.shared.take())
    }

    func testItsInShortcutsAndSiri() {
        let shortcuts = ArugulaShortcuts.appShortcuts
        XCTAssertEqual(shortcuts.count, 1)
    }

    // ＋'s "Call your chief of staff" (Arugula #2214).

    func testTheMenuOffTheCallJoinsTheStaffRoomOpenedLast() async throws {
        ChiefCall.remember(project: "prj_1")
        let did = await call.pressFromMenu(fetch: fetch())
        XCTAssertEqual(did, .joining("prj_1"))
        XCTAssertEqual(fetched, ["prj_1"])
        XCTAssertEqual(system.started.map(\.1), ["Chief of staff"])
        await call.systemStarted(system.started[0].0)
        XCTAssertEqual(call.phase, .on)
    }

    func testTheMenuOnTheCallOnlyShowsIt() async throws {
        ChiefCall.remember(project: "prj_1")
        _ = await call.pressFromMenu(fetch: fetch())
        await call.systemStarted(system.started[0].0)
        let did = await call.pressFromMenu(fetch: fetch())
        XCTAssertEqual(did, .showing)
        XCTAssertEqual(system.mutes, [], "the menu doesn't mute")
        XCTAssertFalse(call.muted)
        XCTAssertEqual(system.started.count, 1)
        XCTAssertEqual(fetched, ["prj_1"])
    }

    func testTheMenuWhileJoiningStartsNoSecondCall() async throws {
        ChiefCall.remember(project: "prj_1")
        _ = await call.pressFromMenu(fetch: fetch())
        XCTAssertEqual(call.phase, .joining)
        let did = await call.pressFromMenu(fetch: fetch())
        XCTAssertEqual(did, .showing)
        XCTAssertEqual(system.started.count, 1)
    }

    func testHomeKnowsAPressCameFromTheMenu() {
        let center = TalkCenter()
        center.request(from: .menu)
        XCTAssertEqual(center.from, .menu)
        XCTAssertTrue(center.take())
        center.request()
        XCTAssertEqual(center.from, .intent)
    }
}

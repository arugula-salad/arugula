// CallKit's provider for the chief of staff's call (Arugula #2177), with
// CallKit stood in for: what it asks of CallKit, what it reports, and what
// CallKit's actions do to the call.

import CallKit
import XCTest
@testable import Arugula

final class FakeProvider: CallProviding {
    weak var delegate: CXProviderDelegate?
    var updates: [(UUID, String?)] = []
    var connecting: [UUID] = []
    var connected: [UUID] = []
    var ended: [(UUID, CXCallEndedReason)] = []

    func setDelegate(_ delegate: CXProviderDelegate?, queue _: DispatchQueue?) { self.delegate = delegate }
    func reportCall(with UUID: UUID, updated update: CXCallUpdate) { updates.append((UUID, update.localizedCallerName)) }
    func reportOutgoingCall(with UUID: UUID, startedConnectingAt _: Date?) { connecting.append(UUID) }
    func reportOutgoingCall(with UUID: UUID, connectedAt _: Date?) { connected.append(UUID) }
    func reportCall(with UUID: UUID, endedAt _: Date?, reason endedReason: CXCallEndedReason) { ended.append((UUID, endedReason)) }
}

final class FakeController: CallRequesting, @unchecked Sendable {
    var actions: [CXAction] = []
    var fail = false

    func request(_ transaction: CXTransaction) async throws {
        if fail { throw Failed() }
        actions += transaction.actions
    }
}

@MainActor
final class FakeDelegate: CallSystemDelegate {
    var said: [String] = []
    func systemStarted(_ id: UUID) async { said.append("started \(id)") }
    func systemMuted(_ id: UUID, _ muted: Bool) async { said.append("muted \(muted) \(id)") }
    func systemEnded(_ id: UUID) async { said.append("ended \(id)") }
}

@MainActor
final class CallKitSystemTests: XCTestCase {
    var provider: FakeProvider!
    var controller: FakeController!
    var delegate: FakeDelegate!
    var audio: [Bool] = []
    var system: CallKitSystem!

    override func setUp() async throws {
        provider = FakeProvider()
        controller = FakeController()
        delegate = FakeDelegate()
        audio = []
        system = CallKitSystem(provider: provider, controller: controller, audio: { [unowned self] in audio.append($0) })
        system.delegate = delegate
    }

    func testItIsTheProvidersDelegate() {
        XCTAssertTrue(provider.delegate === system)
    }

    func testOneVoiceCallKeptOutOfRecents() {
        let c = CallKitSystem.configuration
        XCTAssertFalse(c.includesCallsInRecents)
        XCTAssertFalse(c.supportsVideo)
        XCTAssertEqual(c.maximumCallGroups, 1)
        XCTAssertEqual(c.maximumCallsPerCallGroup, 1)
        XCTAssertEqual(c.supportedHandleTypes, [.generic])
    }

    func testStartAsksCallKitForAnOutgoingCallNamedForTheChief() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        let start = try XCTUnwrap(controller.actions.first as? CXStartCallAction)
        XCTAssertEqual(start.callUUID, id)
        XCTAssertEqual(start.handle.value, "Chief of staff")
        XCTAssertEqual(start.handle.type, .generic)
        XCTAssertEqual(provider.updates.first?.0, id)
        XCTAssertEqual(provider.updates.first?.1, "Chief of staff")
        XCTAssertEqual(system.current, id)
    }

    func testAStartCallKitRefusesThrowsAndHoldsNothing() async {
        controller.fail = true
        do {
            try await system.start(id: UUID(), title: "Chief of staff")
            XCTFail("it started")
        } catch {}
        XCTAssertNil(system.current)
        XCTAssertTrue(provider.updates.isEmpty)
    }

    func testCallKitsStartConnectsTheCall() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        let ok = await system.handleStart(id)
        XCTAssertTrue(ok)
        XCTAssertEqual(provider.connecting, [id])
        XCTAssertEqual(delegate.said, ["started \(id)"])
        system.connected(id: id)
        XCTAssertEqual(provider.connected, [id])

        let other = await system.handleStart(UUID())
        XCTAssertFalse(other, "only the call it asked for")
    }

    func testMuteGoesThroughCallKitAndComesBack() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        system.requestMuted(id: id, true)
        try await eventually { self.controller.actions.count == 2 }
        let mute = try XCTUnwrap(controller.actions.last as? CXSetMutedCallAction)
        XCTAssertEqual(mute.callUUID, id)
        XCTAssertTrue(mute.isMuted)

        // The lock screen's mute, or the app's coming back.
        _ = await system.handleMuted(id, true)
        XCTAssertEqual(delegate.said, ["muted true \(id)"])
    }

    func testEndGoesThroughCallKitAndComesBack() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        system.requestEnd(id: id)
        try await eventually { self.controller.actions.count == 2 }
        XCTAssertEqual((controller.actions.last as? CXEndCallAction)?.callUUID, id)
        await system.handleEnd(id)
        XCTAssertEqual(delegate.said, ["ended \(id)"])
        XCTAssertNil(system.current)
    }

    func testAnEndCallKitRefusesEndsItHereAnyway() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        controller.fail = true
        system.requestEnd(id: id)
        try await eventually { self.delegate.said == ["ended \(id)"] }
        XCTAssertNil(system.current)
    }

    func testADroppedCallIsReportedFailedOnce() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        system.reportEnded(id: UUID(), failed: true)
        XCTAssertTrue(provider.ended.isEmpty, "not another call's")
        system.reportEnded(id: id, failed: true)
        system.reportEnded(id: id, failed: true)
        XCTAssertEqual(provider.ended.map(\.0), [id])
        XCTAssertEqual(provider.ended.first?.1, .failed)
    }

    func testTheAudioEngineRunsOnlyWhileCallKitHasTheSession() {
        system.handleAudio(true)
        system.handleAudio(false)
        XCTAssertEqual(audio, [true, false])
    }

    func testAResetEndsTheCall() async throws {
        let id = UUID()
        try await system.start(id: id, title: "Chief of staff")
        await system.handleReset()
        XCTAssertEqual(delegate.said, ["ended \(id)"])
        await system.handleReset()
        XCTAssertEqual(delegate.said.count, 1, "nothing left to end")
    }

    func testWithoutCallKitEveryAskIsDoneAtOnce() async throws {
        let plain = PlainAudioSystem()
        plain.delegate = delegate
        let id = UUID()
        try await plain.start(id: id, title: "Chief of staff")
        plain.requestMuted(id: id, true)
        plain.requestEnd(id: id)
        try await eventually { self.delegate.said.count == 3 }
        XCTAssertEqual(Set(delegate.said), ["started \(id)", "muted true \(id)", "ended \(id)"])
    }
}

// Who holds the chief of staff's call for the phone (Arugula #2177): CallKit,
// so it keeps going when the phone locks and shows as a call (the green
// pill, the Dynamic Island, the lock screen's mute and end), or, where
// CallKit isn't allowed, background audio alone.
//
// CallKit isn't allowed in apps on China's App Store, so there the call runs
// without it (Jake's pick on #2178): the `audio` background mode keeps it
// going when the phone locks, with only the microphone dot to show it. The
// simulator has no CallKit either, so it runs the same way there.
//
// Each join is reported as an outgoing call, kept out of the Phone app's
// Recents. With CallKit, LiveKit doesn't set up the audio session itself:
// its engine runs only between the provider's didActivate and didDeactivate
// (LiveKit's README, "Integration with CallKit").

import AVFoundation
import CallKit
import Foundation
import StoreKit

@MainActor
enum CallSystems {
    /// The system this phone holds calls with, and whether it's CallKit's.
    static func forThisPhone() async -> (CallSystem, Bool) {
        if await CallRegion.callKitAllowed() {
            return (CallKitSystem.shared, true)
        }
        return (PlainAudioSystem(), false)
    }
}

/// Whether CallKit may hold the call here.
enum CallRegion {
    /// Not where the App Store is China's (`CHN`), nor where the phone's
    /// region is (`CN`) when the store doesn't say.
    static func callKit(storefront: String?, region: String?) -> Bool {
        storefront != "CHN" && region != "CN"
    }

    static func callKitAllowed() async -> Bool {
        #if targetEnvironment(simulator)
        return false
        #else
        let store = await Storefront.current?.countryCode
        return callKit(storefront: store, region: Locale.current.region?.identifier)
        #endif
    }
}

/// CallKit's side the system talks to, so a test can stand in for it.
protocol CallProviding: AnyObject {
    func setDelegate(_ delegate: CXProviderDelegate?, queue: DispatchQueue?)
    func reportCall(with UUID: UUID, updated update: CXCallUpdate)
    func reportOutgoingCall(with UUID: UUID, startedConnectingAt dateStartedConnecting: Date?)
    func reportOutgoingCall(with UUID: UUID, connectedAt dateConnected: Date?)
    func reportCall(with UUID: UUID, endedAt dateEnded: Date?, reason endedReason: CXCallEndedReason)
}

extension CXProvider: CallProviding {}

/// The app's asks of CallKit (start, mute, end), so a test can see them.
protocol CallRequesting: AnyObject {
    func request(_ transaction: CXTransaction) async throws
}

extension CXCallController: CallRequesting {}

@MainActor
final class CallKitSystem: NSObject, CallSystem {
    /// One provider for the app, as CallKit wants.
    static let shared = CallKitSystem(
        provider: CXProvider(configuration: CallKitSystem.configuration),
        controller: CXCallController(),
        audio: CallKitSystem.liveKitAudio)

    weak var delegate: CallSystemDelegate?
    private let provider: CallProviding
    private let controller: CallRequesting
    /// The call's audio session is CallKit's now (`true`), or no longer.
    private let audio: (Bool) throws -> Void
    /// The call CallKit holds for this app, if any.
    private(set) var current: UUID?

    init(provider: CallProviding, controller: CallRequesting, audio: @escaping (Bool) throws -> Void) {
        self.provider = provider
        self.controller = controller
        self.audio = audio
        super.init()
        provider.setDelegate(self, queue: nil)
    }

    /// One call at a time, voice only, and not in Recents.
    static var configuration: CXProviderConfiguration {
        let c = CXProviderConfiguration()
        c.supportsVideo = false
        c.maximumCallGroups = 1
        c.maximumCallsPerCallGroup = 1
        c.supportedHandleTypes = [.generic]
        c.includesCallsInRecents = false
        return c
    }

    /// LiveKit's audio engine runs only while CallKit has the session.
    static func liveKitAudio(_ on: Bool) throws {
        if on {
            try AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP, .defaultToSpeaker])
        }
        try LiveKitCallRoom.engine(on)
    }

    func start(id: UUID, title: String) async throws {
        current = id
        let start = CXStartCallAction(call: id, handle: CXHandle(type: .generic, value: title))
        do {
            try await controller.request(CXTransaction(action: start))
        } catch {
            if current == id { current = nil }
            throw error
        }
        let update = CXCallUpdate()
        update.localizedCallerName = title
        update.supportsHolding = false
        update.supportsGrouping = false
        update.supportsUngrouping = false
        update.supportsDTMF = false
        update.hasVideo = false
        provider.reportCall(with: id, updated: update)
    }

    func connected(id: UUID) {
        provider.reportOutgoingCall(with: id, connectedAt: Date())
    }

    func requestMuted(id: UUID, _ muted: Bool) {
        let controller = controller
        Task { try? await controller.request(CXTransaction(action: CXSetMutedCallAction(call: id, muted: muted))) }
    }

    func requestEnd(id: UUID) {
        let controller = controller
        Task {
            do {
                try await controller.request(CXTransaction(action: CXEndCallAction(call: id)))
            } catch {
                // CallKit no longer has it: end it here anyway.
                await self.handleEnd(id)
            }
        }
    }

    func reportEnded(id: UUID, failed: Bool) {
        guard current == id else { return }
        current = nil
        provider.reportCall(with: id, endedAt: Date(), reason: failed ? .failed : .remoteEnded)
    }

    // What CallKit asks of the app, by the call's id: the provider's
    // delegate below hands each one here, on the main queue.

    func handleStart(_ id: UUID) async -> Bool {
        guard id == current else { return false }
        provider.reportOutgoingCall(with: id, startedConnectingAt: Date())
        await delegate?.systemStarted(id)
        return true
    }

    func handleMuted(_ id: UUID, _ muted: Bool) async -> Bool {
        guard id == current else { return false }
        await delegate?.systemMuted(id, muted)
        return true
    }

    func handleEnd(_ id: UUID) async {
        if current == id { current = nil }
        await delegate?.systemEnded(id)
    }

    func handleAudio(_ on: Bool) {
        try? audio(on)
    }

    func handleReset() async {
        guard let id = current else { return }
        await handleEnd(id)
    }
}

extension CallKitSystem: CXProviderDelegate {
    nonisolated func providerDidReset(_: CXProvider) {
        Task { @MainActor in await handleReset() }
    }

    nonisolated func provider(_: CXProvider, perform action: CXStartCallAction) {
        let id = action.callUUID
        // Fulfilled at once: the call is "connecting" until the room is up.
        action.fulfill()
        Task { @MainActor in _ = await handleStart(id) }
    }

    nonisolated func provider(_: CXProvider, perform action: CXSetMutedCallAction) {
        let id = action.callUUID, muted = action.isMuted
        action.fulfill()
        Task { @MainActor in _ = await handleMuted(id, muted) }
    }

    nonisolated func provider(_: CXProvider, perform action: CXEndCallAction) {
        let id = action.callUUID
        action.fulfill()
        Task { @MainActor in await handleEnd(id) }
    }

    nonisolated func provider(_: CXProvider, didActivate _: AVAudioSession) {
        Task { @MainActor in handleAudio(true) }
    }

    nonisolated func provider(_: CXProvider, didDeactivate _: AVAudioSession) {
        Task { @MainActor in handleAudio(false) }
    }
}

/// Without CallKit: the app asks, and it's done. LiveKit sets up the audio
/// session itself, and the `audio` background mode keeps the call going
/// while the phone is locked.
@MainActor
final class PlainAudioSystem: CallSystem {
    weak var delegate: CallSystemDelegate?

    func start(id: UUID, title _: String) async throws {
        Task { await delegate?.systemStarted(id) }
    }

    func connected(id _: UUID) {}

    func requestMuted(id: UUID, _ muted: Bool) {
        Task { await delegate?.systemMuted(id, muted) }
    }

    func requestEnd(id: UUID) {
        Task { await delegate?.systemEnded(id) }
    }

    func reportEnded(id _: UUID, failed _: Bool) {}
}

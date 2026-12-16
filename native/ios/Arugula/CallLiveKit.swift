// The chief of staff's call in LiveKit (Arugula #2177): LiveKit's Swift SDK,
// the app's one Swift package, as `ChiefCall`'s `CallRoom`. The ticket comes
// from control; LiveKit only connects, publishes the microphone, and says
// who's on and what they send.

import Foundation
import LiveKit

@MainActor
final class LiveKitCallRoom: CallRoom {
    weak var events: CallRoomEvents?
    private let room = Room()
    private var listener: Listener?

    /// With CallKit (`callKit`), LiveKit leaves the audio session to it and
    /// its engine waits for CallKit's didActivate; without, LiveKit sets the
    /// session up itself.
    init(callKit: Bool) {
        AudioManager.shared.audioSession.isAutomaticConfigurationEnabled = !callKit
        try? Self.engine(!callKit)
    }

    /// LiveKit's audio engine may run (`true`), or not.
    nonisolated static func engine(_ on: Bool) throws {
        try AudioManager.shared.setEngineAvailability(on ? .default : .none)
    }

    func connect(url: String, token: String) async throws {
        let l = Listener(self)
        listener = l
        room.add(delegate: l)
        try await room.connect(url: url, token: token)
    }

    func disconnect() async {
        if let listener { room.remove(delegate: listener) }
        listener = nil
        await room.disconnect()
    }

    func setMicrophone(_ on: Bool) async throws {
        try await room.localParticipant.setMicrophone(enabled: on)
    }

    func releaseMicrophone() async {
        for p in room.localParticipant.localAudioTracks {
            try? await room.localParticipant.unpublish(publication: p)
        }
    }

    func send(_ data: Data, topic: String, to identities: [String]) async throws {
        let options = DataPublishOptions(destinationIdentities: identities.map { Participant.Identity(from: $0) }, topic: topic, reliable: true)
        try await room.localParticipant.publish(data: data, options: options)
    }

    var me: CallJoin? {
        let p = room.localParticipant
        guard p.identity != nil else { return nil }
        return Self.join(p, me: true)
    }

    var others: [CallJoin] {
        room.remoteParticipants.values.map { Self.join($0, me: false) }
    }

    nonisolated private static func join(_ p: Participant, me: Bool) -> CallJoin {
        let mic = p.audioTracks.first
        return CallJoin(
            identity: p.identity?.stringValue ?? "", metadata: p.metadata, name: p.name ?? "",
            me: me, muted: mic == nil || mic?.isMuted == true, speaking: p.isSpeaking, joinedAt: p.joinedAt,
            attributes: p.attributes)
    }

    /// Why LiveKit let go of you, in the web's words (call-people.ts's
    /// `endedWords`).
    nonisolated static func words(_ error: LiveKitError?) -> String {
        switch error?.type {
        case .duplicateIdentity: "You joined this call from another device, which took this one's place."
        case .participantRemoved: "You were removed from the call."
        case .roomDeleted: "The call ended."
        case .serverShutdown: "The call's server restarted."
        case .joinFailure, .timedOut: "Couldn't connect to the call."
        case .stateMismatch, .network: "The connection to the call dropped."
        default: "You were disconnected from the call."
        }
    }

    /// LiveKit's delegate, which it calls from its own queues: each event
    /// goes to the call on the main actor.
    private final class Listener: NSObject, RoomDelegate, @unchecked Sendable {
        private weak var owner: LiveKitCallRoom?

        init(_ owner: LiveKitCallRoom) { self.owner = owner }

        private func changed() {
            Task { @MainActor [weak owner] in owner?.events?.roomChanged() }
        }

        func room(_: Room, participantDidConnect participant: RemoteParticipant) {
            let join = LiveKitCallRoom.join(participant, me: false)
            Task { @MainActor [weak owner] in owner?.events?.joinArrived(join) }
        }

        func room(_: Room, participantDidDisconnect _: RemoteParticipant) { changed() }
        func room(_: Room, didUpdateSpeakingParticipants _: [Participant]) { changed() }
        func room(_: Room, participant _: Participant, didUpdateName _: String) { changed() }
        func room(_: Room, participant _: Participant, didUpdateMetadata _: String?) { changed() }
        func room(_: Room, participant _: Participant, didUpdateAttributes _: [String: String]) { changed() }
        func room(_: Room, participant _: Participant, trackPublication _: TrackPublication, didUpdateIsMuted _: Bool) { changed() }
        func room(_: Room, participant _: RemoteParticipant, didPublishTrack _: RemoteTrackPublication) { changed() }
        func room(_: Room, participant _: RemoteParticipant, didUnpublishTrack _: RemoteTrackPublication) { changed() }
        func room(_: Room, participant _: LocalParticipant, didPublishTrack _: LocalTrackPublication) { changed() }
        func room(_: Room, participant _: LocalParticipant, didUnpublishTrack _: LocalTrackPublication) { changed() }

        func room(_: Room, participant: RemoteParticipant?, didReceiveData data: Data, forTopic topic: String, encryptionType _: EncryptionType) {
            guard let from = participant?.identity?.stringValue else { return }
            Task { @MainActor [weak owner] in owner?.events?.received(data, topic: topic, from: from) }
        }

        func room(_: Room, didStartReconnectWithMode _: ReconnectMode) {
            Task { @MainActor [weak owner] in owner?.events?.reconnecting(true) }
        }

        func room(_: Room, didCompleteReconnectWithMode _: ReconnectMode) {
            Task { @MainActor [weak owner] in owner?.events?.reconnecting(false) }
        }

        func room(_: Room, didDisconnectWithError error: LiveKitError?) {
            // Leaving yourself removes this listener first, so any
            // disconnect that reaches here is the room letting go.
            let why = LiveKitCallRoom.words(error)
            Task { @MainActor [weak owner] in owner?.events?.dropped(why) }
        }
    }
}

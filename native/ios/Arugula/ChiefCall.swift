// Talking to your chief of staff (Arugula #2177, spike #2176): the call in
// your staff room, joined from control's one route for it
// (`POST /api/chat/projects/{project}/staff/call`, #2180), which brings the
// chief of staff on. One call at a time, for the whole app: it outlives the
// view that started it, as the web's does.
//
// The call runs in LiveKit (`CallRoom`, ./CallLiveKit.swift) and is held by
// the system (`CallSystem`, ./CallSystem.swift): CallKit's, so it keeps going
// while the phone is locked and shows in the Dynamic Island, or, where
// CallKit isn't allowed (China) and in the simulator, background audio
// alone. Every start, mute and end goes through the system and comes back
// here, so the lock screen's buttons and the app's do the same.
//
// What the web's call does, the app does too:
// - a press when you're off the call joins it, and one when you're on mutes
//   or unmutes (Jake's pick on #2178);
// - holding is "Hold to ask": `ptt` packets to the call's worker, so what you
//   say while holding is for the chief of staff. Held while muted, it
//   unmutes for as long as it's held;
// - one person's joins share one microphone (Arugula #2153): the newest
//   join speaks, an older one goes quiet, and unmuting there ("Use this
//   device") takes it back with a `call.mic` claim;
// - asked to hang up when you're alone on the call with it (Arugula #2230),
//   the chief of staff says goodbye and sends your joins `call.end`: the
//   call ends here as on Leave, through the system.

import Foundation

/// A LiveKit room, or a test's.
@MainActor
protocol CallRoom: AnyObject {
    var events: CallRoomEvents? { get set }
    func connect(url: String, token: String) async throws
    /// Leave, as you: the room says nothing more.
    func disconnect() async
    /// Publish and open the microphone, or mute it.
    func setMicrophone(_ on: Bool) async throws
    /// Stop publishing the microphone: another join of yours has it.
    func releaseMicrophone() async
    func send(_ data: Data, topic: String, to identities: [String]) async throws
    var me: CallJoin? { get }
    var others: [CallJoin] { get }
}

/// What the room tells the call.
@MainActor
protocol CallRoomEvents: AnyObject {
    /// Who's on, who speaks or who's muted changed.
    func roomChanged()
    func joinArrived(_ join: CallJoin)
    func received(_ data: Data, topic: String, from identity: String)
    /// LiveKit lost the connection and is trying again (`true`), or got it back.
    func reconnecting(_ yes: Bool)
    /// The room let go of you, and why in words.
    func dropped(_ why: String)
}

/// Who holds the call for the phone: CallKit, or background audio alone.
@MainActor
protocol CallSystem: AnyObject {
    var delegate: CallSystemDelegate? { get set }
    /// Ask for a call; the system answers with `systemStarted`.
    func start(id: UUID, title: String) async throws
    func connected(id: UUID)
    /// Ask to mute or unmute; the system answers with `systemMuted`.
    func requestMuted(id: UUID, _ muted: Bool)
    /// Ask to end; the system answers with `systemEnded`.
    func requestEnd(id: UUID)
    /// The call ended on its own (the room dropped it, or it never started).
    func reportEnded(id: UUID, failed: Bool)
}

@MainActor
protocol CallSystemDelegate: AnyObject {
    func systemStarted(_ id: UUID) async
    func systemMuted(_ id: UUID, _ muted: Bool) async
    func systemEnded(_ id: UUID) async
}

@MainActor
final class ChiefCall: ObservableObject {
    static let shared = ChiefCall(
        makeRoom: { LiveKitCallRoom(callKit: $0) },
        makeSystem: { await CallSystems.forThisPhone() })

    enum Phase: Equatable {
        case idle
        case joining
        case on
        case reconnecting
        /// It ended without your leaving: why, in words.
        case ended(String)
    }

    @Published private(set) var phase: Phase = .idle
    /// The project whose staff room the call is in.
    @Published private(set) var project: String?
    @Published private(set) var people: [CallPerson] = []
    @Published private(set) var muted = false
    /// Your microphone is on another device of yours (Arugula #2153).
    @Published private(set) var elsewhere = false
    /// "Hold to ask" is held.
    @Published private(set) var asking = false
    /// Your chief of staff, as control said when you joined: whether it's
    /// on, or why it can't join.
    @Published private(set) var chief: CallCharacter?
    /// Control said you have no chief of staff that can join this room.
    @Published private(set) var noChief = false

    /// On the call, or on the way.
    var isOn: Bool { phase == .joining || phase == .on || phase == .reconnecting }

    /// Gets the staff call's ticket for a project: control, or a test's.
    typealias Fetch = (String) async throws -> StaffCall

    private let makeRoom: (Bool) -> CallRoom
    private let makeSystem: () async -> (CallSystem, Bool)
    private var room: CallRoom?
    private var system: CallSystem?
    private var callKit = false
    private var id: UUID?
    private var ticket: CallTicket?
    /// The highest microphone claim this join has seen among yours.
    private var top: MicClaim?
    /// Hold to ask was pressed while muted: let go, it mutes again.
    private var mutedBeforeAsk = false
    /// Hold to ask is held, maybe before the call is up.
    private var wantsAsk = false

    /// `makeSystem` answers the system and whether it's CallKit's.
    /// The system without CallKit, for when CallKit refuses a call.
    private let makePlain: @MainActor () -> CallSystem

    init(makeRoom: @escaping (Bool) -> CallRoom, makeSystem: @escaping () async -> (CallSystem, Bool), makePlain: @escaping @MainActor () -> CallSystem = { PlainAudioSystem() }) {
        self.makeRoom = makeRoom
        self.makeSystem = makeSystem
        self.makePlain = makePlain
    }

    // MARK: What you do

    /// One press (the call button, later the Action Button): off the call
    /// it joins, on it it mutes or unmutes.
    func press(project: String, fetch: @escaping Fetch) async {
        if isOn {
            if phase == .on { setMuted(!muted) }
        } else {
            await join(project: project, fetch: fetch)
        }
    }

    /// Hold to ask (`down`) or let go. Off the call, holding joins it first,
    /// and asks once it's up if it's still held.
    func ask(_ down: Bool, project: String, fetch: @escaping Fetch) async {
        wantsAsk = down
        if down, !isOn {
            await join(project: project, fetch: fetch)
            return
        }
        await applyAsk()
    }

    func join(project: String, fetch: @escaping Fetch) async {
        guard !isOn else { return }
        // Held to ask as it joins: kept for once it's up.
        let held = wantsAsk
        reset()
        wantsAsk = held
        phase = .joining
        self.project = project
        Self.remember(project: project)
        let got: StaffCall
        do {
            got = try await fetch(project)
        } catch {
            if phase == .joining, self.project == project { phase = .ended("Couldn't start the call: \(describe(error))") }
            return
        }
        // Left while control was asked.
        guard phase == .joining, self.project == project else { return }
        ticket = got.ticket
        chief = got.chief
        noChief = got.chief == nil
        let (sys, callKit) = await makeSystem()
        guard phase == .joining, self.project == project else { return }
        sys.delegate = self
        system = sys
        self.callKit = callKit
        let id = UUID()
        self.id = id
        do {
            try await sys.start(id: id, title: "Chief of staff")
        } catch where callKit {
            // CallKit refused it (a phone it won't hold calls on): the call
            // goes on without it, on background audio alone.
            guard self.id == id else { return }
            let plain = makePlain()
            plain.delegate = self
            system = plain
            self.callKit = false
            try? await plain.start(id: id, title: "Chief of staff")
        } catch {
            if self.id == id { finish(.ended("Couldn't start the call: \(describe(error))")) }
        }
    }

    func setMuted(_ muted: Bool) {
        guard let id, let system, phase == .on || phase == .reconnecting else { return }
        system.requestMuted(id: id, muted)
    }

    /// Leave the call. It goes on for the others, and ends 30 seconds after
    /// the last person leaves.
    func leave() {
        guard let id, let system else {
            reset()
            return
        }
        system.requestEnd(id: id)
    }

    /// Clear a call that ended, for a fresh start.
    func dismiss() {
        if case .ended = phase { reset() }
    }

    // MARK: Inside

    private func applyAsk() async {
        guard phase == .on, let room, asking != wantsAsk else { return }
        let down = wantsAsk
        asking = down
        if down, muted {
            mutedBeforeAsk = true
            setMuted(false)
        } else if !down, mutedBeforeAsk {
            mutedBeforeAsk = false
            setMuted(true)
        }
        // To each worker: while the call moves to the chief of staff's
        // machine, the old one may not have left yet.
        let to = room.others.filter(\.whose.transcriber).map(\.identity)
        if !to.isEmpty { try? await room.send(CallTopic.pttPacket(down), topic: CallTopic.ptt, to: to) }
    }

    /// Another join of yours, not a character's or the worker's.
    private func yours(_ j: CallJoin) -> Bool {
        guard let me = room?.me else { return false }
        return !j.whose.agent && !j.whose.transcriber && j.identity != me.identity && j.whose.id == me.whose.id
    }

    /// Your microphone off here: another join of yours has it.
    private func yieldMic() async {
        guard let room, isOn else { return }
        elsewhere = true
        muted = true
        await room.releaseMicrophone()
        roomChanged()
    }

    /// Take your microphone from your other joins: open it here, then tell
    /// them, unless one outranked this claim meanwhile.
    private func take() async throws {
        guard let room, let me = room.me else { return }
        let claim = MicClaim(n: (top?.n ?? 0) + 1, identity: me.identity)
        top = claim
        try await room.setMicrophone(true)
        if top != claim { return await yieldMic() }
        elsewhere = false
        let to = room.others.filter(yours).map(\.identity)
        if !to.isEmpty { try await room.send(claim.packet, topic: CallTopic.mic, to: to) }
    }

    private func finish(_ phase: Phase) {
        let r = room
        room = nil
        if let r { Task { await r.disconnect() } }
        reset()
        self.phase = phase
    }

    private func reset() {
        room = nil
        system = nil
        id = nil
        ticket = nil
        top = nil
        phase = .idle
        people = []
        muted = false
        elsewhere = false
        asking = false
        wantsAsk = false
        mutedBeforeAsk = false
        chief = nil
        noChief = false
    }

    // MARK: The project last opened

    private static let lastKey = "chiefCall.project"

    /// The project whose staff room was opened last: where a call with no
    /// screen to start from goes (Jake's pick on #2178).
    static var lastProject: String? { UserDefaults.standard.string(forKey: lastKey) }

    static func remember(project: String) {
        UserDefaults.standard.set(project, forKey: lastKey)
    }
}

extension ChiefCall: CallSystemDelegate {
    func systemStarted(_ id: UUID) async {
        guard id == self.id, let ticket, phase == .joining else { return }
        let r = makeRoom(callKit)
        r.events = self
        room = r
        do {
            try await r.connect(url: ticket.url, token: ticket.token)
        } catch {
            guard self.id == id else { return }
            system?.reportEnded(id: id, failed: true)
            return finish(.ended("Couldn't connect to the call: \(describe(error))"))
        }
        guard self.id == id else { return await r.disconnect() }
        phase = .on
        system?.connected(id: id)
        // The newest join speaks: this one, as it joins.
        do {
            try await take()
        } catch {
            muted = true
        }
        roomChanged()
        await applyAsk()
    }

    func systemMuted(_ id: UUID, _ muted: Bool) async {
        guard id == self.id, let room else { return }
        do {
            if muted {
                try await room.setMicrophone(false)
            } else if elsewhere {
                try await take()
            } else {
                try await room.setMicrophone(true)
            }
            self.muted = muted
        } catch {
            self.muted = true
        }
        roomChanged()
    }

    func systemEnded(_ id: UUID) async {
        guard id == self.id else { return }
        let r = room
        reset()
        await r?.disconnect()
    }
}

extension ChiefCall: CallRoomEvents {
    func roomChanged() {
        guard let room else { return }
        var joins = room.others
        if var me = room.me {
            me.muted = muted
            joins.insert(me, at: 0)
        }
        people = CallPerson.of(joins)
    }

    func joinArrived(_ join: CallJoin) {
        // A newer join of yours speaks: this one goes quiet. One the server
        // says is older (seen again after a reconnect) doesn't.
        let older = join.joinedAt.flatMap { a in room?.me?.joinedAt.map { a < $0 } } ?? false
        if phase == .on, yours(join), !older, !elsewhere {
            Task { await yieldMic() }
        }
        roomChanged()
    }

    func received(_ data: Data, topic: String, from identity: String) {
        // Your chief of staff hung up for you (Arugula #2230): only a
        // character's join ends it, as Leave does.
        if topic == CallTopic.end {
            if room?.others.first(where: { $0.identity == identity })?.whose.agent == true { leave() }
            return
        }
        guard topic == CallTopic.mic, let j = room?.others.first(where: { $0.identity == identity }), yours(j),
              let claim = MicClaim(packet: data, from: identity), claim.outranks(top) else { return }
        top = claim
        Task { await yieldMic() }
    }

    func reconnecting(_ yes: Bool) {
        guard phase == .on || phase == .reconnecting else { return }
        phase = yes ? .reconnecting : .on
    }

    func dropped(_ why: String) {
        guard let id, isOn else { return }
        system?.reportEnded(id: id, failed: true)
        finish(.ended(why))
    }
}

extension ChiefCall {
    /// Join or toggle with this app's control.
    func press(_ control: Control, project: String) async {
        await press(project: project, fetch: Self.fetch(control))
    }

    func ask(_ down: Bool, _ control: Control, project: String) async {
        await ask(down, project: project, fetch: Self.fetch(control))
    }

    static func fetch(_ control: Control) -> Fetch {
        { project in
            try JSONDecoder().decode(StaffCall.self, from: try await control.call("POST", "/api/chat/projects/\(project)/staff/call"))
        }
    }
}

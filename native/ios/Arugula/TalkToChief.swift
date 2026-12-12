// "Talk to Chief of Staff" (Arugula #2178, spike #2176): an App Intent, so
// the iPhone's Action Button (Settings → Action Button → Shortcut), Shortcuts
// and Siri can start the chief of staff's call (#2177) or, on it, mute and
// unmute (Jake's pick).
//
// CallKit won't start a call from an intent running in the background, so
// the intent opens the app (Face ID first on a locked phone) and leaves its
// press with `TalkCenter`. Home, which holds control and the project picked,
// takes it: it opens the staff room of the call's project, else of the one
// opened last (Jake's pick), and presses the call there.

import AppIntents
import Foundation

struct TalkToChiefIntent: AppIntent {
    static let title: LocalizedStringResource = "Talk to Chief of Staff"
    static let description = IntentDescription("Start a call with your chief of staff, or mute and unmute it when you're on one.")
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        TalkCenter.shared.request()
        return .result()
    }
}

struct ArugulaShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: TalkToChiefIntent(),
            phrases: [
                "Talk to Chief of Staff in \(.applicationName)",
                "Talk to my chief of staff in \(.applicationName)",
                "Call my chief of staff in \(.applicationName)",
            ],
            shortTitle: "Talk to Chief of Staff",
            systemImageName: "phone.fill")
    }
}

/// A press from the intent or ＋'s menu, until Home takes it.
@MainActor
final class TalkCenter: ObservableObject {
    static let shared = TalkCenter()

    /// Where a press came from.
    enum From { case intent, menu }

    /// When the intent asked, if Home hasn't taken it yet.
    @Published private(set) var asked: Date?
    /// Where the press waiting came from.
    private(set) var from = From.intent

    /// A press older than this is dropped: one left waiting through a
    /// sign-in doesn't start a call when it's done.
    static let fresh: TimeInterval = 60

    private let now: () -> Date

    init(now: @escaping () -> Date = Date.init) {
        self.now = now
    }

    func request(from: From = .intent) {
        self.from = from
        asked = now()
    }

    /// The press waiting, taken: true when there is a fresh one.
    func take() -> Bool {
        guard let asked else { return false }
        self.asked = nil
        return now().timeIntervalSince(asked) < Self.fresh
    }
}

extension ChiefCall {
    /// What a press from the intent did.
    enum Pressed: Equatable {
        /// Joining the call in this project's staff room.
        case joining(String)
        /// Asked to mute (`true`) or unmute.
        case muting(Bool)
        /// The call is on its way up or reconnecting: nothing yet.
        case wait
        /// No staff room has been opened, so there's no chief of staff to call.
        case noProject
        /// Already on the call: its staff room is open, nothing else.
        case showing
    }

    /// The project an intent's press goes to: the call's own, else the
    /// staff room's opened last.
    var pressProject: String? { isOn ? project : Self.lastProject }

    /// The Action Button's press: off the call it joins the staff room
    /// opened last, on it it mutes or unmutes.
    func pressFromIntent(fetch: @escaping Fetch) async -> Pressed {
        if isOn {
            guard phase == .on else { return .wait }
            let to = !muted
            setMuted(to)
            return .muting(to)
        }
        guard let project = Self.lastProject else { return .noProject }
        await join(project: project, fetch: fetch)
        return .joining(project)
    }
}

extension ChiefCall {
    /// ＋'s "Call your chief of staff" (Arugula #2214): off the call it
    /// joins as the Action Button does; on it, it only opens the staff room,
    /// whose bar holds the call.
    func pressFromMenu(fetch: @escaping Fetch) async -> Pressed {
        if isOn { return .showing }
        return await pressFromIntent(fetch: fetch)
    }
}

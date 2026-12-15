// A guided session on the iPhone's call bar (Arugula #2256): its words, its
// moves as control takes them, and the store reading and moving it as the
// web's guided.ts does, against a fake control. Compiled with
// Arugula/GuidedRead.swift by run.sh.

import Foundation

var failedGuided = 0
func checkGuide(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedGuided += 1 }
}

private func session(rev: Int = 1, current: String? = "a2", states: [StepState] = [.passed, .open, .open], log: [GuidedEntry] = [], ended: Int? = nil) -> String {
    let steps = zip(["a1", "a2", "a3"], states).map { id, st in
        #"{"id":"\#(id)","title":"Open **the** [app](https://x)","see":"It opens","snag_if":"It doesn't","budget":60,"state":"\#(st.rawValue)"}"#
    }
    let entries = log.map { e in
        #"{"seq":\#(e.seq),"at":\#(e.at),"kind":"\#(e.kind)","text":"\#(e.text)"\#(e.step.map { #","step":"\#($0)""# } ?? ""),"by":{"kind":"account","id":"acc_1","name":"Sam"}}"#
    }
    let cur = current.map { #""current":"\#($0)","# } ?? ""
    let end = ended.map { #""ended_at":\#($0),"# } ?? ""
    return #"{"id":"gds_1","room":"room_1","title":"Onboarding","steps":[\#(steps.joined(separator: ","))],\#(cur)\#(end)"started_at":1000,"runner":{"kind":"chief_of_staff","name":""},"findings":{},"started_by":{"kind":"account","id":"acc_1"},"rev":\#(rev),"log":[\#(entries.joined(separator: ","))]}"#
}

private func decode(_ json: String) -> GuidedSession? {
    try? JSONDecoder().decode(GuidedSession.self, from: Data(json.utf8))
}

/// Control, as a test plays it: each request is kept, and answered by `answer`.
@MainActor
private final class FakeControl {
    var asked: [(method: String, path: String, body: [String: Any]?)] = []
    var answer: (String, String, [String: Any]?) throws -> String = { _, _, _ in "{}" }

    var call: GuidedWatch.Call {
        { [self] m, p, b in
            asked.append((m, p, b))
            return Data(try answer(m, p, b).utf8)
        }
    }
}

private struct Dropped: Error {}

@MainActor
func checkGuided() async {
    // Words, as guided-words.ts says them.
    checkGuide(GuidedWords.clock(247_000) == "4:07", "the clock reads 4:07")
    checkGuide(GuidedWords.clock(3_727_000) == "1:02:07", "past an hour, 1:02:07")
    checkGuide(GuidedWords.clock(-5) == "0:00", "never below nought")
    checkGuide(GuidedWords.plain("Open **the** [app](https://x)  `now`") == "Open the app now", "a step's Markdown as one plain line")
    checkGuide(StepState.allCases.map(\.mark) == ["○", "✓", "✕", "↷"], "each state has its mark")
    checkGuide(StepState.snagged.word == "snag" && StepState.skipped.word == "skipped", "and its word")

    guard let s = decode(session(states: [.passed, .skipped, .open])) else {
        return checkGuide(false, "a session decodes")
    }
    checkGuide(s.steps.map(\.id) == ["a1", "a2", "a3"] && s.steps[0].snagIf == "It doesn't" && s.steps[0].budget == 60, "a session decodes, snag_if and budget too")
    checkGuide(GuidedWords.place(s) == "Step 2 of 3", "where it is: Step 2 of 3")
    checkGuide(GuidedWords.tally(s.steps) == "1 passed · 1 skipped · 1 to run", "its tally leaves out the noughts")
    checkGuide(GuidedWords.stillToRun(s).map(\.id) == ["a2", "a3"], "still to run: the skipped first, then the open")
    checkGuide(!GuidedWords.atEnd(s), "not at the end while a step is open")
    var done = s
    done.steps[2].state = .snagged
    checkGuide(GuidedWords.atEnd(done), "at the end once only skipped steps are left")
    checkGuide(GuidedWords.stillToRun(done).map(\.id) == ["a2"], "and the skipped one is offered again")
    done.current = nil
    checkGuide(GuidedWords.place(done) == "Past the last step", "past the last step")
    checkGuide(GuidedWords.tally([]) == "No steps", "no steps")
    checkGuide(decode(#"{"id":"gds_2","steps":[{"title":"x","state":"wobbly"}]}"#)?.steps.first?.state == .open, "a state this build doesn't know reads as open")

    // The time on the step, from the entry that made it current.
    let timed = decode(session(log: [
        GuidedEntry(seq: 1, at: 1000, step: "a1", kind: "started"),
        GuidedEntry(seq: 2, at: 31_000, step: "a2", kind: "moved"),
    ]))!
    checkGuide(GuidedWords.onStep(timed, now: 73_000) == 42_000, "42 s on the step since it moved there")
    checkGuide(GuidedWords.budget(timed.step, onStep: 42_000) == ("0:42 of 1:00", false), "within its budget")
    checkGuide(GuidedWords.budget(timed.step, onStep: 130_000) == ("2:10 of 1:00 · over budget", true), "over its budget")
    checkGuide(GuidedWords.budget(nil, onStep: 5000).words == "0:05 on this step", "no budget, just the time")
    checkGuide(GuidedWords.clockOf(timed, now: 248_000) == 247_000, "the clock runs from its start")
    let over = decode(session(ended: 42_000))!
    checkGuide(GuidedWords.ended(over) == "Session ended at 0:41 · 1 passed · 2 to run", "an ended one: its time and tally")

    // The log, whole and merged.
    let e = { (n: Int) in GuidedEntry(seq: n, at: n, kind: "note", text: "\(n)") }
    checkGuide(GuidedWords.wholeTo([e(1), e(2), e(4)]) == 2, "the log is whole to 2 with 3 missing")
    checkGuide(GuidedWords.withEntries([e(1), e(4)], [e(2), e(1)]).map(\.seq) == [1, 2, 4], "entries merge by seq, each once")

    // Moves, as control takes them.
    let next = GuidedOp.next(from: "a2").body(key: "k1")
    checkGuide(next["op"] as? String == "next" && next["from"] as? String == "a2" && next["key"] as? String == "k1", "Next carries from and its key")
    checkGuide(GuidedOp.back(from: nil).body(key: "k")["from"] == nil, "Back with no step has no from")
    checkGuide(GuidedOp.back(from: "a2").body(key: "k")["op"] as? String == "back", "Back is back")
    let pass = GuidedOp.mark("a2", .passed, note: "  fine ").body(key: "k")
    checkGuide(pass["op"] as? String == "mark" && pass["state"] as? String == "passed" && pass["text"] as? String == "fine" && pass["next"] as? Bool == true, "Passed marks, with the note, and moves on")
    let snag = GuidedOp.mark("a2", .snagged, note: "").body(key: "k")
    checkGuide(snag["state"] as? String == "snagged" && snag["text"] == nil && snag["next"] == nil, "Snag stays on the step; no note, no text")
    checkGuide(GuidedOp.mark("a2", .skipped, note: "") == .mark(step: "a2", state: .skipped, text: "", next: true), "Skip moves on")
    let note = GuidedOp.note(step: "a2", text: "slow ").body(key: "k")
    checkGuide(note["op"] as? String == "log" && note["kind"] as? String == "note" && note["text"] as? String == "slow", "a note is logged")
    checkGuide(GuidedOp.go(step: "a2").body(key: "k")["step"] as? String == "a2", "Go names its step")
    checkGuide(GuidedOp.end.body(key: "k")["op"] as? String == "end", "End is end")
    let k1 = GuidedOp.newKey(), k2 = GuidedOp.newKey()
    checkGuide(k1.hasPrefix("app:") && k1 != k2 && k1.count <= 120, "each move has a key of its own")

    // What control's answer means.
    checkGuide(GuidedAnswer.of(.success(Data(session().utf8))) == .session(decode(session())!), "a session is a session")
    checkGuide(GuidedAnswer.of(.success(Data(#"{"ok":true}"#.utf8))) == .unsupported, "a 200 that isn't one: no guided sessions here")
    checkGuide(GuidedAnswer.of(.failure(GuidedRefused(status: 404, words: ""))) == .unsupported, "a bare 404: no guided sessions here")
    checkGuide(GuidedAnswer.of(.failure(GuidedRefused(status: 405, words: "x"))) == .unsupported, "a 405: no guided sessions here")
    checkGuide(GuidedAnswer.of(.failure(GuidedRefused(status: 404, words: "no guided session in this room"))) == .none, "control's 404: none yet")
    checkGuide(GuidedAnswer.of(.failure(GuidedRefused(status: 403, words: "not yours"))) == .failed("not yours"), "anything else, in control's words")
    checkGuide(GuidedAnswer.of(.failure(GuidedRefused(status: 500, words: ""))) == .failed("HTTP 500"), "or its status")

    // The store: reads the room's, then only news.
    let c = FakeControl()
    c.answer = { _, _, _ in session(rev: 3, log: [GuidedEntry(seq: 1, at: 1000, step: "a1", kind: "started"), GuidedEntry(seq: 2, at: 2000, step: "a2", kind: "moved")]) }
    let w = GuidedWatch(room: "room 1", call: c.call)
    await w.read(.room)
    checkGuide(c.asked.last?.path == "/api/chat/rooms/room%201/guided", "it reads the room's, escaped")
    checkGuide(w.loaded && w.supported && w.session?.current == "a2" && w.session?.log.count == 2, "and keeps it")

    await w.heard(id: "gds_1", rev: 3)
    checkGuide(c.asked.count == 1, "a rev it has already isn't read again")
    c.answer = { _, _, _ in session(rev: 4, current: "a3", states: [.passed, .passed, .open], log: [GuidedEntry(seq: 3, at: 3000, step: "a3", kind: "moved")]) }
    await w.heard(id: "gds_1", rev: 4)
    checkGuide(c.asked.last?.path == "/api/chat/rooms/room%201/guided/gds_1?after=2", "a newer one reads what's after its log")
    checkGuide(w.session?.current == "a3" && w.session?.log.map(\.seq) == [1, 2, 3], "the desktop's move shows here, its log whole")

    // A move: sent with its key and from, kept as control answers it.
    c.answer = { _, _, _ in #"{"session":\#(session(rev: 5, current: nil, states: [.passed, .passed, .passed])),"entries":[{"seq":4,"at":4000,"step":"a3","kind":"passed","text":"","by":{"kind":"account","id":"acc_1"}}]}"# }
    try? await w.move(.mark("a3", .passed, note: ""), key: "app:k")
    let sent = c.asked.last
    checkGuide(sent?.method == "POST" && sent?.path == "/api/chat/rooms/room%201/guided/gds_1/moves" && sent?.body?["key"] as? String == "app:k", "a move posts with its key")
    checkGuide(w.session?.rev == 5 && w.session?.current == nil && w.session?.log.map(\.seq) == [1, 2, 3, 4], "and its answer is kept, the log whole")

    // An older rev adds its entries and changes nothing else.
    c.answer = { _, _, _ in session(rev: 4, current: "a1", log: [GuidedEntry(seq: 5, at: 5000, kind: "note", text: "late")]) }
    await w.heard(id: "gds_1", rev: 6)
    checkGuide(w.session?.rev == 5 && w.session?.current == nil && w.session?.log.last?.text == "late", "an older answer keeps the newer step")

    // A gap in a move's entries (another move landed between) is read to fill it.
    let before = c.asked.count
    var calls = 0
    c.answer = { m, _, _ in
        calls += 1
        if m == "POST" {
            return #"{"session":\#(session(rev: 8)),"entries":[{"seq":8,"at":8000,"kind":"note","text":"x","by":{"kind":"account","id":"acc_1"}}]}"#
        }
        return session(rev: 8, log: [GuidedEntry(seq: 6, at: 6000, kind: "note"), GuidedEntry(seq: 7, at: 7000, kind: "note")])
    }
    try? await w.move(.note(step: "a2", text: "x"))
    checkGuide(c.asked.count == before + 2 && c.asked.last?.path.hasSuffix("?after=5") == true, "a gap is read after the log's whole part")
    checkGuide(w.session?.log.map(\.seq) == [1, 2, 3, 4, 5, 6, 7, 8], "and filled")

    // A move whose answer was lost is sent once more, with the same key.
    var posts: [String] = []
    c.answer = { m, _, b in
        guard m == "POST" else { return session(rev: 9) }
        posts.append(b?["key"] as? String ?? "")
        if posts.count == 1 { throw Dropped() }
        return #"{"session":\#(session(rev: 9)),"entries":[]}"#
    }
    try? await w.move(.next(from: "a2"))
    checkGuide(posts.count == 2 && posts[0] == posts[1] && !posts[0].isEmpty, "a lost move is sent again with its key")

    // One control refused isn't sent again, and says why.
    posts = []
    c.answer = { m, _, b in
        posts.append(b?["key"] as? String ?? "")
        throw GuidedRefused(status: 409, words: "the session ended")
    }
    var said = ""
    do { try await w.move(.next(from: "a2")) } catch { said = error.localizedDescription }
    checkGuide(posts.count == 1 && said == "the session ended", "a refused move is sent once, and says control's words")

    // A control with no guided sessions: nothing, and no error.
    let old = FakeControl()
    old.answer = { _, _, _ in throw GuidedRefused(status: 404, words: "") }
    let w2 = GuidedWatch(room: "room_2", call: old.call)
    await w2.read(.room)
    checkGuide(w2.loaded && !w2.supported && w2.session == nil && w2.error.isEmpty, "an older control shows nothing of them")
    try? await w2.move(.next(from: nil))
    checkGuide(old.asked.count == 1, "and nothing to move")

    // A failed read keeps what it had and says why.
    c.answer = { _, _, _ in throw GuidedRefused(status: 502, words: "control is busy") }
    await w.read(.room)
    checkGuide(w.session?.id == "gds_1" && w.error == "control is busy", "a failed read keeps the session, with why")
    _ = calls
}

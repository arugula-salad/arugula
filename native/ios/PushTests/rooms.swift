// Chat's kept rooms list (Arugula #2120): what Chat shows at once while it
// reads again. Compiled with Arugula/RoomsCache.swift by run.sh.

import Foundation

var failedRooms = 0
func checkRoom(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedRooms += 1 }
}

func checkRoomsCache() {
    let file = FileManager.default.temporaryDirectory.appendingPathComponent("rooms-\(UUID().uuidString).json")
    defer { try? FileManager.default.removeItem(at: file) }
    let a = Data(#"{"rooms":[{"id":"a"}]}"#.utf8)
    let b = Data(#"{"rooms":[{"id":"b"}]}"#.utf8)
    let t = Date()

    let cache = RoomsCache(file: file)
    checkRoom(cache.last() == nil, "nothing kept, nothing shown")
    cache.keep(a, asked: t)
    checkRoom(cache.last() == a, "the list read is kept")

    // Home's, the Inbox's and Chat's reads cross: a late answer to an older
    // ask doesn't replace a newer one.
    cache.keep(b, asked: t.addingTimeInterval(2))
    cache.keep(a, asked: t.addingTimeInterval(1))
    checkRoom(cache.last() == b, "an older ask's late answer doesn't replace a newer one")

    // The next launch has it.
    checkRoom(RoomsCache(file: file).last() == b, "a launch reads the last one's list")

    cache.forget()
    checkRoom(cache.last() == nil, "signing out forgets it")
    checkRoom(RoomsCache(file: file).last() == nil, "and the next launch has none")

    // Kept after a sign out, any ask counts again.
    cache.keep(a, asked: t)
    checkRoom(cache.last() == a, "after forgetting, the next read is kept")
}
